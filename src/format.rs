//! Numbers in the language of the interface.
use crate::lang::{tf, turkish};

/// 1.5 or 1,5
fn decimal(value: f64, turkish: bool) -> String {
    let text = format!("{value:.1}");
    if turkish { text.replace('.', ",") } else { text }
}

pub fn bytes(n: u64) -> String {
    bytes_in(n, turkish())
}

fn bytes_in(n: u64, turkish: bool) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = n as f64;
    let mut unit = 0;
    // 1023.95 would print as "1024.0"
    while value >= 1023.95 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else {
        format!("{} {}", decimal(value, turkish), UNITS[unit])
    }
}

/// "12 files"
pub fn files(n: u64) -> String {
    let number = count(n);
    if n == 1 { tf!("{number} dosya", "{number} file") } else { tf!("{number} dosya", "{number} files") }
}

pub fn seconds(s: f32) -> String {
    let number = decimal(s.into(), turkish());
    tf!("{number} sn", "{number} s")
}

pub fn count(n: u64) -> String {
    count_in(n, turkish())
}

fn count_in(n: u64, turkish: bool) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(if turkish { '.' } else { ',' });
        }
        out.push(c);
    }
    out
}

pub fn percent(part: u64, whole: u64) -> String {
    percent_in(part, whole, turkish())
}

fn percent_in(part: u64, whole: u64, turkish: bool) -> String {
    let p = if whole == 0 { 0.0 } else { part as f64 * 100.0 / whole as f64 };
    let number = decimal(p, turkish);
    if turkish { format!("%{number}") } else { format!("{number}%") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(bytes_in(0, true), "0 B");
        assert_eq!(bytes_in(1023, true), "1023 B");
        assert_eq!(bytes_in(1536, true), "1,5 KB");
        assert_eq!(bytes_in(1536, false), "1.5 KB");
        assert_eq!(bytes_in(1024 * 1024 - 1, true), "1,0 MB");
        assert_eq!(count_in(999, true), "999");
        assert_eq!(count_in(1234567, true), "1.234.567");
        assert_eq!(count_in(1234567, false), "1,234,567");
        assert_eq!(percent_in(1, 8, true), "%12,5");
        assert_eq!(percent_in(1, 8, false), "12.5%");
        assert_eq!(percent_in(1, 0, true), "%0,0");
    }
}
