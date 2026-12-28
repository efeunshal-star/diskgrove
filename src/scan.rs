//! Folder tree: parallel scan, statistics and removal.
use crate::{mft, platform};
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

/// Position of a node: child index at every level, starting from the root.
pub type NodePath = Vec<usize>;

pub struct Node {
    pub name: Box<OsStr>,
    pub size: u64,
    /// Files at or below this node (1 for a file).
    pub files: u64,
    pub is_dir: bool,
    /// The folder could not be (fully) read.
    pub denied: bool,
    /// Expanded in the tree view.
    pub open: bool,
    /// Largest first.
    pub children: Vec<Node>,
}

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub denied: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
    /// Records of the NTFS file table; 0 during a normal scan.
    pub table_total: AtomicU64,
    pub table_done: AtomicU64,
}

pub struct Scan {
    pub root: Node,
    /// Read from the NTFS file table.
    pub fast: bool,
}

/// Size a file really takes locally. Cloud-only files (OneDrive etc.) take none.
fn local_size(meta: &fs::Metadata) -> u64 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x4_0000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
        if meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0 {
            return 0;
        }
    }
    meta.len()
}

/// Scans `root`, the fast way when possible. `Ok(None)` when cancelled.
pub fn scan(root: &Path, progress: &Progress) -> Result<Option<Scan>, String> {
    // Recursion follows folder depth. More threads than cores, because they mostly wait.
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get() * 2).clamp(8, 32);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .stack_size(16 * 1024 * 1024)
        .build()
        .map_err(|e| e.to_string())?;
    pool.install(|| {
        if let Some(volume) = platform::open_volume(root) {
            match mft::scan(volume, root.as_os_str(), progress) {
                Ok(root) => {
                    return Ok(root.map(|mut root| {
                        root.open = true;
                        Scan { root, fast: true }
                    }));
                }
                // Not NTFS, or something unexpected: start over folder by folder.
                Err(_) => {
                    for counter in [&progress.files, &progress.bytes, &progress.table_total, &progress.table_done] {
                        counter.store(0, Relaxed);
                    }
                }
            }
        }
        Ok(scan_folders(root, progress)?.map(|root| Scan { root, fast: false }))
    })
}

pub fn scan_folders(root: &Path, progress: &Progress) -> Result<Option<Node>, String> {
    // Checked up front so a missing drive is an error and not an empty tree.
    fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut node = scan_dir(root, root.as_os_str().into(), progress);
    node.open = true;
    Ok((!progress.cancel.load(Relaxed)).then_some(node))
}

fn scan_dir(path: &Path, name: Box<OsStr>, progress: &Progress) -> Node {
    let mut node = Node {
        name,
        size: 0,
        files: 0,
        is_dir: true,
        denied: false,
        open: false,
        children: Vec::new(),
    };
    if progress.cancel.load(Relaxed) {
        return node;
    }
    if let Ok(mut current) = progress.current.try_lock() {
        *current = path.display().to_string();
    }
    let mut dirs: Vec<OsString> = Vec::new();
    match fs::read_dir(path) {
        Err(_) => node.denied = true,
        Ok(entries) => {
            for entry in entries {
                let Ok(entry) = entry else {
                    node.denied = true;
                    continue;
                };
                // Links and junctions are skipped: their target is counted where it lives.
                let Ok(kind) = entry.file_type() else { continue };
                if kind.is_symlink() {
                    continue;
                }
                if kind.is_dir() {
                    dirs.push(entry.file_name());
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                let size = local_size(&meta);
                node.size += size;
                node.files += 1;
                node.children.push(Node {
                    name: entry.file_name().into_boxed_os_str(),
                    size,
                    files: 1,
                    is_dir: false,
                    denied: false,
                    open: false,
                    children: Vec::new(),
                });
            }
        }
    }
    progress.files.fetch_add(node.files, Relaxed);
    progress.bytes.fetch_add(node.size, Relaxed);
    if node.denied {
        progress.denied.fetch_add(1, Relaxed);
    }
    let subdirs: Vec<Node> = dirs
        .into_par_iter()
        .map(|name| scan_dir(&path.join(&name), name.into_boxed_os_str(), progress))
        .collect();
    for dir in &subdirs {
        node.size += dir.size;
        node.files += dir.files;
    }
    node.children.extend(subdirs);
    node.sort();
    node.children.shrink_to_fit();
    node
}

impl Node {
    pub fn sort(&mut self) {
        self.children
            .sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    }

    pub fn label(&self) -> String {
        self.name.to_string_lossy().into_owned()
    }

    pub fn get(&self, path: &[usize]) -> Option<&Node> {
        path.iter().try_fold(self, |n, &i| n.children.get(i))
    }

    pub fn get_mut(&mut self, path: &[usize]) -> Option<&mut Node> {
        path.iter().try_fold(self, |n, &i| n.children.get_mut(i))
    }

    /// Path on disk; the root's name is its full path.
    pub fn disk_path(&self, path: &[usize]) -> PathBuf {
        let mut out = PathBuf::from(&*self.name);
        let mut node = self;
        for &i in path {
            node = &node.children[i];
            out.push(&*node.name);
        }
        out
    }

    fn names(&self, path: &[usize]) -> Vec<Box<OsStr>> {
        (1..=path.len())
            .filter_map(|n| self.get(&path[..n]))
            .map(|n| n.name.clone())
            .collect()
    }

    /// Deepest still existing position for a chain of names.
    fn resolve(&self, names: &[Box<OsStr>]) -> NodePath {
        let mut node = self;
        let mut out = Vec::new();
        for name in names {
            let Some(i) = node.children.iter().position(|c| c.name == *name) else { break };
            out.push(i);
            node = &node.children[i];
        }
        out
    }

    /// Drops a node, fixes totals and order, and moves the paths in `keep` to
    /// where their nodes are now (or to their closest surviving ancestor).
    pub fn remove(&mut self, path: &[usize], keep: &mut [&mut NodePath]) {
        let Some((size, files)) = self.get(path).map(|n| (n.size, n.files)) else { return };
        let Some((&last, parent)) = path.split_last() else { return };
        let kept: Vec<_> = keep.iter().map(|p| self.names(p)).collect();
        for depth in 0..=parent.len() {
            let node = self.get_mut(&parent[..depth]).expect("ancestor exists");
            node.size -= size;
            node.files -= files;
        }
        self.get_mut(parent).expect("parent exists").children.remove(last);
        // Deepest first: sorting a level must not move the ones still to visit.
        for depth in (0..=parent.len()).rev() {
            self.get_mut(&parent[..depth]).expect("ancestor exists").sort();
        }
        for (path, names) in keep.iter_mut().zip(kept) {
            **path = self.resolve(&names);
        }
    }
}

pub struct ExtStat {
    /// Lower case without the dot; empty for files without one.
    pub ext: String,
    pub size: u64,
    pub files: u64,
}

pub struct Stats {
    pub largest: Vec<(u64, NodePath)>,
    pub extensions: Vec<ExtStat>,
}

pub fn extension(name: &OsStr) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

impl Stats {
    pub fn new(root: &Node, top: usize) -> Self {
        let mut heap = BinaryHeap::new();
        let mut map = HashMap::new();
        walk(root, &mut Vec::new(), top, &mut heap, &mut map);
        let mut largest: Vec<_> = heap.into_iter().map(|Reverse(x)| x).collect();
        largest.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut extensions: Vec<_> = map
            .into_iter()
            .map(|(ext, (size, files))| ExtStat { ext, size, files })
            .collect();
        extensions.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));
        Self { largest, extensions }
    }
}

fn walk(
    node: &Node,
    path: &mut NodePath,
    top: usize,
    heap: &mut BinaryHeap<Reverse<(u64, NodePath)>>,
    map: &mut HashMap<String, (u64, u64)>,
) {
    for (i, child) in node.children.iter().enumerate() {
        path.push(i);
        if child.is_dir {
            walk(child, path, top, heap, map);
        } else {
            let entry = map.entry(extension(&child.name)).or_default();
            entry.0 += child.size;
            entry.1 += 1;
            if heap.len() < top || heap.peek().is_some_and(|m| child.size > m.0 .0) {
                heap.push(Reverse((child.size, path.clone())));
                if heap.len() > top {
                    heap.pop();
                }
            }
        }
        path.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("diskgrove-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn file(&self, path: &str, len: usize) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![0u8; len]).unwrap();
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample(tag: &str) -> (Temp, Node) {
        let t = Temp::new(tag);
        t.file("a/big.MP4", 500);
        t.file("a/deep/x.txt", 40);
        t.file("b/çığ.txt", 520);
        t.file("root", 7);
        fs::create_dir(t.0.join("empty")).unwrap();
        let node = scan(&t.0, &Progress::default()).unwrap().unwrap().root;
        (t, node)
    }

    #[test]
    fn totals_and_order() {
        let (t, n) = sample("totals");
        assert_eq!((n.size, n.files), (1067, 4));
        let names: Vec<_> = n.children.iter().map(Node::label).collect();
        assert_eq!(names, ["a", "b", "root", "empty"]);
        assert_eq!(n.disk_path(&[0, 0]), t.0.join("a").join("big.MP4"));
        assert!(n.disk_path(&[1, 0]).exists());
    }

    #[test]
    fn stats() {
        let (_t, n) = sample("stats");
        let s = Stats::new(&n, 2);
        assert_eq!(s.largest, [(520, vec![1, 0]), (500, vec![0, 0])]);
        let e: Vec<_> = s.extensions.iter().map(|e| (&*e.ext, e.size, e.files)).collect();
        assert_eq!(e, [("txt", 560, 2), ("mp4", 500, 1), ("", 7, 1)]);
    }

    #[test]
    fn remove_updates_totals_and_paths() {
        let (_t, mut n) = sample("remove");
        let mut gone = vec![0, 0];
        let mut moved = vec![1, 0]; // b/çığ.txt; b becomes the largest folder
        n.remove(&[0, 0], &mut [&mut gone, &mut moved]);
        assert_eq!((n.size, n.files), (567, 3));
        assert_eq!(moved, [0, 0]);
        assert_eq!(n.get(&moved).unwrap().label(), "çığ.txt");
        assert_eq!(gone, [1]);
        assert_eq!(n.get(&gone).unwrap().size, 40);
    }

    #[test]
    fn missing_folder_is_an_error_and_cancel_gives_none() {
        assert!(scan(Path::new("/no/such/folder"), &Progress::default()).is_err());
        let t = Temp::new("cancel");
        let p = Progress::default();
        p.cancel.store(true, Relaxed);
        assert!(scan(&t.0, &p).unwrap().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let t = Temp::new("links");
        t.file("f", 10);
        std::os::unix::fs::symlink(&t.0, t.0.join("loop")).unwrap();
        let n = scan(&t.0, &Progress::default()).unwrap().unwrap().root;
        assert_eq!((n.size, n.files), (10, 1));
    }
}
