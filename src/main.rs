#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod advice;
mod app;
mod format;
mod lang;
mod mft;
mod platform;
mod scan;
mod settings;
mod theme;
mod treemap;

use eframe::egui;

fn main() {
    // A folder on the command line is scanned right away.
    let start: Option<std::path::PathBuf> = std::env::args_os().nth(1).map(Into::into);
    let settings = settings::Settings::load();
    lang::set(settings.language);
    // Only a drive can be handed over to the new process.
    let movable = start.as_deref().is_none_or(|p| platform::drive_letter(p).is_some());
    if settings.fast_start && movable && !platform::elevated() && platform::restart_elevated(start.as_deref()) {
        return;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DiskGrove")
            .with_icon(icon())
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([860.0, 520.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "DiskGrove",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, start, settings)))),
    );
    if let Err(e) = result {
        eprintln!("{e}");
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("DiskGrove")
            .set_description(lang::tf!(
                "Pencere açılamadı. Ekran kartı sürücüsü OpenGL 2.0 desteklemiyor olabilir.\n\n{e}",
                "The window could not be opened. The graphics driver may not support OpenGL 2.0.\n\n{e}",
            ))
            .show();
        std::process::exit(1);
    }
}

/// Treemap-like tiles.
fn icon() -> egui::IconData {
    const N: u32 = 64;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let edge = |v: u32| !(3..N - 3).contains(&v);
            let c = if edge(x) || edge(y) || (35..38).contains(&x) || (x >= 38 && (30..33).contains(&y)) {
                theme::BRAND
            } else if x < 35 {
                theme::KINDS[6].1
            } else if y < 30 {
                theme::KINDS[1].1
            } else {
                theme::KINDS[0].1
            };
            rgba.extend_from_slice(&c.to_array());
        }
    }
    egui::IconData { rgba, width: N, height: N }
}
