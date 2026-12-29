//! Window and interaction.
use crate::advice::{self, Advice, Level};
use crate::format::{bytes, count, files, percent, seconds};
use crate::lang::{self, pick, t, tf, Language};
use crate::platform::{self, Drive};
use crate::scan::{self, Node, NodePath, Progress, Scan, Stats};
use crate::settings::{Settings, Theme, ZOOMS};
use crate::theme::*;
use crate::treemap::{self, Cell};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Galley, Key, Layout,
    Margin, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui,
};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const TOP_FILES: usize = 100;
const ROW: f32 = 30.0;

enum Msg {
    Drives(Vec<Drive>),
    Picked(Option<PathBuf>),
    Scanned(Result<Option<Box<Loaded>>, String>),
    Recycled(NodePath, Result<(), String>),
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Map,
    Files,
    Kinds,
    Clean,
}

/// Collected while drawing, carried out afterwards.
enum Action {
    Select(NodePath),
    Toggle(NodePath),
    View(NodePath),
    Reveal(NodePath),
    Copy(NodePath),
    Ask(NodePath),
    Explain(NodePath),
}

struct Loaded {
    root: Node,
    stats: Stats,
    /// Places that may be cleaned.
    clean: Vec<(u64, NodePath)>,
    denied: u64,
    fast: bool,
    seconds: f32,
    selected: NodePath,
    /// Folder shown in the treemap.
    view: NodePath,
    rows: Vec<NodePath>,
    rows_dirty: bool,
    scroll_to_selected: bool,
    cells: Vec<Cell>,
    cells_rect: Rect,
}

enum Screen {
    Start,
    Scanning(PathBuf, Arc<Progress>),
    Ready(Box<Loaded>),
}

pub struct App {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    drives: Vec<Drive>,
    screen: Screen,
    tab: Tab,
    picking: bool,
    /// Item waiting for the user's confirmation.
    asking: Option<NodePath>,
    /// Item whose mark was clicked.
    explaining: Option<NodePath>,
    elevated: bool,
    recycling: bool,
    notice: Option<(String, bool)>,
    settings: Settings,
    settings_open: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, start: Option<PathBuf>, settings: Settings) -> Self {
        apply(&cc.egui_ctx);
        set(&cc.egui_ctx, &settings);
        let (tx, rx) = channel();
        let mut app = Self {
            tx,
            rx,
            drives: Vec::new(),
            screen: Screen::Start,
            tab: Tab::Map,
            picking: false,
            asking: None,
            explaining: None,
            elevated: platform::elevated(),
            recycling: false,
            notice: None,
            settings,
            settings_open: false,
        };
        app.spawn(&cc.egui_ctx, || Msg::Drives(platform::drives()));
        if let Some(path) = start {
            // Absolute, so that names and system checks do not depend on the working folder.
            app.start_scan(&cc.egui_ctx, std::path::absolute(&path).unwrap_or(path));
        }
        app
    }

    fn spawn(&self, ctx: &egui::Context, work: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    fn start_scan(&mut self, ctx: &egui::Context, path: PathBuf) {
        let progress = Arc::new(Progress::default());
        self.notice = None;
        self.asking = None;
        self.explaining = None;
        self.screen = Screen::Scanning(path.clone(), progress.clone());
        self.spawn(ctx, move || {
            let began = Instant::now();
            Msg::Scanned(scan::scan(&path, &progress).map(|scan| {
                scan.map(|scan| {
                    let denied = progress.denied.load(Relaxed);
                    Box::new(Loaded::new(scan, denied, began))
                })
            }))
        });
    }

    fn pick(&mut self, ctx: &egui::Context) {
        self.picking = true;
        self.spawn(ctx, || {
            Msg::Picked(rfd::FileDialog::new().set_title(t("Taranacak klasörü seç", "Choose a folder to scan")).pick_folder())
        });
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Drives(d) => self.drives = d,
                Msg::Picked(path) => {
                    self.picking = false;
                    if let Some(path) = path {
                        self.start_scan(ctx, path);
                    }
                }
                Msg::Scanned(result) => {
                    self.screen = match result {
                        Ok(Some(loaded)) => Screen::Ready(loaded),
                        Ok(None) => Screen::Start,
                        Err(e) => {
                            self.notice = Some((tf!("Klasör açılamadı: {e}", "Could not open the folder: {e}"), true));
                            Screen::Start
                        }
                    };
                }
                Msg::Recycled(path, result) => {
                    self.recycling = false;
                    let Screen::Ready(l) = &mut self.screen else { continue };
                    match result {
                        Ok(()) => {
                            if let Some(n) = l.root.get(&path) {
                                let text = tf!(
                                    "{} Geri Dönüşüm Kutusu'na taşındı ({}). Yer, kutu boşaltılınca açılır.",
                                    "{} was moved to the Recycle Bin ({}). Empty the bin to free the space.",
                                    n.label(),
                                    bytes(n.size),
                                );
                                self.notice = Some((text, false));
                            }
                            l.remove(&path);
                        }
                        Err(e) => self.notice = Some((e, true)),
                    }
                }
            }
        }
    }

    fn act(&mut self, ctx: &egui::Context, action: Action) {
        let Screen::Ready(l) = &mut self.screen else { return };
        match action {
            Action::Select(p) => l.select(p),
            Action::Toggle(p) => l.toggle(&p),
            Action::View(p) => {
                l.set_view(p);
                self.tab = Tab::Map;
            }
            Action::Reveal(p) => {
                if let Err(e) = platform::reveal(&l.root.disk_path(&p)) {
                    self.notice = Some((tf!("Dosya yöneticisi açılamadı: {e}", "Could not open the file manager: {e}"), true));
                }
            }
            Action::Copy(p) => ctx.copy_text(l.root.disk_path(&p).display().to_string()),
            Action::Explain(p) => self.explaining = Some(p),
            Action::Ask(p) => {
                if p.is_empty() || self.recycling {
                    return;
                }
                if platform::is_protected(&l.root.disk_path(&p)) {
                    self.notice = Some((t("Bu bir sistem öğesi, DiskGrove silmez.", "This is a system item, DiskGrove does not delete it.").into(), true));
                } else {
                    self.asking = Some(p);
                }
            }
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new("DiskGrove").size(21.0).strong().color(pal().accent));
            ui.add_space(12.0);
            let scanning = matches!(self.screen, Screen::Scanning(..));
            let idle = !scanning && !self.recycling && !self.picking;
            if ui.add_enabled(idle, egui::Button::new(t("Klasör seç…", "Choose folder…"))).clicked() {
                self.pick(&ctx);
            }
            let ready = match &self.screen {
                Screen::Ready(l) => Some((PathBuf::from(&*l.root.name), l.root.size, l.root.files, l.seconds)),
                _ => None,
            };
            if let Some((root, ..)) = &ready {
                if ui.add_enabled(idle, egui::Button::new(t("Yeniden tara", "Scan again"))).clicked() {
                    self.start_scan(&ctx, root.clone());
                }
                if ui.add_enabled(idle, egui::Button::new(t("Diskler", "Drives"))).clicked() {
                    self.screen = Screen::Start;
                    self.asking = None;
                    self.explaining = None;
                    self.notice = None;
                    // Free space may have changed.
                    self.spawn(&ctx, || Msg::Drives(platform::drives()));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Ayarlar", "Settings")).clicked() {
                    self.settings_open = true;
                }
                if let Some((root, size, found, took)) = ready {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{}  ·  {}  ·  {}", bytes(size), files(found), seconds(took))).strong());
                    ui.add(egui::Label::new(RichText::new(root.display().to_string()).color(pal().muted)).truncate());
                }
            });
        });
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut new = self.settings.clone();
        let mut close = false;
        let modal = egui::Modal::new("settings".into()).frame(modal_frame()).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new(t("Ayarlar", "Settings")).size(21.0).strong());
            ui.add_space(8.0);
            // Both languages, for whoever landed in the wrong one.
            ui.label("Dil / Language");
            let system = t("Sistemle aynı", "Same as system");
            choice(ui, &mut new.language, &[(Language::System, system), (Language::Turkish, "Türkçe"), (Language::English, "English")]);
            ui.add_space(8.0);
            ui.label(t("Tema", "Theme"));
            choice(ui, &mut new.theme, &[(Theme::System, system), (Theme::Light, t("Açık", "Light")), (Theme::Dark, t("Koyu", "Dark"))]);
            ui.add_space(8.0);
            ui.label(t("Yazı ve öğe boyutu", "Text and item size"));
            choice(ui, &mut new.zoom, &ZOOMS.map(|(zoom, name)| (zoom, pick(name))));
            ui.add_space(8.0);
            ui.label(t("Açılışta hızlı tarama", "Fast scan at startup"));
            choice(ui, &mut new.fast_start, &[(false, t("Sorma", "Do not ask")), (true, t("Yönetici izni iste", "Ask for administrator rights"))]);
            let hint = t(
                "İzin verirsen diskler her zaman hızlı taranır. Windows her açılışta onay sorar.",
                "With your permission drives are always scanned the fast way. Windows asks at every start.",
            );
            ui.add(egui::Label::new(RichText::new(hint).small().color(pal().muted)).wrap());
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(concat!("DiskGrove ", env!("CARGO_PKG_VERSION"))).small().color(pal().muted));
                ui.hyperlink_to(RichText::new("GitHub").small(), env!("CARGO_PKG_REPOSITORY"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = ui.button(t("Tamam", "OK")).clicked());
            });
        });
        if new != self.settings {
            if new.language != self.settings.language {
                lang::set(new.language);
                // These were written in the old language.
                self.notice = None;
                self.spawn(ctx, || Msg::Drives(platform::drives()));
            }
            self.settings = new;
            set(ctx, &self.settings);
            if let Err(e) = self.settings.save() {
                self.notice = Some((tf!("Ayarlar kaydedilemedi: {e}", "Could not save the settings: {e}"), true));
            }
        }
        if close || modal.should_close() {
            self.settings_open = false;
        }
    }

    fn start_screen(&mut self, ui: &mut Ui) {
        let mut open = None;
        let mut restart = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = ui.available_width().min(680.0);
            let left = (ui.available_width() - width) / 2.0;
            ui.add_space(40.0);
            ui.horizontal(|ui| {
                ui.add_space(left);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.heading(t("Diskinde yer kaplayan ne?", "What is taking up space on your disk?"));
                    ui.label(RichText::new(t("Bir disk seç ya da yukarıdan bir klasör aç.", "Pick a drive, or open a folder from the bar above.")).color(pal().muted));
                    ui.add_space(14.0);
                    if !self.elevated {
                        restart |= speed_card(ui);
                        ui.add_space(6.0);
                    }
                    for d in &self.drives {
                        if drive_row(ui, d).clicked() {
                            open = Some(d.path.clone());
                        }
                    }
                });
            });
        });
        if let Some(path) = open {
            self.start_scan(ui.ctx(), path);
        }
        if restart {
            self.restart_elevated(ui.ctx(), None);
        }
    }

    fn restart_elevated(&mut self, ctx: &egui::Context, scan: Option<&std::path::Path>) {
        if platform::restart_elevated(scan) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.notice = Some((t("Yönetici izni verilmedi, normal taramayla devam edebilirsin.", "Administrator rights were not given. You can go on with a normal scan.").into(), true));
        }
    }

    /// Window behind a coloured mark.
    fn explain(&mut self, ctx: &egui::Context) {
        let (Some(path), Screen::Ready(l)) = (self.explaining.clone(), &self.screen) else { return };
        let disk = l.root.disk_path(&path);
        let (Some(node), Some(a)) = (l.root.get(&path), advice::advise(&disk)) else {
            self.explaining = None;
            return;
        };
        let mut close = false;
        let mut action = None;
        let modal = egui::Modal::new("explain".into()).frame(modal_frame()).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                draw_mark(ui, r.center(), 12.0, a.level);
                ui.label(RichText::new(&a.name).size(19.0).strong());
            });
            ui.label(RichText::new(level_text(a.level)).color(level_ink(a.level)).strong());
            ui.add(egui::Label::new(&a.text).wrap());
            ui.add_space(4.0);
            let line = format!("{}\n{}", disk.display(), bytes(node.size));
            ui.add(egui::Label::new(RichText::new(line).small().color(pal().muted)).wrap());
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button(t("Tamam", "OK")).clicked();
                if a.level == Level::Clean {
                    if !platform::is_protected(&disk) {
                        if ui.button(t("Kutuya taşı…", "Move to bin…")).clicked() {
                            action = Some(Action::Ask(path.clone()));
                        }
                    } else if ui.button(t("Depolama ayarlarını aç", "Open storage settings")).clicked() {
                        close = true;
                        if let Err(e) = platform::open_storage_settings() {
                            self.notice = Some((tf!("Ayarlar açılamadı: {e}", "Could not open the settings: {e}"), true));
                        }
                    }
                }
                if ui.button(reveal_text()).clicked() {
                    action = Some(Action::Reveal(path.clone()));
                }
            });
        });
        if close || action.is_some() || modal.should_close() {
            self.explaining = None;
        }
        if let Some(action) = action {
            self.act(ctx, action);
        }
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let (Some(path), Screen::Ready(l)) = (self.asking.clone(), &self.screen) else { return };
        let Some(node) = l.root.get(&path) else { return };
        let disk = l.root.disk_path(&path);
        let mut answer = None;
        let modal = egui::Modal::new("confirm".into())
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(RichText::new(t("Geri Dönüşüm Kutusu'na taşınsın mı?", "Move to the Recycle Bin?")).size(19.0).strong());
                ui.add(egui::Label::new(disk.display().to_string()).wrap());
                let what = if node.is_dir {
                    tf!("Klasör, {}, {}", "Folder, {}, {}", files(node.files), bytes(node.size))
                } else {
                    bytes(node.size)
                };
                ui.label(RichText::new(what).color(pal().muted));
                if let Some(a) = advice::advise(&disk) {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        draw_mark(ui, r.center(), 9.0, a.level);
                        ui.label(RichText::new(format!("{}: {}", a.name, level_text(a.level))).color(level_ink(a.level)).strong());
                    });
                    ui.add(egui::Label::new(a.text).wrap());
                }
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let yes = egui::Button::new(RichText::new(t("Kutuya taşı", "Move to bin")).color(pal().on_accent)).fill(pal().warn);
                    if ui.add(yes).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(t("Vazgeç", "Cancel")).clicked() {
                        answer = Some(false);
                    }
                });
            });
        if answer.is_none() && modal.should_close() {
            answer = Some(false);
        }
        if let Some(yes) = answer {
            self.asking = None;
            if yes {
                self.recycling = true;
                self.notice = None;
                self.spawn(ctx, move || Msg::Recycled(path, platform::recycle(&disk)));
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        sync(ctx);
        self.receive(ctx);
        let bar = Frame::new().fill(pal().card).inner_margin(Margin::symmetric(16, 10));
        egui::TopBottomPanel::top("top").frame(bar).show(ctx, |ui| self.top_bar(ui));

        let denied = match &self.screen {
            Screen::Ready(l) => l.denied,
            _ => 0,
        };
        // A whole drive that was read the slow way for lack of rights.
        let slow_drive = match &self.screen {
            Screen::Ready(l) if !self.elevated && !l.fast => {
                Some(PathBuf::from(&*l.root.name)).filter(|p| platform::drive_letter(p).is_some())
            }
            _ => None,
        };
        let mut restart = false;
        if self.notice.is_some() || self.recycling || denied > 0 || slow_drive.is_some() {
            let bar = Frame::new().fill(pal().card).inner_margin(Margin::symmetric(16, 8));
            egui::TopBottomPanel::bottom("status").frame(bar).show(ctx, |ui| {
                if self.recycling {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t("Geri Dönüşüm Kutusu'na taşınıyor…", "Moving to the Recycle Bin…"));
                    });
                } else if let Some((text, bad)) = &self.notice {
                    ui.label(RichText::new(text).color(if *bad { pal().warn } else { pal().accent }));
                } else if slow_drive.is_some() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t(
                            "Bu disk normal hızda tarandı. Yönetici izniyle çok daha hızlı taranır.",
                            "This drive was scanned at normal speed. With administrator rights it is much faster.",
                        )).color(pal().muted));
                        restart = ui.button(t("Hızlı tara", "Fast scan")).clicked();
                    });
                } else {
                    let hint = if cfg!(windows) && !self.elevated {
                        t(" Yönetici olarak çalıştırırsan daha fazlası görünür.", " Run as administrator to see more.")
                    } else {
                        ""
                    };
                    ui.label(RichText::new(tf!("{} klasör izin olmadığı için okunamadı.{hint}", "Folders that could not be read for lack of permission: {}.{hint}", count(denied))).color(pal().muted));
                }
            });
        }

        if restart {
            self.restart_elevated(ctx, slow_drive.as_deref());
        }

        let mut actions = Vec::new();
        match &mut self.screen {
            Screen::Start => {
                egui::CentralPanel::default().show(ctx, |ui| self.start_screen(ui));
            }
            Screen::Scanning(path, progress) => {
                egui::CentralPanel::default().show(ctx, |ui| scanning(ui, path, progress));
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Screen::Ready(l) => {
                let card = Frame::new().fill(pal().card).inner_margin(Margin::same(12));
                egui::SidePanel::left("tree")
                    .frame(card)
                    .default_width(560.0)
                    .width_range(400.0..=(ctx.screen_rect().width() - 380.0).max(400.0))
                    .show(ctx, |ui| l.tree(ui, &mut actions));
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (tab, name) in [
                            (Tab::Map, t("Harita", "Map")),
                            (Tab::Files, t("En büyük dosyalar", "Largest files")),
                            (Tab::Kinds, t("Dosya türleri", "File types")),
                            (Tab::Clean, t("Temizlik", "Cleanup")),
                        ] {
                            let on = self.tab == tab;
                            let text = RichText::new(name).color(if on { pal().on_accent } else { pal().ink });
                            if ui.add(egui::Button::new(text).fill(if on { pal().accent } else { pal().card })).clicked() {
                                self.tab = tab;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    match self.tab {
                        Tab::Map => l.map(ui, &mut actions),
                        Tab::Files => l.files(ui, &mut actions),
                        Tab::Kinds => l.kinds(ui),
                        Tab::Clean => l.clean(ui, &mut actions),
                    }
                });
                if self.asking.is_none() && self.explaining.is_none() && !self.settings_open && !ctx.wants_keyboard_input() {
                    l.keys(ctx, &mut actions);
                }
            }
        }
        for action in actions {
            self.act(ctx, action);
        }
        self.explain(ctx);
        self.confirm(ctx);
        self.settings_window(ctx);
    }
}

fn scanning(ui: &mut Ui, path: &std::path::Path, p: &Progress) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.28);
        ui.add(egui::Spinner::new().size(36.0).color(pal().accent));
        ui.add_space(10.0);
        let stopping = p.cancel.load(Relaxed);
        ui.heading(if stopping { t("Durduruluyor…", "Stopping…").to_owned() } else { tf!("{} taranıyor", "Scanning {}", path.display()) });
        ui.label(format!("{}  ·  {}", files(p.files.load(Relaxed)), bytes(p.bytes.load(Relaxed))));
        let total = p.table_total.load(Relaxed);
        if total > 0 {
            let done = p.table_done.load(Relaxed) as f32 / total as f32;
            ui.add(egui::ProgressBar::new(done).desired_width(320.0).desired_height(10.0).fill(pal().accent));
            ui.label(RichText::new(t("Hızlı tarama: NTFS dosya tablosu okunuyor", "Fast scan: reading the NTFS file table")).small().color(pal().muted));
        }
        let current = p.current.lock().map(|c| c.clone()).unwrap_or_default();
        ui.add(egui::Label::new(RichText::new(current).small().color(pal().muted)).truncate());
        ui.add_space(10.0);
        if ui.add_enabled(!stopping, egui::Button::new(t("Durdur", "Stop"))).clicked() {
            p.cancel.store(true, Relaxed);
        }
    });
}

fn reveal_text() -> &'static str {
    if cfg!(windows) { t("Explorer'da göster", "Show in Explorer") } else { t("Klasörde göster", "Show in folder") }
}

/// Row of buttons of which one is on.
fn choice<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    ui.horizontal(|ui| {
        for &(option, name) in options {
            let on = *value == option;
            let text = RichText::new(name).color(if on { pal().on_accent } else { pal().ink });
            if ui.add(egui::Button::new(text).fill(if on { pal().accent } else { pal().card })).clicked() {
                *value = option;
            }
        }
    });
}

fn modal_frame() -> Frame {
    Frame::new().fill(pal().card).corner_radius(10).inner_margin(24).stroke(Stroke::new(1.0_f32, pal().line))
}

fn level_text(level: Level) -> &'static str {
    match level {
        Level::Keep => t("Silme", "Do not delete"),
        Level::Known => t("Bilinen program, buradan silme", "Known program, do not delete it here"),
        Level::Unknown => t("Tanınmıyor, önce araştır", "Not recognized, look it up first"),
        Level::Clean => t("Yer açmak için silinebilir", "Can be deleted to free space"),
    }
}

fn level_fill(level: Level) -> Color32 {
    match level {
        Level::Keep => Color32::from_rgb(200, 52, 40),
        Level::Known => Color32::from_rgb(242, 184, 36),
        Level::Unknown => Color32::from_rgb(143, 143, 155),
        Level::Clean => Color32::from_rgb(40, 148, 84),
    }
}

/// The same meaning as text, readable on a card.
fn level_ink(level: Level) -> Color32 {
    let (light, dark) = match level {
        Level::Keep => ([176, 40, 30], [246, 132, 118]),
        Level::Known => ([130, 92, 0], [242, 196, 84]),
        Level::Unknown => return pal().muted,
        Level::Clean => ([24, 116, 62], [104, 206, 146]),
    };
    let [r, g, b] = if is_dark() { dark } else { light };
    Color32::from_rgb(r, g, b)
}

/// Round "i", drawn so that it does not depend on the font.
fn draw_mark(ui: &Ui, c: egui::Pos2, radius: f32, level: Level) {
    let ink = if level == Level::Known { TILE_INK } else { Color32::WHITE };
    let p = ui.painter();
    p.circle_filled(c, radius, level_fill(level));
    p.circle_filled(c - vec2(0.0, radius * 0.45), radius * 0.16, ink);
    let stem = Rect::from_center_size(c + vec2(0.0, radius * 0.22), vec2(radius * 0.26, radius * 0.75));
    p.rect_filled(stem, 0, ink);
}

fn badge_text(a: &Advice) -> String {
    format!("{}: {}", a.name, level_text(a.level))
}

fn speed_card(ui: &mut Ui) -> bool {
    Frame::new()
        .fill(pal().soft)
        .corner_radius(8)
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 150.0);
                    ui.label(RichText::new(t("Hızlı tarama kapalı", "Fast scan is off")).strong());
                    let text = t(
                        "Disk tablosunu doğrudan okumak çok daha hızlıdır, ama Windows bunun için yönetici izni ister.",
                        "Reading the disk table directly is much faster, but Windows asks for administrator rights.",
                    );
                    ui.add(egui::Label::new(RichText::new(text).small()).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = egui::Button::new(RichText::new(t("Hızlıyı aç", "Turn it on")).color(pal().on_accent)).fill(pal().accent);
                    ui.add(b).clicked()
                })
                .inner
            })
            .inner
        })
        .inner
}

fn drive_row(ui: &mut Ui, d: &Drive) -> Response {
    let height = if d.space.is_some() { 84.0 } else { 60.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let hot = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    p.rect(rect, 8, if hot { pal().hover } else { pal().card }, Stroke::new(1.0_f32, if hot { pal().accent } else { pal().line }), StrokeKind::Inside);
    let r = rect.shrink2(vec2(18.0, 14.0));
    p.text(r.left_top(), Align2::LEFT_TOP, &d.label, FontId::proportional(17.0), pal().ink);
    match d.space {
        Some((free, total)) => {
            let used = total.saturating_sub(free);
            let text = tf!("{} boş / {}", "{} free of {}", bytes(free), bytes(total));
            p.text(r.right_top(), Align2::RIGHT_TOP, text, FontId::proportional(15.0), pal().muted);
            let track = Rect::from_min_max(pos2(r.left(), r.bottom() - 12.0), r.right_bottom());
            let ratio = used as f32 / total as f32;
            p.rect_filled(track, 6, pal().paper);
            let fill = if ratio > 0.9 { pal().warn } else { pal().accent };
            p.rect_filled(track.with_max_x(track.left() + track.width() * ratio), 6, fill);
        }
        None => {
            p.text(r.right_top(), Align2::RIGHT_TOP, d.path.display().to_string(), FontId::proportional(15.0), pal().muted);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One line of text cut with an ellipsis at `width`.
fn clipped(ui: &Ui, text: String, size: f32, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

fn put(ui: &Ui, galley: Arc<Galley>, left: f32, middle: f32) {
    let pos = pos2(left, middle - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, pal().ink);
}

fn menu(resp: &Response, node: &Node, path: &NodePath, out: &mut Vec<Action>) {
    resp.context_menu(|ui| {
        ui.set_min_width(210.0);
        let mut item = |ui: &mut Ui, text: &str, action: fn(NodePath) -> Action| {
            if ui.button(text).clicked() {
                out.push(action(path.clone()));
                ui.close_menu();
            }
        };
        item(ui, reveal_text(), Action::Reveal);
        if node.is_dir {
            item(ui, t("Haritada aç", "Open in map"), Action::View);
        }
        item(ui, t("Yolu kopyala", "Copy path"), Action::Copy);
        if !path.is_empty() {
            ui.separator();
            item(ui, t("Geri Dönüşüm Kutusu'na taşı…", "Move to Recycle Bin…"), Action::Ask);
        }
    });
}

impl Loaded {
    fn new(scan: Scan, denied: u64, began: Instant) -> Self {
        let root = scan.root;
        let stats = Stats::new(&root, TOP_FILES);
        let clean = advice::cleanable(&root);
        Self {
            root,
            stats,
            clean,
            denied,
            fast: scan.fast,
            seconds: began.elapsed().as_secs_f32(),
            selected: Vec::new(),
            view: Vec::new(),
            rows: Vec::new(),
            rows_dirty: true,
            scroll_to_selected: false,
            cells: Vec::new(),
            cells_rect: Rect::NOTHING,
        }
    }

    fn select(&mut self, path: NodePath) {
        for depth in 0..path.len() {
            if let Some(n) = self.root.get_mut(&path[..depth]) {
                self.rows_dirty |= !n.open;
                n.open = true;
            }
        }
        // Keep the selection visible in the map.
        if !path.starts_with(&self.view) {
            let shared = path.iter().zip(&self.view).take_while(|(a, b)| a == b).count();
            self.set_view(path[..shared].to_vec());
        }
        self.selected = path;
        self.scroll_to_selected = true;
    }

    fn toggle(&mut self, path: &NodePath) {
        let Some(n) = self.root.get_mut(path) else { return };
        n.open = !n.open;
        let closed = !n.open;
        self.rows_dirty = true;
        if closed && self.selected.len() > path.len() && self.selected.starts_with(path) {
            self.selected = path.clone();
        }
    }

    fn set_view(&mut self, path: NodePath) {
        self.view = path;
        self.cells_rect = Rect::NOTHING;
    }

    fn remove(&mut self, path: &NodePath) {
        self.root.remove(path, &mut [&mut self.selected, &mut self.view]);
        self.stats = Stats::new(&self.root, TOP_FILES);
        self.clean = advice::cleanable(&self.root);
        self.rows_dirty = true;
        self.scroll_to_selected = true;
        self.cells_rect = Rect::NOTHING;
    }

    fn rebuild_rows(&mut self) {
        fn walk(node: &Node, path: &mut NodePath, rows: &mut Vec<NodePath>) {
            rows.push(path.clone());
            if node.open {
                for (i, child) in node.children.iter().enumerate() {
                    path.push(i);
                    walk(child, path, rows);
                    path.pop();
                }
            }
        }
        self.rows.clear();
        walk(&self.root, &mut Vec::new(), &mut self.rows);
        self.rows_dirty = false;
    }

    fn keys(&mut self, ctx: &egui::Context, out: &mut Vec<Action>) {
        if self.rows_dirty {
            self.rebuild_rows();
        }
        let hit = |key| ctx.input(|i| i.key_pressed(key));
        let at = self.rows.iter().position(|r| *r == self.selected).unwrap_or(0);
        let node = self.root.get(&self.selected);
        let (open, has_children) = node.map_or((false, false), |n| (n.open, !n.children.is_empty()));
        if hit(Key::ArrowDown) && at + 1 < self.rows.len() {
            out.push(Action::Select(self.rows[at + 1].clone()));
        } else if hit(Key::ArrowUp) && at > 0 {
            out.push(Action::Select(self.rows[at - 1].clone()));
        } else if hit(Key::ArrowRight) && has_children && !open {
            out.push(Action::Toggle(self.selected.clone()));
        } else if hit(Key::ArrowLeft) {
            if open {
                out.push(Action::Toggle(self.selected.clone()));
            } else if let Some((_, parent)) = self.selected.split_last() {
                out.push(Action::Select(parent.to_vec()));
            }
        } else if hit(Key::Delete) {
            out.push(Action::Ask(self.selected.clone()));
        }
    }

    fn tree(&mut self, ui: &mut Ui, out: &mut Vec<Action>) {
        if self.rows_dirty {
            self.rebuild_rows();
        }
        // Column positions, measured from the right edge.
        const FILES: f32 = 84.0;
        const SHARE: f32 = 116.0;
        const SIZE: f32 = 88.0;
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let right = head.right() - 12.0;
        for (x, align, text) in [
            (head.left() + 24.0, Align2::LEFT_CENTER, t("Ad", "Name")),
            (right - FILES - SHARE, Align2::RIGHT_CENTER, t("Boyut", "Size")),
            (right - FILES - SHARE + 14.0, Align2::LEFT_CENTER, t("Üst klasördeki payı", "Share of folder")),
            (right, Align2::RIGHT_CENTER, t("Dosya", "Files")),
        ] {
            ui.painter().text(pos2(x, head.center().y), align, text, FontId::proportional(13.0), pal().muted);
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = egui::ScrollArea::vertical().auto_shrink(false);
        let id = ui.make_persistent_id(egui::Id::new("tree_offset"));
        if std::mem::take(&mut self.scroll_to_selected)
            && let Some(i) = self.rows.iter().position(|r| *r == self.selected)
        {
            let (top, height) = (i as f32 * ROW, ui.available_height());
            let offset = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
            if top < offset {
                area = area.vertical_scroll_offset(top);
            } else if top + ROW > offset + height {
                area = area.vertical_scroll_offset(top + ROW - height);
            }
        }
        let shown = area.show_rows(ui, ROW, self.rows.len(), |ui, range| {
            for i in range {
                let path = &self.rows[i];
                let Some(node) = self.root.get(path) else { continue };
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                let resp = ui.interact(rect, ui.id().with(("row", i)), Sense::click());
                let selected = *path == self.selected;
                if selected || resp.hovered() {
                    ui.painter().rect_filled(rect, 5, if selected { pal().soft } else { pal().hover });
                }
                let mid = rect.center().y;
                // Deep levels stop indenting so the name stays readable.
                let left = rect.left() + 6.0 + 16.0 * path.len().min(12) as f32;
                let arrow = Rect::from_center_size(pos2(left + 6.0, mid), vec2(20.0, ROW));
                if !node.children.is_empty() {
                    triangle(ui, arrow.center(), node.open);
                }
                let right = right.min(rect.right() - 12.0);
                let name_end = right - FILES - SHARE - SIZE;
                let color = if node.denied { pal().warn } else { pal().ink };
                let mark = if node.is_dir { pal().accent } else { kind_color(kind_of(&scan::extension(&node.name))) };
                let icon = Rect::from_center_size(pos2(left + 24.0, mid), vec2(12.0, if node.is_dir { 10.0 } else { 12.0 }));
                ui.painter().rect_filled(icon, 2, mark);
                if node.is_dir {
                    let tab = Rect::from_min_size(icon.left_top() - vec2(0.0, 2.0), vec2(6.0, 3.0));
                    ui.painter().rect_filled(tab, 1, mark);
                }
                let x = left + 36.0;
                let advice = advice::advise(&self.root.disk_path(path));
                let room = if advice.is_some() { 26.0 } else { 0.0 };
                let name = clipped(ui, node.label(), 15.0, color, name_end - x - room);
                let badge = Rect::from_center_size(pos2(x + name.size().x + 14.0, mid), vec2(24.0, ROW));
                put(ui, name, x, mid);
                let badge = advice.map(|a| {
                    draw_mark(ui, badge.center(), 7.5, a.level);
                    (badge, a)
                });
                let number = |x: f32, text: String, color| {
                    ui.painter().text(pos2(x, mid), Align2::RIGHT_CENTER, text, FontId::proportional(14.0), color);
                };
                number(right - FILES - SHARE, bytes(node.size), pal().ink);
                if node.is_dir {
                    number(right, count(node.files), pal().muted);
                }
                let whole = match path.split_last() {
                    Some((_, parent)) => self.root.get(parent).map_or(0, |p| p.size),
                    None => node.size,
                };
                let ratio = if whole == 0 { 0.0 } else { node.size as f32 / whole as f32 };
                let bar_left = right - FILES - SHARE + 14.0;
                let bar = Rect::from_min_size(pos2(bar_left, mid - 4.0), vec2(44.0, 8.0));
                ui.painter().rect_filled(bar, 4, pal().line);
                ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * ratio), 4, pal().accent);
                ui.painter().text(pos2(bar.right() + 6.0, mid), Align2::LEFT_CENTER, percent(node.size, whole), FontId::proportional(13.0), pal().muted);

                if resp.clicked() || resp.secondary_clicked() {
                    let on_arrow = resp.interact_pointer_pos().is_some_and(|p| arrow.contains(p));
                    let on_badge = badge.as_ref().is_some_and(|(b, _)| resp.interact_pointer_pos().is_some_and(|p| b.contains(p)));
                    if on_badge && resp.clicked() {
                        out.push(Action::Select(path.clone()));
                        out.push(Action::Explain(path.clone()));
                    } else if on_arrow && resp.clicked() && !node.children.is_empty() {
                        out.push(Action::Toggle(path.clone()));
                    } else {
                        out.push(Action::Select(path.clone()));
                        if resp.double_clicked() && !node.children.is_empty() {
                            out.push(Action::Toggle(path.clone()));
                        }
                    }
                }
                menu(&resp, node, path, out);
                if let Some((rect, a)) = &badge
                    && resp.hover_pos().is_some_and(|p| rect.contains(p))
                {
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(badge_text(a));
                } else if node.denied {
                    resp.on_hover_text(t("Bu klasörün tamamı okunamadı, boyut eksik olabilir.", "This folder could not be read completely, its size may be too low."));
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, shown.state.offset.y));
    }

    fn map(&mut self, ui: &mut Ui, out: &mut Vec<Action>) {
        // Breadcrumb
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = vec2(6.0, 3.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            for depth in 0..=self.view.len() {
                let here = &self.view[..depth];
                let Some(n) = self.root.get(here) else { break };
                if depth > 0 {
                    ui.label(RichText::new("›").color(pal().muted));
                }
                let last = depth == self.view.len();
                let text = RichText::new(n.label()).color(if last { pal().ink } else { pal().accent });
                if ui.add(egui::Button::new(text).frame(false)).clicked() && !last {
                    out.push(Action::View(here.to_vec()));
                }
            }
        });
        let legend = 26.0;
        let size = ui.available_size() - vec2(0.0, legend + 8.0);
        let (rect, resp) = ui.allocate_exact_size(size.max(vec2(50.0, 50.0)), Sense::click());
        let Some(view) = self.root.get(&self.view) else { return };
        if rect != self.cells_rect {
            self.cells = treemap::layout(view, &self.view, rect);
            self.cells_rect = rect;
        }
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4, pal().hover);
        if self.cells.is_empty() {
            p.text(rect.center(), Align2::CENTER_CENTER, t("Bu klasörde gösterilecek dosya yok.", "There are no files to show in this folder."), FontId::proportional(15.0), pal().muted);
        }
        for c in &self.cells {
            let Some(n) = self.root.get(&c.path) else { continue };
            if c.is_dir {
                p.rect(c.rect, 2, pal().soft, Stroke::new(1.0_f32, pal().accent.gamma_multiply(0.45)), StrokeKind::Inside);
                if c.titled {
                    let text = clipped(ui, n.label(), 13.0, pal().ink, c.rect.width() - 12.0);
                    p.galley(c.rect.left_top() + vec2(6.0, 2.0), text, pal().ink);
                }
            } else {
                let color = kind_color(kind_of(&scan::extension(&n.name)));
                let small = c.rect.width().min(c.rect.height()) < 4.0;
                p.rect_filled(if small { c.rect } else { c.rect.shrink(0.5) }, CornerRadius::ZERO, color);
                if c.rect.width() > 54.0 && c.rect.height() > 22.0 {
                    let text = clipped(ui, n.label(), 13.0, TILE_INK, c.rect.width() - 10.0);
                    p.galley(c.rect.left_top() + vec2(5.0, 3.0), text, TILE_INK);
                    if c.rect.height() > 40.0 {
                        let text = clipped(ui, bytes(n.size), 12.0, TILE_INK, c.rect.width() - 10.0);
                        p.galley(c.rect.left_top() + vec2(5.0, 19.0), text, TILE_INK);
                    }
                }
            }
        }
        if let Some(c) = self.cells.iter().find(|c| c.path == self.selected) {
            p.rect_stroke(c.rect, 2, Stroke::new(3.0_f32, Color32::WHITE), StrokeKind::Inside);
            p.rect_stroke(c.rect, 2, Stroke::new(2.0_f32, TILE_INK), StrokeKind::Inside);
        }
        // Later cells lie on top of earlier ones.
        let at = |pos: egui::Pos2| self.cells.iter().rev().find(|c| c.rect.contains(pos));
        let pointer = resp.interact_pointer_pos();
        if let Some(c) = pointer.and_then(at) {
            if resp.double_clicked() {
                // Open the folder one step below the current one that was hit.
                let step = &c.path[..self.view.len() + 1];
                if self.root.get(step).is_some_and(|n| n.is_dir) {
                    out.push(Action::View(step.to_vec()));
                }
            } else if resp.clicked() || resp.secondary_clicked() {
                out.push(Action::Select(c.path.clone()));
            }
        }
        if let Some(n) = self.root.get(&self.selected) {
            menu(&resp, n, &self.selected, out);
        }
        if let Some(n) = resp.hover_pos().and_then(at).and_then(|c| self.root.get(&c.path).map(|n| (c, n))) {
            let (c, n) = n;
            p.rect_stroke(c.rect, 2, Stroke::new(1.5_f32, pal().ink), StrokeKind::Inside);
            let text = format!("{}\n{}  ·  {}", self.root.disk_path(&c.path).display(), bytes(n.size), percent(n.size, view.size));
            if !resp.context_menu_opened() {
                resp.on_hover_text_at_pointer(text);
            }
        }
        ui.horizontal(|ui| {
            for (i, (name, _)) in KINDS.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().rect_filled(r, 2, kind_color(i));
                ui.label(RichText::new(pick(*name)).small().color(pal().muted));
            }
        });
    }

    fn files(&mut self, ui: &mut Ui, out: &mut Vec<Action>) {
        self.list(ui, "files", &self.stats.largest, false, out);
    }

    fn clean(&mut self, ui: &mut Ui, out: &mut Vec<Action>) {
        if self.clean.is_empty() {
            ui.add_space(8.0);
            ui.label(t("Burada temizlenebilecek bilinen bir yer bulunamadı.", "No known place to clean was found here."));
            ui.label(RichText::new(t("Önbellek ve geçici dosyaları bulmak için C: diskinin tamamını tara.", "Scan the whole C: drive to find caches and temporary files.")).color(pal().muted));
            return;
        }
        let total = self.clean.iter().map(|c| c.0).sum();
        ui.label(RichText::new(tf!("{} yer açılabilir", "{} can be freed", bytes(total))).size(19.0).strong());
        ui.label(RichText::new(t(
            "Önbellek, geçici dosya ve artıklar. Silmeden önce i işaretine tıklayıp açıklamayı oku.",
            "Caches, temporary files and leftovers. Click the i mark and read the note before you delete anything.",
        )).color(pal().muted));
        ui.add_space(4.0);
        self.list(ui, "clean", &self.clean, true, out);
    }

    /// Two-line rows. `titled` shows what the place is instead of its bare name.
    fn list(&self, ui: &mut Ui, salt: &str, items: &[(u64, NodePath)], titled: bool, out: &mut Vec<Action>) {
        ui.spacing_mut().item_spacing.y = 0.0;
        const HIGH: f32 = 50.0;
        egui::ScrollArea::vertical().id_salt(salt).auto_shrink(false).show_rows(ui, HIGH, items.len(), |ui, range| {
            for i in range {
                let (size, path) = &items[i];
                let Some(node) = self.root.get(path) else { continue };
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
                let resp = ui.interact(rect, ui.id().with((salt, i)), Sense::click());
                let selected = *path == self.selected;
                if selected || resp.hovered() {
                    ui.painter().rect_filled(rect, 5, if selected { pal().soft } else { pal().hover });
                }
                let disk = self.root.disk_path(path);
                let advice = advice::advise(&disk);
                let dot = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(12.0, 12.0));
                if !titled {
                    ui.painter().rect_filled(dot, 2, kind_color(kind_of(&scan::extension(&node.name))));
                }
                let left = rect.left() + if titled { 12.0 } else { 32.0 };
                let width = rect.right() - left - 110.0;
                let title = match &advice {
                    Some(a) if titled => a.name.clone(),
                    _ => node.label(),
                };
                let below = if titled { Some(disk.as_path()) } else { disk.parent() };
                let title = clipped(ui, title, 15.0, pal().ink, width - 26.0);
                let badge = Rect::from_center_size(pos2(left + title.size().x + 14.0, rect.top() + 16.0), vec2(24.0, 28.0));
                put(ui, title, left, rect.top() + 16.0);
                let below = below.map(|p| p.display().to_string()).unwrap_or_default();
                put(ui, clipped(ui, below, 13.0, pal().muted, width), left, rect.top() + 35.0);
                ui.painter().text(pos2(rect.right() - 14.0, rect.center().y), Align2::RIGHT_CENTER, bytes(*size), FontId::proportional(15.0), pal().ink);
                if let Some(a) = &advice {
                    draw_mark(ui, badge.center(), 7.5, a.level);
                }
                if resp.clicked() || resp.secondary_clicked() {
                    out.push(Action::Select(path.clone()));
                    let on_badge = resp.interact_pointer_pos().is_some_and(|p| badge.contains(p));
                    if resp.clicked() && on_badge && advice.is_some() {
                        out.push(Action::Explain(path.clone()));
                    }
                }
                menu(&resp, node, path, out);
                if let Some(a) = &advice
                    && resp.hover_pos().is_some_and(|p| badge.contains(p))
                {
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(badge_text(a));
                }
            }
        });
    }

    fn kinds(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let most = self.stats.extensions.first().map_or(1, |e| e.size.max(1));
        egui::ScrollArea::vertical().id_salt("kinds").auto_shrink(false).show_rows(ui, 34.0, self.stats.extensions.len(), |ui, range| {
            for e in &self.stats.extensions[range] {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                let mid = rect.center().y;
                let name = if e.ext.is_empty() { t("uzantısız", "no extension").to_owned() } else { format!(".{}", e.ext) };
                put(ui, clipped(ui, name, 15.0, pal().ink, 104.0), rect.left() + 8.0, mid);
                let right = rect.right() - 14.0;
                let track = Rect::from_min_max(pos2(rect.left() + 120.0, mid - 6.0), pos2(right - 210.0, mid + 6.0));
                let width = (track.width() * e.size as f32 / most as f32).max(2.0);
                ui.painter().rect_filled(track.with_max_x(track.left() + width), 3, kind_color(kind_of(&e.ext)));
                let text = |x, text: String, color| {
                    ui.painter().text(pos2(x, mid), Align2::RIGHT_CENTER, text, FontId::proportional(14.0), color);
                };
                text(right - 110.0, bytes(e.size), pal().ink);
                text(right, files(e.files), pal().muted);
            }
        });
    }
}

fn triangle(ui: &Ui, c: egui::Pos2, open: bool) {
    let points = if open {
        vec![c + vec2(-4.5, -2.5), c + vec2(4.5, -2.5), c + vec2(0.0, 3.5)]
    } else {
        vec![c + vec2(-2.5, -4.5), c + vec2(3.5, 0.0), c + vec2(-2.5, 4.5)]
    };
    ui.painter().add(egui::Shape::convex_polygon(points, pal().muted, Stroke::NONE));
}
