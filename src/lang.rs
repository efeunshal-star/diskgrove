//! Language of the interface. Every text stands next to its translation.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// (Turkish, English)
pub type Text = (&'static str, &'static str);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Language {
    /// Turkish on a Turkish Windows, English on any other.
    System,
    English,
    Turkish,
}

static TURKISH: AtomicBool = AtomicBool::new(false);

pub fn set(language: Language) {
    let turkish = match language {
        Language::System => system_is_turkish(),
        Language::English => false,
        Language::Turkish => true,
    };
    TURKISH.store(turkish, Relaxed);
}

pub fn turkish() -> bool {
    TURKISH.load(Relaxed)
}

pub fn pick(text: Text) -> &'static str {
    if turkish() { text.0 } else { text.1 }
}

pub fn t(turkish: &'static str, english: &'static str) -> &'static str {
    pick((turkish, english))
}

/// `format!` with a Turkish and an English pattern.
macro_rules! tf {
    ($turkish:literal, $english:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::turkish() { format!($turkish $(, $arg)*) } else { format!($english $(, $arg)*) }
    };
}
pub(crate) use tf;

#[cfg(windows)]
fn system_is_turkish() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // The low ten bits are the language, the rest is the country.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x1f }
}

#[cfg(not(windows))]
fn system_is_turkish() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty()))
        .is_some_and(|v| v.starts_with("tr"))
}
