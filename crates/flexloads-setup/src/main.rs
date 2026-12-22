//! FlexLoads installer and uninstaller: one executable that carries the program.
//!
//!   FlexLoads-<version>-setup.exe                 the installation wizard
//!   ... /S                                        install without a window, with the defaults
//!   ... /S /D=<folder>                            ... into a chosen folder (/D= goes last)
//!   ... /uninstall                                remove an installation (add /S for no window)
//!   ... /desktop  /noshortcuts  /noregister       with /S: desktop shortcut, no shortcuts,
//!                                                 no entry under Installed apps
//!   ... /purge                                    with /uninstall: also remove the settings file
//!
//! Exit code 0 means success, 1 a failure (the reason is in %TEMP%\FlexLoads-setup.log and on
//! standard output when that is redirected), 2 an unknown switch.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
#[path = "../../flexloads-app/src/png.rs"]
mod png;
#[path = "../../flexloads-app/src/winicon.rs"]
mod winicon;

use eframe::egui::{self, Color32, FontFamily, FontId, RichText};
use install::{Check, Options, APP, VERSION};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};

#[derive(Default)]
struct Args {
    silent: bool,
    uninstall: bool,
    /// Set on the temporary copy the uninstaller continues in.
    cleanup: bool,
    dir: Option<PathBuf>,
    desktop: bool,
    no_shortcuts: bool,
    no_register: bool,
    purge: bool,
    /// Test aid: run the wizard by itself and save a picture of each page here.
    shots: Option<PathBuf>,
    unknown: Vec<String>,
}

fn parse(raw: &[String]) -> Args {
    let mut a = Args::default();
    for (i, arg) in raw.iter().enumerate() {
        let low = arg.to_ascii_lowercase();
        match low.as_str() {
            "/s" | "/silent" => a.silent = true,
            "/uninstall" => a.uninstall = true,
            "/cleanup" => a.cleanup = true,
            "/desktop" => a.desktop = true,
            "/noshortcuts" => a.no_shortcuts = true,
            "/noregister" => a.no_register = true,
            "/purge" => a.purge = true,
            _ if low.starts_with("/shots=") => a.shots = Some(PathBuf::from(arg[7..].trim_matches('"'))),
            _ if low.starts_with("/d=") => {
                // As in other Windows installers the folder is the last switch and may contain
                // spaces without quotes.
                let mut path = arg[3..].to_string();
                for rest in &raw[i + 1..] {
                    path.push(' ');
                    path.push_str(rest);
                }
                a.dir = Some(PathBuf::from(path.trim().trim_matches('"')));
                break;
            }
            _ => a.unknown.push(arg.clone()),
        }
    }
    a
}

fn options(args: &Args) -> Options {
    let mut opt = Options::default();
    if let Some(d) = &args.dir {
        opt.dir = d.clone();
    }
    opt.start_menu = !args.no_shortcuts;
    opt.desktop = args.desktop && !args.no_shortcuts;
    opt.register = !args.no_register;
    let icon = winicon::window_icon();
    opt.icon = install::ico_from_rgba(icon.width, &icon.rgba);
    opt
}

/// The installation an uninstall request is about.
fn uninstall_dir(args: &Args) -> Option<PathBuf> {
    args.dir
        .clone()
        .or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).filter(|d| install::installed_version(d).is_some()))
        .or_else(install::existing_install)
}

fn run_silent(args: &Args) -> i32 {
    let mut log = String::new();
    let mut say = |line: String| {
        println!("{}", line);
        log.push_str(&line);
        log.push('\n');
    };
    let code = if !args.unknown.is_empty() {
        say(format!("Unknown switch: {}", args.unknown.join(" ")));
        2
    } else if args.uninstall {
        match uninstall_dir(args) {
            None => {
                say("No FlexLoads installation was found.".into());
                1
            }
            Some(dir) => match install::uninstall(&dir, args.purge, &|_, _| {}) {
                Ok(remarks) => {
                    say(format!("{} removed from {}", APP, dir.display()));
                    remarks.into_iter().for_each(&mut say);
                    0
                }
                Err(e) => {
                    say(e);
                    1
                }
            },
        }
    } else {
        let opt = options(args);
        match install::install(&opt, &|_, _| {}) {
            Ok(remarks) => {
                say(format!("{} {} installed in {}", APP, VERSION, opt.dir.display()));
                remarks.into_iter().for_each(&mut say);
                0
            }
            Err(e) => {
                say(e);
                1
            }
        }
    };
    let _ = std::fs::write(std::env::temp_dir().join("FlexLoads-setup.log"), log);
    code
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let args = parse(&raw);
    // An uninstaller started from inside the installation continues from a temporary copy.
    if args.uninstall && !args.cleanup && args.unknown.is_empty() {
        if let Some(dir) = uninstall_dir(&args) {
            let mut extra = Vec::new();
            if args.silent {
                extra.push("/S");
            }
            if args.purge {
                extra.push("/purge");
            }
            if install::relaunch_from_temp(&dir, &extra) {
                return;
            }
        }
    }
    let code = if args.silent {
        run_silent(&args)
    } else {
        run_window(&args);
        0
    };
    if args.cleanup {
        install::delete_self_later();
    }
    std::process::exit(code);
}

// ---------------------------------------------------------------------------------------------
// The wizard
// ---------------------------------------------------------------------------------------------

const TEXT: Color32 = Color32::from_rgb(0xe8, 0xec, 0xf2);
const MUTED: Color32 = Color32::from_rgb(0x8d, 0x98, 0xa8);
const ACCENT_FILL: Color32 = Color32::from_rgb(0x1f, 0x6f, 0xeb);
const GOOD: Color32 = Color32::from_rgb(0x3f, 0xb9, 0x6a);
const WARN: Color32 = Color32::from_rgb(0xe3, 0xa0, 0x2b);
const BAD: Color32 = Color32::from_rgb(0xf0, 0x5d, 0x5d);
const BORDER: Color32 = Color32::from_rgb(0x26, 0x2c, 0x36);

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Start,
    Working,
    Done,
}

struct Shots {
    dir: PathBuf,
    stage: u8,
    wait: u32,
    pending: Option<&'static str>,
}

struct Setup {
    uninstalling: bool,
    page: Page,
    opt: Options,
    dir_text: String,
    /// False when an uninstall was asked for and there is nothing to remove.
    found: bool,
    previous: Option<String>,
    checks: Vec<Check>,
    purge: bool,
    launch: bool,
    progress: Arc<Mutex<(f32, String)>>,
    rx: Option<mpsc::Receiver<Result<Vec<String>, String>>>,
    outcome: Option<Result<Vec<String>, String>>,
    icon: egui::TextureHandle,
    shots: Option<Shots>,
}

fn style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").map(|w| format!("{}\\Fonts", w)).unwrap_or_else(|_| "C:\\Windows\\Fonts".into());
    let mut bold: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Ok(bytes) = std::fs::read(format!("{}\\segoeui.ttf", dir)) {
        fonts.font_data.insert("segoe".to_owned(), egui::FontData::from_owned(bytes));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".to_owned());
        bold.insert(0, "segoe".to_owned());
    }
    if let Ok(bytes) = std::fs::read(format!("{}\\seguisb.ttf", dir)) {
        fonts.font_data.insert("segoe-semibold".to_owned(), egui::FontData::from_owned(bytes));
        bold.insert(0, "segoe-semibold".to_owned());
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::BLACK;
    v.window_fill = Color32::BLACK;
    v.extreme_bg_color = Color32::from_rgb(0x0c, 0x0e, 0x12);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT_FILL;
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    for (w, fill) in [(&mut v.widgets.inactive, 0x16), (&mut v.widgets.hovered, 0x22), (&mut v.widgets.active, 0x2c)] {
        w.bg_fill = Color32::from_rgb(fill, fill + 6, fill + 16);
        w.weak_bg_fill = w.bg_fill;
        w.bg_stroke = egui::Stroke::new(1.0_f32, BORDER);
        w.rounding = egui::Rounding::same(5.0);
    }
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.button_padding = egui::vec2(16.0, 7.0);
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.interact_size.y = 30.0;
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.5));
    });
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn run_window(args: &Args) {
    let icon = winicon::window_icon();
    let rgba = icon.rgba.clone();
    let viewport = egui::ViewportBuilder::default()
        .with_title(format!("{} {} Setup", APP, VERSION))
        .with_inner_size([680.0, 560.0])
        .with_resizable(false)
        .with_maximize_button(false)
        .with_icon(Arc::new(icon));
    let uninstalling = args.uninstall;
    let mut opt = options(args);
    let mut found = true;
    if uninstalling {
        match uninstall_dir(args) {
            Some(d) => opt.dir = d,
            None => found = false,
        }
    }
    let purge = args.purge;
    let shots = args.shots.clone().map(|dir| Shots { dir, stage: 0, wait: 12, pending: None });
    let result = eframe::run_native(
        "FlexLoads Setup",
        eframe::NativeOptions { viewport, centered: true, ..Default::default() },
        Box::new(move |cc| {
            style(&cc.egui_ctx);
            let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
            let icon = cc.egui_ctx.load_texture("icon", image, egui::TextureOptions::LINEAR);
            Ok(Box::new(Setup {
                uninstalling,
                page: Page::Start,
                dir_text: opt.dir.display().to_string(),
                previous: install::installed_version(&opt.dir),
                opt,
                found,
                checks: if uninstalling { Vec::new() } else { install::prerequisites() },
                purge,
                launch: true,
                progress: Arc::new(Mutex::new((0.0, String::new()))),
                rx: None,
                outcome: None,
                icon,
                shots,
            }))
        }),
    );
    if let Err(e) = result {
        // No window could be opened (no usable graphics driver): say so in the log.
        let _ = std::fs::write(std::env::temp_dir().join("FlexLoads-setup.log"), format!("The setup window could not be opened: {}\nRun the installer with /S to install without a window.\n", e));
    }
}

enum Act {
    None,
    Go,
    Back,
    Close,
    Browse,
}

impl Setup {
    fn dir_error(&self) -> Option<String> {
        install::check_dir(std::path::Path::new(self.dir_text.trim())).err()
    }

    fn blocked(&self) -> Option<&Check> {
        self.checks.iter().find(|c| c.required && !c.ok)
    }

    fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        *self.progress.lock().unwrap() = (0.0, "Starting".into());
        let progress = self.progress.clone();
        let repaint = ctx.clone();
        let report = move |f: f32, s: &str| {
            *progress.lock().unwrap() = (f, s.to_string());
            repaint.request_repaint();
        };
        if self.uninstalling {
            let (dir, purge) = (self.opt.dir.clone(), self.purge);
            std::thread::spawn(move || {
                let r = install::uninstall(&dir, purge, &report);
                let _ = tx.send(r);
            });
        } else {
            self.opt.dir = PathBuf::from(self.dir_text.trim());
            let opt = self.opt.clone();
            std::thread::spawn(move || {
                let r = install::install(&opt, &report);
                let _ = tx.send(r);
            });
        }
        self.rx = Some(rx);
        self.page = Page::Working;
    }

    /// Test aid: page pictures without anyone clicking.
    fn run_shots(&mut self, ctx: &egui::Context) {
        let page = self.page;
        let Some(sh) = &mut self.shots else { return };
        ctx.request_repaint();
        if let Some(name) = sh.pending {
            let image = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = image {
                let _ = std::fs::create_dir_all(&sh.dir);
                let _ = png::write_png(&sh.dir.join(format!("{}.png", name)), &image);
                sh.pending = None;
                sh.stage += 1;
            }
            return;
        }
        if sh.wait > 0 {
            sh.wait -= 1;
            return;
        }
        let uninstalling = self.uninstalling;
        let mut begin = false;
        match sh.stage {
            0 | 3 => {
                sh.pending = Some(match (uninstalling, sh.stage) {
                    (false, 0) => "setup_1_options",
                    (false, _) => "setup_2_done",
                    (true, 0) => "uninstall_1_confirm",
                    (true, _) => "uninstall_2_done",
                });
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            1 => {
                begin = true;
                sh.stage = 2;
            }
            2 => {
                if page == Page::Done {
                    sh.stage = 3;
                    sh.wait = 8;
                }
            }
            _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
        if begin {
            if self.found && self.dir_error().is_none() && self.blocked().is_none() {
                self.start(ctx);
            } else {
                self.page = Page::Done;
            }
        }
    }

    fn header(&self, ui: &mut egui::Ui, title: &str, sub: &str) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(&self.icon).fit_to_exact_size(egui::vec2(48.0, 48.0)));
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).font(bold(23.0)));
                ui.label(RichText::new(sub).color(MUTED));
            });
        });
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
    }

    fn page_install(&mut self, ui: &mut egui::Ui, act: &mut Act) {
        let title = match &self.previous {
            Some(v) if v != VERSION => format!("Update {} {} to {}", APP, v, VERSION),
            Some(_) => format!("Reinstall {} {}", APP, VERSION),
            None => format!("Install {} {}", APP, VERSION),
        };
        self.header(ui, &title, "Aeroelastic loads workbench. For this Windows account only; no administrator rights needed.");
        for c in &self.checks {
            ui.horizontal(|ui| {
                let (mark, colour) = if c.ok { ("OK", GOOD) } else if c.required { ("STOP", BAD) } else { ("NOTE", WARN) };
                ui.add_sized([46.0, 20.0], egui::Label::new(RichText::new(mark).font(bold(12.0)).color(colour)));
                ui.label(RichText::new(c.name).font(bold(14.5)));
                ui.add(egui::Label::new(RichText::new(&c.detail).color(MUTED).size(13.5)).wrap());
            });
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Install in").font(bold(14.5)));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.dir_text).desired_width(ui.available_width() - 110.0));
            if ui.button("Browse...").clicked() {
                *act = Act::Browse;
            }
        });
        match self.dir_error() {
            Some(e) => ui.label(RichText::new(e).color(BAD).size(13.5)),
            None => ui.label(RichText::new(format!("Needs {:.0} MB. Nothing is downloaded: everything is inside this installer.", (install::payload_size() as f64 / 1.0e6).ceil())).color(MUTED).size(13.5)),
        };
        ui.add_space(4.0);
        ui.checkbox(&mut self.opt.start_menu, "Add FlexLoads to the Start menu");
        ui.checkbox(&mut self.opt.desktop, "Put a shortcut on the desktop");
        ui.checkbox(&mut self.opt.register, "List FlexLoads under Windows Settings, Installed apps (with its uninstaller)");
    }

    fn page_uninstall(&mut self, ui: &mut egui::Ui) {
        self.header(ui, &format!("Remove {}", APP), "Takes away the program files, the shortcuts and the entry under Installed apps.");
        if self.found {
            ui.label(format!("Installed in  {}", self.opt.dir.display()));
            if let Some(v) = &self.previous {
                ui.label(RichText::new(format!("Version {}", v)).color(MUTED));
            }
            ui.add_space(8.0);
            ui.label("Your projects are not touched, and neither is anything else you saved in that folder: only the files FlexLoads installed are removed.");
            ui.add_space(8.0);
            ui.checkbox(&mut self.purge, "Also remove my FlexLoads settings (theme, update source)");
        } else {
            ui.label(RichText::new("No FlexLoads installation was found on this account.").color(WARN));
        }
    }

    fn page_working(&mut self, ui: &mut egui::Ui) {
        let title = if self.uninstalling { "Removing FlexLoads" } else { "Installing FlexLoads" };
        self.header(ui, title, "This takes a few seconds.");
        let (f, text) = self.progress.lock().unwrap().clone();
        ui.add_space(30.0);
        ui.add(egui::ProgressBar::new(f).desired_height(10.0).fill(ACCENT_FILL));
        ui.label(RichText::new(text).color(MUTED));
    }

    fn page_done(&mut self, ui: &mut egui::Ui) {
        let outcome = self.outcome.clone().unwrap_or_else(|| Err(if self.found { "Nothing was done.".into() } else { "No FlexLoads installation was found.".into() }));
        match outcome {
            Ok(remarks) => {
                if self.uninstalling {
                    self.header(ui, "FlexLoads has been removed", "Thank you for using it.");
                } else {
                    self.header(ui, &format!("{} {} is installed", APP, VERSION), &self.opt.dir.display().to_string());
                    ui.label("Start with Learn > Getting Started, or open one of the example projects in the examples folder.");
                    ui.label(RichText::new("The user guide and theory chapters are in the docs folder and inside the program under Learn.").color(MUTED));
                    ui.add_space(10.0);
                    ui.checkbox(&mut self.launch, "Start FlexLoads now");
                }
                if !remarks.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Not everything optional worked:").color(WARN));
                    for r in remarks {
                        ui.label(RichText::new(format!("-  {}", r)).color(MUTED));
                    }
                }
            }
            Err(e) => {
                self.header(ui, if self.uninstalling { "FlexLoads was not removed" } else { "FlexLoads was not installed" }, "Nothing else on this computer was changed.");
                ui.label(RichText::new(e).color(BAD));
            }
        }
    }
}

impl eframe::App for Setup {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            if let Ok(r) = rx.try_recv() {
                self.outcome = Some(r);
                self.rx = None;
                self.page = Page::Done;
            }
        }
        self.run_shots(ctx);

        let mut act = Act::None;
        let primary = |ui: &mut egui::Ui, text: &str, enabled: bool| ui.add_enabled(enabled, egui::Button::new(RichText::new(text).font(bold(15.0)).color(Color32::WHITE)).fill(ACCENT_FILL).min_size(egui::vec2(120.0, 34.0))).clicked();
        let frame = egui::Frame::none().fill(Color32::from_rgb(0x08, 0x0a, 0x0d)).inner_margin(egui::Margin::symmetric(24.0, 14.0));
        egui::TopBottomPanel::bottom("buttons").frame(frame).show_separator_line(false).show(ctx, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match self.page {
                Page::Start => {
                    let ready = if self.uninstalling { self.found } else { self.dir_error().is_none() && self.blocked().is_none() };
                    let label = if self.uninstalling { "Remove" } else if self.previous.is_some() { "Update" } else { "Install" };
                    if primary(ui, label, ready) {
                        act = Act::Go;
                    }
                    if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(96.0, 34.0))).clicked() {
                        act = Act::Close;
                    }
                }
                Page::Working => {
                    ui.label(RichText::new("Please wait").color(MUTED));
                }
                Page::Done => {
                    let failed = matches!(self.outcome, Some(Err(_)));
                    if primary(ui, if failed { "Close" } else { "Finish" }, true) {
                        act = Act::Close;
                    }
                    if failed && !self.uninstalling && ui.add(egui::Button::new("Back").min_size(egui::vec2(96.0, 34.0))).clicked() {
                        act = Act::Back;
                    }
                }
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK).inner_margin(egui::Margin::symmetric(28.0, 22.0))).show(ctx, |ui| match self.page {
            Page::Start if self.uninstalling => self.page_uninstall(ui),
            Page::Start => self.page_install(ui, &mut act),
            Page::Working => {
                self.page_working(ui);
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Page::Done => self.page_done(ui),
        });

        match act {
            Act::None => {}
            Act::Go => self.start(ctx),
            Act::Back => {
                self.outcome = None;
                self.page = Page::Start;
            }
            Act::Browse => {
                if let Some(mut picked) = rfd::FileDialog::new().set_title("Choose where to install FlexLoads").pick_folder() {
                    // A general folder gets a FlexLoads folder of its own inside it.
                    let named = picked.file_name().map(|n| n.eq_ignore_ascii_case(APP)).unwrap_or(false);
                    if !named && !picked.join(install::MAIN_EXE).is_file() {
                        picked.push(APP);
                    }
                    self.dir_text = picked.display().to_string();
                    self.previous = install::installed_version(&picked);
                }
            }
            Act::Close => {
                let installed = !self.uninstalling && self.page == Page::Done && matches!(self.outcome, Some(Ok(_)));
                if installed && self.launch && self.shots.is_none() {
                    let _ = install::launch(&self.opt.dir);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}
