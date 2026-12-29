//! Drives, file manager and recycle bin.
use crate::lang::t;
use std::path::{Path, PathBuf};

pub struct Drive {
    pub path: PathBuf,
    pub label: String,
    /// (free, total) in bytes
    pub space: Option<(u64, u64)>,
}

/// System locations the app refuses to delete. Works on text so it can be tested anywhere.
pub fn is_protected(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let mut parts = text.split('\\').filter(|p| !p.is_empty());
    if !parts.next().is_some_and(|p| p.ends_with(':')) {
        return false; // not a Windows drive path
    }
    let parts: Vec<&str> = parts.collect();
    match parts[..] {
        [] => true,
        // Nothing inside these may go
        ["windows" | "$recycle.bin" | "system volume information" | "boot" | "efi" | "recovery", ..] => true,
        ["programdata", "microsoft", ..] => true,
        ["program files" | "program files (x86)", inner, ..] if inner.starts_with("windows") => true,
        // Only the item itself is protected
        ["program files" | "program files (x86)" | "programdata" | "users" | "pagefile.sys"
        | "hiberfil.sys" | "swapfile.sys" | "bootmgr"] => true,
        ["users", _] | ["users", _, "appdata"] => true,
        ["users", _, "appdata", "local" | "locallow" | "roaming"] => true,
        ["users", _, file] => file.starts_with("ntuser"),
        _ => false,
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::lang::tf;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetDiskFreeSpaceExW(p: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }

    // Natural alignment is right on 64-bit Windows only (32-bit packs this struct).
    #[cfg(target_pointer_width = "64")]
    #[repr(C)]
    struct FileOp {
        hwnd: *mut core::ffi::c_void,
        func: u32,
        from: *const u16,
        to: *const u16,
        flags: u16,
        aborted: i32,
        mappings: *mut core::ffi::c_void,
        title: *const u16,
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn IsUserAnAdmin() -> i32;
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            verb: *const u16,
            file: *const u16,
            args: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
        fn SHFileOperationW(op: *mut FileOp) -> i32;
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    /// Raw access to the volume when `root` is a whole drive and rights allow it.
    pub fn open_volume(root: &Path) -> Option<std::fs::File> {
        let letter = drive_letter(root)?;
        std::fs::File::open(format!(r"\\.\{letter}:")).ok()
    }

    pub fn elevated() -> bool {
        unsafe { IsUserAnAdmin() != 0 }
    }

    /// Starts the app again with administrator rights; false when the user declines.
    pub fn restart_elevated(scan: Option<&Path>) -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let verb = wide(Path::new("runas"));
        // Only drive roots are passed on: they need no quoting.
        let args = scan.and_then(drive_letter).map_or(String::new(), |l| format!("{l}:\\"));
        let args = wide(Path::new(&args));
        let code = unsafe {
            ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), wide(&exe).as_ptr(), args.as_ptr(), std::ptr::null(), 1)
        };
        code > 32
    }

    pub fn drives() -> Vec<Drive> {
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let letter = (b'A' + i) as char;
                let path = PathBuf::from(format!("{letter}:\\"));
                let root = wide(&path);
                let kind = match unsafe { GetDriveTypeW(root.as_ptr()) } {
                    2 => t("Çıkarılabilir disk", "Removable disk"),
                    3 => t("Yerel disk", "Local disk"),
                    4 => t("Ağ sürücüsü", "Network drive"),
                    5 => "CD/DVD",
                    6 => "RAM disk",
                    _ => return None,
                };
                let (mut avail, mut total, mut free) = (0, 0, 0);
                let ok = unsafe {
                    GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free)
                };
                // An empty card reader or DVD drive has nothing to scan.
                (ok != 0 && total > 0).then(|| Drive {
                    path,
                    label: format!("{kind} ({letter}:)"),
                    space: Some((free, total)),
                })
            })
            .collect()
    }

    pub fn reveal(path: &Path) -> std::io::Result<()> {
        // Explorer wants the quotes after the comma, so the argument is passed raw.
        // Windows file names cannot contain a quote.
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(drop)
    }

    /// The Windows page that cleans temporary system files.
    pub fn open_storage_settings() -> std::io::Result<()> {
        std::process::Command::new("explorer.exe").arg("ms-settings:storagesense").spawn().map(drop)
    }

    /// Windows itself warns, and lets the user stop, when an item is too big for
    /// the recycle bin or its drive has none.
    pub fn recycle(path: &Path) -> Result<(), String> {
        const DELETE: u32 = 3;
        const NO_CONFIRMATION: u16 = 0x10; // the app already asked
        const ALLOW_UNDO: u16 = 0x40;
        const WANT_NUKE_WARNING: u16 = 0x4000;
        let mut from = wide(path);
        from.push(0); // the list ends with a second zero
        let mut op = FileOp {
            hwnd: std::ptr::null_mut(),
            func: DELETE,
            from: from.as_ptr(),
            to: std::ptr::null(),
            flags: ALLOW_UNDO | NO_CONFIRMATION | WANT_NUKE_WARNING,
            aborted: 0,
            mappings: std::ptr::null_mut(),
            title: std::ptr::null(),
        };
        let code = unsafe { SHFileOperationW(&mut op) };
        if op.aborted != 0 {
            Err(t("İşlem iptal edildi.", "Cancelled.").into())
        } else if code != 0 {
            Err(tf!(
                "Windows bu öğeyi silemedi (kod {code:#x}). Kullanımda olabilir ya da izin gerekebilir.",
                "Windows could not delete this item (code {code:#x}). It may be in use or need permission.",
            ))
        } else {
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn open_volume(_: &Path) -> Option<std::fs::File> {
        // For trying the fast scan during development.
        std::fs::File::open(std::env::var_os("DISKGROVE_VOLUME")?).ok()
    }

    pub fn elevated() -> bool {
        std::env::var_os("DISKGROVE_NOT_ELEVATED").is_none()
    }

    pub fn restart_elevated(_: Option<&Path>) -> bool {
        false
    }

    pub fn drives() -> Vec<Drive> {
        let mut out = vec![Drive { path: "/".into(), label: t("Dosya sistemi (/)", "File system (/)").into(), space: None }];
        if let Some(home) = std::env::var_os("HOME") {
            out.insert(0, Drive { path: home.into(), label: t("Ev klasörü", "Home folder").into(), space: None });
        }
        out
    }

    pub fn reveal(path: &Path) -> std::io::Result<()> {
        std::process::Command::new("xdg-open")
            .arg(path.parent().unwrap_or(path))
            .spawn()
            .map(drop)
    }

    pub fn open_storage_settings() -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    pub fn recycle(path: &Path) -> Result<(), String> {
        trash::delete(path).map_err(|e| e.to_string())
    }
}

pub use imp::{drives, elevated, open_storage_settings, open_volume, restart_elevated, reveal};

/// Letter of a path that is exactly a drive root, like `C:\`.
pub fn drive_letter(path: &Path) -> Option<char> {
    let text = path.to_str()?;
    let mut chars = text.chars();
    let letter = chars.next().filter(char::is_ascii_alphabetic)?;
    matches!(chars.as_str(), ":" | ":\\" | ":/").then_some(letter)
}

/// Moves to the recycle bin; an error means the item is still (partly) there.
pub fn recycle(path: &Path) -> Result<(), String> {
    if is_protected(path) {
        return Err(t("Bu bir sistem öğesi, DiskGrove silmez.", "This is a system item, DiskGrove does not delete it.").into());
    }
    imp::recycle(path)?;
    if path.symlink_metadata().is_ok() {
        return Err(t("Öğenin tamamı silinemedi. Güncel durum için yeniden tara.", "The item was only partly deleted. Scan again to see what is left.").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_system_locations() {
        for p in [r"C:\", r"C:\Windows", r"c:\windows\System32\x.dll", r"C:\Users", r"D:\Program Files", r"C:\pagefile.sys", r"C:\Users\ali", r"C:\Users\ali\AppData\Local", r"C:\Users\ali\NTUSER.DAT", r"C:\Program Files\WindowsApps\x", r"\\?\C:\Windows"] {
            assert!(is_protected(Path::new(p)), "{p}");
        }
        for p in [r"C:\Users\ali\film.mp4", r"C:\Program Files\Oyun", r"D:\windows.old", r"C:\Users\ali\AppData\Local\Temp", r"C:\Users\ali\Desktop", r"\\server\share\a", "/home/x"] {
            assert!(!is_protected(Path::new(p)), "{p}");
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "puts a file into the recycle bin of this computer"]
    fn live_recycle() {
        fn bin() -> usize {
            let mut found = 0;
            for user in std::fs::read_dir(r"C:\$Recycle.Bin").into_iter().flatten().flatten() {
                for item in std::fs::read_dir(user.path()).into_iter().flatten().flatten() {
                    found += item.file_name().to_string_lossy().ends_with(".dgtest") as usize;
                }
            }
            found
        }
        let file = Path::new(r"C:\diskgrove silinecek ş.dgtest");
        std::fs::write(file, b"x").unwrap();
        let before = bin();
        recycle(file).unwrap();
        assert!(!file.exists());
        // Two entries: the file and the note about where it came from.
        assert_eq!(bin(), before + 2);
        assert!(!drives().is_empty());
    }
}
