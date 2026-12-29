//! Colours, fonts and file kinds.
use crate::lang::Text;
use crate::settings::{Settings, Theme};
use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub struct Palette {
    pub paper: Color32,
    pub card: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub accent: Color32,
    /// Text on `accent` and `warn`.
    pub on_accent: Color32,
    pub soft: Color32,
    pub hover: Color32,
    pub warn: Color32,
}

/// White with a clear blue.
const LIGHT: Palette = Palette {
    paper: Color32::from_rgb(244, 246, 250),
    card: Color32::from_rgb(255, 255, 255),
    ink: Color32::from_rgb(27, 34, 51),
    muted: Color32::from_rgb(89, 98, 118),
    line: Color32::from_rgb(214, 220, 232),
    accent: Color32::from_rgb(43, 92, 196),
    on_accent: Color32::from_rgb(255, 255, 255),
    soft: Color32::from_rgb(219, 230, 250),
    hover: Color32::from_rgb(235, 240, 250),
    warn: Color32::from_rgb(176, 52, 40),
};

/// Near black with violet.
const DARK: Palette = Palette {
    paper: Color32::from_rgb(20, 19, 24),
    card: Color32::from_rgb(30, 29, 35),
    ink: Color32::from_rgb(226, 223, 234),
    muted: Color32::from_rgb(163, 158, 177),
    line: Color32::from_rgb(58, 55, 70),
    accent: Color32::from_rgb(167, 139, 250),
    on_accent: Color32::from_rgb(24, 16, 46),
    soft: Color32::from_rgb(55, 45, 87),
    hover: Color32::from_rgb(42, 39, 54),
    warn: Color32::from_rgb(244, 134, 112),
};

/// The violet of the icon.
pub const BRAND: Color32 = Color32::from_rgb(91, 58, 168);
/// Text on file tiles, which keep their colours in both themes.
pub const TILE_INK: Color32 = Color32::from_rgb(30, 27, 42);

static IS_DARK: AtomicBool = AtomicBool::new(false);

pub fn is_dark() -> bool {
    IS_DARK.load(Relaxed)
}

/// Colours of the theme in use.
pub fn pal() -> &'static Palette {
    if is_dark() { &DARK } else { &LIGHT }
}

/// Follows the theme egui settled on; called at the start of every frame.
pub fn sync(ctx: &egui::Context) {
    IS_DARK.store(ctx.theme() == egui::Theme::Dark, Relaxed);
}

/// Applies the user's preferences, to the title bar as well.
pub fn set(ctx: &egui::Context, settings: &Settings) {
    let (preference, window) = match settings.theme {
        Theme::System => (egui::ThemePreference::System, egui::SystemTheme::SystemDefault),
        Theme::Light => (egui::ThemePreference::Light, egui::SystemTheme::Light),
        Theme::Dark => (egui::ThemePreference::Dark, egui::SystemTheme::Dark),
    };
    ctx.set_theme(preference);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(window));
    ctx.set_zoom_factor(settings.zoom as f32 / 100.0);
}

pub const KINDS: [(Text, Color32); 8] = [
    (("Video", "Video"), Color32::from_rgb(232, 142, 112)),
    (("Resim", "Image"), Color32::from_rgb(240, 196, 98)),
    (("Ses", "Audio"), Color32::from_rgb(214, 152, 196)),
    (("Arşiv", "Archive"), Color32::from_rgb(146, 200, 130)),
    (("Belge", "Document"), Color32::from_rgb(126, 178, 226)),
    (("Kod", "Code"), Color32::from_rgb(120, 200, 194)),
    (("Program", "Program"), Color32::from_rgb(176, 160, 232)),
    (("Diğer", "Other"), Color32::from_rgb(192, 194, 204)),
];

pub fn kind_color(kind: usize) -> Color32 {
    // Plain grey would be the brightest thing on a dark window.
    if is_dark() && kind == KINDS.len() - 1 { Color32::from_rgb(142, 140, 153) } else { KINDS[kind].1 }
}

pub fn kind_of(ext: &str) -> usize {
    match ext {
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts" | "flv" => 0,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "tif" | "tiff" | "raw"
        | "cr2" | "nef" | "arw" | "psd" | "svg" | "ico" => 1,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => 2,
        "zip" | "rar" | "7z" | "gz" | "tar" | "xz" | "bz2" | "zst" | "cab" | "iso" | "img"
        | "vhd" | "vhdx" | "vmdk" | "deb" | "pack" => 3,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
        | "txt" | "md" | "rtf" | "csv" | "epub" | "pst" => 4,
        "rs" | "py" | "js" | "mjs" | "tsx" | "jsx" | "html" | "css" | "json" | "xml" | "c"
        | "h" | "cpp" | "hpp" | "cs" | "java" | "go" | "php" | "sql" | "yml" | "yaml"
        | "toml" | "sh" | "ps1" | "bat" | "map" => 5,
        "exe" | "dll" | "msi" | "sys" | "so" | "lib" | "a" | "o" | "bin" | "node" | "jar"
        | "apk" | "msix" | "appx" | "pdb" | "rlib" | "wasm" => 6,
        _ => 7,
    }
}

pub fn apply(ctx: &egui::Context) {
    // The Windows interface font when there is one, else egui's own.
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("segoe".into(), egui::FontData::from_owned(data).into());
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, "segoe".into());
        }
        ctx.set_fonts(fonts);
    }
    ctx.options_mut(|o| o.fallback_theme = egui::Theme::Light);
    for (theme, c) in [(egui::Theme::Light, &LIGHT), (egui::Theme::Dark, &DARK)] {
        ctx.style_mut_of(theme, |style| set_style(style, c));
    }
}

fn set_style(style: &mut egui::Style, c: &Palette) {

        style.text_styles = [
            (TextStyle::Heading, FontId::proportional(24.0)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::proportional(15.0)),
            (TextStyle::Small, FontId::proportional(13.0)),
            (TextStyle::Monospace, FontId::monospace(14.0)),
        ]
        .into();
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.interaction.selectable_labels = false;
        let v = &mut style.visuals;
        v.panel_fill = c.paper;
        v.window_fill = c.card;
        v.hyperlink_color = c.accent;
        v.window_stroke = Stroke::new(1.0_f32, c.line);
        v.extreme_bg_color = c.card;
        v.selection.bg_fill = c.soft;
        v.selection.stroke = Stroke::new(1.0_f32, c.accent);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, c.line);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, c.ink);
        for (w, fill, line) in [
            (&mut v.widgets.inactive, c.card, c.line),
            (&mut v.widgets.hovered, c.hover, c.accent),
            (&mut v.widgets.active, c.soft, c.accent),
            (&mut v.widgets.open, c.soft, c.accent),
        ] {
            w.weak_bg_fill = fill;
            w.bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0_f32, line);
            w.fg_stroke = Stroke::new(1.0_f32, c.ink);
            w.corner_radius = CornerRadius::same(6);
            w.expansion = 0.0;
        }
}
