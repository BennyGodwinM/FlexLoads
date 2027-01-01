//! Central document area: tab strip plus the result pages (V-n, spanwise loads, loads envelope,
//! aeroelastic stability, margins, mission).

use crate::app::{Action, App, CenterTab};
use crate::panels::tab_strip as strip;
use crate::theme::{self, icon, Theme};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Rounding, Stroke, Ui, Vec2};
use egui_plot::{Corner, HLine, Legend, Line, LineStyle, MarkerShape, Plot, PlotPoint, PlotPoints, PlotUi, Points, Text, VLine};
use flexloads_core::envelope::{convex_hull, AnalysisResults};
use flexloads_core::export::critical_case_ids;
use flexloads_core::solver::{CaseResult, CaseType};
use std::sync::Arc;

mod rotor_views;

/// Categorical series colours (readable on both themes, distinguishable with colour-vision deficiency).
pub const SERIES: [Color32; 8] = [
    Color32::from_rgb(0x2f, 0x7e, 0xd8),
    Color32::from_rgb(0xf2, 0x8e, 0x2b),
    Color32::from_rgb(0x2c, 0xa0, 0x6c),
    Color32::from_rgb(0xe1, 0x57, 0x59),
    Color32::from_rgb(0x94, 0x67, 0xbd),
    Color32::from_rgb(0x17, 0xa2, 0xb8),
    Color32::from_rgb(0xb0, 0x7a, 0xa1),
    Color32::from_rgb(0x8c, 0x8c, 0x8c),
];

fn pts(x: impl IntoIterator<Item = f64>, y: impl IntoIterator<Item = f64>) -> PlotPoints {
    PlotPoints::from(x.into_iter().zip(y).filter(|(a, b)| a.is_finite() && b.is_finite()).map(|(a, b)| [a, b]).collect::<Vec<_>>())
}

fn plot<'a>(id: &str, x: &str, y: &str, size: Vec2) -> Plot<'a> {
    Plot::new(id.to_owned())
        .width(size.x)
        .height(size.y)
        .x_axis_label(x.to_owned())
        .y_axis_label(y.to_owned())
        .legend(Legend::default().position(Corner::RightTop).background_alpha(0.6).text_style(egui::TextStyle::Small))
        .allow_scroll(false)
        .y_axis_min_width(46.0)
}

/// The rectangle a page may fill, captured before anything is drawn. egui widens a container
/// once a child overflows it, so pages measure against this instead of asking again later.
struct Page {
    top: f32,
    size: Vec2,
}

impl Page {
    fn new(ui: &Ui) -> Page {
        Page { top: ui.cursor().min.y, size: ui.available_size() }
    }
    /// Space left below what has been drawn so far.
    fn rest(&self, ui: &Ui) -> Vec2 {
        Vec2::new(self.size.x, (self.size.y - (ui.cursor().min.y - self.top)).max(120.0))
    }
}

/// Lays out `cols` x `rows` equally sized cells inside `area`.
fn cells(ui: &mut Ui, th: &Theme, cols: usize, titles: &[&str], area: Vec2, mut add: impl FnMut(&mut Ui, usize, Vec2)) {
    let rows = titles.len().div_ceil(cols);
    let gap = 10.0;
    let w = ((area.x - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);
    let h = ((area.y - gap * rows as f32) / rows as f32).max(140.0);
    for r in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for c in 0..cols {
                let i = r * cols + c;
                if i >= titles.len() {
                    break;
                }
                ui.allocate_ui_with_layout(Vec2::new(w, h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.set_min_size(Vec2::new(w, h));
                    ui.label(RichText::new(titles[i]).font(theme::bold(12.5)).color(th.text));
                    add(ui, i, Vec2::new(w, h - 24.0));
                });
            }
        });
        ui.add_space(gap - 4.0);
    }
}

/// Status chip: coloured dot, caption, value. Sized up front so a wrapping row can place it.
fn chip(ui: &mut Ui, th: &Theme, color: Color32, label: &str, value: String) {
    let a = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(12.0), th.muted);
    let b = ui.painter().layout_no_wrap(value, theme::bold(12.5), th.text);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(a.size().x + b.size().x + 40.0, 26.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect(rect, Rounding::same(4.0), th.panel_alt, Stroke::new(1.0_f32, th.border));
    p.circle_filled(rect.left_center() + Vec2::new(12.0, 0.0), 4.0, color);
    let x = rect.min.x + 22.0;
    p.galley(egui::pos2(x, rect.center().y - 0.5 * a.size().y), a.clone(), th.muted);
    p.galley(egui::pos2(x + a.size().x + 8.0, rect.center().y - 0.5 * b.size().y), b, th.text);
}

fn type_name(t: CaseType) -> &'static str {
    match t {
        CaseType::Maneuver => "Maneuver",
        CaseType::Gust => "Gust",
        CaseType::Roll => "Roll",
        CaseType::Level => "Level flight",
        CaseType::Mission => "Mission",
        CaseType::Custom => "User case",
        CaseType::DynamicGust => "Dynamic gust",
    }
}

fn case_color(t: CaseType) -> Color32 {
    match t {
        CaseType::Maneuver => SERIES[0],
        CaseType::Gust => SERIES[1],
        CaseType::Roll => SERIES[2],
        CaseType::Level => SERIES[7],
        CaseType::Mission => SERIES[4],
        CaseType::Custom => SERIES[5],
        CaseType::DynamicGust => SERIES[3],
    }
}

/// Nearest of `points` (x, y, id) to a click inside a plot, within 16 px.
fn pick(pu: &PlotUi, points: &[(f64, f64, usize)]) -> Option<usize> {
    if !pu.response().clicked() {
        return None;
    }
    let pos = pu.response().interact_pointer_pos()?;
    let mut best = (16.0f32, None);
    for &(x, y, id) in points {
        let d = pu.screen_from_plot(PlotPoint::new(x, y)).distance(pos);
        if d < best.0 {
            best = (d, Some(id));
        }
    }
    best.1
}

impl App {
    pub fn center_panel(&mut self, ctx: &egui::Context) {
        let th = self.th;
        // When the selection changes, the V-n and stability pages follow it to the diagram
        // that contains the case.
        if self.current_case != self.followed_case {
            self.followed_case = self.current_case;
            if let (Some(res), Some(id)) = (self.results.clone(), self.current_case) {
                if let Some(c) = res.case(id) {
                    if let Some(i) = res.vn.iter().position(|v| v.mass_name == c.case.mass_name && (v.altitude - c.case.altitude).abs() < 1.0) {
                        self.vn_index = i;
                    }
                    let near = res.stability.iter().enumerate().filter(|(_, s)| s.mass_name == c.case.mass_name).min_by(|a, b| (a.1.altitude - c.case.altitude).abs().partial_cmp(&(b.1.altitude - c.case.altitude).abs()).unwrap());
                    if let Some((i, _)) = near {
                        self.stab_index = i;
                    }
                }
            }
        }
        let frame = egui::Frame::none().fill(th.window).inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 4.0, bottom: 4.0 });
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let rotor = self.is_rotor();
            let rotor_page = matches!(self.center, CenterTab::RotorPerf | CenterTab::BladeLoads | CenterTab::FanPlot | CenterTab::Airframe);
            let shared_page = matches!(self.center, CenterTab::View3D | CenterTab::Learn);
            if !shared_page && rotor != rotor_page {
                self.center = CenterTab::View3D;
            }
            let rotor_tabs = [
                (CenterTab::View3D, icon::VIEW3D, "3D View".to_string()),
                (CenterTab::RotorPerf, icon::CHART, "Rotor Performance".to_string()),
                (CenterTab::BladeLoads, icon::LAYERS, "Blade Loads".to_string()),
                (CenterTab::FanPlot, icon::FLUTTER, "Fan Plot".to_string()),
                (CenterTab::Airframe, icon::STRUCTURE, "Airframe".to_string()),
                (CenterTab::Learn, icon::LEARN, "Learn".to_string()),
            ];
            let tabs = [
                (CenterTab::View3D, icon::VIEW3D, "3D View".to_string()),
                (CenterTab::Vn, icon::CHART, "V-n Diagram".to_string()),
                (CenterTab::Spanwise, icon::LAYERS, "Spanwise Loads".to_string()),
                (CenterTab::Envelope, icon::ENVELOPE, "Loads Envelope".to_string()),
                (CenterTab::Stability, icon::FLUTTER, "Stability".to_string()),
                (CenterTab::Gust, icon::DIAGNOSTIC, "Gust Response".to_string()),
                (CenterTab::Margins, icon::MARGIN, "Margins".to_string()),
                (CenterTab::Mission, icon::MISSION, "Mission".to_string()),
                (CenterTab::Learn, icon::LEARN, "Learn".to_string()),
            ];
            ui.spacing_mut().item_spacing.y = 0.0;
            if rotor {
                strip(ui, &th, &mut self.center, &rotor_tabs);
            } else {
                strip(ui, &th, &mut self.center, &tabs);
            }
            let margin = if self.center == CenterTab::View3D { 0.0 } else { 10.0 };
            egui::Frame::none().fill(th.panel).stroke(Stroke::new(1.0_f32, th.border)).inner_margin(egui::Margin::same(margin)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.set_min_size(ui.available_size());
                match self.center {
                    CenterTab::View3D => self.view3d(ui),
                    CenterTab::Vn => self.page_vn(ui),
                    CenterTab::Spanwise => self.page_spanwise(ui),
                    CenterTab::Envelope => self.page_envelope(ui),
                    CenterTab::Stability => self.page_stability(ui),
                    CenterTab::Gust => self.page_gust(ui),
                    CenterTab::Margins => self.page_margins(ui),
                    CenterTab::Mission => self.page_mission(ui),
                    CenterTab::Learn => self.page_learn(ui),
                    CenterTab::RotorPerf => self.page_rotor_perf(ui),
                    CenterTab::BladeLoads => self.page_blade_loads(ui),
                    CenterTab::FanPlot => self.page_fan_plot(ui),
                    CenterTab::Airframe => self.page_airframe(ui),
                }
            });
        });
    }

    /// Results, or a placeholder inviting the user to run the analysis.
    fn results_or_hint(&mut self, ui: &mut Ui) -> Option<Arc<AnalysisResults>> {
        if let Some(r) = &self.results {
            if self.stale {
                let th = self.th;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::WARNING).font(theme::icon_font(14.0)).color(th.warn));
                    ui.label(RichText::new("The model changed after this run. These results describe the previous model - press F5 to update.").color(th.warn));
                });
            }
            return Some(r.clone());
        }
        let th = self.th;
        let running = self.job.is_some();
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            ui.label(RichText::new(icon::CHART).font(theme::icon_font(46.0)).color(th.muted.gamma_multiply(0.6)));
            ui.add_space(8.0);
            ui.label(RichText::new(if running { "Analysis running..." } else { "No results yet" }).font(theme::bold(17.0)));
            ui.label(RichText::new("This page shows results of the flight-envelope analysis.").color(th.muted));
            ui.add_space(10.0);
            if !running && ui.add(egui::Button::new(RichText::new(format!("{}   Run Envelope  (F5)", icon::PLAY)).size(14.0)).min_size(Vec2::new(190.0, 32.0))).clicked() {
                self.act(Action::Run);
            }
        });
        None
    }

    fn case_header(&mut self, ui: &mut Ui, res: &AnalysisResults) -> Option<usize> {
        let th = self.th;
        let id = self.current_case.filter(|&id| res.case(id).is_some());
        ui.horizontal(|ui| {
            if theme::tool_button(ui, &th, icon::PREV, "Previous envelope-governing case", false).clicked() {
                self.act(Action::StepCritical(-1));
            }
            if theme::tool_button(ui, &th, icon::NEXT, "Next envelope-governing case (F6)", false).clicked() {
                self.act(Action::StepCritical(1));
            }
            if theme::tool_button(ui, &th, icon::TARGET, "Case with the lowest margin of safety", false).clicked() {
                self.act(Action::WorstCase);
            }
            match id.and_then(|id| res.case(id)) {
                Some(c) => {
                    ui.label(RichText::new(format!("LC{}  {}", c.case.id, c.case.label)).font(theme::bold(14.0)));
                    let detail = format!("{}   |   {:.0} m   {:.1} m/s EAS   Mach {:.3}   nz {:+.2} g", c.case.mass_name, c.case.altitude, c.case.veas, c.mach, c.case.nz);
                    ui.add(egui::Label::new(RichText::new(detail).color(th.muted)).truncate());
                }
                None => {
                    ui.add(egui::Label::new(RichText::new("No load case selected - pick one in the Load Cases table below.").color(th.muted)).truncate());
                }
            }
        });
        id
    }

    // -----------------------------------------------------------------------------------------
    fn page_vn(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let th = self.th;
        if res.vn.is_empty() {
            ui.label("No V-n data: enable at least one mass case.");
            return;
        }
        self.vn_index = self.vn_index.min(res.vn.len() - 1);
        let label = |i: usize| format!("{}  -  {:.0} m", res.vn[i].mass_name, res.vn[i].altitude);
        ui.horizontal(|ui| {
            ui.label("Mass case and altitude");
            egui::ComboBox::from_id_salt("vn_pick").width(280.0).selected_text(label(self.vn_index)).show_ui(ui, |ui| {
                for i in 0..res.vn.len() {
                    ui.selectable_value(&mut self.vn_index, i, label(i));
                }
            });
            ui.add(egui::Label::new(RichText::new("Solid: maneuver envelope.  Dashed: gust lines.  Markers: solved cases - click one to select it.").color(th.muted).size(12.0)).truncate());
        });
        let v = &res.vn[self.vn_index];
        let cases: Vec<&CaseResult> = res.cases.iter().filter(|c| c.case.case_type != CaseType::Mission && c.case.mass_name == v.mass_name && (c.case.altitude - v.altitude).abs() < 1.0).collect();
        let current = self.current_case;
        let avail = page.rest(ui);
        let side = 250.0;
        let mut picked = None;
        ui.horizontal_top(|ui| {
            let size = Vec2::new(avail.x - side - 14.0, avail.y - 4.0);
            let out = plot("vn_plot", "Equivalent airspeed [m/s]", "Load factor nz [g]", size).include_y(0.0).show(ui, |pu| {
                let mut mv = v.man_v.clone();
                let mut mn = v.man_n.clone();
                mv.push(v.man_v[0]);
                mn.push(v.man_n[0]);
                pu.line(Line::new(pts(mv, mn)).color(SERIES[0]).width(2.2_f32).name("Maneuver envelope"));
                pu.line(Line::new(pts(v.gust_v.clone(), v.gust_pos_n.clone())).color(SERIES[1]).width(1.6_f32).style(LineStyle::dashed_loose()).name("Gust lines"));
                pu.line(Line::new(pts(v.gust_v.clone(), v.gust_neg_n.clone())).color(SERIES[1]).width(1.6_f32).style(LineStyle::dashed_loose()));
                pu.hline(HLine::new(1.0).color(th.muted.gamma_multiply(0.5)).width(1.0_f32));
                for (name, speed) in [("VS1", v.vs1), ("VA", v.va), ("VB", v.vb), ("VC", v.vc), ("VD", v.vd)] {
                    pu.vline(VLine::new(speed).color(th.muted.gamma_multiply(0.45)).width(1.0_f32).style(LineStyle::dotted_dense()));
                    pu.text(Text::new(PlotPoint::new(speed, v.n_min - 0.35), RichText::new(name).size(12.0)).color(th.muted));
                }
                let mut hit = Vec::new();
                for (t, name, shape) in [
                    (CaseType::Maneuver, "Maneuver cases", MarkerShape::Circle),
                    (CaseType::Gust, "Gust cases", MarkerShape::Diamond),
                    (CaseType::Roll, "Roll cases", MarkerShape::Square),
                    (CaseType::Level, "Level flight", MarkerShape::Up),
                    (CaseType::Custom, "User cases", MarkerShape::Cross),
                    (CaseType::DynamicGust, "Dynamic gust cases", MarkerShape::Asterisk),
                ] {
                    let flyable: Vec<[f64; 2]> = cases.iter().filter(|c| c.case.case_type == t && !c.stall_limited).map(|c| [c.case.veas, c.case.nz]).collect();
                    let stalled: Vec<[f64; 2]> = cases.iter().filter(|c| c.case.case_type == t && c.stall_limited).map(|c| [c.case.veas, c.case.nz]).collect();
                    if !flyable.is_empty() {
                        pu.points(Points::new(PlotPoints::from(flyable)).color(case_color(t)).radius(5.0_f32).shape(shape).name(name));
                    }
                    if !stalled.is_empty() {
                        pu.points(Points::new(PlotPoints::from(stalled)).color(case_color(t)).radius(5.0_f32).shape(shape).filled(false).name("Stall-limited"));
                    }
                }
                for c in &cases {
                    hit.push((c.case.veas, c.case.nz, c.case.id));
                    if current == Some(c.case.id) {
                        pu.points(Points::new(PlotPoints::from(vec![[c.case.veas, c.case.nz]])).color(th.error).radius(9.0_f32).shape(MarkerShape::Circle).filled(false).name("Selected case"));
                    }
                }
                pick(pu, &hit)
            });
            picked = out.inner;
            ui.vertical(|ui| {
                ui.set_width(side);
                theme::section(ui, &th, "Design speeds [m/s EAS]");
                egui::Grid::new("vn_info").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                    let mut row = |a: &str, b: String| {
                        ui.label(RichText::new(a).color(th.muted));
                        ui.label(b);
                        ui.end_row();
                    };
                    row("VS1  stall, 1 g", format!("{:.1}", v.vs1));
                    row("VA  maneuver", format!("{:.1}", v.va));
                    row("VB  rough air", format!("{:.1}", v.vb));
                    row("VC  cruise", format!("{:.1}", v.vc));
                    row("VD  dive", format!("{:.1}", v.vd));
                });
                theme::section(ui, &th, "Limit load factors [g]");
                egui::Grid::new("vn_info2").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                    let mut row = |a: &str, b: String| {
                        ui.label(RichText::new(a).color(th.muted));
                        ui.label(b);
                        ui.end_row();
                    };
                    row("Maneuver", format!("{:+.2} / {:+.2}", v.n_max, v.n_min));
                    row("Negative at VD", format!("{:+.2}", v.n_min_vd));
                    row("Gust at VB", format!("1 +/- {:.2}", v.dn_vb));
                    row("Gust at VC", format!("1 +/- {:.2}", v.dn_vc));
                    row("Gust at VD", format!("1 +/- {:.2}", v.dn_vd));
                    row("Gross mass", format!("{:.0} kg", v.gross_mass));
                });
                ui.add_space(8.0);
                ui.label(RichText::new("Gust increments use the flexible lift-curve slope, so wing flexibility changes the gust envelope. Hollow markers cannot be reached in steady flight (section stall) and are excluded from the loads envelope.").color(th.muted).size(12.0));
            });
        });
        if let Some(id) = picked {
            self.current_case = Some(id);
        }
    }

    // -----------------------------------------------------------------------------------------
    fn page_spanwise(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let th = self.th;
        let Some(id) = self.case_header(ui, &res) else { return };
        let c = res.case(id).unwrap();
        let mesh = res.mesh();
        let env = &res.envelope;
        let yn: Vec<f64> = mesh.y_node.clone();
        let ym: Vec<f64> = mesh.y_mid.clone();
        let station_y = yn.get(self.station).copied();
        let cl_max = res.project().wing.cl_max_section;
        let titles = ["Lift per unit span [kN/m]", "Shear force [kN]", "Bending moment [kN m]", "Section lift coefficient", "Torque about the elastic axis [kN m]", "Deflection [m] and elastic twist [deg]"];
        let band = th.muted.gamma_multiply(0.55);
        let area = page.rest(ui);
        cells(ui, &th, 3, &titles, area, |ui, i, size| {
            let k = |v: &[f64]| v.iter().map(|x| x / 1000.0).collect::<Vec<_>>();
            plot(&format!("span{}", i), "Spanwise station y [m]", "", size).link_axis("span_x", true, false).link_cursor("span_x", true, false).include_y(0.0).show(ui, |pu| {
                let envelope = |pu: &mut PlotUi, hi: &[f64], lo: &[f64]| {
                    pu.line(Line::new(pts(yn.clone(), k(hi))).color(band).style(LineStyle::dashed_dense()).name("Envelope max / min"));
                    pu.line(Line::new(pts(yn.clone(), k(lo))).color(band).style(LineStyle::dashed_dense()));
                };
                match i {
                    0 => pu.line(Line::new(pts(ym.clone(), c.lift.iter().map(|l| l / mesh.dy / 1000.0))).color(SERIES[0]).width(2.0_f32).name("Lift")),
                    1 => {
                        envelope(pu, &env.max_shear, &env.min_shear);
                        pu.line(Line::new(pts(yn.clone(), k(&c.shear))).color(SERIES[0]).width(2.0_f32).name("Shear"));
                    }
                    2 => {
                        envelope(pu, &env.max_bending, &env.min_bending);
                        pu.line(Line::new(pts(yn.clone(), k(&c.bending))).color(SERIES[3]).width(2.0_f32).name("Bending"));
                    }
                    3 => {
                        pu.line(Line::new(pts(ym.clone(), c.cl_section.clone())).color(SERIES[2]).width(2.0_f32).name("Section CL"));
                        let sign = if c.max_section_cl < 0.0 { -1.0 } else { 1.0 };
                        pu.hline(HLine::new(sign * cl_max).color(th.error).style(LineStyle::dashed_loose()).name("Section CL max"));
                    }
                    4 => {
                        envelope(pu, &env.max_torque, &env.min_torque);
                        pu.line(Line::new(pts(yn.clone(), k(&c.torque))).color(SERIES[4]).width(2.0_f32).name("Torque"));
                    }
                    _ => {
                        pu.line(Line::new(pts(yn.clone(), c.deflection.clone())).color(SERIES[0]).width(2.0_f32).name("Deflection [m]"));
                        pu.line(Line::new(pts(yn.clone(), c.node_twist.iter().map(|t| t.to_degrees()))).color(SERIES[1]).width(2.0_f32).name("Twist [deg]"));
                    }
                }
                if let Some(y) = station_y {
                    pu.vline(VLine::new(y).color(th.error.gamma_multiply(0.6)).width(1.0_f32));
                }
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    fn page_envelope(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let th = self.th;
        let mesh = res.mesh();
        let env = &res.envelope;
        let n = mesh.n;
        self.station = self.station.min(n);
        let yn = mesh.y_node.clone();
        let current = self.current_case.and_then(|id| res.case(id));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Limit-load envelope over all flyable cases").font(theme::bold(14.0)));
            ui.add(egui::Label::new(RichText::new(format!("{} cases, {} of them govern at least one station", res.cases.len(), critical_case_ids(&res).len())).color(th.muted)).truncate());
        });
        let avail = page.rest(ui);
        let left_w = (avail.x * 0.56).max(300.0);
        let mut picked = None;
        let mut station = self.station;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(left_w, avail.y), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                let titles = ["Shear force [kN]", "Bending moment [kN m]", "Torque [kN m]"];
                cells(ui, &th, 1, &titles, Vec2::new(left_w, avail.y), |ui, i, size| {
                    let (hi, lo, hi_case, lo_case, cur, color) = match i {
                        0 => (&env.max_shear, &env.min_shear, &env.max_shear_case, &env.min_shear_case, current.map(|c| &c.shear), SERIES[0]),
                        1 => (&env.max_bending, &env.min_bending, &env.max_bending_case, &env.min_bending_case, current.map(|c| &c.bending), SERIES[3]),
                        _ => (&env.max_torque, &env.min_torque, &env.max_torque_case, &env.min_torque_case, current.map(|c| &c.torque), SERIES[4]),
                    };
                    let k = |v: &[f64]| v.iter().map(|x| x / 1000.0).collect::<Vec<_>>();
                    let yn2 = yn.clone();
                    let res2 = res.clone();
                    let (hc, lc) = (hi_case.clone(), lo_case.clone());
                    let out = plot(&format!("env{}", i), if i == 2 { "Spanwise station y [m]" } else { "" }, "", size)
                        .link_axis("env_x", true, false)
                        .include_y(0.0)
                        .label_formatter(move |name, p| {
                            let kk = yn2.iter().enumerate().min_by(|a, b| (a.1 - p.x).abs().partial_cmp(&(b.1 - p.x).abs()).unwrap()).map(|x| x.0).unwrap_or(0);
                            let who = |id: usize| res2.case(id).map(|c| format!("LC{} {} ({})", c.case.id, c.case.label, c.case.mass_name)).unwrap_or_default();
                            format!("{}\ny = {:.2} m, value {:.1}\nmax: {}\nmin: {}", name, p.x, p.y, who(hc[kk]), who(lc[kk]))
                        })
                        .show(ui, |pu| {
                            pu.line(Line::new(pts(yn.clone(), k(hi))).color(color).width(2.2_f32).name("Maximum"));
                            pu.line(Line::new(pts(yn.clone(), k(lo))).color(color).width(2.2_f32).style(LineStyle::dashed_dense()).name("Minimum"));
                            if let Some(v) = cur {
                                pu.line(Line::new(pts(yn.clone(), k(v))).color(th.muted).width(1.4_f32).name("Selected case"));
                            }
                            pu.vline(VLine::new(yn[station]).color(th.error.gamma_multiply(0.6)).width(1.0_f32));
                            if pu.response().clicked() {
                                pu.pointer_coordinate().map(|p| yn.iter().enumerate().min_by(|a, b| (a.1 - p.x).abs().partial_cmp(&(b.1 - p.x).abs()).unwrap()).map(|x| x.0).unwrap_or(0))
                            } else {
                                None
                            }
                        });
                    if let Some(kk) = out.inner {
                        station = kk;
                    }
                });
            });
            let right_w = avail.x - left_w - 16.0;
            ui.allocate_ui_with_layout(Vec2::new(right_w, avail.y), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_max_width(right_w);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Bending - torque interaction").font(theme::bold(12.5)));
                    ui.add(egui::Slider::new(&mut station, 0..=n).text("station"));
                });
                ui.add(egui::Label::new(RichText::new(format!("y = {:.2} m ({:.0} % semi-span). Each point is one load case; the hull is what the section must sustain. Click a point to select its case.", yn[station], 100.0 * station as f64 / n as f64)).color(th.muted).size(12.0)).wrap());
                let flyable: Vec<&CaseResult> = res.cases.iter().filter(|c| !c.stall_limited).collect();
                let tx: Vec<f64> = flyable.iter().map(|c| c.torque[station] / 1000.0).collect();
                let by: Vec<f64> = flyable.iter().map(|c| c.bending[station] / 1000.0).collect();
                let hull = convex_hull(&tx, &by);
                let size = Vec2::new(right_w, (page.rest(ui).y - 6.0).max(160.0));
                let out = plot("potato", "Torque [kN m]", "Bending moment [kN m]", size).show(ui, |pu| {
                    for t in [CaseType::Maneuver, CaseType::Gust, CaseType::Roll, CaseType::Level, CaseType::Mission, CaseType::Custom, CaseType::DynamicGust] {
                        let p: Vec<[f64; 2]> = flyable.iter().enumerate().filter(|(_, c)| c.case.case_type == t).map(|(i, _)| [tx[i], by[i]]).collect();
                        if !p.is_empty() {
                            pu.points(Points::new(PlotPoints::from(p)).color(case_color(t).gamma_multiply(0.75)).radius(2.6_f32).name(type_name(t)));
                        }
                    }
                    if hull.len() > 1 {
                        let mut h: Vec<[f64; 2]> = hull.iter().map(|&i| [tx[i], by[i]]).collect();
                        h.push(h[0]);
                        pu.line(Line::new(PlotPoints::from(h)).color(th.text).width(1.8_f32).name("Envelope hull"));
                        for &i in &hull {
                            pu.text(Text::new(PlotPoint::new(tx[i], by[i]), RichText::new(format!("LC{}", flyable[i].case.id)).size(11.0)).color(th.muted).anchor(Align2::LEFT_BOTTOM));
                        }
                    }
                    if let Some(c) = current {
                        pu.points(Points::new(PlotPoints::from(vec![[c.torque[station] / 1000.0, c.bending[station] / 1000.0]])).color(th.error).radius(8.0_f32).filled(false).name("Selected case"));
                    }
                    let hit: Vec<(f64, f64, usize)> = flyable.iter().enumerate().map(|(i, c)| (tx[i], by[i], c.case.id)).collect();
                    pick(pu, &hit)
                });
                picked = out.inner;
            });
        });
        self.station = station;
        if let Some(id) = picked {
            self.current_case = Some(id);
        }
    }

    // -----------------------------------------------------------------------------------------
    fn page_stability(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let th = self.th;
        if res.stability.is_empty() {
            ui.label("No stability sweeps were run.");
            return;
        }
        self.stab_index = self.stab_index.min(res.stability.len() - 1);
        let label = |i: usize| format!("{}  -  {:.0} m", res.stability[i].mass_name, res.stability[i].altitude);
        let margin = res.project().criteria.aeroelastic_margin;
        ui.horizontal_wrapped(|ui| {
            ui.label("Mass case and altitude");
            egui::ComboBox::from_id_salt("stab_pick").width(280.0).selected_text(label(self.stab_index)).show_ui(ui, |ui| {
                for i in 0..res.stability.len() {
                    ui.selectable_value(&mut self.stab_index, i, label(i));
                }
            });
            let s = &res.stability[self.stab_index];
            let limit = margin * s.vd_eas;
            let status = |v: f64| if v.is_nan() { th.ok } else if v < limit { th.error } else if v < 1.15 * limit { th.warn } else { th.ok };
            let speed = |v: f64| if v.is_nan() { "none in sweep".to_string() } else { format!("{:.0} m/s EAS  ({:.2} VD)", v, v / s.vd_eas) };
            chip(ui, &th, status(s.flutter_eas), "Flutter", if s.flutter_eas.is_nan() { speed(s.flutter_eas) } else { format!("{}, {:.2} Hz, mode {}", speed(s.flutter_eas), s.flutter_freq_hz, s.flutter_mode + 1) });
            chip(ui, &th, status(s.divergence_eas), "Divergence", speed(s.divergence_eas));
            chip(ui, &th, status(s.reversal_eas), "Aileron reversal", speed(s.reversal_eas));
            chip(ui, &th, th.info, "Required", format!("{:.2} VD = {:.0} m/s", margin, limit));
        });
        let s = &res.stability[self.stab_index];
        let limit = margin * s.vd_eas;
        let same_mass: Vec<&flexloads_core::stability::StabilityPoint> = res.stability.iter().filter(|x| x.mass_name == s.mass_name).collect();
        let titles = ["V-g: modal damping (positive = unstable)", "V-f: modal frequency [Hz]", "Aileron effectiveness (flexible / rigid rolling moment)", "Aeroelastic boundaries over altitude"];
        let area = page.rest(ui);
        cells(ui, &th, 2, &titles, area, |ui, i, size| {
            let speed_marks = |pu: &mut PlotUi| {
                pu.vline(VLine::new(s.vd_eas).color(th.muted).style(LineStyle::dashed_loose()).name("VD"));
                pu.vline(VLine::new(limit).color(th.warn).style(LineStyle::dashed_loose()).name(format!("{:.2} VD", margin)));
                if !s.flutter_eas.is_nan() {
                    pu.vline(VLine::new(s.flutter_eas).color(th.error).width(1.6_f32).name("Flutter"));
                }
            };
            match i {
                0 => {
                    plot("vg", "Equivalent airspeed [m/s]", "Damping g", size).link_axis("stab_x", true, false).include_y(-0.4).include_y(0.2).show(ui, |pu| {
                        for (m, g) in s.curve.damping.iter().enumerate() {
                            let clipped: Vec<f64> = g.iter().map(|v| v.clamp(-1.5, 1.0)).collect();
                            pu.line(Line::new(pts(s.curve.veas.clone(), clipped)).color(SERIES[m % 8]).width(1.8_f32).name(format!("Mode {}  ({:.2} Hz)", m + 1, s.mode_freq_hz.get(m).copied().unwrap_or(f64::NAN))));
                        }
                        pu.hline(HLine::new(0.0).color(th.error.gamma_multiply(0.7)).width(1.2_f32));
                        speed_marks(pu);
                    });
                }
                1 => {
                    plot("vf", "Equivalent airspeed [m/s]", "Frequency [Hz]", size).link_axis("stab_x", true, false).include_y(0.0).show(ui, |pu| {
                        for (m, f) in s.curve.freq_hz.iter().enumerate() {
                            pu.line(Line::new(pts(s.curve.veas.clone(), f.clone())).color(SERIES[m % 8]).width(1.8_f32).name(format!("Mode {}", m + 1)));
                        }
                        speed_marks(pu);
                    });
                }
                2 => {
                    plot("ail", "Equivalent airspeed [m/s]", "Effectiveness", size).include_y(0.0).include_y(1.0).show(ui, |pu| {
                        if s.eff_v.is_empty() {
                            pu.text(Text::new(PlotPoint::new(0.5, 0.5), "No aileron defined").color(th.muted));
                        } else {
                            pu.line(Line::new(pts(s.eff_v.clone(), s.eff_value.clone())).color(SERIES[2]).width(2.0_f32).name("Effectiveness"));
                            pu.hline(HLine::new(0.0).color(th.error.gamma_multiply(0.7)).name("Reversal"));
                            pu.vline(VLine::new(s.vd_eas).color(th.muted).style(LineStyle::dashed_loose()).name("VD"));
                        }
                    });
                }
                _ => {
                    plot("bounds", "Equivalent airspeed [m/s]", "Altitude [m]", size).include_x(0.0).show(ui, |pu| {
                        let alt: Vec<f64> = same_mass.iter().map(|x| x.altitude).collect();
                        let series = |f: &dyn Fn(&flexloads_core::stability::StabilityPoint) -> f64| pts(same_mass.iter().map(|x| f(x)), alt.clone());
                        pu.line(Line::new(series(&|x| x.vd_eas)).color(th.muted).width(1.6_f32).name("VD"));
                        pu.line(Line::new(series(&|x| margin * x.vd_eas)).color(th.warn).width(1.6_f32).style(LineStyle::dashed_loose()).name(format!("{:.2} VD (required)", margin)));
                        for (name, color, f) in [
                            ("Flutter", SERIES[3], &(|x: &flexloads_core::stability::StabilityPoint| x.flutter_eas) as &dyn Fn(&flexloads_core::stability::StabilityPoint) -> f64),
                            ("Divergence", SERIES[4], &|x| x.divergence_eas),
                            ("Aileron reversal", SERIES[2], &|x| x.reversal_eas),
                        ] {
                            pu.line(Line::new(series(f)).color(color).width(2.0_f32).name(name));
                            pu.points(Points::new(series(f)).color(color).radius(3.5_f32));
                        }
                    });
                }
            }
        });
    }

    // -----------------------------------------------------------------------------------------
    fn page_gust(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let th = self.th;
        if res.gust.is_empty() {
            ui.label("The dynamic gust response was not run. Switch it on under Design Criteria > Gusts.");
            return;
        }
        self.gust_index = self.gust_index.min(res.gust.len() - 1);
        let label = |i: usize| format!("{}  -  {:.0} m  -  {}", res.gust[i].mass_name, res.gust[i].altitude, res.gust[i].speed_name);
        ui.horizontal_wrapped(|ui| {
            ui.label("Mass case, altitude and speed");
            egui::ComboBox::from_id_salt("gust_pick").width(300.0).selected_text(label(self.gust_index)).show_ui(ui, |ui| {
                for i in 0..res.gust.len() {
                    ui.selectable_value(&mut self.gust_index, i, label(i));
                }
            });
            let g = &res.gust[self.gust_index];
            let f = g.root_bending_factor;
            chip(ui, &th, th.info, "Gust", format!("{:.1} m/s EAS over {:.1} m, flown at {:.0} m/s EAS", g.ude, g.gradient, g.veas));
            chip(ui, &th, th.info, "Load factor increment", format!("{:.2} dynamic, {:.2} Pratt", g.dn_dynamic, g.dn_pratt));
            chip(ui, &th, if f > 1.02 { th.warn } else { th.ok }, "Root bending, dynamic / quasi-steady", if f.is_nan() { "-".to_string() } else { format!("{:.2}", f) });
            if let Some(t) = &g.tuned {
                let i = t.critical_bending;
                let ratio = t.root_bending[i] / g.static_bending[0].abs().max(1e-9);
                chip(ui, &th, if ratio > 1.02 { th.warn } else { th.ok }, "Tuned gust", format!("worst at {:.0} m gradient, {:.1} m/s EAS: root bending {:.2} x quasi-steady", t.gradients[i], t.u_ds[i], ratio));
            }
            if let Some(pm) = &g.pitch {
                let peak = g.history.pitch.iter().fold(0.0_f64, |m, v| m.max(v.abs())).to_degrees();
                chip(ui, &th, th.info, "Pitch", format!("static margin {:.0} % MAC, short period {:.1} s, up to {:.1} deg", 100.0 * (pm.neutral_point - pm.cg), pm.short_period, peak));
            }
            if res.dynamic_cases > 0 {
                chip(ui, &th, th.info, "Envelope", if g.tuned.is_some() { "includes these loads as the DYN and TUN cases".to_string() } else { "includes these loads as the DYN cases".to_string() });
            }
        });
        let g = &res.gust[self.gust_index];
        let h = &g.history;
        // The grey lines stay those of the quasi-steady cases, so that the comparison holds
        // when the dynamic loads are part of the envelope.
        let env = &res.static_envelope;
        let vtas = g.veas * (flexloads_core::solver::RHO0 / flexloads_core::solver::isa(g.altitude).0).sqrt();
        let yn = res.mesh().y_node.clone();
        let kn = |v: &[f64]| v.iter().map(|x| x / 1000.0).collect::<Vec<f64>>();
        // With the sweep of gust lengths there is a fourth column: the peaks against gust length.
        let mut titles = vec!["Gust velocity at the wing [m/s, true]", "Load factor increment at the fuselage", "Root bending increment [kN m]", "Shear along the span [kN]", "Bending along the span [kN m]", "Torque along the span [kN m]"];
        let cols = if g.tuned.is_some() { 4 } else { 3 };
        if g.tuned.is_some() {
            // Four columns are narrow: titles that fit on one line.
            titles = vec!["Gust velocity [m/s, true]", "Load factor increment", "Root bending increment [kN m]", "Root bending by gust length", "Shear along the span [kN]", "Bending along the span [kN m]", "Torque along the span [kN m]", "Load factor by gust length"];
        }
        if g.pitch.is_some() {
            // The gust as an angle, so that the pitch can be read against it.
            titles[0] = "Gust angle and pitch [deg]";
        }
        let area = page.rest(ui);
        // Cell numbers of the three-column layout; 6 and 7 are the two sweep plots.
        let cell = move |i: usize| if cols == 3 { i } else { [0, 1, 2, 6, 3, 4, 5, 7][i] };
        cells(ui, &th, cols, &titles, area, |ui, i, size| match cell(i) {
            0 if g.pitch.is_some() => {
                let deg = |v: &[f64], scale: f64| v.iter().map(|x| (x * scale).to_degrees()).collect::<Vec<f64>>();
                plot("gust_u", "Time [s]", "Angle [deg]", size).link_axis("gust_t", true, false).show(ui, |pu| {
                    pu.line(Line::new(pts(h.t.clone(), deg(&h.gust, 1.0 / vtas))).color(SERIES[1]).width(2.0_f32).name("Gust velocity / flight speed"));
                    pu.line(Line::new(pts(h.t.clone(), deg(&h.pitch, 1.0))).color(SERIES[4]).width(2.0_f32).name("Pitch, nose up"));
                });
            }
            0 => {
                plot("gust_u", "Time [s]", "Gust velocity", size).link_axis("gust_t", true, false).show(ui, |pu| {
                    pu.line(Line::new(pts(h.t.clone(), h.gust.clone())).color(SERIES[1]).width(2.0_f32).name("Gust"));
                });
            }
            1 => {
                plot("gust_dn", "Time [s]", "Load factor increment", size).link_axis("gust_t", true, false).show(ui, |pu| {
                    pu.line(Line::new(pts(h.t.clone(), h.dn.clone())).color(SERIES[0]).width(2.0_f32).name("Dynamic"));
                    pu.hline(HLine::new(g.dn_pratt).color(SERIES[3]).style(LineStyle::dashed_loose()).name("Pratt (quasi-steady case)"));
                });
            }
            2 => {
                plot("gust_mb", "Time [s]", "Bending [kN m]", size).link_axis("gust_t", true, false).show(ui, |pu| {
                    pu.line(Line::new(pts(h.t.clone(), kn(&h.root_bending))).color(SERIES[0]).width(2.0_f32).name("Dynamic"));
                    pu.hline(HLine::new(g.static_bending[0] / 1000.0).color(SERIES[3]).style(LineStyle::dashed_loose()).name("Quasi-steady case"));
                });
            }
            6 | 7 => {
                let Some(t) = &g.tuned else { return };
                let (id, unit, values, steady, crit) = if cell(i) == 6 { ("gust_h_mb", "Bending [kN m]", kn(&t.root_bending), g.static_bending[0].abs() / 1000.0, t.critical_bending) } else { ("gust_h_dn", "Load factor increment", t.dn.clone(), g.dn_pratt, (0..t.dn.len()).max_by(|a, b| t.dn[*a].total_cmp(&t.dn[*b])).unwrap_or(0)) };
                plot(id, "Gradient distance H [m]", unit, size).link_axis("gust_h", true, false).include_y(0.0).show(ui, |pu| {
                    pu.line(Line::new(pts(t.gradients.clone(), values.clone())).color(SERIES[2]).width(2.0_f32).name("Tuned gust"));
                    pu.points(Points::new(pts(t.gradients.clone(), values.clone())).color(SERIES[2]).radius(2.5_f32));
                    pu.points(Points::new(pts(vec![t.gradients[crit]], vec![values[crit]])).color(th.error).radius(5.0_f32).name("Largest"));
                    pu.hline(HLine::new(steady).color(SERIES[3]).style(LineStyle::dashed_loose()).name(if cell(i) == 6 { "Quasi-steady case" } else { "Pratt (quasi-steady case)" }));
                });
            }
            _ => {
                let (id, unit, level, stat, peak, hi, lo) = match cell(i) {
                    3 => ("gust_sy", "Shear [kN]", &g.level_shear, &g.static_shear, &g.peak_shear, &env.max_shear, &env.min_shear),
                    4 => ("gust_my", "Bending [kN m]", &g.level_bending, &g.static_bending, &g.peak_bending, &env.max_bending, &env.min_bending),
                    _ => ("gust_ty", "Torque [kN m]", &g.level_torque, &g.static_torque, &g.peak_torque, &env.max_torque, &env.min_torque),
                };
                let sum = |sign: f64, inc: &[f64]| level.iter().zip(inc).map(|(a, b)| (a + sign * b) / 1000.0).collect::<Vec<f64>>();
                plot(id, "Spanwise station y [m]", unit, size).show(ui, |pu| {
                    pu.line(Line::new(pts(yn.clone(), kn(hi))).color(th.muted).width(1.4_f32).name("Static envelope"));
                    pu.line(Line::new(pts(yn.clone(), kn(lo))).color(th.muted).width(1.4_f32));
                    pu.line(Line::new(pts(yn.clone(), kn(level))).color(SERIES[7]).width(1.4_f32).name("1 g flight"));
                    pu.line(Line::new(pts(yn.clone(), sum(1.0, stat))).color(SERIES[3]).width(1.6_f32).style(LineStyle::dashed_loose()).name("1 g + quasi-steady gust"));
                    pu.line(Line::new(pts(yn.clone(), sum(-1.0, stat))).color(SERIES[3]).width(1.6_f32).style(LineStyle::dashed_loose()));
                    pu.line(Line::new(pts(yn.clone(), sum(1.0, peak))).color(SERIES[0]).width(2.2_f32).name("1 g + dynamic gust"));
                    pu.line(Line::new(pts(yn.clone(), sum(-1.0, peak))).color(SERIES[0]).width(2.2_f32));
                    if let Some(t) = &g.tuned {
                        let tp = match cell(i) {
                            3 => &t.peak_shear,
                            4 => &t.peak_bending,
                            _ => &t.peak_torque,
                        };
                        pu.line(Line::new(pts(yn.clone(), sum(1.0, tp))).color(SERIES[2]).width(2.0_f32).name("1 g + tuned gust"));
                        pu.line(Line::new(pts(yn.clone(), sum(-1.0, tp))).color(SERIES[2]).width(2.0_f32));
                    }
                });
            }
        });
    }

    // -----------------------------------------------------------------------------------------
    fn page_margins(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let th = self.th;
        let mesh = res.mesh();
        let env = &res.envelope;
        let yn = mesh.y_node.clone();
        let current = self.case_header(ui, &res).and_then(|id| res.case(id));
        if env.min_margin.iter().all(|m| m.is_nan()) {
            ui.add_space(10.0);
            ui.label(RichText::new("No strength allowables are defined for this structure, so no margins can be computed. Use the wing-box definition, or enter bending and torque allowables under Wing Structure.").color(th.muted));
            return;
        }
        let ult = res.project().criteria.ultimate_factor;
        let avail = page.rest(ui);
        let table_w = (avail.x * 0.42).clamp(330.0, 440.0);
        let mut select: Option<(usize, usize)> = None;
        ui.horizontal_top(|ui| {
            let plot_w = avail.x - table_w - 16.0;
            ui.allocate_ui_with_layout(Vec2::new(plot_w, avail.y), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.add(egui::Label::new(RichText::new(format!("Margin of safety at ultimate load ({:.2} x limit):  MS = allowable / applied - 1   (plot capped at +2)", ult)).font(theme::bold(12.5))).truncate());
                let size = Vec2::new(plot_w, avail.y - 30.0);
                plot("margins", "Spanwise station y [m]", "Margin of safety", size).include_y(-0.5).include_y(1.0).show(ui, |pu| {
                    let cap = |v: &[f64]| v.iter().map(|m| m.min(2.0)).collect::<Vec<_>>();
                    pu.line(Line::new(pts(yn.clone(), cap(&env.min_margin))).color(SERIES[3]).width(2.4_f32).name("Minimum over all cases"));
                    pu.points(Points::new(pts(yn.clone(), cap(&env.min_margin))).color(SERIES[3]).radius(3.0_f32));
                    if let Some(c) = current {
                        pu.line(Line::new(pts(yn.clone(), cap(&c.margin))).color(SERIES[0]).width(1.6_f32).name(format!("LC{} (selected)", c.case.id)));
                    }
                    pu.hline(HLine::new(0.0).color(th.error).width(1.4_f32).name("MS = 0"));
                    pu.vline(VLine::new(yn[self.station.min(yn.len() - 1)]).color(th.error.gamma_multiply(0.5)).width(1.0_f32));
                });
            });
            ui.vertical(|ui| {
                ui.set_width(table_w);
                ui.label(RichText::new("Governing check per station (click a row)").font(theme::bold(12.5)));
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("margin_table").striped(true).num_columns(4).spacing([12.0, 4.0]).show(ui, |ui| {
                        for h in ["y [m]", "Min MS", "Check", "Governing case"] {
                            ui.label(RichText::new(h).color(th.muted).size(12.0));
                        }
                        ui.end_row();
                        for k in 0..yn.len() {
                            let ms = env.min_margin[k];
                            if ms.is_nan() {
                                continue;
                            }
                            let color = if ms < 0.0 { th.error } else if ms < 0.1 { th.warn } else { th.text };
                            let case = res.case(env.min_margin_case[k]);
                            let name = case.map(|c| format!("LC{} {}", c.case.id, c.case.label)).unwrap_or_default();
                            let mut clicked = ui.add(egui::Label::new(format!("{:.2}", yn[k])).sense(egui::Sense::click())).clicked();
                            clicked |= ui.add(egui::Label::new(RichText::new(format!("{:+.2}", ms)).color(color).font(theme::bold(12.5))).sense(egui::Sense::click())).clicked();
                            clicked |= ui.add(egui::Label::new(env.min_margin_mode[k].clone()).sense(egui::Sense::click())).clicked();
                            clicked |= ui.add(egui::Label::new(RichText::new(name).color(th.accent)).sense(egui::Sense::click())).clicked();
                            ui.end_row();
                            if clicked {
                                select = Some((k, env.min_margin_case[k]));
                            }
                        }
                    });
                });
            });
        });
        if let Some((k, id)) = select {
            self.station = k;
            if res.case(id).is_some() {
                self.current_case = Some(id);
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    fn page_mission(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let th = self.th;
        let segs: Vec<_> = res.project().mission.iter().filter(|s| s.gross_mass > 0.0 && s.mach > 0.0).collect();
        if segs.is_empty() {
            ui.label(RichText::new("No mission segments are defined. Add them under Mission Profile in the model browser.").color(th.muted));
            return;
        }
        let of = |seg: &str, label: &str| res.cases.iter().find(|c| c.case.case_type == CaseType::Mission && c.case.mass_name == format!("Mission: {}", seg) && c.case.label == label);
        let labels = ["MSN 1g", "MSN gust +", "MSN gust -", "MSN man +n", "MSN man -n"];
        ui.add(egui::Label::new(RichText::new("Loads along the mission: 1 g, design gust and limit maneuver at each segment's weight, speed and altitude").font(theme::bold(14.0))).truncate());
        let avail = page.rest(ui);
        let table_w = (avail.x * 0.46).clamp(340.0, 640.0);
        let mut select = None;
        ui.horizontal_top(|ui| {
            let plots_w = avail.x - table_w - 16.0;
            ui.allocate_ui_with_layout(Vec2::new(plots_w, avail.y), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                let titles = ["Flight profile: altitude [m] over elapsed time [min]", "Wing root bending moment per segment [kN m]"];
                cells(ui, &th, 1, &titles, Vec2::new(plots_w, avail.y), |ui, i, size| {
                    if i == 0 {
                        plot("msn_alt", "Elapsed time [min]", "Altitude [m]", size).include_y(0.0).show(ui, |pu| {
                            let mut t = 0.0;
                            let mut line = Vec::new();
                            for (si, s) in segs.iter().enumerate() {
                                line.push([t, s.altitude]);
                                pu.text(Text::new(PlotPoint::new(t + 0.5 * s.duration_min.max(1.0), s.altitude), RichText::new(format!("{}", si + 1)).font(theme::bold(12.0))).color(th.text).anchor(Align2::CENTER_BOTTOM));
                                t += s.duration_min.max(1.0);
                                line.push([t, s.altitude]);
                            }
                            pu.line(Line::new(PlotPoints::from(line)).color(SERIES[0]).width(2.2_f32).name("Altitude"));
                        });
                    } else {
                        plot("msn_bend", "Mission segment", "Root bending [kN m]", size).include_y(0.0).show(ui, |pu| {
                            for (j, l) in labels.iter().enumerate() {
                                let p: Vec<[f64; 2]> = segs.iter().enumerate().filter_map(|(si, s)| of(&s.name, l).map(|c| [si as f64 + 1.0, c.bending[0] / 1000.0])).collect();
                                pu.line(Line::new(PlotPoints::from(p.clone())).color(SERIES[j]).width(1.8_f32).name(l.replace("MSN ", "")));
                                pu.points(Points::new(PlotPoints::from(p)).color(SERIES[j]).radius(3.5_f32));
                            }
                        });
                    }
                });
            });
            ui.vertical(|ui| {
                ui.label(RichText::new("Segment summary (click a row to select its governing case)").font(theme::bold(12.5)));
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("msn_table").striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                        for h in ["#", "Segment", "Alt [m]", "Mach", "EAS [m/s]", "1 g tip defl [m]", "Gust dn [g]", "Min MS", "Governing"] {
                            ui.label(RichText::new(h).color(th.muted).size(12.0));
                        }
                        ui.end_row();
                        for (si, s) in segs.iter().enumerate() {
                            let one_g = of(&s.name, "MSN 1g");
                            let gust = of(&s.name, "MSN gust +");
                            let worst = labels.iter().filter_map(|l| of(&s.name, l)).filter(|c| !c.stall_limited && !c.min_margin.is_nan()).min_by(|a, b| a.min_margin.partial_cmp(&b.min_margin).unwrap());
                            let row = [
                                format!("{}", si + 1),
                                s.name.clone(),
                                format!("{:.0}", s.altitude),
                                format!("{:.2}", s.mach),
                                one_g.map(|c| format!("{:.1}", c.case.veas)).unwrap_or_default(),
                                one_g.map(|c| format!("{:.3}", c.tip_deflection)).unwrap_or_default(),
                                gust.map(|c| format!("{:.2}", c.case.nz - 1.0)).unwrap_or_default(),
                            ];
                            let mut clicked = false;
                            for cell in row {
                                clicked |= ui.add(egui::Label::new(cell).sense(egui::Sense::click())).clicked();
                            }
                            match worst {
                                Some(c) => {
                                    let color = if c.min_margin < 0.0 { th.error } else if c.min_margin < 0.1 { th.warn } else { th.text };
                                    clicked |= ui.add(egui::Label::new(RichText::new(format!("{:+.2}", c.min_margin)).color(color).font(theme::bold(12.5))).sense(egui::Sense::click())).clicked();
                                    clicked |= ui.add(egui::Label::new(RichText::new(format!("LC{} {}", c.case.id, c.case.label.replace("MSN ", ""))).color(th.accent)).sense(egui::Sense::click())).clicked();
                                }
                                None => {
                                    ui.label("-");
                                    ui.label("-");
                                }
                            }
                            ui.end_row();
                            if clicked {
                                select = worst.or(one_g).map(|c| c.case.id);
                            }
                        }
                    });
                });
            });
        });
        if let Some(id) = select {
            self.current_case = Some(id);
        }
    }
}


