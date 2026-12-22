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

use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Pos2, Rect, RichText, Rounding, Stroke};
use install::{Check, Options, APP, VERSION};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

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
            // Screenshot mode carries over to the copy, which would otherwise wait for a click.
            let shots = args.shots.as_ref().map(|d| format!("/shots={}", d.display()));
            extra.extend(shots.as_deref());
            if install::relaunch_from_temp(&dir, &extra) {
                return;
            }
        }
    }
    let code = if args.silent { run_silent(&args) } else { run_window(&args) };
    if args.cleanup {
        install::delete_self_later();
    }
    std::process::exit(code);
}

// ---------------------------------------------------------------------------------------------
// The wizard
// ---------------------------------------------------------------------------------------------

const TEXT: Color32 = Color32::from_rgb(0xe6, 0xed, 0xf3);
const MUTED: Color32 = Color32::from_rgb(0x8b, 0x98, 0xa9);
const FAINT: Color32 = Color32::from_rgb(0x5c, 0x68, 0x7a);
const CYAN: Color32 = Color32::from_rgb(0x22, 0xd3, 0xee);
const GOOD: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
const WARN: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
const BAD: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
const RAIL: Color32 = Color32::from_rgb(0x05, 0x08, 0x0f);
const RAIL_EDGE: Color32 = Color32::from_rgb(0x16, 0x23, 0x3c);
const CARD: Color32 = Color32::from_rgb(0x0b, 0x10, 0x18);
const CARD_EDGE: Color32 = Color32::from_rgb(0x1a, 0x24, 0x33);
const TRACK: Color32 = Color32::from_rgb(0x12, 0x1a, 0x26);

/// Normal, hovered and pressed fill of a button, and its border.
type ButtonLook = ([Color32; 3], Color32);
const PRIMARY: ButtonLook = ([Color32::from_rgb(0x25, 0x63, 0xeb), Color32::from_rgb(0x3b, 0x74, 0xf0), Color32::from_rgb(0x1d, 0x4f, 0xc4)], Color32::TRANSPARENT);
const DANGER: ButtonLook = ([Color32::from_rgb(0xdc, 0x26, 0x26), Color32::from_rgb(0xe8, 0x3c, 0x3c), Color32::from_rgb(0xb9, 0x1c, 0x1c)], Color32::TRANSPARENT);
const SECONDARY: ButtonLook = ([Color32::from_rgb(0x11, 0x18, 0x23), Color32::from_rgb(0x19, 0x23, 0x33), Color32::from_rgb(0x0d, 0x13, 0x1c)], Color32::from_rgb(0x25, 0x32, 0x47));

/// In screenshot mode the work waits at this point until the working page has been pictured.
const HOLD_AT: f32 = 0.45;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Start,
    Working,
    Done,
}

#[derive(Default)]
struct Hold {
    reached: AtomicBool,
    release: AtomicBool,
}

struct Shots {
    dir: PathBuf,
    stage: u8,
    wait: u32,
    pending: Option<&'static str>,
    hold: Arc<Hold>,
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
    shots: Option<Shots>,
}

fn log_path() -> PathBuf {
    std::env::temp_dir().join("FlexLoads-setup.log")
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
    if let Ok(bytes) = std::fs::read(format!("{}\\segoeuib.ttf", dir)) {
        fonts.font_data.insert("segoe-bold".to_owned(), egui::FontData::from_owned(bytes));
        bold.insert(0, "segoe-bold".to_owned());
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::BLACK;
    v.window_fill = Color32::BLACK;
    v.extreme_bg_color = Color32::from_rgb(0x05, 0x08, 0x0f);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = PRIMARY.0[0];
    v.selection.stroke = Stroke::new(1.0_f32, CYAN);
    for (w, fill, edge) in [(&mut v.widgets.inactive, SECONDARY.0[0], SECONDARY.1), (&mut v.widgets.hovered, SECONDARY.0[1], Color32::from_rgb(0x38, 0x4a, 0x68)), (&mut v.widgets.active, SECONDARY.0[2], CYAN)] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0_f32, edge);
        w.rounding = Rounding::same(6.0);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, CARD_EDGE);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.button_padding = egui::vec2(16.0, 6.0);
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.icon_width = 18.0;
        s.spacing.icon_width_inner = 10.0;
        s.spacing.icon_spacing = 12.0;
        s.interaction.selectable_labels = false;
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
    });
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn button(ui: &mut egui::Ui, text: &str, look: ButtonLook, enabled: bool, size: [f32; 2]) -> bool {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (w, fill) in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active].into_iter().zip(look.0) {
            w.weak_bg_fill = fill;
            if look.1 == Color32::TRANSPARENT {
                w.bg_stroke = Stroke::NONE;
            }
        }
        let label = if look.1 == Color32::TRANSPARENT { RichText::new(text).font(bold(14.0)).color(Color32::WHITE) } else { RichText::new(text) };
        ui.add_enabled(enabled, egui::Button::new(label).min_size(size.into())).clicked()
    })
    .inner
}

fn check_mark(p: &egui::Painter, c: Pos2, size: f32, width: f32, colour: Color32) {
    let points = [c + egui::vec2(-0.5, 0.02) * size, c + egui::vec2(-0.14, 0.36) * size, c + egui::vec2(0.5, -0.32) * size];
    for q in points {
        p.circle_filled(q, width / 2.0, colour);
    }
    p.add(egui::Shape::line(points.to_vec(), Stroke::new(width, colour)));
}

fn cross(p: &egui::Painter, c: Pos2, size: f32, width: f32, colour: Color32) {
    for (dx, dy) in [(1.0_f32, 1.0_f32), (1.0, -1.0)] {
        let d = egui::vec2(dx, dy) * size * 0.36;
        p.line_segment([c - d, c + d], Stroke::new(width, colour));
        p.circle_filled(c - d, width / 2.0, colour);
        p.circle_filled(c + d, width / 2.0, colour);
    }
}

fn title(ui: &mut egui::Ui, text: &str, sub: &str) {
    ui.label(RichText::new(text).font(bold(20.0)));
    ui.add_space(-4.0);
    ui.label(RichText::new(sub).color(MUTED));
    ui.add_space(8.0);
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(11.0)).color(MUTED));
    ui.add_space(-3.0);
}

fn card<R>(ui: &mut egui::Ui, padding: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, CARD_EDGE))
        .rounding(Rounding::same(8.0))
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// One line of text that is cut off with an ellipsis, with the whole of it on hover.
fn one_line(ui: &mut egui::Ui, text: RichText) {
    ui.add(egui::Label::new(text).truncate());
}

fn option_row(ui: &mut egui::Ui, value: &mut bool, name: &str, description: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(136.0, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(136.0);
            ui.checkbox(value, RichText::new(name).font(bold(13.5)));
        });
        one_line(ui, RichText::new(description).color(MUTED).size(13.0));
    });
}

/// A check as a small rounded label: green tick, amber exclamation mark or red cross.
fn pill(ui: &mut egui::Ui, colour: Color32, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(12.5), TEXT);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(galley.size().x + 38.0, 26.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect(rect, Rounding::same(13.0), colour.gamma_multiply(0.10), Stroke::new(1.0_f32, colour.gamma_multiply(0.45)));
    let mark = Pos2::new(rect.left() + 16.0, rect.center().y);
    if colour == GOOD {
        check_mark(p, mark, 10.0, 2.0, colour);
    } else if colour == BAD {
        cross(p, mark, 11.0, 2.0, colour);
    } else {
        p.line_segment([mark + egui::vec2(0.0, -5.0), mark + egui::vec2(0.0, 1.5)], Stroke::new(2.2_f32, colour));
        p.circle_filled(mark + egui::vec2(0.0, 5.0), 1.4, colour);
    }
    p.galley(Pos2::new(rect.left() + 27.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
}

/// The colour of a check's pill and its short text.
fn summary(c: &Check) -> (Color32, String) {
    // A required check that could not be carried out is reported as passed but optional.
    let unsure = c.name == "Windows version" && !c.required;
    let colour = match (c.ok, c.required) {
        (false, true) => BAD,
        (false, false) => WARN,
        _ if unsure => WARN,
        _ => GOOD,
    };
    let text = match c.name {
        "Program files" if c.ok => format!("{} files, {:.1} MB", install::FILES.len(), install::payload_size() as f64 / 1.0e6),
        "Program files" => "No program files".into(),
        "Windows version" if unsure => "Windows build unknown".into(),
        "Windows version" if c.ok => c.detail.rsplit_once("build ").map(|(_, b)| format!("Windows build {}", b)).unwrap_or_else(|| c.detail.clone()),
        "Windows version" => "Windows too old".into(),
        "Update check" if c.ok => "Update check ready".into(),
        "Update check" => "Update check unavailable".into(),
        other => other.into(),
    };
    (colour, text)
}

/// The large round sign of the last page.
fn result_sign(ui: &mut egui::Ui, ok: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
    let p = ui.painter();
    p.circle_filled(rect.center(), 32.0, if ok { GOOD } else { BAD });
    if ok {
        check_mark(p, rect.center(), 30.0, 5.0, Color32::WHITE);
    } else {
        cross(p, rect.center(), 32.0, 5.0, Color32::WHITE);
    }
}

fn link_row(ui: &mut egui::Ui, text: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Link, true, text));
    let lit = response.hovered() || response.has_focus();
    let p = ui.painter();
    if lit {
        p.rect_filled(rect, Rounding::same(5.0), SECONDARY.0[1]);
    }
    let colour = if lit { Color32::from_rgb(0x67, 0xe8, 0xf9) } else { CYAN };
    p.text(Pos2::new(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, text, FontId::proportional(14.0), colour);
    let tip = Pos2::new(rect.right() - 12.0, rect.center().y);
    p.add(egui::Shape::line(vec![tip + egui::vec2(-5.0, -5.0), tip, tip + egui::vec2(-5.0, 5.0)], Stroke::new(1.8_f32, colour)));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Opens a file or folder of the installation the way Explorer would.
fn open(path: PathBuf) {
    let mut c = std::process::Command::new("explorer.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Always quoted: Explorer splits an unquoted argument at commas.
        c.raw_arg(format!("\"{}\"", path.display()));
    }
    let _ = c.spawn();
}

/// What to tell the user when the wizard's window could not be opened.
fn window_error_message(error: &str, uninstalling: bool) -> String {
    let advice = flexloads_core::opengl_advice(error).map(|a| format!("{}\n\n", a)).unwrap_or_default();
    let instead = if uninstalling { format!("To remove FlexLoads without a window, run {} /uninstall /S", install::UNINSTALLER) } else { format!("To install without a window, run FlexLoads-{}-setup.exe /S", VERSION) };
    format!("The setup window could not be opened.\n\n{}{}\n\nOriginal error: {}", advice, instead, error)
}

/// Runs the wizard and returns the process exit code.
fn run_window(args: &Args) -> i32 {
    let icon = winicon::window_icon();
    let viewport = egui::ViewportBuilder::default()
        .with_title(format!("{} {} Setup", APP, VERSION))
        .with_inner_size([760.0, 540.0])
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
    let shots = args.shots.clone().map(|dir| Shots { dir, stage: 0, wait: 12, pending: None, hold: Arc::default() });
    if shots.is_some() {
        // Screenshot mode always ends, even if no frame is ever drawn.
        let started = Instant::now();
        std::thread::spawn(move || {
            while started.elapsed() < Duration::from_secs(90) {
                std::thread::sleep(Duration::from_millis(500));
            }
            std::process::exit(1);
        });
    }
    let result = eframe::run_native(
        "FlexLoads Setup",
        eframe::NativeOptions { viewport, centered: true, ..Default::default() },
        Box::new(move |cc| {
            style(&cc.egui_ctx);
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
                shots,
            }))
        }),
    );
    let Err(e) = result else {
        return 0;
    };
    // No window could be opened (no usable graphics driver): say so in the log and, when someone
    // is there to read it, on screen.
    let _ = std::fs::write(log_path(), format!("The setup window could not be opened: {}\nRun the installer with /S to install without a window.\n", e));
    if args.shots.is_none() {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("FlexLoads Setup").set_description(window_error_message(&format!("{:?}", e), args.uninstall)).show();
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_errors_are_explained() {
        let error = r#"OpenGL(PainterError("egui_glow requires opengl 2.0+. "))"#;
        let message = window_error_message(error, false);
        for part in ["setup window could not be opened", "OpenGL 2.0 or newer", "-setup.exe /S", error] {
            assert!(message.contains(part), "missing: {}", part);
        }
        let other = window_error_message("AppCreation(\"out of memory\")", false);
        assert!(other.contains("-setup.exe /S") && !other.contains("OpenGL 2.0"));
        assert!(window_error_message(error, true).contains("uninstall.exe /uninstall /S"));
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
        let hold = self.shots.as_ref().map(|s| s.hold.clone());
        let report = move |f: f32, s: &str| {
            *progress.lock().unwrap() = (f, s.to_string());
            repaint.request_repaint();
            if let Some(h) = hold.as_ref().filter(|_| f >= HOLD_AT) {
                h.reached.store(true, Ordering::SeqCst);
                let since = Instant::now();
                while !h.release.load(Ordering::SeqCst) && since.elapsed() < Duration::from_secs(30) {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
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
        let uninstalling = self.uninstalling;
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
                sh.wait = 8;
            }
            return;
        }
        if sh.wait > 0 {
            sh.wait -= 1;
            return;
        }
        let shoot = |sh: &mut Shots, install: &'static str, uninstall: &'static str| {
            sh.pending = Some(if uninstalling { uninstall } else { install });
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        };
        let mut begin = false;
        match sh.stage {
            0 => shoot(sh, "setup_1_options", "uninstall_1_confirm"),
            1 => {
                begin = true;
                sh.stage = 2;
            }
            2 => {
                if sh.hold.reached.load(Ordering::SeqCst) && page == Page::Working {
                    sh.stage = 3;
                    sh.wait = 8;
                } else if page == Page::Done {
                    // The work ended before the holding point: there is no working page to picture.
                    sh.stage = 4;
                    sh.wait = 8;
                }
            }
            3 => shoot(sh, "setup_2_working", "uninstall_2_working"),
            4 => {
                sh.hold.release.store(true, Ordering::SeqCst);
                if page == Page::Done {
                    sh.stage = 5;
                    sh.wait = 8;
                }
            }
            5 => shoot(sh, "setup_3_done", "uninstall_3_done"),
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

    fn rail(&self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        let p = ui.painter().clone();
        p.line_segment([Pos2::new(area.right() - 0.5, area.top()), Pos2::new(area.right() - 0.5, area.bottom())], Stroke::new(1.0_f32, RAIL_EDGE));
        let x = area.left() + 24.0;
        let at = |y: f32| Pos2::new(x, area.top() + y);
        egui::Image::new(&winicon::texture(ui.ctx())).paint_at(ui, Rect::from_min_size(at(28.0), egui::vec2(72.0, 72.0)));
        p.text(at(112.0), Align2::LEFT_TOP, APP, bold(22.0), TEXT);
        p.text(at(143.0), Align2::LEFT_TOP, format!("Version {}", VERSION), FontId::proportional(12.0), MUTED);
        p.text(at(161.0), Align2::LEFT_TOP, "Aeroelastic loads workbench", FontId::proportional(12.0), MUTED);

        let names = if self.uninstalling { ["Confirm", "Remove", "Done"] } else { ["Options", "Install", "Finish"] };
        let current = match self.page {
            Page::Start => 0,
            Page::Working => 1,
            Page::Done => 2,
        };
        // Nothing to remove counts as a failure too, though no work was started.
        let failed = self.page == Page::Done && !matches!(self.outcome, Some(Ok(_)));
        for (k, name) in names.iter().enumerate() {
            let c = at(228.0 + 44.0 * k as f32) + egui::vec2(10.0, 0.0);
            if k + 1 < names.len() {
                let colour = if k < current && !(failed && k == 1) { GOOD.gamma_multiply(0.6) } else { RAIL_EDGE };
                p.line_segment([c + egui::vec2(0.0, 14.0), c + egui::vec2(0.0, 30.0)], Stroke::new(2.0_f32, colour));
            }
            let mut text = (FontId::proportional(14.0), FAINT);
            if failed && k == 1 {
                p.circle_filled(c, 10.0, BAD);
                cross(&p, c, 11.0, 2.0, Color32::WHITE);
                text.1 = MUTED;
            } else if failed && k == 2 {
                p.circle_stroke(c, 9.0, Stroke::new(2.0_f32, CYAN));
                p.circle_filled(c, 4.0, CYAN);
                text = (bold(14.0), Color32::WHITE);
            } else if k < current {
                p.circle_filled(c, 10.0, GOOD);
                check_mark(&p, c, 10.0, 2.2, Color32::WHITE);
                text.1 = MUTED;
            } else if k == current {
                p.circle_stroke(c, 9.0, Stroke::new(2.0_f32, CYAN));
                p.circle_filled(c, 4.0, CYAN);
                text = (bold(14.0), Color32::WHITE);
            } else {
                p.circle_stroke(c, 9.0, Stroke::new(2.0_f32, FAINT));
            }
            p.text(c + egui::vec2(22.0, -1.0), Align2::LEFT_CENTER, *name, text.0, text.1);
        }

        let foot = Pos2::new(x, area.bottom() - 22.0);
        p.text(foot - egui::vec2(0.0, 17.0), Align2::LEFT_BOTTOM, "MIT license", FontId::proportional(11.0), FAINT);
        p.text(foot, Align2::LEFT_BOTTOM, "No administrator rights needed", FontId::proportional(11.0), FAINT);
    }

    fn page_install(&mut self, ui: &mut egui::Ui, act: &mut Act) {
        // The checks sit at the bottom of the page, above the buttons.
        egui::TopBottomPanel::bottom("checks").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for c in &self.checks {
                    let (colour, text) = summary(c);
                    pill(ui, colour, &text);
                }
            });
            for c in &self.checks {
                let (colour, _) = summary(c);
                if colour != GOOD {
                    ui.add(egui::Label::new(RichText::new(&c.detail).color(colour).size(12.5)).wrap());
                }
            }
        });

        let sub = match &self.previous {
            Some(v) if v != VERSION => format!("Updates version {} to {}, for this Windows account only.", v, VERSION),
            Some(_) => format!("Reinstalls version {} for this Windows account only.", VERSION),
            None => "Installs for this Windows account only.".into(),
        };
        title(ui, &format!("Set up {}", APP), &sub);
        section(ui, "INSTALL LOCATION");
        card(ui, 14.0, |ui| {
            ui.horizontal(|ui| {
                let width = ui.available_width() - 100.0;
                ui.add(egui::TextEdit::singleline(&mut self.dir_text).desired_width(width - 16.0).margin(egui::Margin::symmetric(8.0, 6.0)));
                if button(ui, "Browse...", SECONDARY, true, [92.0, 30.0]) {
                    *act = Act::Browse;
                }
            });
            match self.dir_error() {
                Some(e) => ui.add(egui::Label::new(RichText::new(e).color(BAD).size(12.5)).truncate()),
                None => ui.add(egui::Label::new(RichText::new(format!("Needs {:.0} MB. Nothing is downloaded: everything is inside this installer.", (install::payload_size() as f64 / 1.0e6).ceil())).color(MUTED).size(12.5)).truncate()),
            };
        });
        ui.add_space(8.0);
        section(ui, "SHORTCUTS");
        card(ui, 14.0, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            option_row(ui, &mut self.opt.start_menu, "Start menu", "Add FlexLoads to the Start menu");
            option_row(ui, &mut self.opt.desktop, "Desktop", "Put a shortcut on the desktop");
            option_row(ui, &mut self.opt.register, "Installed apps", "List it in Windows Settings, with its uninstaller");
        });
    }

    fn page_uninstall(&mut self, ui: &mut egui::Ui) {
        let sub = match &self.previous {
            Some(v) => format!("Version {} on this Windows account.", v),
            None => "For this Windows account only.".into(),
        };
        title(ui, &format!("Remove {}", APP), &sub);
        if !self.found {
            card(ui, 14.0, |ui| {
                ui.label(RichText::new("No FlexLoads installation was found on this account.").color(WARN));
            });
            return;
        }
        section(ui, "WILL BE REMOVED");
        card(ui, 14.0, |ui| {
            for item in ["The program files, examples and user guide", "The shortcuts the installer created", "The entry under Installed apps"] {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 16.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 2.5, MUTED);
                    ui.label(item);
                });
            }
            ui.add_space(2.0);
            one_line(ui, RichText::new(format!("From {}", self.opt.dir.display())).color(MUTED).size(12.5));
        });
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new("Your projects are not touched, and neither is anything else you saved in that folder: only the files FlexLoads installed are removed.").color(MUTED)).wrap());
        ui.add_space(8.0);
        section(ui, "SETTINGS");
        card(ui, 14.0, |ui| {
            ui.checkbox(&mut self.purge, "Also remove my FlexLoads settings (theme, update source)");
        });
    }

    fn page_working(&mut self, ui: &mut egui::Ui) {
        let heading = if self.uninstalling { "Removing FlexLoads" } else { "Installing FlexLoads" };
        title(ui, heading, "This takes a few seconds.");
        let (f, text) = self.progress.lock().unwrap().clone();
        let f = f.clamp(0.0, 1.0);
        ui.add_space(96.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.label(RichText::new(format!("{:.0} %", f * 100.0)).font(bold(14.0)));
        });
        let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), egui::Sense::hover());
        ui.painter().rect_filled(bar, Rounding::same(5.0), TRACK);
        if f > 0.0 {
            let filled = Rect::from_min_size(bar.min, egui::vec2((bar.width() * f).max(10.0), bar.height()));
            ui.painter().rect_filled(filled, Rounding::same(5.0), CYAN);
        }
        one_line(ui, RichText::new(text).color(MUTED).size(12.5));
    }

    fn page_done(&mut self, ui: &mut egui::Ui) {
        let outcome = self.outcome.clone().unwrap_or_else(|| Err(if self.found { "Nothing was done.".into() } else { "No FlexLoads installation was found.".into() }));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match outcome {
            Ok(remarks) => {
                result_sign(ui, true);
                ui.add_space(6.0);
                if self.uninstalling {
                    ui.label(RichText::new("FlexLoads has been removed").font(bold(20.0)));
                    ui.label(RichText::new("Thank you for using it.").color(MUTED));
                } else {
                    ui.label(RichText::new(format!("{} {} is installed", APP, VERSION)).font(bold(20.0)));
                    ui.add_space(-4.0);
                    one_line(ui, RichText::new(self.opt.dir.display().to_string()).color(MUTED));
                    ui.add_space(10.0);
                    card(ui, 6.0, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // Screenshot mode never opens anything.
                        if link_row(ui, "Open the user guide") && self.shots.is_none() {
                            open(self.opt.dir.join("docs").join("index.html"));
                        }
                        if link_row(ui, "Open the examples folder") && self.shots.is_none() {
                            open(self.opt.dir.join("examples"));
                        }
                    });
                    ui.add_space(6.0);
                    ui.checkbox(&mut self.launch, "Start FlexLoads now");
                }
                if !remarks.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Not everything optional worked:").color(WARN));
                    for r in remarks {
                        ui.add(egui::Label::new(RichText::new(r).color(MUTED)).wrap());
                    }
                }
            }
            Err(e) => {
                result_sign(ui, false);
                ui.add_space(6.0);
                ui.label(RichText::new(if self.uninstalling { "FlexLoads was not removed" } else { "FlexLoads was not installed" }).font(bold(20.0)));
                ui.add_space(6.0);
                card(ui, 14.0, |ui| {
                    ui.add(egui::Label::new(RichText::new(e).color(BAD)).wrap());
                });
                if self.outcome.is_some() {
                    ui.add_space(6.0);
                    one_line(ui, RichText::new(format!("Log: {}", log_path().display())).color(MUTED).size(12.5));
                }
            }
        });
    }
}

impl eframe::App for Setup {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            if let Ok(r) = rx.try_recv() {
                if let Err(e) = &r {
                    let _ = std::fs::write(log_path(), format!("{}\n", e));
                }
                self.outcome = Some(r);
                self.rx = None;
                self.page = Page::Done;
            }
        }
        self.run_shots(ctx);

        let mut act = Act::None;
        egui::SidePanel::left("rail").exact_width(220.0).resizable(false).show_separator_line(false).frame(egui::Frame::none().fill(RAIL)).show(ctx, |ui| self.rail(ui));
        let footer = egui::Frame::none().fill(Color32::BLACK).inner_margin(egui::Margin { left: 28.0, right: 28.0, top: 10.0, bottom: 20.0 });
        egui::TopBottomPanel::bottom("buttons").frame(footer).show_separator_line(false).show(ctx, |ui| {
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 34.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                match self.page {
                    Page::Start => {
                        let ready = if self.uninstalling { self.found } else { self.dir_error().is_none() && self.blocked().is_none() };
                        let label = if self.uninstalling { "Uninstall" } else if self.previous.is_some() { "Update" } else { "Install" };
                        if button(ui, label, if self.uninstalling { DANGER } else { PRIMARY }, ready, [120.0, 34.0]) {
                            act = Act::Go;
                        }
                        if button(ui, "Cancel", SECONDARY, true, [96.0, 34.0]) {
                            act = Act::Close;
                        }
                    }
                    Page::Working => {
                        ui.label(RichText::new("Please wait").color(MUTED));
                    }
                    Page::Done => {
                        let failed = matches!(self.outcome, Some(Err(_)));
                        if button(ui, if failed { "Close" } else { "Finish" }, PRIMARY, true, [120.0, 34.0]) {
                            act = Act::Close;
                        }
                        if failed && !self.uninstalling && button(ui, "Back", SECONDARY, true, [96.0, 34.0]) {
                            act = Act::Back;
                        }
                    }
                }
            });
        });
        let body = egui::Frame::none().fill(Color32::BLACK).inner_margin(egui::Margin { left: 28.0, right: 28.0, top: 24.0, bottom: 0.0 });
        egui::CentralPanel::default().frame(body).show(ctx, |ui| match self.page {
            Page::Start if self.uninstalling => self.page_uninstall(ui),
            Page::Start => self.page_install(ui, &mut act),
            Page::Working => {
                self.page_working(ui);
                ctx.request_repaint_after(Duration::from_millis(100));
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
                // Owned by the wizard window, so it opens over the wizard and is modal to it.
                if let Some(mut picked) = rfd::FileDialog::new().set_title("Choose where to install FlexLoads").set_parent(frame).pick_folder() {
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
