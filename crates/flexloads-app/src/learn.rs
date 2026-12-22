//! Built-in training: guides (Markdown files compiled into the program), guided tutorials that
//! drive the real workbench, and the validation report.

use crate::app::{Action, App, BottomTab, CenterTab, Contour, Node, ViewPreset};
use crate::theme::{self, icon, Theme};
use eframe::egui::{self, text::LayoutJob, Align2, Color32, FontFamily, FontId, RichText, Rounding, Sense, Stroke, TextFormat, Ui, Vec2};
use flexloads_core::envelope::Severity;

pub struct Topic {
    pub title: &'static str,
    pub glyph: &'static str,
    pub text: &'static str,
    /// Heading the topic is listed under.
    pub group: &'static str,
}

const QUICK: &str = "QUICK GUIDES";
const REFERENCE: &str = "USER GUIDE AND THEORY";

/// The quick guides live with the program; the reference chapters are the files of the
/// project's `docs` folder, so the program, the repository and the website share one text.
pub const TOPICS: [Topic; 13] = [
    Topic { title: "Getting started", glyph: icon::HELP, text: include_str!("../training/01_getting_started.md"), group: QUICK },
    Topic { title: "Workbench tour", glyph: icon::LAYERS, text: include_str!("../training/02_workbench_tour.md"), group: QUICK },
    Topic { title: "Theory in brief", glyph: icon::BOOK, text: include_str!("../training/03_theory.md"), group: QUICK },
    Topic { title: "How load cases are built", glyph: icon::CRITERIA, text: include_str!("../training/04_load_cases.md"), group: QUICK },
    Topic { title: "Reading the results", glyph: icon::CHART, text: include_str!("../training/05_reading_results.md"), group: QUICK },
    Topic { title: "Interfaces to other tools", glyph: icon::CONNECT, text: include_str!("../training/06_interfaces.md"), group: QUICK },
    Topic { title: "Glossary", glyph: icon::SEARCH, text: include_str!("../training/09_glossary.md"), group: QUICK },
    Topic { title: "User guide", glyph: icon::HELP, text: include_str!("../../../docs/user-guide.md"), group: REFERENCE },
    Topic { title: "Theory: fixed wing", glyph: icon::WING, text: include_str!("../../../docs/theory-fixed-wing.md"), group: REFERENCE },
    Topic { title: "Theory: rotors and multirotors", glyph: icon::ROTATE, text: include_str!("../../../docs/theory-rotorcraft.md"), group: REFERENCE },
    Topic { title: "Worked examples", glyph: icon::REPORT, text: include_str!("../../../docs/examples.md"), group: REFERENCE },
    Topic { title: "Validation", glyph: icon::CHECKLIST, text: include_str!("../../../docs/validation.md"), group: REFERENCE },
    Topic { title: "Limits of the method", glyph: icon::WARNING, text: include_str!("../../../docs/limits.md"), group: REFERENCE },
];
pub const THEORY_TOPIC: usize = 2;
pub const INTERFACES_TOPIC: usize = 5;
pub const GUIDE_TOPIC: usize = 7;
pub const EXAMPLES_TOPIC: usize = 10;
pub const VALIDATION_TOPIC: usize = 11;
pub const LIMITS_TOPIC: usize = 12;

pub struct TutStep {
    pub title: &'static str,
    pub body: &'static str,
    /// Caption of the "do it for me" button.
    pub button: &'static str,
    pub actions: fn(&App) -> Vec<Action>,
    /// Shown as a check mark once true; `None` for steps without a detectable outcome.
    pub done: Option<fn(&App) -> bool>,
}

pub struct Tutorial {
    pub short: &'static str,
    pub title: &'static str,
    pub intro: &'static str,
    pub minutes: u32,
    pub steps: &'static [TutStep],
}

fn fresh(a: &App) -> bool {
    a.results.is_some() && !a.stale
}

fn strength_ok(a: &App) -> bool {
    fresh(a) && a.results.as_ref().map(|r| !r.issues.iter().any(|i| i.category == "Strength" && i.severity == Severity::Error)).unwrap_or(false)
}

pub static TUTORIALS: [Tutorial; 5] = [
    Tutorial {
        short: "First\nRun",
        title: "Your first envelope run",
        intro: "Load an example aircraft, run the whole flight envelope and find the load case that sizes the wing.",
        minutes: 5,
        steps: &[
            TutStep {
                title: "Load the regional transport",
                body: "Home > New lists the example aircraft. The regional transport is a 70-seat class turboprop-style aircraft with a moderately swept wing, wing-mounted engines and four mass cases.",
                button: "Load it",
                actions: |_| vec![Action::NewFromTemplate(0)],
                done: Some(|a| a.project.name == "Regional transport"),
            },
            TutStep {
                title: "Look at the wing definition",
                body: "The Model Browser on the left lists everything that defines the analysis. Select Wing planform: its values appear in the Properties panel on the right. Hover a label to see what it means. The 3D View shows the geometry you are editing.",
                button: "Show the wing",
                actions: |_| vec![Action::Select(Node::Wing), Action::View(ViewPreset::Iso)],
                done: Some(|a| a.node == Node::Wing),
            },
            TutStep {
                title: "Run the envelope",
                body: "Press F5. FlexLoads builds a V-n diagram for every mass case and altitude, solves the trimmed flexible wing at each corner, and sweeps flutter, divergence and aileron reversal. The status bar shows progress.",
                button: "Run (F5)",
                actions: |_| vec![Action::Run],
                done: Some(fresh),
            },
            TutStep {
                title: "Read the findings",
                body: "The Findings tab at the bottom lists what the analysis found, most severe first. Each finding names the governing load case. Click one to jump to it.",
                button: "Show findings",
                actions: |_| vec![Action::ShowBottom(BottomTab::Findings)],
                done: Some(|a| a.bottom == BottomTab::Findings && a.results.is_some()),
            },
            TutStep {
                title: "See the governing case in 3D",
                body: "The governing case is the one with the lowest margin of safety. The contour shows the margin along the span: red is critical. Hover the wing to read the values at a station; drag to rotate.",
                button: "Show it",
                actions: |_| vec![Action::WorstCase, Action::SetContour(Contour::Margin), Action::View(ViewPreset::Iso)],
                done: Some(|a| a.view.contour == Contour::Margin && a.center == CenterTab::View3D),
            },
            TutStep {
                title: "Find the case on the V-n diagram",
                body: "The V-n diagram shows the permitted load factor against speed. Each marker is a solved case; the selected one is circled in red. Click another marker to select that case instead: every page follows the selection.",
                button: "Open the V-n diagram",
                actions: |_| vec![Action::Show(CenterTab::Vn)],
                done: Some(|a| a.center == CenterTab::Vn),
            },
            TutStep {
                title: "Write the report",
                body: "Home > Report writes a self-contained HTML report with the findings, the envelope plots and the critical cases, and opens it in your browser.",
                button: "Write the report",
                actions: |_| vec![Action::Report],
                done: None,
            },
        ],
    },
    Tutorial {
        short: "Fix a\nMargin",
        title: "Fix a negative margin of safety",
        intro: "The regional transport example is delivered with an under-sized wing cover. Find out why it fails and fix it.",
        minutes: 6,
        steps: &[
            TutStep {
                title: "Load and run the example",
                body: "Start from the regional transport and run the envelope. The Findings tab reports a negative margin for skin buckling.",
                button: "Load and run",
                actions: |_| vec![Action::NewFromTemplate(0), Action::Run, Action::ShowBottom(BottomTab::Findings)],
                done: Some(|a| a.project.name == "Regional transport" && a.results.is_some()),
            },
            TutStep {
                title: "Locate the failure",
                body: "The Margins page plots the lowest margin of safety at every station, and the table names the check and the case that govern there. A margin below zero means the wing box does not carry ultimate load (1.5 times limit).",
                button: "Open Margins",
                actions: |_| vec![Action::WorstCase, Action::Show(CenterTab::Margins)],
                done: Some(|a| a.center == CenterTab::Margins),
            },
            TutStep {
                title: "Understand the cause",
                body: "The governing check is skin buckling: under up-bending the upper cover is compressed, and the skin panels between stringers buckle before the material yields. The buckling stress grows with the square of thickness over stringer pitch, so closer stringers are the lightest fix.",
                button: "Show the wing structure",
                actions: |_| vec![Action::Select(Node::Structure)],
                done: Some(|a| a.node == Node::Structure),
            },
            TutStep {
                title: "Reduce the stringer pitch",
                body: "In Properties, find Skin buckling > Stringer pitch and reduce it by about 30 %. That roughly doubles the buckling stress. You can drag the number or type a value.",
                button: "Reduce by 30 %",
                actions: |a| vec![Action::SetStringerPitch((a.project.structure.stringer_pitch * 0.7 * 1000.0).round() / 1000.0)],
                done: Some(|a| a.project.structure.stringer_pitch < flexloads_core::model::regional_transport().structure.stringer_pitch - 1e-6),
            },
            TutStep {
                title: "Run again and compare",
                body: "The status bar says the results are out of date. Run again: the margin plot moves up. If a station is still negative, reduce the pitch further or thicken the skin, and repeat. A run takes less than a second, so iterate freely.",
                button: "Run and show margins",
                actions: |_| vec![Action::Run, Action::Show(CenterTab::Margins)],
                done: Some(strength_ok),
            },
        ],
    },
    Tutorial {
        short: "Flutter\nCheck",
        title: "Flutter check on the Goland wing",
        intro: "Reproduce the classic flutter benchmark and learn to read V-g and V-f plots.",
        minutes: 6,
        steps: &[
            TutStep {
                title: "Load the Goland wing",
                body: "The Goland wing is a uniform, unswept cantilever wing used since 1948 to check flutter codes. Its section centre of gravity lies aft of the elastic axis, which makes it flutter at a modest speed.",
                button: "Load it",
                actions: |_| vec![Action::NewFromTemplate(3)],
                done: Some(|a| a.project.name == "Goland wing"),
            },
            TutStep {
                title: "Run the analysis",
                body: "The run includes a flutter sweep for each mass case and altitude.",
                button: "Run (F5)",
                actions: |_| vec![Action::Run],
                done: Some(fresh),
            },
            TutStep {
                title: "Read the V-g and V-f plots",
                body: "On the Stability page, each curve is one structural mode. In the V-g plot, damping below zero is stable; flutter is where a curve crosses zero (red line). In the V-f plot the bending and torsion frequencies approach each other towards that speed: the two modes couple through the airflow. The chips at the top compare the flutter speed with the required 1.15 VD.",
                button: "Open Stability",
                actions: |_| vec![Action::Show(CenterTab::Stability), Action::ShowBottom(BottomTab::Findings)],
                done: Some(|a| a.center == CenterTab::Stability),
            },
            TutStep {
                title: "Look at the mode shapes",
                body: "The 3D View can show the normal modes. Mode 1 is mainly bending, mode 2 mainly torsion. In the View tab of the ribbon, tick Animate and change the mode number.",
                button: "Show mode shapes",
                actions: |_| vec![Action::SetContour(Contour::Mode), Action::View(ViewPreset::Iso)],
                done: Some(|a| a.view.contour == Contour::Mode),
            },
            TutStep {
                title: "Raise the flutter speed",
                body: "Flutter improves when the section centre of gravity moves forward towards the elastic axis (33 % chord here). Under Wing structure > Section inertia, change Section CG from 43 % to 36 % and run again. Watch the flutter speed on the Stability page.",
                button: "Show the wing structure",
                actions: |_| vec![Action::Select(Node::Structure), Action::Show(CenterTab::Stability)],
                done: Some(|a| a.project.name == "Goland wing" && a.project.structure.section_cg_frac < 0.40 && fresh(a)),
            },
        ],
    },
    Tutorial {
        short: "Export\nLoads",
        title: "Hand the loads to another tool",
        intro: "Export the loads in a neutral format and set up a connector for a downstream tool.",
        minutes: 4,
        steps: &[
            TutStep {
                title: "Make sure results exist",
                body: "Exports write the results of the last run.",
                button: "Run (F5)",
                actions: |_| vec![Action::Run],
                done: Some(fresh),
            },
            TutStep {
                title: "Review the connectors",
                body: "Each connector profile names a tool, the format written for it, the units and an exchange folder. AVIDES, ORION and ALDER are marked unverified: no public specification of their formats was available, so they write FlexLoads' documented formats until you confirm what each tool reads.",
                button: "Show connectors",
                actions: |_| vec![Action::Select(Node::Connectors)],
                done: Some(|a| a.node == Node::Connectors),
            },
            TutStep {
                title: "Export neutral JSON",
                body: "The neutral JSON file holds everything: cases, spanwise loads, envelope, stability and findings. It is the best starting point for a conversion script.",
                button: "Export JSON...",
                actions: |_| vec![Action::ExportJson],
                done: None,
            },
            TutStep {
                title: "Export a NASTRAN deck",
                body: "The deck contains a stick model of the wing and one subcase for each envelope-governing load case.",
                button: "Export NASTRAN...",
                actions: |_| vec![Action::ExportNastran],
                done: None,
            },
        ],
    },
    Tutorial {
        short: "Rotor\nRun",
        title: "Loads of a multirotor",
        intro: "Run the envelope of a quadcopter, read the blade loads, check resonance and change the layout.",
        minutes: 6,
        steps: &[
            TutStep {
                title: "Load the quadcopter",
                body: "Home > New > Quadcopter is a 3.4 kg vehicle with four fixed-pitch two-blade propellers on carbon tube arms. The ribbon and the Model Browser now show rotor items: the same workbench, a different solver.",
                button: "Load it",
                actions: |_| vec![Action::NewFromTemplate(5), Action::Show(CenterTab::View3D), Action::View(ViewPreset::Iso)],
                done: Some(|a| a.is_rotor() && a.project.rotor.rotors.len() == 4),
            },
            TutStep {
                title: "Look at the layout",
                body: "Rotor layout lists every rotor with its position and spin direction. The quick layouts only fill in positions: any number of rotors can be placed anywhere, and the thrust each one carries follows from the positions and the centre of gravity of the mass case.",
                button: "Show the layout",
                actions: |_| vec![Action::Select(Node::Layout), Action::View(ViewPreset::Top)],
                done: Some(|a| a.node == Node::Layout),
            },
            TutStep {
                title: "Run the envelope",
                body: "Press F5. For every mass case and altitude FlexLoads trims the rotor speed in hover, forward flight, manoeuvres and gusts, marches the elastic blade around the azimuth until its motion repeats, and recovers the bending along the blade.",
                button: "Run (F5)",
                actions: |_| vec![Action::Run],
                done: Some(fresh),
            },
            TutStep {
                title: "Read the findings",
                body: "Blade strength, vibratory strain, resonance, arm strength and hover performance are each summarised. A case marked rotor-limited asked for more thrust than the rotor has: it is solved at the highest thrust the rotor reaches, and the load factor it reached is shown.",
                button: "Show findings",
                actions: |_| vec![Action::ShowBottom(BottomTab::Findings), Action::WorstCase],
                done: Some(|a| a.bottom == BottomTab::Findings && a.results.is_some()),
            },
            TutStep {
                title: "Blade loads",
                body: "The Blade Loads page shows the bending envelope along the blade and, for the selected case, how the root moment varies around the azimuth. A steady moment sets the static margin; the swing between maximum and minimum sets the fatigue strain.",
                button: "Open Blade Loads",
                actions: |_| vec![Action::Show(CenterTab::BladeLoads)],
                done: Some(|a| a.center == CenterTab::BladeLoads),
            },
            TutStep {
                title: "Check resonance",
                body: "The fan plot draws the blade frequencies against rotor speed, with one ray per rotor harmonic. Where a curve crosses a ray, that harmonic drives the blade at resonance. A fixed-pitch rotor sweeps a wide speed range, so look for crossings near the hover speed.",
                button: "Open the fan plot",
                actions: |_| vec![Action::Show(CenterTab::FanPlot)],
                done: Some(|a| a.center == CenterTab::FanPlot),
            },
            TutStep {
                title: "Arms and hub loads",
                body: "The Airframe page lists the hub loads of every case and checks the arm tube for stress and for its bending frequency against the rotor's 1/rev and blade-passing ranges. The highlighted rotor is the one the selected case solves.",
                button: "Open Airframe",
                actions: |_| vec![Action::Show(CenterTab::Airframe), Action::Select(Node::Arms)],
                done: Some(|a| a.center == CenterTab::Airframe),
            },
        ],
    },
];

// ---------------------------------------------------------------------------------------------
// Markdown subset renderer
// ---------------------------------------------------------------------------------------------

fn inline(th: &Theme, text: &str, size: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let normal = TextFormat { font_id: FontId::proportional(size), color, ..Default::default() };
    let bold = TextFormat { font_id: theme::bold(size), color, ..Default::default() };
    let code = TextFormat { font_id: FontId::new(size - 1.0, FontFamily::Monospace), color, background: th.panel_alt, ..Default::default() };
    let (mut is_bold, mut is_code) = (false, false);
    let mut buf = String::new();
    let flush = |buf: &mut String, is_bold: bool, is_code: bool, job: &mut LayoutJob| {
        if !buf.is_empty() {
            job.append(buf, 0.0, if is_code { code.clone() } else if is_bold { bold.clone() } else { normal.clone() });
            buf.clear();
        }
    };
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`' {
            flush(&mut buf, is_bold, is_code, &mut job);
            is_code = !is_code;
        } else if !is_code && chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            flush(&mut buf, is_bold, is_code, &mut job);
            is_bold = !is_bold;
            i += 1;
        } else if !is_code && chars[i] == '[' {
            // [text](target): the page is compiled in, so only the text is shown.
            let close = (i + 1..chars.len()).find(|&k| chars[k] == ']');
            let end = close.filter(|&k| chars.get(k + 1) == Some(&'(')).and_then(|k| (k + 2..chars.len()).find(|&m| chars[m] == ')'));
            if let (Some(k), Some(m)) = (close, end) {
                flush(&mut buf, is_bold, is_code, &mut job);
                let text: String = chars[i + 1..k].iter().collect();
                job.append(&text, 0.0, TextFormat { color: th.accent, ..normal.clone() });
                i = m;
            } else {
                buf.push('[');
            }
        } else {
            buf.push(chars[i]);
        }
        i += 1;
    }
    flush(&mut buf, is_bold, is_code, &mut job);
    job
}

fn paragraph(ui: &mut Ui, th: &Theme, text: &str) {
    ui.add(egui::Label::new(inline(th, text, 14.0, th.text)).wrap());
}

fn list_item(ui: &mut Ui, th: &Theme, marker: &str, text: &str) {
    let width = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.add_space(10.0);
        ui.add_sized([20.0, 18.0], egui::Label::new(RichText::new(marker).color(th.accent).font(theme::bold(13.5))));
        ui.vertical(|ui| {
            ui.set_max_width(width - 44.0);
            paragraph(ui, th, text);
        });
    });
}

pub fn markdown(ui: &mut Ui, th: &Theme, src: &str, id: &str) {
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    let mut para = String::new();
    let mut tables = 0;
    let flush = |ui: &mut Ui, para: &mut String| {
        if !para.is_empty() {
            paragraph(ui, th, para);
            ui.add_space(4.0);
            para.clear();
        }
    };
    while i < lines.len() {
        let line = lines[i].trim_end();
        let t = line.trim_start();
        if t.starts_with("```") {
            flush(ui, &mut para);
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            egui::Frame::none().fill(th.panel_alt).stroke(Stroke::new(1.0_f32, th.border)).rounding(Rounding::same(4.0)).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(code.join("\n")).monospace().size(12.5));
            });
            ui.add_space(6.0);
        } else if t.starts_with('|') {
            flush(ui, &mut para);
            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                let cells: Vec<String> = lines[i].trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
                if !cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':')) {
                    rows.push(cells);
                }
                i += 1;
            }
            i -= 1;
            tables += 1;
            let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1);
            let width = ui.available_width();
            let first = (width * if cols > 2 { 0.26 } else { 0.32 }).min(300.0);
            egui::Grid::new((id, "tbl", tables)).striped(true).num_columns(cols).spacing([18.0, 7.0]).show(ui, |ui| {
                for (r, row) in rows.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        let w = if c == 0 { first } else { (width - first - 18.0 * cols as f32) / (cols as f32 - 1.0).max(1.0) };
                        ui.vertical(|ui| {
                            ui.set_max_width(w);
                            if r == 0 {
                                ui.add(egui::Label::new(RichText::new(cell).font(theme::bold(13.0)).color(th.accent)).wrap());
                            } else {
                                ui.add(egui::Label::new(inline(th, cell, 13.5, th.text)).wrap());
                            }
                        });
                    }
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
        } else if let Some(h) = t.strip_prefix("### ") {
            flush(ui, &mut para);
            ui.add_space(4.0);
            ui.label(RichText::new(h).font(theme::bold(14.5)));
        } else if let Some(h) = t.strip_prefix("## ") {
            flush(ui, &mut para);
            ui.add_space(12.0);
            ui.label(RichText::new(h).font(theme::bold(17.0)).color(th.accent));
            ui.add_space(2.0);
        } else if let Some(h) = t.strip_prefix("# ") {
            flush(ui, &mut para);
            ui.label(RichText::new(h).font(theme::bold(25.0)));
            ui.add_space(6.0);
        } else if let Some(q) = t.strip_prefix("> ") {
            flush(ui, &mut para);
            egui::Frame::none().fill(th.accent_soft).rounding(Rounding::same(4.0)).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                paragraph(ui, th, q);
            });
            ui.add_space(6.0);
        } else if let Some(b) = t.strip_prefix("- ") {
            flush(ui, &mut para);
            list_item(ui, th, "\u{2022}", b);
        } else if t.len() > 2 && t.as_bytes()[0].is_ascii_digit() && (t[1..].starts_with(". ") || t[2..].starts_with(". ")) {
            flush(ui, &mut para);
            let (num, rest) = t.split_once(". ").unwrap();
            list_item(ui, th, &format!("{}.", num), rest);
        } else if t.is_empty() {
            flush(ui, &mut para);
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(t);
        }
        i += 1;
    }
    flush(ui, &mut para);
}

// ---------------------------------------------------------------------------------------------
// Learn page and the floating tutorial coach
// ---------------------------------------------------------------------------------------------

fn nav_row(ui: &mut Ui, th: &Theme, glyph: &str, label: &str, sub: &str, selected: bool) -> bool {
    let h = if sub.is_empty() { 28.0 } else { 40.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, Rounding::same(4.0), th.accent_soft);
    } else if resp.hovered() {
        p.rect_filled(rect, Rounding::same(4.0), th.hover);
    }
    p.text(rect.left_center() + Vec2::new(16.0, 0.0), Align2::CENTER_CENTER, glyph, theme::icon_font(15.0), th.accent);
    if sub.is_empty() {
        p.text(rect.left_center() + Vec2::new(34.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(13.5), th.text);
    } else {
        p.text(rect.left_top() + Vec2::new(34.0, 5.0), Align2::LEFT_TOP, label, FontId::proportional(13.5), th.text);
        p.text(rect.left_top() + Vec2::new(34.0, 22.0), Align2::LEFT_TOP, sub, FontId::proportional(11.5), th.muted);
    }
    resp.clicked()
}

impl App {
    pub fn page_learn(&mut self, ui: &mut Ui) {
        let th = self.th;
        let avail = ui.available_size();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(250.0, avail.y), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                egui::ScrollArea::vertical().id_salt("learn_nav").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut group = "";
                    for (i, t) in TOPICS.iter().enumerate() {
                        if t.group != group {
                            if !group.is_empty() {
                                ui.add_space(12.0);
                            }
                            group = t.group;
                            ui.label(RichText::new(group).color(th.muted).size(11.5));
                        }
                        if nav_row(ui, &th, t.glyph, t.title, "", self.learn_topic == i) {
                            self.learn_topic = i;
                        }
                    }
                    ui.add_space(12.0);
                    ui.label(RichText::new("GUIDED TUTORIALS").color(th.muted).size(11.5));
                    for (i, t) in TUTORIALS.iter().enumerate() {
                        let active = self.tutorial.map(|x| x.0) == Some(i);
                        if nav_row(ui, &th, icon::LEARN, t.title, &format!("{} steps, about {} min", t.steps.len(), t.minutes), active) {
                            self.tutorial = Some((i, 0));
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("A tutorial opens as a floating coach panel that stays on top while you work. Each step can be done by hand or with its button.").color(th.muted).size(12.0));
                });
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("learn_body").auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(4.0);
                // A fixed text column: wrapping needs a definite width, and long lines read
                // badly beyond about 840 points.
                let column = (ui.available_width() - 36.0).clamp(240.0, 840.0);
                egui::Frame::none().inner_margin(egui::Margin { left: 14.0, right: 14.0, top: 0.0, bottom: 0.0 }).show(ui, |ui| {
                    // The page sits in a left-to-right row, so the column needs its own
                    // top-down layout.
                    ui.vertical(|ui| {
                        ui.set_width(column);
                        ui.set_max_width(column);
                        let topic = &TOPICS[self.learn_topic.min(TOPICS.len() - 1)];
                        markdown(ui, &th, topic.text, topic.title);
                        if self.learn_topic == VALIDATION_TOPIC {
                            self.validation_report(ui);
                        }
                        ui.add_space(30.0);
                    });
                });
            });
        });
    }

    fn validation_report(&mut self, ui: &mut Ui) {
        let th = self.th;
        ui.add_space(6.0);
        if ui.add(egui::Button::new(format!("{}   Run validation suite", icon::PLAY)).min_size(Vec2::new(200.0, 30.0))).clicked() {
            self.act(Action::RunValidation);
        }
        let Some(results) = &self.validation else { return };
        ui.add_space(8.0);
        let pass = results.iter().filter(|t| t.pass).count();
        let color = if pass == results.len() { th.ok } else { th.error };
        ui.label(RichText::new(format!("{} of {} checks passed", pass, results.len())).font(theme::bold(16.0)).color(color));
        ui.add_space(4.0);
        egui::Grid::new("validation_table").striped(true).num_columns(6).spacing([16.0, 6.0]).show(ui, |ui| {
            for h in ["", "Check", "Reference", "Computed", "Error", "Source"] {
                ui.label(RichText::new(h).font(theme::bold(12.5)).color(th.accent));
            }
            ui.end_row();
            for t in results {
                let (c, glyph) = if t.pass { (th.ok, icon::VALIDATE) } else { (th.error, icon::ERROR) };
                ui.label(RichText::new(glyph).font(theme::icon_font(13.0)).color(c));
                ui.label(&t.name);
                ui.label(RichText::new(flexloads_core::validation::sig(t.reference)).monospace());
                ui.label(RichText::new(flexloads_core::validation::sig(t.computed)).monospace());
                ui.label(RichText::new(format!("{:+.3} %", t.error_pct())).monospace().color(if t.pass { th.text } else { th.error }));
                ui.label(RichText::new(&t.source).color(th.muted).size(12.0));
                ui.end_row();
            }
        });
    }

    /// Floating coach panel of the active tutorial.
    pub fn tutorial_window(&mut self, ctx: &egui::Context) {
        let Some((ti, si)) = self.tutorial else { return };
        let th = self.th;
        let tut = &TUTORIALS[ti.min(TUTORIALS.len() - 1)];
        let si = si.min(tut.steps.len() - 1);
        let mut open = true;
        let mut goto: Option<usize> = None;
        let mut run: Vec<Action> = Vec::new();
        let screen = ctx.screen_rect();
        egui::Window::new(format!("Tutorial: {}", tut.title))
            .id(egui::Id::new("tutorial_coach"))
            .open(&mut open)
            .collapsible(true)
            .resizable(false)
            .default_pos([screen.max.x - 420.0, screen.max.y - 560.0])
            .show(ctx, |ui| {
                ui.set_width(372.0);
                ui.label(RichText::new(tut.intro).color(th.muted).size(12.5));
                ui.add_space(4.0);
                for (i, step) in tut.steps.iter().enumerate() {
                    let done = step.done.map(|f| f(self)).unwrap_or(false);
                    let current = i == si;
                    let frame = egui::Frame::none()
                        .fill(if current { th.accent_soft } else { th.panel })
                        .stroke(Stroke::new(1.0_f32, if current { th.accent } else { th.border }))
                        .rounding(Rounding::same(5.0))
                        .inner_margin(egui::Margin::same(8.0));
                    let resp = frame
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                                let fill = if done { th.ok } else if current { th.accent } else { th.border };
                                ui.painter().circle_filled(r.center(), 10.0, fill);
                                if done {
                                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon::VALIDATE, theme::icon_font(11.0), Color32::WHITE);
                                } else {
                                    ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{}", i + 1), theme::bold(12.0), if current { Color32::WHITE } else { th.text });
                                }
                                ui.label(RichText::new(step.title).font(theme::bold(13.5)));
                            });
                            if current {
                                ui.add(egui::Label::new(RichText::new(step.body).size(13.0)).wrap());
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if ui.add(egui::Button::new(RichText::new(format!("{}  {}", icon::PLAY, step.button)).color(Color32::WHITE)).fill(th.accent)).on_hover_text("Do this step for me").clicked() {
                                        run = (step.actions)(self);
                                    }
                                    if i + 1 < tut.steps.len() {
                                        if ui.button("Next step").clicked() {
                                            goto = Some(i + 1);
                                        }
                                    } else if ui.button("Finish").clicked() {
                                        goto = Some(usize::MAX);
                                    }
                                    if i > 0 && ui.button("Back").clicked() {
                                        goto = Some(i - 1);
                                    }
                                });
                            }
                        })
                        .response;
                    if !current && resp.interact(Sense::click()).clicked() {
                        goto = Some(i);
                    }
                    ui.add_space(3.0);
                }
            });
        self.actions.extend(run);
        match goto {
            Some(usize::MAX) => {
                self.tutorial = None;
                self.log(Severity::Ok, format!("Tutorial '{}' finished.", tut.title));
            }
            Some(i) => self.tutorial = Some((ti, i)),
            None => {}
        }
        if !open {
            self.tutorial = None;
        }
    }
}
