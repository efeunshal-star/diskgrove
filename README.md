<div align="center">

<img src="assets/icon.png" width="96" alt="DiskGrove icon">

# DiskGrove

**Free disk space analyzer for Windows, written in Rust.**
See what is filling up your drive, and what is safe to clean before you delete it.

[![Latest release](https://img.shields.io/github/v/release/efeunshal-star/diskgrove)](https://github.com/efeunshal-star/diskgrove/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/efeunshal-star/diskgrove/build.yml?branch=main)](https://github.com/efeunshal-star/diskgrove/actions)
[![Written in Rust](https://img.shields.io/badge/written_in-Rust-b7410e?logo=rust)](https://www.rust-lang.org)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

### [⬇ Download for Windows](https://github.com/efeunshal-star/diskgrove/releases/latest/download/DiskGrove-windows-x64.zip)

2.5 MB. No installation, no ads, no account.

**English** | [Türkçe](README.tr.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/dark.png">
  <img src="assets/light.png" width="860" alt="DiskGrove showing a folder tree next to a treemap of the C: drive">
</picture>

<sub>Shown with sample data. The app's interface is in Turkish for now.</sub>

</div>

## Why use it

- **Find large files fast.** A folder tree sorted by size, a treemap and a list of the 100 biggest files.
- **Know what you are looking at.** Colored marks explain Windows files, installed programs and caches it recognizes.
- **Fast NTFS scan.** With administrator rights it reads the Master File Table directly:
  1.18 million files in 10 seconds on a GitHub Windows machine. A folder-by-folder scan
  reached 92 thousand files in 30 seconds.
- **Careful with deleting.** It asks first, uses the Recycle Bin and leaves system files alone.
- **Private and offline.** It never connects to the internet.
- **Light and dark themes** that follow Windows.

## How to free up disk space

1. Unzip the download and open `DiskGrove.exe`.
2. Pick a drive or a folder (**Klasör seç…**).
3. Look for the biggest boxes in the treemap (**Harita**). Double-click to go into a folder.
4. Open the cleanup tab (**Temizlik**) for known caches and temporary files.

The first time you run it, Windows may say "Windows protected your PC" because
the app is not code-signed yet. Click **More info → Run anyway**.

## What the marks mean

| Mark | Meaning |
|---|---|
| 🔴 Red | Keep it. Deleting breaks Windows or loses personal data |
| 🟡 Yellow | A known program. Uninstall it from Windows Settings instead |
| ⚪ Grey | An unrecognized program. Look it up before deleting |
| 🟢 Green | Can be deleted to free space |

No mark means there is no rule for that file. It does not mean the file is safe to delete.

## Questions

**Why does it ask for administrator rights?** Windows only lets administrators read the
NTFS file table. Without them DiskGrove still works, just more slowly.

**Does it send my data anywhere?** No. It only saves its own settings in `%APPDATA%\DiskGrove`.

**Why do sizes differ from what Windows shows?** DiskGrove shows file size, not the space
used on disk. OneDrive files that are only in the cloud count as 0. Files with several names
(`Windows\WinSxS`) count once in a fast scan and once per name in a normal scan.

**Is there an English version of the app?** Not yet. If you want one,
[open an issue](https://github.com/efeunshal-star/diskgrove/issues).

## Built with Rust

The scanner, the NTFS file table reader and the treemap are written in Rust, with
[egui](https://github.com/emilk/egui) for the window and
[Rayon](https://github.com/rayon-rs/rayon) for parallel work.

```
cargo build --release
cargo test
```

Tests on a real drive and Recycle Bin need administrator rights:
`cargo test live_ -- --ignored --nocapture --test-threads=1`

The deletion rules are in [`src/advice.rs`](src/advice.rs). If a program is missing, open an issue.

## License

[MIT](LICENSE). Made by Efekan Ünsal.

---

If it helped you free some space, a ⭐ helps other people find it.

See also: [Easy Video Shrinker](https://github.com/efeunshal-star/easy-video-shrinker), a free video compressor,
and [PC Check-up](https://github.com/efeunshal-star/pc-checkup), which shows why your Windows PC lags.
