//! Result pages for helicopters and multi-rotors: performance sweeps, blade loads, fan plot and
//! airframe (hub and arm) loads.

use super::{cells, chip, pick, plot, pts, Page, SERIES};
use crate::app::{Action, App};
use crate::panels::rotor_panels::{force_text, power_text, sig};
use crate::theme::{self, icon};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use egui_extras::{Column, TableBuilder};
use egui_plot::{HLine, Line, LineStyle, MarkerShape, PlotPoint, PlotPoints, Points, Polygon, Text, VLine};
use flexloads_core::model::VehicleKind;
use flexloads_core::rotor::{RotorControl, RotorResults};

fn peak_bending(bend_max: &[f64], bend_min: &[f64]) -> f64 {
    bend_max.iter().zip(bend_min).map(|(a, b)| a.abs().max(b.abs())).fold(0.0, f64::max)
}

impl App {
    fn rotor_header(&mut self, ui: &mut Ui, r: &RotorResults) -> Option<usize> {
        let th = self.th;
        let id = self.current_case.filter(|&id| r.case(id).is_some());
        ui.horizontal(|ui| {
            if theme::tool_button(ui, &th, icon::PREV, "Previous envelope-governing case", false).clicked() {
                self.act(Action::StepCritical(-1));
            }
            if theme::tool_button(ui, &th, icon::NEXT, "Next envelope-governing case (F6)", false).clicked() {
                self.act(Action::StepCritical(1));
            }
            if theme::tool_button(ui, &th, icon::TARGET, "Case with the lowest blade margin of safety", false).clicked() {
                self.act(Action::WorstCase);
            }
            match id.and_then(|id| r.case(id)) {
                Some(c) => {
                    ui.label(RichText::new(format!("LC{}  {}", c.id, c.def.label)).font(theme::bold(14.0)));
                    let detail = format!("{}   |   {:.0} m   {:.1} m/s   nz {:+.2} g   {:.0} rpm   thrust {}", c.def.mass_name, c.def.altitude, c.def.speed, c.def.nz, c.rpm, force_text(c.thrust));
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
    pub(super) fn page_rotor_perf(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let Some(r) = res.rotor.as_ref() else { return };
        let th = self.th;
        let sys = &res.project().rotor;
        let fixed = sys.control == RotorControl::FixedPitchRpm;
        let area_disc = sys.blade.disc_area();
        if let Some(h) = r.cases.first() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                chip(ui, &th, th.accent, "Hover thrust per rotor", force_text(h.thrust));
                chip(ui, &th, th.accent, "Rotor speed", format!("{:.0} rpm", h.rpm));
                chip(ui, &th, th.accent, "Shaft power per rotor", power_text(h.power));
                if h.figure_of_merit.is_finite() {
                    chip(ui, &th, if h.figure_of_merit >= 0.6 { th.ok } else { th.warn }, "Figure of merit", format!("{:.3}", h.figure_of_merit));
                }
                chip(ui, &th, th.info, "Disc loading", format!("{:.1} N/m2", h.thrust / area_disc));
                chip(ui, &th, if h.tip_mach < 0.75 { th.info } else { th.warn }, "Tip Mach", format!("{:.3}", h.tip_mach));
                chip(ui, &th, if h.ct_sigma < 0.12 { th.info } else { th.warn }, "CT / sigma", format!("{:.3}", h.ct_sigma));
                chip(ui, &th, th.info, "Lock number", format!("{:.2}", r.lock_number));
                chip(ui, &th, th.info, "Solidity", format!("{:.4}", r.solidity));
                chip(ui, &th, th.info, "Blade mass", if r.blade_mass < 1.0 { format!("{:.1} g", r.blade_mass * 1000.0) } else { format!("{:.2} kg", r.blade_mass) });
            });
        }
        let (hs, ss) = (&r.hover_sweep, &r.speed_sweep);
        let kw = hs.iter().chain(ss.iter()).any(|s| s.power > 2000.0);
        let (ps, punit) = if kw { (1.0e-3, "kW") } else { (1.0, "W") };
        let control = if fixed { "Rotor speed [rpm]" } else { "Collective [deg]" };
        let ctrl = |s: &flexloads_core::rotor::SweepPoint| if fixed { s.rpm } else { s.collective_deg };
        let titles = [
            "Hover: power against thrust",
            "Hover: figure of merit",
            if fixed { "Hover: rotor speed against thrust" } else { "Hover: collective against thrust" },
            "Level flight at 1 g: power against airspeed",
            if fixed { "Level flight at 1 g: rotor speed" } else { "Level flight at 1 g: collective" },
            "Level flight at 1 g: vibratory blade bending and hub moment",
        ];
        let hover_thrust = r.cases.first().map(|c| c.thrust);
        let v_max = sys.envelope.v_max;
        let limited_pts = |list: &[flexloads_core::rotor::SweepPoint], x: &dyn Fn(&flexloads_core::rotor::SweepPoint) -> f64, y: &dyn Fn(&flexloads_core::rotor::SweepPoint) -> f64| -> PlotPoints {
            PlotPoints::from(list.iter().filter(|s| s.limited).map(|s| [x(s), y(s)]).filter(|p| p[0].is_finite() && p[1].is_finite()).collect::<Vec<_>>())
        };
        let area = page.rest(ui);
        cells(ui, &th, 3, &titles, area, |ui, i, size| match i {
            0 => {
                plot("rp_hover_power", "Thrust per rotor [N]", &format!("Shaft power [{}]", punit), size).include_y(0.0).show(ui, |pu| {
                    pu.line(Line::new(pts(hs.iter().map(|s| s.thrust), hs.iter().map(|s| s.power * ps))).color(SERIES[0]).width(2.0_f32).name("Shaft power"));
                    pu.points(Points::new(limited_pts(hs, &|s| s.thrust, &|s| s.power * ps)).color(th.error).radius(4.0_f32).shape(MarkerShape::Cross).name("Thrust-limited"));
                    if let Some(t) = hover_thrust {
                        pu.vline(VLine::new(t).color(th.muted).style(LineStyle::dashed_loose()).name("1 g hover"));
                    }
                });
            }
            1 => {
                plot("rp_hover_fm", "Thrust / hover thrust", "Figure of merit", size).include_y(0.0).include_y(1.0).show(ui, |pu| {
                    pu.line(Line::new(pts(hs.iter().map(|s| s.x), hs.iter().map(|s| s.figure_of_merit))).color(SERIES[2]).width(2.0_f32).name("Figure of merit"));
                    pu.vline(VLine::new(1.0).color(th.muted).style(LineStyle::dashed_loose()).name("1 g hover"));
                });
            }
            2 => {
                plot("rp_hover_ctrl", "Thrust per rotor [N]", control, size).show(ui, |pu| {
                    pu.line(Line::new(pts(hs.iter().map(|s| s.thrust), hs.iter().map(&ctrl))).color(SERIES[1]).width(2.0_f32).name(control));
                    pu.points(Points::new(limited_pts(hs, &|s| s.thrust, &ctrl)).color(th.error).radius(4.0_f32).shape(MarkerShape::Cross).name("Thrust-limited"));
                    if fixed {
                        pu.hline(HLine::new(sys.rpm_max).color(th.error).style(LineStyle::dashed_loose()).name("Maximum speed"));
                    }
                });
            }
            3 => {
                plot("rp_speed_power", "Airspeed [m/s]", &format!("Shaft power [{}]", punit), size).include_y(0.0).show(ui, |pu| {
                    pu.line(Line::new(pts(ss.iter().map(|s| s.x), ss.iter().map(|s| s.power * ps))).color(SERIES[0]).width(2.0_f32).name("Shaft power"));
                    pu.points(Points::new(limited_pts(ss, &|s| s.x, &|s| s.power * ps)).color(th.error).radius(4.0_f32).shape(MarkerShape::Cross).name("Thrust-limited"));
                    pu.vline(VLine::new(v_max).color(th.muted).style(LineStyle::dashed_loose()).name("VH"));
                });
            }
            4 => {
                plot("rp_speed_ctrl", "Airspeed [m/s]", control, size).show(ui, |pu| {
                    pu.line(Line::new(pts(ss.iter().map(|s| s.x), ss.iter().map(&ctrl))).color(SERIES[1]).width(2.0_f32).name(control));
                    pu.vline(VLine::new(v_max).color(th.muted).style(LineStyle::dashed_loose()).name("VH"));
                });
            }
            _ => {
                plot("rp_speed_vib", "Airspeed [m/s]", "Moment [N m]", size).include_y(0.0).show(ui, |pu| {
                    pu.line(Line::new(pts(ss.iter().map(|s| s.x), ss.iter().map(|s| s.vib_bending))).color(SERIES[3]).width(2.0_f32).name("Blade bending, half peak-to-peak"));
                    pu.line(Line::new(pts(ss.iter().map(|s| s.x), ss.iter().map(|s| s.hub_moment))).color(SERIES[4]).width(2.0_f32).name("Hub moment (1/rev)"));
                    pu.vline(VLine::new(v_max).color(th.muted).style(LineStyle::dashed_loose()).name("VH"));
                });
            }
        });
    }

    // -----------------------------------------------------------------------------------------
    pub(super) fn page_blade_loads(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let Some(r) = res.rotor.as_ref() else { return };
        let th = self.th;
        let id = self.rotor_header(ui, r);
        let c = id.and_then(|id| r.case(id));
        let sys = &res.project().rotor;
        let blade = &sys.blade;
        let radius = blade.radius;
        let x: Vec<f64> = r.r_node.iter().map(|v| v / radius).collect();
        let xm: Vec<f64> = r.r_mid.iter().map(|v| v / radius).collect();
        let limit_strain = blade.strain_allow / sys.envelope.ultimate_factor * 1.0e6;
        let endurance = blade.strain_endurance * 1.0e6;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            let env_min = r.env_margin.iter().cloned().filter(|m| m.is_finite() && *m < 1.0e6).fold(f64::INFINITY, f64::min);
            if env_min.is_finite() {
                chip(ui, &th, if env_min < 0.0 { th.error } else if env_min < 0.1 { th.warn } else { th.ok }, "Lowest blade margin, all cases", format!("{:+.2}", env_min));
            }
            let alt = r.env_alt_strain.iter().cloned().fold(0.0, f64::max) * 1.0e6;
            chip(ui, &th, if alt > endurance { th.warn } else { th.ok }, "Peak alternating strain", format!("{:.0} of {:.0} microstrain", alt, endurance));
            if let Some(c) = c {
                chip(ui, &th, if c.limited { th.muted } else if c.min_margin < 0.0 { th.error } else if c.min_margin < 0.1 { th.warn } else { th.ok }, "This case", format!("MS {:+.2} at {:.0} % R", c.min_margin, 100.0 * x.get(c.min_margin_node).copied().unwrap_or(0.0)));
                chip(ui, &th, th.info, "Coning", format!("{:.2} deg", c.coning_deg));
                chip(ui, &th, th.info, "Peak tip deflection", format!("{:.1} mm", c.tip_deflection * 1000.0));
                chip(ui, &th, if c.stall_frac > 0.3 { th.warn } else { th.info }, "Disc stalled", format!("{:.0} %", c.stall_frac * 100.0));
                if c.limited {
                    chip(ui, &th, th.warn, "Not flyable", "thrust-limited".into());
                }
            }
        });
        let titles = ["Flap bending moment along the blade [N m]", "Margin of safety (ultimate)", "Strain along the blade [microstrain]", "Root flap bending around the azimuth [N m]", "Tip deflection around the azimuth [mm]", "Mean lift per unit length [N/m]"];
        let mut picked = None;
        let area = page.rest(ui);
        let dashed = LineStyle::dashed_loose();
        let azimuth = |v: &[f64]| -> Vec<f64> { (0..v.len()).map(|i| 360.0 * i as f64 / v.len().max(1) as f64).collect() };
        cells(ui, &th, 3, &titles, area, |ui, i, size| match i {
            0 => {
                plot("bl_bending", "Radius r / R", "Flap bending [N m]", size).show(ui, |pu| {
                    pu.line(Line::new(pts(x.iter().cloned(), r.env_bend_max.iter().cloned())).color(th.muted).style(dashed).name("Envelope, all cases"));
                    pu.line(Line::new(pts(x.iter().cloned(), r.env_bend_min.iter().cloned())).color(th.muted).style(dashed));
                    if let Some(c) = c {
                        pu.line(Line::new(pts(x.iter().cloned(), c.bend_max.iter().cloned())).color(SERIES[0]).width(2.0_f32).name("Maximum over a revolution"));
                        pu.line(Line::new(pts(x.iter().cloned(), c.bend_min.iter().cloned())).color(SERIES[1]).width(2.0_f32).name("Minimum over a revolution"));
                    }
                    pu.hline(HLine::new(0.0).color(th.border));
                    let mut points: Vec<(f64, f64, usize)> = Vec::new();
                    for k in 0..x.len() {
                        points.push((x[k], r.env_bend_max[k], r.env_bend_max_case[k]));
                        points.push((x[k], r.env_bend_min[k], r.env_bend_min_case[k]));
                    }
                    points.retain(|p| p.2 > 0);
                    if let Some(id) = pick(pu, &points) {
                        picked = Some(id);
                    }
                });
            }
            1 => {
                plot("bl_margin", "Radius r / R", "Margin of safety", size).include_y(0.0).show(ui, |pu| {
                    pu.line(Line::new(pts(x.iter().cloned(), r.env_margin.iter().map(|m| m.min(3.0)))).color(th.muted).style(dashed).name("Lowest, all cases"));
                    if let Some(c) = c {
                        pu.line(Line::new(pts(x.iter().cloned(), c.margin.iter().map(|m| m.min(3.0)))).color(SERIES[0]).width(2.0_f32).name("This case"));
                    }
                    pu.hline(HLine::new(0.0).color(th.error).name("MS = 0"));
                    let points: Vec<(f64, f64, usize)> = (0..x.len()).filter(|&k| r.env_margin_case[k] > 0).map(|k| (x[k], r.env_margin[k].min(3.0), r.env_margin_case[k])).collect();
                    if let Some(id) = pick(pu, &points) {
                        picked = Some(id);
                    }
                });
            }
            2 => {
                plot("bl_strain", "Radius r / R", "Strain [microstrain]", size).include_y(0.0).show(ui, |pu| {
                    pu.line(Line::new(pts(x.iter().cloned(), r.env_alt_strain.iter().map(|s| s * 1.0e6))).color(th.muted).style(dashed).name("Alternating, all cases"));
                    if let Some(c) = c {
                        pu.line(Line::new(pts(x.iter().cloned(), c.strain.iter().map(|s| s * 1.0e6))).color(SERIES[0]).width(2.0_f32).name("Peak (bending + centrifugal)"));
                        pu.line(Line::new(pts(x.iter().cloned(), c.alt_strain.iter().map(|s| s * 1.0e6))).color(SERIES[3]).width(2.0_f32).name("Alternating"));
                    }
                    pu.hline(HLine::new(limit_strain).color(th.error).style(dashed).name("Allowable / ultimate factor"));
                    pu.hline(HLine::new(endurance).color(th.warn).style(dashed).name("Endurance"));
                });
            }
            3 => {
                plot("bl_root_psi", "Azimuth [deg]  (0 = over the tail, 90 = advancing side)", "Root flap bending [N m]", size).include_x(0.0).include_x(360.0).show(ui, |pu| {
                    if let Some(c) = c {
                        pu.line(Line::new(pts(azimuth(&c.root_bend_psi), c.root_bend_psi.iter().cloned())).color(SERIES[0]).width(2.0_f32).name("Root bending"));
                    }
                });
            }
            4 => {
                plot("bl_tip_psi", "Azimuth [deg]", "Tip deflection [mm]", size).include_x(0.0).include_x(360.0).show(ui, |pu| {
                    if let Some(c) = c {
                        pu.line(Line::new(pts(azimuth(&c.tip_psi), c.tip_psi.iter().map(|w| w * 1000.0))).color(SERIES[2]).width(2.0_f32).name("Tip deflection"));
                    }
                });
            }
            _ => {
                plot("bl_lift", "Radius r / R", "Lift [N/m]", size).include_y(0.0).show(ui, |pu| {
                    if let Some(c) = c {
                        pu.line(Line::new(pts(xm.iter().cloned(), c.lift.iter().cloned())).color(SERIES[4]).width(2.0_f32).name("Mean over a revolution"));
                    }
                });
            }
        });
        if let Some(id) = picked {
            self.act(Action::SelectCase(id));
        }
    }

    // -----------------------------------------------------------------------------------------
    pub(super) fn page_fan_plot(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let Some(r) = res.rotor.as_ref() else { return };
        let th = self.th;
        let sys = &res.project().rotor;
        let nb = sys.blade.n_blades.max(1);
        let fan = &r.fan;
        if fan.rpm.is_empty() || fan.freq_hz.is_empty() {
            ui.label("No blade frequencies were computed.");
            return;
        }
        ui.add(egui::Label::new(RichText::new("Curves: rotating flap frequencies. Dashed rays: multiples of the rotor speed. A crossing inside the shaded operating band means a blade is driven at its own frequency.").color(th.muted).size(12.0)).truncate());
        let (lo, hi) = (0.97 * r.rpm_min, 1.03 * r.rpm_max);
        let inside = |rpm: f64| rpm >= lo && rpm <= hi;
        let avail = page.rest(ui);
        let side = 300.0;
        ui.horizontal_top(|ui| {
            let size = Vec2::new(avail.x - side - 14.0, avail.y - 4.0);
            let ymax = fan.freq_hz.iter().flat_map(|m| m.iter().cloned()).fold(0.0, f64::max) * 1.08;
            let top = fan.rpm.last().copied().unwrap_or(1.0);
            plot("fan_plot", "Rotor speed [rpm]", "Frequency [Hz]", size).include_x(0.0).include_y(0.0).show(ui, |pu| {
                pu.polygon(Polygon::new(PlotPoints::from(vec![[lo, 0.0], [hi, 0.0], [hi, ymax], [lo, ymax]])).fill_color(th.accent.gamma_multiply(0.12)).stroke(Stroke::new(1.0_f32, th.accent.gamma_multiply(0.5))).name("Operating band"));
                let rays = (2 * nb).max(8);
                for k in 1..=rays {
                    let end = top.min(ymax * 60.0 / k as f64);
                    let passing = k % nb == 0;
                    let color = if passing { th.text.gamma_multiply(0.75) } else { th.muted.gamma_multiply(0.7) };
                    pu.line(Line::new(PlotPoints::from(vec![[0.0, 0.0], [end, k as f64 * end / 60.0]])).color(color).style(LineStyle::dashed_loose()).width(if passing { 1.4 } else { 1.0_f32 }));
                    pu.text(Text::new(PlotPoint::new(end, k as f64 * end / 60.0), RichText::new(format!("{}/rev", k)).size(11.0).color(color)).anchor(Align2::RIGHT_BOTTOM));
                }
                for (j, f) in fan.freq_hz.iter().enumerate() {
                    pu.line(Line::new(pts(fan.rpm.iter().cloned(), f.iter().cloned())).color(SERIES[j % SERIES.len()]).width(2.2_f32).name(format!("Flap mode {}", j + 1)));
                }
                if r.arm_freq_hz > 0.0 && r.arm_freq_hz < ymax {
                    pu.hline(HLine::new(r.arm_freq_hz).color(SERIES[6]).style(LineStyle::dashed_dense()).name("Arm first bending"));
                }
                pu.vline(VLine::new(sys.rpm).color(th.accent).style(LineStyle::dotted_dense()).name("Nominal speed"));
                let freq_at = |mode: usize, rpm: f64| -> f64 {
                    let f = &fan.freq_hz[mode];
                    let t = (rpm / top * (fan.rpm.len() - 1) as f64).clamp(0.0, (fan.rpm.len() - 1) as f64);
                    let i = (t.floor() as usize).min(fan.rpm.len().saturating_sub(2));
                    f[i] + (f[i + 1] - f[i]) * (t - i as f64)
                };
                let (mut hot, mut cold) = (Vec::new(), Vec::new());
                for &(mode, _, rpm) in &fan.crossings {
                    if mode < fan.freq_hz.len() && fan.rpm.len() >= 2 {
                        let pt = [rpm, freq_at(mode, rpm)];
                        if inside(rpm) {
                            hot.push(pt);
                        } else {
                            cold.push(pt);
                        }
                    }
                }
                pu.points(Points::new(PlotPoints::from(cold)).color(th.muted).radius(3.5_f32).shape(MarkerShape::Circle).name("Crossing outside the band"));
                pu.points(Points::new(PlotPoints::from(hot)).color(th.error).radius(5.0_f32).shape(MarkerShape::Diamond).name("Crossing inside the band"));
            });
            ui.vertical(|ui| {
                ui.set_width(side);
                theme::section(ui, &th, "Flap frequencies");
                egui::Grid::new("fan_freqs").num_columns(3).spacing([14.0, 4.0]).show(ui, |ui| {
                    ui.label(RichText::new("Mode").color(th.muted).size(12.0));
                    ui.label(RichText::new("At rest").color(th.muted).size(12.0));
                    ui.label(RichText::new(format!("At {:.0} rpm", sys.rpm)).color(th.muted).size(12.0));
                    ui.end_row();
                    for j in 0..r.freq_per_rev.len() {
                        ui.label(RichText::new(format!("Flap {}", j + 1)).color(SERIES[j % SERIES.len()]).font(theme::bold(12.5)));
                        ui.label(format!("{:.1} Hz", r.nonrotating_hz.get(j).copied().unwrap_or(f64::NAN)));
                        ui.label(format!("{:.2} /rev", r.freq_per_rev[j]));
                        ui.end_row();
                    }
                });
                theme::section(ui, &th, "Operating band");
                ui.label(format!("{:.0} to {:.0} rpm in the achievable cases", r.rpm_min, r.rpm_max));
                ui.label(RichText::new(format!("1/rev {:.1} to {:.1} Hz,  {}/rev {:.1} to {:.1} Hz", r.rpm_min / 60.0, r.rpm_max / 60.0, nb, nb as f64 * r.rpm_min / 60.0, nb as f64 * r.rpm_max / 60.0)).color(th.muted).size(12.0));
                if r.arm_freq_hz > 0.0 {
                    ui.label(format!("Arm first bending {:.1} Hz", r.arm_freq_hz));
                }
                theme::section(ui, &th, "Crossings");
                let mut list = fan.crossings.clone();
                list.sort_by(|a, b| inside(b.2).cmp(&inside(a.2)).then(a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal)));
                if list.is_empty() {
                    ui.label(RichText::new("None up to the highest speed plotted.").color(th.muted));
                }
                egui::ScrollArea::vertical().id_salt("fan_crossings").auto_shrink([false, false]).show(ui, |ui| {
                    for (mode, k, rpm) in list {
                        let hot = inside(rpm);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if hot { icon::WARNING } else { icon::INFO }).font(theme::icon_font(12.0)).color(if hot { th.error } else { th.muted }));
                            ui.label(RichText::new(format!("Flap {} meets {}/rev at {:.0} rpm", mode + 1, k, rpm)).color(if hot { th.text } else { th.muted }).size(12.5));
                        });
                    }
                });
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    pub(super) fn page_airframe(&mut self, ui: &mut Ui) {
        let page = Page::new(ui);
        let Some(res) = self.results_or_hint(ui) else { return };
        let Some(r) = res.rotor.as_ref() else { return };
        let th = self.th;
        let id = self.rotor_header(ui, r);
        let current = id.and_then(|id| r.case(id));
        let p = res.project();
        let sys = &p.rotor;
        let multi = p.kind == VehicleKind::Multirotor;
        let several = sys.rotors.len() > 1;
        let has_arms = r.cases.iter().any(|c| c.arm.is_some());
        let avail = page.rest(ui);
        let left_w = (avail.x * 0.38).clamp(260.0, 520.0);
        let mut select = None;
        ui.horizontal_top(|ui| {
            // ---- plan view ----------------------------------------------------------------------
            let (rect, _) = ui.allocate_exact_size(Vec2::new(left_w, avail.y - 4.0), Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect(rect, Rounding::same(4.0), th.panel_alt, Stroke::new(1.0_f32, th.border));
            let rad = sys.blade.radius;
            let extent = sys.rotors.iter().map(|m| m.x.abs().max(m.y.abs()) + rad).fold(1.25 * rad, f64::max) as f32;
            let scale = 0.44 * rect.width().min(rect.height() - 50.0) / extent;
            let centre = rect.center() + Vec2::new(0.0, 8.0);
            let at = |x: f64, y: f64| centre + Vec2::new(y as f32, x as f32) * scale;
            painter.text(rect.left_top() + Vec2::new(10.0, 8.0), Align2::LEFT_TOP, "Plan view", theme::bold(12.5), th.text);
            painter.text(egui::pos2(rect.center().x, rect.min.y + 10.0), Align2::CENTER_TOP, "FORWARD", FontId::proportional(11.0), th.muted);
            painter.arrow(egui::pos2(rect.center().x, rect.min.y + 44.0), Vec2::new(0.0, -16.0), Stroke::new(1.5_f32, th.muted));
            let body = if th.dark { Color32::from_rgb(0x6c, 0x76, 0x86) } else { Color32::from_rgb(0xb4, 0xbe, 0xcc) };
            if multi {
                for m in &sys.rotors {
                    painter.line_segment([at(0.0, 0.0), at(m.x, m.y)], Stroke::new((sys.arm.outer_diameter as f32 * scale).clamp(2.5, 9.0), body));
                }
                painter.circle_filled(at(0.0, 0.0), (sys.arm.hub_radius as f32 * scale).max(6.0), body);
            } else if sys.rotors.len() > 1 {
                // One body carrying several rotors.
                let (x0, x1) = sys.rotors.iter().fold((f64::MAX, f64::MIN), |a, m| (a.0.min(m.x), a.1.max(m.x)));
                let y = sys.rotors.iter().map(|m| m.y).sum::<f64>() / sys.rotors.len() as f64;
                let half = Vec2::new(0.14 * rad as f32 * scale, 0.0);
                painter.rect_filled(egui::Rect::from_min_max(at(x0 - 0.35 * rad, y) - half, at(x1 + 0.35 * rad, y) + half), Rounding::same(0.12 * rad as f32 * scale), body);
                for m in &sys.rotors {
                    painter.line_segment([at(m.x, y), at(m.x, m.y)], Stroke::new(3.0_f32, body));
                }
            } else {
                // Schematic fuselage and tail boom.
                let nose = at(-0.55 * rad, 0.0);
                let tail = at(1.15 * rad, 0.0);
                painter.line_segment([at(0.3 * rad, 0.0), tail], Stroke::new((0.05 * rad as f32 * scale).max(3.0), body));
                painter.rect_filled(egui::Rect::from_min_max(nose - Vec2::new(0.16 * rad as f32 * scale, 0.0), at(0.35 * rad, 0.0) + Vec2::new(0.16 * rad as f32 * scale, 0.0)), Rounding::same(0.14 * rad as f32 * scale), body);
            }
            for (i, m) in sys.rotors.iter().enumerate() {
                let c = at(m.x, m.y);
                let hot = current.map(|c| several && c.def.rotor_index == i).unwrap_or(false);
                let ring = if hot { th.accent } else { th.muted };
                painter.circle(c, rad as f32 * scale, if hot { th.accent.gamma_multiply(0.14) } else { Color32::TRANSPARENT }, Stroke::new(if hot { 2.0 } else { 1.2_f32 }, ring));
                painter.circle_filled(c, 3.0, ring);
                painter.text(c - Vec2::new(0.0, 9.0), Align2::CENTER_BOTTOM, &m.name, theme::bold(11.5), th.text);
                painter.text(c + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, if m.clockwise { "CW" } else { "CCW" }, FontId::proportional(11.0), th.muted);
                if let (true, Some(cs)) = (hot || !several, current) {
                    painter.text(c + Vec2::new(0.0, 22.0), Align2::CENTER_TOP, force_text(cs.thrust), FontId::proportional(11.5), th.accent);
                }
            }
            // Centre of gravity of the mass case the selected case flies.
            if let Some(mc) = current.and_then(|c| p.mass_cases.iter().find(|m| m.name == c.def.mass_name)) {
                let g = at(mc.cg_x, mc.cg_y);
                painter.line_segment([g - Vec2::new(6.0, 0.0), g + Vec2::new(6.0, 0.0)], Stroke::new(1.6_f32, th.warn));
                painter.line_segment([g - Vec2::new(0.0, 6.0), g + Vec2::new(0.0, 6.0)], Stroke::new(1.6_f32, th.warn));
                painter.text(g + Vec2::new(8.0, -8.0), Align2::LEFT_BOTTOM, "CG", FontId::proportional(11.0), th.warn);
            }
            let caption = if several { "Highlighted: the rotor the selected case solves.\nThrust is shared so that it balances about the CG." } else { "One rotor of this design is analysed; a tail rotor is not modelled." };
            painter.text(rect.center_bottom() - Vec2::new(0.0, 8.0), Align2::CENTER_BOTTOM, caption, FontId::proportional(11.0), th.muted);

            // ---- loads table --------------------------------------------------------------------
            ui.vertical(|ui| {
                let w = avail.x - left_w - 14.0;
                ui.set_width(w);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    if has_arms {
                        let nb = sys.blade.n_blades as f64;
                        let worst = r.cases.iter().filter(|c| !c.limited).filter_map(|c| c.arm.as_ref().map(|a| a.margin)).fold(f64::INFINITY, f64::min);
                        if worst.is_finite() {
                            chip(ui, &th, if worst < 0.0 { th.error } else if worst < 0.1 { th.warn } else { th.ok }, "Lowest arm margin", format!("{:+.2}", worst));
                        }
                        chip(ui, &th, th.info, "Longest arm", format!("{:.3} m, {:.0} g tube", r.arm_length, r.arm_mass * 1000.0));
                        let f = r.arm_freq_hz;
                        let (lo, hi) = (r.rpm_min / 60.0, r.rpm_max / 60.0);
                        let clash = (f >= 0.9 * lo && f <= 1.1 * hi) || (f >= 0.9 * nb * lo && f <= 1.1 * nb * hi);
                        chip(ui, &th, if clash { th.warn } else { th.ok }, "Arm first bending", format!("{:.1} Hz", f));
                        chip(ui, &th, th.info, "1/rev", format!("{:.0} to {:.0} Hz", lo, hi));
                        chip(ui, &th, th.info, &format!("{:.0}/rev (blade passing)", nb), format!("{:.0} to {:.0} Hz", nb * lo, nb * hi));
                    } else {
                        let flyable = || r.cases.iter().filter(|c| !c.limited);
                        chip(ui, &th, th.info, "Peak hub moment", format!("{} N m", sig(flyable().map(|c| c.hub_moment).fold(0.0, f64::max))));
                        chip(ui, &th, th.info, "Peak in-plane hub force", force_text(flyable().map(|c| c.h_force.abs()).fold(0.0, f64::max)));
                        chip(ui, &th, th.info, &format!("Peak {}/rev thrust", sys.blade.n_blades), force_text(flyable().map(|c| c.vib_thrust).fold(0.0, f64::max)));
                        chip(ui, &th, th.info, "Peak centrifugal force", force_text(flyable().map(|c| c.cf_root).fold(0.0, f64::max)));
                    }
                });
                ui.add_space(4.0);
                let headers: Vec<(&str, f32)> = if has_arms {
                    vec![("LC", 40.0), ("Case", 140.0), ("Rotor", 80.0), ("Thrust [N]", 78.0), ("M vert [N m]", 88.0), ("M in-plane [N m]", 104.0), ("Torsion [N m]", 88.0), ("Stress [MPa]", 84.0), ("Arm MS", 62.0), ("Tip defl [mm]", 84.0)]
                } else {
                    vec![("LC", 40.0), ("Case", 150.0), ("Thrust [N]", 84.0), ("H force [N]", 84.0), ("Hub moment [N m]", 112.0), ("Vib thrust [N]", 96.0), ("Torque [N m]", 92.0), ("Power", 84.0), ("Blade M [N m]", 96.0), ("Blade MS", 70.0)]
                };
                let mut order: Vec<usize> = (0..r.cases.len()).collect();
                if has_arms {
                    let m = |i: usize| r.cases[i].arm.as_ref().map(|a| if r.cases[i].limited { f64::INFINITY } else { a.margin }).unwrap_or(f64::INFINITY);
                    order.sort_by(|&a, &b| m(a).partial_cmp(&m(b)).unwrap_or(std::cmp::Ordering::Equal));
                } else {
                    order.sort_by(|&a, &b| r.cases[b].hub_moment.partial_cmp(&r.cases[a].hub_moment).unwrap_or(std::cmp::Ordering::Equal));
                }
                ui.label(RichText::new(if has_arms { "Arm root loads, lowest margin first. Click a row to select the case." } else { "Hub loads, largest hub moment first. Click a row to select the case." }).color(th.muted).size(12.0));
                let mut table = TableBuilder::new(ui).id_salt("airframe_table").striped(true).resizable(true).sense(Sense::click()).cell_layout(egui::Layout::left_to_right(egui::Align::Center)).min_scrolled_height(0.0);
                for (i, (_, cw)) in headers.iter().enumerate() {
                    table = table.column(if i + 1 == headers.len() { Column::remainder().at_least(*cw) } else { Column::initial(*cw).at_least(34.0) });
                }
                table
                    .header(22.0, |mut header| {
                        for (name, _) in &headers {
                            header.col(|ui| {
                                ui.label(RichText::new(*name).font(theme::bold(12.0)));
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(20.0, order.len(), |mut row| {
                            let c = &r.cases[order[row.index()]];
                            row.set_selected(id == Some(c.id));
                            let ms_color = |m: f64| {
                                if c.limited || !m.is_finite() {
                                    th.muted
                                } else if m < 0.0 {
                                    th.error
                                } else if m < 0.1 {
                                    th.warn
                                } else {
                                    th.text
                                }
                            };
                            let base = if c.limited { th.muted } else { th.text };
                            let cols: Vec<(String, Color32)> = match &c.arm {
                                Some(a) => vec![
                                    (format!("{}", c.id), th.muted),
                                    (c.def.label.clone(), base),
                                    (c.def.rotor.clone(), base),
                                    (sig(c.thrust), base),
                                    (sig(a.bend_vertical), base),
                                    (sig(a.bend_inplane), base),
                                    (sig(a.torsion), base),
                                    (format!("{:.1}", a.stress / 1.0e6), base),
                                    (format!("{:+.2}", a.margin), ms_color(a.margin)),
                                    (format!("{:.2}", a.tip_deflection * 1000.0), base),
                                ],
                                None => vec![
                                    (format!("{}", c.id), th.muted),
                                    (c.def.label.clone(), base),
                                    (sig(c.thrust), base),
                                    (sig(c.h_force), base),
                                    (sig(c.hub_moment), base),
                                    (sig(c.vib_thrust), base),
                                    (sig(c.torque), base),
                                    (power_text(c.power), base),
                                    (sig(peak_bending(&c.bend_max, &c.bend_min)), base),
                                    (if c.min_margin.is_finite() { format!("{:+.2}", c.min_margin) } else { "-".into() }, ms_color(c.min_margin)),
                                ],
                            };
                            for (text, color) in cols {
                                row.col(|ui| {
                                    ui.add(egui::Label::new(RichText::new(text).color(color).size(12.5)).selectable(false).truncate());
                                });
                            }
                            if row.response().clicked() {
                                select = Some(c.id);
                            }
                        });
                    });
            });
        });
        if let Some(id) = select {
            self.act(Action::SelectCase(id));
        }
    }
}
