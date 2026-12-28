//! Fast scan of a whole NTFS volume: reads the Master File Table in one sweep
//! instead of opening every folder. Needs administrator rights on Windows.
//!
//! Everything read from disk is treated as untrusted: out-of-range values give
//! an error or a skipped record, never a panic.
use crate::scan::{Node, Progress};
use rayon::prelude::*;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::sync_channel;

const CHUNK: usize = 4 * 1024 * 1024;
const ROOT: usize = 5;
/// The first records belong to the file system itself.
const FIRST_USER: usize = 16;
const MAX_DEPTH: usize = 2000;

const STANDARD_INFO: u32 = 0x10;
const ATTRIBUTE_LIST: u32 = 0x20;
const FILE_NAME: u32 = 0x30;
const DATA: u32 = 0x80;
const REPARSE: u32 = 0xC0;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}
/// Record number of a file reference (the top 16 bits are a sequence number).
fn reference(b: &[u8], at: usize) -> Option<u64> {
    Some(u64_at(b, at)? & 0xFFFF_FFFF_FFFF)
}

struct Volume<R> {
    source: R,
    cluster: u64,
    record: usize,
    /// Bytes on the volume.
    size: u64,
}

/// (first cluster on disk, number of clusters)
type Runs = Vec<(u64, u64)>;

struct Attr<'a> {
    kind: u32,
    named: bool,
    resident: bool,
    flags: u16,
    raw: &'a [u8],
}

impl<'a> Attr<'a> {
    /// Contents of a resident attribute.
    fn value(&self) -> Option<&'a [u8]> {
        if !self.resident {
            return None;
        }
        let len = u32_at(self.raw, 0x10)? as usize;
        let at = u16_at(self.raw, 0x14)? as usize;
        self.raw.get(at..at.checked_add(len)?)
    }

    fn first_vcn(&self) -> Option<u64> {
        if self.resident { Some(0) } else { u64_at(self.raw, 0x10) }
    }

    /// File length; only the first piece of a split attribute carries it.
    fn len(&self) -> Option<u64> {
        if self.resident {
            Some(u32_at(self.raw, 0x10)? as u64)
        } else {
            u64_at(self.raw, 0x30)
        }
    }

    /// Bytes really allocated, which matters for sparse files.
    fn allocated(&self) -> Option<u64> {
        if self.resident {
            self.len()
        } else if self.flags & 0x8001 != 0 {
            u64_at(self.raw, 0x40)
        } else {
            u64_at(self.raw, 0x28)
        }
    }

    fn runs(&self) -> Option<Runs> {
        let mut at = u16_at(self.raw, 0x20)? as usize;
        let mut lcn = 0i64;
        let mut out = Vec::new();
        loop {
            let head = *self.raw.get(at)?;
            if head == 0 {
                return Some(out);
            }
            let (len_size, lcn_size) = ((head & 15) as usize, (head >> 4) as usize);
            // A table with holes makes no sense, hence no zero-sized offset.
            if !(1..=8).contains(&len_size) || !(1..=8).contains(&lcn_size) {
                return None;
            }
            let len = int(self.raw.get(at + 1..at + 1 + len_size)?);
            let step = int(self.raw.get(at + 1 + len_size..at + 1 + len_size + lcn_size)?);
            lcn = lcn.checked_add(step)?;
            if len <= 0 || lcn < 0 {
                return None;
            }
            out.push((lcn as u64, len as u64));
            at += 1 + len_size + lcn_size;
        }
    }
}

/// Little-endian signed integer of 1 to 8 bytes.
fn int(b: &[u8]) -> i64 {
    let mut full = [if b[b.len() - 1] & 0x80 != 0 { 0xFF } else { 0 }; 8];
    full[..b.len()].copy_from_slice(b);
    i64::from_le_bytes(full)
}

struct Attrs<'a> {
    record: &'a [u8],
    at: usize,
}

impl<'a> Iterator for Attrs<'a> {
    type Item = Attr<'a>;
    fn next(&mut self) -> Option<Attr<'a>> {
        let kind = u32_at(self.record, self.at)?;
        let len = u32_at(self.record, self.at + 4)? as usize;
        if kind == u32::MAX || len < 0x18 {
            return None;
        }
        let raw = self.record.get(self.at..self.at.checked_add(len)?)?;
        self.at += len;
        Some(Attr { kind, named: raw[9] != 0, resident: raw[8] == 0, flags: u16_at(raw, 12)?, raw })
    }
}

/// Checks a record and undoes the per-sector protection. False when unusable.
fn repair(record: &mut [u8]) -> bool {
    let fix = |record: &mut [u8]| -> Option<()> {
        if record.get(..4)? != b"FILE" {
            return None;
        }
        let table = u16_at(record, 4)? as usize;
        let count = u16_at(record, 6)? as usize;
        let mark = u16_at(record, table)?;
        for i in 1..count {
            let end = i * 512;
            if end > record.len() {
                break;
            }
            if u16_at(record, end - 2)? != mark {
                return None; // torn write
            }
            let original = u16_at(record, table + i * 2)?;
            record[end - 2..end].copy_from_slice(&original.to_le_bytes());
        }
        Some(())
    };
    fix(record).is_some()
}

fn attrs(record: &[u8]) -> Attrs<'_> {
    let used = (u32_at(record, 0x18).unwrap_or(0) as usize).min(record.len());
    Attrs { record: &record[..used], at: u16_at(record, 0x14).unwrap_or(u16::MAX) as usize }
}

/// What one record says about a file. Large files are spread over several.
struct Piece {
    target: u32,
    base: bool,
    is_dir: bool,
    link: bool,
    name: Option<(u32, Box<OsStr>)>,
    size: Option<u64>,
}

fn os_name(units: &[u8]) -> Box<OsStr> {
    let wide: Vec<u16> = units.as_chunks().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
    #[cfg(windows)]
    let name: OsString = std::os::windows::ffi::OsStringExt::from_wide(&wide);
    #[cfg(not(windows))]
    let name: OsString = String::from_utf16_lossy(&wide).into();
    name.into_boxed_os_str()
}

fn parse(record: &mut [u8], index: usize) -> Option<Piece> {
    if !repair(record) {
        return None;
    }
    let flags = u16_at(record, 0x16)?;
    if flags & 1 == 0 {
        return None; // deleted
    }
    let owner = reference(record, 0x20)?;
    let mut piece = Piece {
        target: if owner == 0 { index as u32 } else { u32::try_from(owner).ok()? },
        base: owner == 0,
        is_dir: flags & 2 != 0,
        link: false,
        name: None,
        size: None,
    };
    let mut allocated = None;
    let (mut offline, mut cloud) = (false, false);
    for a in attrs(record) {
        match a.kind {
            STANDARD_INFO => {
                let bits = a.value().and_then(|v| u32_at(v, 0x20)).unwrap_or(0);
                offline = bits & (0x1000 | 0x4_0000 | 0x40_0000) != 0;
            }
            FILE_NAME if piece.name.is_none() => {
                // Hard links have more names; the first one counts, so the
                // file is counted once. Namespace 2 is the short DOS alias.
                if let Some(v) = a.value()
                    && v.len() >= 0x42
                    && v[0x41] != 2
                    && let Some(units) = v.get(0x42..0x42 + v[0x40] as usize * 2)
                    && let Ok(parent) = u32::try_from(reference(v, 0)?)
                {
                    piece.name = Some((parent, os_name(units)));
                }
            }
            DATA if !a.named && a.first_vcn() == Some(0) => {
                piece.size = a.len();
                allocated = a.allocated();
            }
            REPARSE => {
                let tag = a.value().and_then(|v| u32_at(v, 0)).unwrap_or(0);
                // Name surrogates: symbolic links and junctions.
                piece.link |= tag & 0x2000_0000 != 0;
                cloud |= tag & 0xFFFF_0FFF == 0x9000_001A;
            }
            _ => {}
        }
    }
    if offline {
        piece.size = piece.size.map(|_| 0);
    } else if cloud {
        piece.size = piece.size.map(|s| s.min(allocated.unwrap_or(s)));
    }
    Some(piece)
}

impl<R: Read + Seek> Volume<R> {
    fn open(mut source: R) -> Result<(Self, u64), String> {
        // Raw volumes only allow whole-sector reads; 4096 covers every sector size.
        let mut boot = vec![0u8; 4096];
        source.read_exact(&mut boot).map_err(|e| e.to_string())?;
        if &boot[3..11] != b"NTFS    " {
            return Err("NTFS değil".into());
        }
        let bad = || "NTFS önyükleme kaydı okunamadı".to_string();
        let sector = u16_at(&boot, 11).ok_or_else(bad)? as u64;
        let per_cluster = match boot[13] {
            n @ 0..=128 => n as u64,
            n => 1u64.checked_shl(256 - n as u32).unwrap_or(0),
        };
        let cluster = sector * per_cluster;
        let record = match boot[64] as i8 {
            n if n > 0 => n as u64 * cluster,
            n => 1u64.checked_shl(n.unsigned_abs() as u32).unwrap_or(0),
        };
        let size = u64_at(&boot, 40).ok_or_else(bad)?.checked_mul(sector).ok_or_else(bad)?;
        let start = u64_at(&boot, 48).ok_or_else(bad)?;
        if !(512..=4096).contains(&sector)
            || !cluster.is_power_of_two()
            || cluster > 2 * 1024 * 1024
            || !(512..=65536).contains(&record)
            || !record.is_power_of_two()
        {
            return Err(bad());
        }
        Ok((Self { source, cluster, record: record as usize, size }, start))
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> Result<(), String> {
        self.source
            .seek(SeekFrom::Start(at))
            .and_then(|_| self.source.read_exact(buf))
            .map_err(|e| e.to_string())
    }

    fn check(&self, runs: &Runs) -> Result<(), String> {
        let end = self.size / self.cluster + 1;
        if runs.iter().all(|&(lcn, len)| lcn.checked_add(len).is_some_and(|e| e <= end)) {
            Ok(())
        } else {
            Err("MFT konumu geçersiz".into())
        }
    }

    /// Reads a small stretch of a stream described by `runs`.
    fn read_stream(&mut self, runs: &Runs, at: u64, len: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let first = at / self.cluster;
        let skip = (at % self.cluster) as usize;
        let mut vcn = 0;
        for &(lcn, count) in runs {
            let mut c = first.max(vcn) - vcn;
            while c < count && out.len() < skip + len {
                let mut buf = vec![0; self.cluster as usize];
                self.read_at((lcn + c) * self.cluster, &mut buf)?;
                out.extend(buf);
                c += 1;
            }
            vcn += count;
        }
        out.get(skip..skip + len).map(<[u8]>::to_vec).ok_or_else(|| "MFT eksik".into())
    }

    /// Where the table itself lies, and its length in bytes.
    fn table(&mut self, start: u64) -> Result<(Runs, u64), String> {
        let bad = || "MFT okunamadı".to_string();
        let at = start.checked_mul(self.cluster).filter(|&a| a < self.size).ok_or_else(bad)?;
        let mut first = vec![0; self.record.max(4096)];
        self.read_at(at, &mut first)?;
        let record = &mut first[..self.record];
        if !repair(record) {
            return Err(bad());
        }
        let data = |a: &Attr| a.kind == DATA && !a.named;
        let head = attrs(record).find(|a| data(a) && a.first_vcn() == Some(0)).ok_or_else(bad)?;
        let len = head.len().filter(|&l| l <= self.size).ok_or_else(bad)?;
        let mut runs = head.runs().ok_or_else(bad)?;
        self.check(&runs)?;

        // A very fragmented table lists its other pieces in an attribute list.
        if let Some(list) = attrs(record).find(|a| a.kind == ATTRIBUTE_LIST) {
            let list = if list.resident {
                list.value().ok_or_else(bad)?.to_vec()
            } else {
                let list_runs = list.runs().ok_or_else(bad)?;
                self.check(&list_runs)?;
                let len = list.len().filter(|&l| l <= 1 << 20).ok_or_else(bad)?;
                self.read_stream(&list_runs, 0, len as usize)?
            };
            let mut pieces = Vec::new();
            let mut at = 0;
            while let (Some(kind), Some(step)) = (u32_at(&list, at), u16_at(&list, at + 4)) {
                if step < 0x1A {
                    break;
                }
                let vcn = u64_at(&list, at + 8).ok_or_else(bad)?;
                if kind == DATA && list.get(at + 6) == Some(&0) && vcn > 0 {
                    pieces.push((vcn, reference(&list, at + 16).ok_or_else(bad)?));
                }
                at += step as usize;
            }
            pieces.sort_unstable();
            for (vcn, index) in pieces {
                // Pieces must join up; a gap would shift every later record.
                if runs.iter().map(|r| r.1).sum::<u64>() != vcn {
                    return Err(bad());
                }
                let at = index.checked_mul(self.record as u64).ok_or_else(bad)?;
                let mut record = self.read_stream(&runs, at, self.record)?;
                if !repair(&mut record) {
                    return Err(bad());
                }
                let more = attrs(&record)
                    .find(|a| data(a) && a.first_vcn() == Some(vcn))
                    .and_then(|a| a.runs())
                    .ok_or_else(bad)?;
                self.check(&more)?;
                runs.extend(more);
            }
        }
        if runs.iter().map(|r| r.1).sum::<u64>().saturating_mul(self.cluster) < len {
            return Err(bad());
        }
        Ok((runs, len))
    }
}

#[derive(Default)]
struct Slot {
    name: Option<Box<OsStr>>,
    size: u64,
    parent: u32,
    used: bool,
    is_dir: bool,
    link: bool,
}

/// Reads the volume behind `source`. `Ok(None)` when cancelled.
pub fn scan<R: Read + Seek + Send>(
    source: R,
    root_name: &OsStr,
    progress: &Progress,
) -> Result<Option<Node>, String> {
    let (mut volume, start) = Volume::open(source)?;
    let (runs, len) = volume.table(start)?;
    let record = volume.record;
    let total = usize::try_from(len / record as u64).map_err(|e| e.to_string())?;
    if total <= ROOT || total > u32::MAX as usize {
        return Err("MFT boyutu geçersiz".into());
    }
    progress.table_total.store(total as u64, Relaxed);
    let mut slots: Vec<Slot> = Vec::new();
    slots.resize_with(total, Slot::default);

    // One thread reads ahead while the others parse.
    let (tx, rx) = sync_channel::<Result<Vec<u8>, String>>(3);
    let error = std::thread::scope(|scope| {
        scope.spawn(move || {
            let mut left = len.next_multiple_of(volume.cluster);
            let mut buf = vec![0; CHUNK.min(left as usize)];
            let mut filled = 0;
            for (lcn, count) in runs {
                let mut at = lcn * volume.cluster;
                let mut bytes = (count * volume.cluster).min(left);
                left -= bytes;
                while bytes > 0 {
                    let n = bytes.min((buf.len() - filled) as u64) as usize;
                    if let Err(e) = volume.read_at(at, &mut buf[filled..filled + n]) {
                        let _ = tx.send(Err(e));
                        return;
                    }
                    filled += n;
                    at += n as u64;
                    bytes -= n as u64;
                    if filled == buf.len() {
                        let next = vec![0; CHUNK.min((bytes + left) as usize)];
                        if tx.send(Ok(std::mem::replace(&mut buf, next))).is_err() {
                            return; // cancelled
                        }
                        filled = 0;
                    }
                }
            }
        });
        let mut base = 0;
        for chunk in rx {
            let mut chunk = match chunk {
                Ok(c) => c,
                Err(e) => return Some(e),
            };
            if progress.cancel.load(Relaxed) {
                return None;
            }
            let pieces: Vec<Piece> = chunk
                .par_chunks_exact_mut(record)
                .enumerate()
                .filter_map(|(i, r)| parse(r, base + i))
                .collect();
            base += chunk.len() / record;
            let (mut files, mut bytes) = (0, 0);
            for p in pieces {
                let Some(slot) = slots.get_mut(p.target as usize) else { continue };
                if p.base {
                    slot.used = true;
                    slot.is_dir = p.is_dir;
                    files += !p.is_dir as u64;
                }
                slot.link |= p.link;
                // No real file is this long; the cap keeps damaged sizes from overflowing sums.
                if let Some(size) = p.size.map(|s| s.min(1 << 50)) {
                    slot.size = size;
                    bytes = u64::saturating_add(bytes, size);
                }
                if let (None, Some((parent, name))) = (&slot.name, p.name) {
                    slot.parent = parent;
                    slot.name = Some(name);
                }
            }
            progress.files.fetch_add(files, Relaxed);
            progress.bytes.fetch_add(bytes, Relaxed);
            progress.table_done.store(base.min(total) as u64, Relaxed);
        }
        None
    });
    if let Some(e) = error {
        return Err(e);
    }
    if progress.cancel.load(Relaxed) {
        return Ok(None);
    }
    if !slots[ROOT].used || !slots[ROOT].is_dir {
        return Err("Kök klasör bulunamadı".into());
    }
    let children = Children::new(&slots);
    let mut root = build(&mut slots, &children, ROOT, 0);
    root.name = root_name.into();
    Ok(Some(root))
}

/// Children of every record, packed into one list.
struct Children {
    start: Vec<u32>,
    list: Vec<u32>,
}

impl Children {
    fn new(slots: &[Slot]) -> Self {
        let wanted = |i: usize, s: &Slot| {
            i >= FIRST_USER && s.used && !s.link && s.name.is_some() && (s.parent as usize) < slots.len()
        };
        let mut start = vec![0u32; slots.len() + 1];
        for (i, s) in slots.iter().enumerate() {
            if wanted(i, s) {
                start[s.parent as usize + 1] += 1;
            }
        }
        for i in 1..start.len() {
            start[i] += start[i - 1];
        }
        let mut next = start.clone();
        let mut list = vec![0; start[slots.len()] as usize];
        for (i, s) in slots.iter().enumerate() {
            if wanted(i, s) {
                let at = &mut next[s.parent as usize];
                list[*at as usize] = i as u32;
                *at += 1;
            }
        }
        Self { start, list }
    }

    fn of(&self, i: usize) -> &[u32] {
        &self.list[self.start[i] as usize..self.start[i + 1] as usize]
    }
}

/// Every record has one parent, so nothing reachable from the root can loop.
fn build(slots: &mut [Slot], children: &Children, index: usize, depth: usize) -> Node {
    let slot = &mut slots[index];
    let mut node = Node {
        name: slot.name.take().unwrap_or_default(),
        size: slot.size,
        files: 1,
        is_dir: slot.is_dir,
        denied: false,
        open: false,
        children: Vec::new(),
    };
    if node.is_dir {
        node.size = 0;
        node.files = 0;
        if depth < MAX_DEPTH {
            node.children = children
                .of(index)
                .iter()
                .map(|&c| build(slots, children, c as usize, depth + 1))
                .collect();
        }
        node.size = node.children.iter().map(|c| c.size).fold(0, u64::saturating_add);
        node.files = node.children.iter().map(|c| c.files).sum();
        node.sort();
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::io::Cursor;

    #[test]
    fn signed_integers() {
        assert_eq!(int(&[0x7F]), 127);
        assert_eq!(int(&[0xFF]), -1);
        assert_eq!(int(&[0x00, 0x80]), -32768);
        assert_eq!(int(&[0, 0, 1]), 65536);
    }

    #[test]
    fn rejects_other_data() {
        for bytes in [vec![], vec![0; 10], vec![0; 8192], vec![0xFF; 8192]] {
            assert!(scan(Cursor::new(bytes), "x".as_ref(), &Progress::default()).is_err());
        }
    }

    fn flat(node: &Node, at: String, out: &mut BTreeMap<String, (u64, u64)>) {
        for c in &node.children {
            let path = format!("{at}/{}", c.label());
            out.insert(path.clone(), (c.size, c.files));
            flat(c, path, out);
        }
    }

    /// The list has one line per item: size (or `d` for a folder), a tab, the path.
    /// DISKGROVE_IMAGE=disk.img DISKGROVE_LIST=list.txt cargo test -- --ignored
    #[test]
    #[ignore = "needs an NTFS image and the list of what it holds"]
    fn matches_known_contents() {
        let list = std::fs::read_to_string(std::env::var("DISKGROVE_LIST").unwrap()).unwrap();
        let file = std::fs::File::open(std::env::var("DISKGROVE_IMAGE").unwrap()).unwrap();
        let progress = Progress::default();
        let tree = scan(file, "".as_ref(), &progress).unwrap().unwrap();
        let mut found = BTreeMap::new();
        flat(&tree, String::new(), &mut found);
        // The one file with hard links counts under a single name, whichever it is.
        let linked = |p: &str| p.starts_with("/links/") || p == "/Windows/System32/a.dll";
        let links: Vec<_> = found.iter().filter(|(p, _)| linked(p)).map(|(_, v)| *v).collect();
        assert_eq!(links, [(5_000_000, 1)]);
        found.retain(|p, _| !linked(p));
        let mut total = 5_000_000;
        let mut expected = 0;
        for line in list.lines() {
            let (size, path) = line.split_once('\t').unwrap();
            if linked(path) {
                continue;
            }
            let item = found.get(path).unwrap_or_else(|| panic!("missing {path}"));
            if size != "d" {
                let size: u64 = size.parse().unwrap();
                assert_eq!(*item, (size, 1), "{path}");
                total += size;
            }
            expected += 1;
        }
        assert_eq!(found.len(), expected);
        assert_eq!(tree.size, total);
        assert_eq!(progress.table_done.load(Relaxed), progress.table_total.load(Relaxed));
        println!("{expected} items, {total} bytes");
    }

    /// Damaged tables must give an error or a partial tree, never a crash.
    #[test]
    #[ignore = "needs an NTFS image"]
    fn survives_damage() {
        let mut file = std::fs::File::open(std::env::var("DISKGROVE_IMAGE").unwrap()).unwrap();
        let mut image = vec![0; 24 * 1024 * 1024];
        file.read_exact(&mut image).unwrap();
        let mut seed = 7u64;
        let mut random = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let start = u64_at(&image, 48).unwrap() as usize * 4096;
        for round in 0..150 {
            let mut bad = image.clone();
            for _ in 0..2000 {
                let at = if round % 3 == 0 { random(100) } else { start + random(4 << 20) };
                bad[at] = random(256) as u8;
                if round % 3 == 0 && random(4) == 0 {
                    break;
                }
            }
            let _ = scan(Cursor::new(bad), "x".as_ref(), &Progress::default());
        }
    }

    /// Real Windows volume; needs administrator rights and scans all of C:.
    #[cfg(windows)]
    #[test]
    #[ignore = "scans the C: drive of this computer"]
    fn live_drive() {
        use std::time::Instant;
        let dir = std::path::PathBuf::from(r"C:\diskgrove-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ğüşıöç")).unwrap();
        for i in 0..300usize {
            std::fs::write(dir.join("ğüşıöç").join(format!("dosya {i}.bin")), vec![1; i * 97]).unwrap();
        }
        // The table is read from the disk, so what was just written must be there.
        let flushed = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Write-VolumeCache -DriveLetter C"])
            .status()
            .unwrap();
        assert!(flushed.success());

        let root = std::path::Path::new(r"C:\");
        let began = Instant::now();
        let fast = crate::scan::scan(root, &Progress::default()).unwrap().unwrap();
        println!("fast: {:.1?}, {} files, {} bytes", began.elapsed(), fast.root.files, fast.root.size);
        assert!(fast.fast, "the fast scan was not used");

        // The folder scan of a whole drive can take many minutes, so measure its pace.
        let progress = Progress::default();
        let began = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..6 {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    println!("folders: {:.0?}, {} files", began.elapsed(), progress.files.load(Relaxed));
                }
                progress.cancel.store(true, Relaxed);
            });
            crate::scan::scan_folders(root, &progress).unwrap();
        });

        for place in ["diskgrove-test", r"Program Files\dotnet", r"Program Files\Git"] {
            let mut node = &fast.root;
            for name in place.split('\\') {
                node = node.children.iter().find(|c| c.label() == name).unwrap();
            }
            let slow = crate::scan::scan_folders(&root.join(place), &Progress::default()).unwrap().unwrap();
            let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
            flat(node, String::new(), &mut a);
            flat(&slow, String::new(), &mut b);
            if place == "diskgrove-test" {
                assert_eq!(a.len(), 301);
                assert_eq!(a, b);
            }
            // Folder totals may differ because of hard links; single files may not.
            let is_file = |p: &String| !b.keys().any(|q| q.starts_with(&format!("{p}/")));
            let differ: Vec<_> =
                a.iter().filter(|(p, v)| b.get(*p).is_some_and(|w| w != *v) && is_file(p)).collect();
            println!("{place}: {} in the table, {} in folders, {} differ", a.len(), b.len(), differ.len());
            assert!(a.keys().all(|p| b.contains_key(p)), "{place} has items that do not exist");
            assert!(differ.is_empty(), "{:?}", &differ[..differ.len().min(10)]);
            assert!(!a.is_empty());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
