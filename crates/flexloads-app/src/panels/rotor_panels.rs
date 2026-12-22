//! Rotorcraft side of the model browser, the property editors, the case card and the case table.

use super::{combo, grid, note, tree_row};
use crate::app::{App, BottomTab, CenterTab, Node, SortKey};
use crate::theme::{self, icon};
use eframe::egui::{self, Color32, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};
use flexloads_core::envelope::{AnalysisResults, Severity};
use flexloads_core::model::VehicleKind;
use flexloads_core::rotor::{self, BladeMode, HubType, RotorControl, RotorMount};
use std::f64::consts::PI;
use std::sync::Arc;

/// Three to four significant figures, whatever the size of the vehicle.
pub(crate) fn sig(v: f64) -> String {
    let a = v.abs();
    if !v.is_finite() {
        "-".into()
    } else if a >= 1000.0 {
        format!("{:.0}", v)
    } else if a >= 100.0 {
        format!("{:.1}", v)
    } else if a >= 1.0 {
        format!("{:.2}", v)
    } else {
        format!("{:.3}", v)
    }
}

/// Power with a unit that suits its size.
pub(crate) fn power_text(w: f64) -> String {
    if w.abs() >= 2000.0 {
        format!("{:.1} kW", w / 1000.0)
    } else {
        format!("{:.0} W", w)
    }
}

/// Force with a unit that suits its size.
pub(crate) fn force_text(n: f64) -> String {
    if n.abs() >= 5000.0 {
        format!("{:.2} kN", n / 1000.0)
    } else {
        format!("{} N", sig(n))
    }
}

impl App {
    /// Results and selected case id when a rotor case is selected.
    pub(crate) fn rotor_current(&self) -> Option<(Arc<AnalysisResults>, usize)> {
        let res = self.results.clone()?;
        let id = self.current_case?;
        res.rotor.as_ref()?.case(id)?;
        Some((res, id))
    }

    pub(super) fn rotor_tree(&mut self, ui: &mut Ui) {
        let th = self.th;
        let mut pick: Option<Node> = None;
        {
            let p = &self.project;
            let r = &p.rotor;
            let node = self.node;
            let mut row = |ui: &mut Ui, depth: usize, glyph: &str, label: &str, badge: String, n: Node| {
                if tree_row(ui, &th, depth, glyph, label, &badge, node == n) {
                    pick = Some(n);
                }
            };
            row(ui, 0, icon::AIRPLANE, &p.name, String::new(), Node::Project);
            row(ui, 1, icon::SETTINGS, "Rotor system", format!("{:.0} rpm", r.rpm), Node::Rotor);
            row(ui, 1, icon::WING, "Blade geometry", format!("R {:.2} m", r.blade.radius), Node::Blade);
            row(ui, 1, icon::STRUCTURE, "Blade structure", if r.blade.mode == BladeMode::SolidSection { "solid".into() } else { "EI/EA".into() }, Node::BladeStructure);
            row(ui, 1, icon::VIEW3D, "Rotor layout", format!("{}", r.rotors.len()), Node::Layout);
            row(ui, 1, icon::AILERON, "Arms", if r.arm.enabled { format!("{:.0} mm", r.arm.outer_diameter * 1000.0) } else { "none".into() }, Node::Arms);
            ui.add_space(6.0);
            row(ui, 0, icon::CRITERIA, "Flight envelope", String::new(), Node::RotorEnvelope);
            row(ui, 1, icon::CRITERIA, "Envelope and criteria", format!("{:.0} m/s", r.envelope.v_max), Node::RotorEnvelope);
            row(ui, 1, icon::TABLE, "Mass cases", format!("{}", p.mass_cases.iter().filter(|m| m.enabled).count()), Node::MassCases);
            row(ui, 1, icon::ADD, "User load cases", format!("{}", p.custom_cases.iter().filter(|c| c.enabled).count()), Node::CustomCases);
            ui.add_space(6.0);
            row(ui, 0, icon::SETTINGS, "Analysis", String::new(), Node::Rotor);
            row(ui, 1, icon::CONNECT, "Tool connectors", format!("{}", p.connectors.len()), Node::Connectors);
        }
        if let Some(n) = pick {
            self.node = n;
        }
        if let Some(res) = self.results.clone() {
            let Some(r) = res.rotor.as_ref() else { return };
            ui.add_space(6.0);
            let errors = res.issues.iter().filter(|i| i.severity == Severity::Error).count();
            let warnings = res.issues.iter().filter(|i| i.severity == Severity::Warning).count();
            tree_row(ui, &th, 0, icon::CHART, "Results", if self.stale { "out of date" } else { "" }, false);
            let pages = [
                (icon::VIEW3D, "3D view", String::new(), CenterTab::View3D),
                (icon::CHART, "Rotor performance", String::new(), CenterTab::RotorPerf),
                (icon::LAYERS, "Blade loads", format!("{} cases", r.cases.len()), CenterTab::BladeLoads),
                (icon::FLUTTER, "Fan plot", format!("{} crossings", r.fan.crossings.len()), CenterTab::FanPlot),
                (icon::STRUCTURE, "Airframe loads", String::new(), CenterTab::Airframe),
            ];
            for (glyph, label, badge, tab) in pages {
                if tree_row(ui, &th, 1, glyph, label, &badge, false) {
                    self.center = tab;
                }
            }
            let badge = format!("{} err, {} warn", errors, warnings);
            if tree_row(ui, &th, 1, icon::DIAGNOSTIC, "Findings", &badge, false) {
                self.bottom = BottomTab::Findings;
            }
        }
    }

    pub(super) fn edit_rotor(&mut self, ui: &mut Ui) -> bool {
        match self.node {
            Node::Rotor => self.edit_rotor_system(ui),
            Node::Blade => self.edit_blade(ui),
            Node::BladeStructure => self.edit_blade_structure(ui),
            Node::Layout => self.edit_layout(ui),
            Node::Arms => self.edit_arms(ui),
            _ => self.edit_rotor_envelope(ui),
        }
    }

    fn edit_rotor_system(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        theme::section(ui, &th, "Rotor system");
        ui.horizontal(|ui| {
            ui.label("Airframe drawing");
            changed |= combo(ui, "c_kind", &mut self.project.kind, &[(VehicleKind::Helicopter, "Fuselage and mast"), (VehicleKind::Multirotor, "Frame with arms")]);
        });
        ui.label(RichText::new("The drawing style does not change the analysis. Rotor count and position, arms, control type and the load cases are all set independently.").color(th.muted).size(12.0));
        ui.horizontal(|ui| {
            ui.label("Thrust control");
            changed |= combo(ui, "c_control", &mut self.project.rotor.control, &[(RotorControl::CollectiveCyclic, "Collective and cyclic pitch"), (RotorControl::FixedPitchRpm, "Fixed pitch, speed controlled")]);
        });
        let r = &mut self.project.rotor;
        let fixed = r.control == RotorControl::FixedPitchRpm;
        theme::section(ui, &th, "Rotor speed");
        changed |= grid(ui, &th, "g_rotor_speed", |g| {
            g.num("Nominal speed", &mut r.rpm, 1.0, "rpm", 0, "Collective-controlled rotors run at this speed. For fixed-pitch rotors it is the reference speed for the blade frequencies");
            if fixed {
                g.num("Maximum speed", &mut r.rpm_max, 1.0, "rpm", 0, "Highest speed the drive can reach. It sets the thrust limit of a fixed-pitch rotor");
            }
            g.info("Tip speed at nominal", format!("{:.0} m/s", r.rpm * PI / 30.0 * r.blade.radius));
        });
        theme::section(ui, &th, "Discretisation");
        changed |= grid(ui, &th, "g_rotor_mesh", |g| {
            g.int("Blade elements", &mut r.elements, 8..=60, "Beam and blade-element stations along the blade");
            g.int("Flap modes", &mut r.modes, 1..=8, "Rotating flap-bending modes kept in the response");
            g.int("Azimuth steps", &mut r.azimuth_steps, 24..=360, "Steps per revolution of the time march. 72 is 5 degrees");
        });
        ui.add_space(6.0);
        note(
            ui,
            &th,
            th.info,
            icon::INFO,
            if fixed {
                "Fixed pitch: the rotor speed is trimmed until the thrust matches the demand. A case is thrust-limited when the maximum speed cannot deliver it."
            } else {
                "Collective and cyclic: the rotor turns at the nominal speed. Collective is trimmed to the thrust and cyclic to a level tip-path plane."
            },
        );
        changed
    }

    fn edit_blade(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let b = &mut self.project.rotor.blade;
        theme::section(ui, &th, "Planform");
        changed |= grid(ui, &th, "g_blade_plan", |g| {
            g.num("Rotor radius", &mut b.radius, 1.0, "m", 3, "Hub centre to blade tip");
            g.num("Root cut-out", &mut b.root_cutout, 100.0, "% R", 1, "Radius where the blade proper starts: the clamp of a hingeless blade or the flap hinge");
            g.num("Pre-cone", &mut b.precone_deg, 1.0, "deg", 2, "The unloaded blade axis is tilted up out of the hub plane by this angle. Centrifugal force then relieves the steady flap bending of a hingeless blade; zero for a flat hub");
            g.int("Blades per rotor", &mut b.n_blades, 2..=8, "");
            g.num("Chord at root", &mut b.chord_root, 1000.0, "mm", 1, "");
            g.num("Chord at tip", &mut b.chord_tip, 1000.0, "mm", 1, "");
            g.info("Solidity", format!("{:.4}", b.solidity()));
            g.info("Disc area", format!("{:.3} m2", b.disc_area()));
        });
        theme::section(ui, &th, "Twist");
        changed |= grid(ui, &th, "g_blade_twist", |g| {
            g.num("Pitch / diameter", &mut b.pitch_ratio, 1.0, "", 3, "Propeller convention: constant geometric pitch. Set to 0 to use the linear twist below instead");
            if b.pitch_ratio <= 0.0 {
                g.num("Twist at root", &mut b.twist_root_deg, 1.0, "deg", 2, "Built-in pitch at the root cut-out, relative to the collective reference");
                g.num("Twist at tip", &mut b.twist_tip_deg, 1.0, "deg", 2, "");
            }
        });
        theme::section(ui, &th, "Hub");
        ui.horizontal(|ui| {
            ui.label("Blade attachment");
            changed |= combo(ui, "c_hub", &mut b.hub, &[(HubType::Hingeless, "Hingeless (clamped)"), (HubType::Articulated, "Articulated (flap hinge)")]);
        });
        theme::section(ui, &th, "Section aerodynamics");
        changed |= grid(ui, &th, "g_blade_aero", |g| {
            g.num("Lift-curve slope", &mut b.cl_alpha, 1.0, "/rad", 2, "Two-dimensional, incompressible. Compressibility is added with the Prandtl-Glauert factor");
            g.num("Maximum lift coefficient", &mut b.cl_max, 1.0, "", 2, "The section lift is held at this value beyond stall");
            g.num("Profile drag cd0", &mut b.cd0, 1.0, "", 4, "");
            g.num("Drag rise cd2", &mut b.cd2, 1.0, "/rad2", 2, "cd = cd0 + cd2 * alpha^2");
            g.check("Prandtl tip loss", &mut b.tip_loss, "Reduces the lift near the tip for the finite number of blades");
        });
        changed
    }

    fn edit_blade_structure(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let b = &mut self.project.rotor.blade;
        theme::section(ui, &th, "Definition");
        ui.horizontal(|ui| {
            ui.label("Blade properties");
            changed |= combo(ui, "c_blade_mode", &mut b.mode, &[(BladeMode::SolidSection, "Solid section from material"), (BladeMode::Direct, "Mass and stiffness entered directly")]);
        });
        if b.mode == BladeMode::SolidSection {
            theme::section(ui, &th, "Solid aerofoil section");
            changed |= grid(ui, &th, "g_blade_solid", |g| {
                g.num("Thickness at root", &mut b.thickness_ratio_root, 100.0, "% chord", 1, "");
                g.num("Thickness at tip", &mut b.thickness_ratio_tip, 100.0, "% chord", 1, "");
                g.sci("Elastic modulus", &mut b.e_modulus, "Pa", "Spanwise modulus of the blade material");
                g.num("Density", &mut b.density, 1.0, "kg/m3", 0, "");
            });
        } else {
            theme::section(ui, &th, "Distributed properties");
            changed |= grid(ui, &th, "g_blade_direct", |g| {
                g.num("Mass per length at root", &mut b.mass_root, 1.0, "kg/m", 3, "");
                g.num("Mass per length at tip", &mut b.mass_tip, 1.0, "kg/m", 3, "");
                g.sci("Flap stiffness EI at root", &mut b.ei_root, "N m2", "");
                g.sci("Flap stiffness EI at tip", &mut b.ei_tip, "N m2", "");
                g.sci("Axial stiffness EA at root", &mut b.ea_root, "N", "Carries the centrifugal tension");
                g.sci("Axial stiffness EA at tip", &mut b.ea_tip, "N", "");
                g.num("Thickness at root", &mut b.thickness_ratio_root, 100.0, "% chord", 1, "Sets the distance of the extreme fibre used for the strain");
                g.num("Thickness at tip", &mut b.thickness_ratio_tip, 100.0, "% chord", 1, "");
            });
        }
        theme::section(ui, &th, "Allowables and damping");
        changed |= grid(ui, &th, "g_blade_allow", |g| {
            g.num("Ultimate strain", &mut b.strain_allow, 1.0e6, "microstrain", 0, "Checked against the peak strain times the ultimate factor");
            g.num("Endurance strain", &mut b.strain_endurance, 1.0e6, "microstrain", 0, "Alternating strain the blade tolerates for unlimited life");
            g.num("Structural damping", &mut b.damping, 100.0, "% critical", 2, "Modal damping added to the aerodynamic damping");
        });
        let root = b.section(b.radius * b.root_cutout);
        theme::section(ui, &th, "Root section (derived)");
        grid(ui, &th, "g_blade_root", |g| {
            g.info("Mass per length", format!("{:.4} kg/m", root.mass));
            g.info("Flap stiffness EI", format!("{:.3e} N m2", root.ei));
            g.info("Axial stiffness EA", format!("{:.3e} N", root.ea));
            g.info("Extreme fibre distance", format!("{:.2} mm", root.z * 1000.0));
        });
        changed
    }

    fn edit_layout(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let r = &mut self.project.rotor;
        theme::section(ui, &th, "Quick layouts");
        let ring = r.rotors.iter().map(|m| m.x.hypot(m.y)).fold(0.0, f64::max).max(1.2 * r.blade.radius);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Single").on_hover_text("One rotor on the reference point").clicked() {
                r.rotors = vec![RotorMount { name: "Main rotor".into(), ..Default::default() }];
                changed = true;
            }
            if ui.button("Tandem").on_hover_text("Two counter-rotating rotors, fore and aft").clicked() {
                r.rotors = vec![RotorMount { name: "Front rotor".into(), x: -ring, ..Default::default() }, RotorMount { name: "Rear rotor".into(), x: ring, clockwise: true, ..Default::default() }];
                changed = true;
            }
            if ui.button("Coaxial").on_hover_text("Two counter-rotating rotors on one axis. Their mutual interference is not modelled").clicked() {
                r.rotors = vec![RotorMount { name: "Upper rotor".into(), z: 0.15 * r.blade.radius, ..Default::default() }, RotorMount { name: "Lower rotor".into(), clockwise: true, ..Default::default() }];
                changed = true;
            }
            for (name, n, offset) in [("Tri", 3usize, 60.0), ("Quad X", 4, 45.0), ("Hexa", 6, 0.0), ("Octo", 8, 22.5)] {
                if ui.button(name).on_hover_text("Evenly spaced rotors on the current radius, alternating spin direction").clicked() {
                    r.rotors = rotor::ring_layout(n, ring, offset);
                    changed = true;
                }
            }
        });
        ui.label(RichText::new("These only fill in positions. Any number of rotors can be placed anywhere below.").color(th.muted).size(12.0));
        theme::section(ui, &th, "Rotors");
        let mut remove = None;
        let count = r.rotors.len();
        for (i, m) in r.rotors.iter_mut().enumerate() {
            egui::CollapsingHeader::new(format!("{}  ({})", m.name, if m.clockwise { "clockwise" } else { "counter-clockwise" })).id_salt(("rotor", i)).default_open(count <= 2).show(ui, |ui| {
                changed |= grid(ui, &th, &format!("g_rotor{}", i), |g| {
                    g.text("Name", &mut m.name, "");
                    g.num("x (aft)", &mut m.x, 1.0, "m", 3, "Hub position in the layout axes, positive towards the tail. The centre of gravity of each mass case is entered in the same axes");
                    g.num("y (right)", &mut m.y, 1.0, "m", 3, "");
                    g.num("z (up)", &mut m.z, 1.0, "m", 3, "Used for the drawing only");
                    g.check("Turns clockwise", &mut m.clockwise, "Seen from above");
                });
                if count > 1 && ui.button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            r.rotors.remove(i);
            changed = true;
        }
        if ui.button(format!("{}  Add rotor", icon::ADD)).clicked() {
            r.rotors.push(RotorMount { name: format!("Rotor {}", r.rotors.len() + 1), ..Default::default() });
            changed = true;
        }
        ui.add_space(6.0);
        note(ui, &th, th.info, icon::INFO, "All rotors share one blade design, one speed and one control type, and each is analysed as an isolated rotor. A rotor of a different design (a tail rotor, a pusher propeller) cannot be added, and interference between rotors is not computed.");
        changed
    }

    fn edit_arms(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let r = &mut self.project.rotor;
        theme::section(ui, &th, "Arms");
        changed |= grid(ui, &th, "g_arm_on", |g| {
            g.check("Rotors are carried on arms", &mut r.arm.enabled, "Checks the arm tubes for strength and resonance. Switch off for rotors on a mast or directly on the body");
        });
        if !r.arm.enabled {
            return changed;
        }
        theme::section(ui, &th, "Arm tube");
        changed |= grid(ui, &th, "g_arm", |g| {
            g.num("Outer diameter", &mut r.arm.outer_diameter, 1000.0, "mm", 1, "");
            g.num("Wall thickness", &mut r.arm.wall_thickness, 1000.0, "mm", 2, "");
            g.sci("Elastic modulus", &mut r.arm.e_modulus, "Pa", "");
            g.num("Density", &mut r.arm.density, 1.0, "kg/m3", 0, "");
            g.num("Allowable stress", &mut r.arm.allowable_stress, 1.0e-6, "MPa", 0, "Checked against the von Mises stress at the arm root times the ultimate factor");
        });
        theme::section(ui, &th, "Ends");
        changed |= grid(ui, &th, "g_arm_ends", |g| {
            g.num("Mass at the arm tip", &mut r.arm.motor_mass, 1.0, "kg", 3, "Motor, propeller and speed controller");
            g.num("Centre body radius", &mut r.arm.hub_radius, 1000.0, "mm", 0, "The arm is clamped at this radius");
        });
        let (i, l) = r.longest_arm();
        theme::section(ui, &th, "Longest arm (derived)");
        grid(ui, &th, "g_arm_info", |g| {
            g.info("Rotor", r.rotors.get(i).map(|m| m.name.clone()).unwrap_or_default());
            g.info("Free length", format!("{:.3} m", l));
            g.info("Tube mass", format!("{:.3} kg", r.arm.mass_per_length() * l));
            if l > 1e-3 {
                g.info("First bending frequency", format!("{:.1} Hz", r.arm.frequency(l)));
            }
        });
        changed
    }

    fn edit_rotor_envelope(&mut self, ui: &mut Ui) -> bool {
        let th = self.th;
        let mut changed = false;
        let r = &mut self.project.rotor;
        let collective = r.control == RotorControl::CollectiveCyclic;
        let several = r.rotors.len() > 1;
        let v = &mut r.envelope;
        theme::section(ui, &th, "Generated cases");
        changed |= grid(ui, &th, "g_renv_std", |g| {
            g.check("Generate the standard cases", &mut v.standard_cases, "Hover, forward flight, manoeuvre, gust and the special cases below, for every mass case and altitude. Switch off to analyse only your own load cases");
        });
        theme::section(ui, &th, "Speed and altitude");
        changed |= grid(ui, &th, "g_renv_speed", |g| {
            g.num("Maximum level speed VH", &mut v.v_max, 1.0, "m/s", 1, "True airspeed. 0 leaves out the forward-flight cases");
            g.num("Never-exceed speed", &mut v.vne_factor, 1.0, "x VH", 2, "Adds a 1 g case at this multiple of VH. 1 or less adds none");
            g.num("Maximum altitude", &mut v.max_altitude, 1.0, "m", 0, "");
            g.int("Altitude stations", &mut v.altitude_stations, 1..=12, "Sea level plus stations up to the maximum altitude");
            g.num("Airframe drag area", &mut v.drag_area, 1.0, "m2", 4, "Equivalent flat-plate area. Sets the rotor tilt and thrust in forward flight");
        });
        theme::section(ui, &th, "Load factors and gust");
        changed |= grid(ui, &th, "g_renv_n", |g| {
            g.num("Maximum load factor", &mut v.n_max, 1.0, "g", 2, "");
            g.num("Minimum load factor", &mut v.n_min, 1.0, "g", 2, "");
            g.num("Vertical gust", &mut v.gust_w, 1.0, "m/s", 1, "Sharp-edged, applied with the controls held at their trim position");
            g.num("Ultimate factor", &mut v.ultimate_factor, 1.0, "", 2, "Factor of safety on limit load");
        });
        theme::section(ui, &th, "Special cases");
        changed |= grid(ui, &th, "g_renv_special", |g| {
            if several {
                g.num("Control thrust demand", &mut v.control_fraction, 100.0, "% of trim", 0, "Thrust change one rotor sees at full roll, pitch or yaw control. 0 adds no control cases");
                g.check("One rotor inoperative", &mut v.rotor_out, "Redistributes the thrust over the remaining rotors so that thrust, roll and pitch balance. A case is added for every layout in which that is possible; yaw is not balanced");
            }
            if collective {
                g.num("Overspeed", &mut v.overspeed, 1.0, "x nominal", 2, "Rotor overspeed case");
            }
        });
        changed
    }

    pub(super) fn rotor_case_card(&mut self, ui: &mut Ui) {
        let th = self.th;
        let Some((res, id)) = self.rotor_current() else { return };
        let Some(c) = res.rotor.as_ref().and_then(|r| r.case(id)) else { return };
        theme::section(ui, &th, &format!("Selected load case  LC{}", c.id));
        ui.label(RichText::new(format!("{}  -  {}", c.def.label, c.def.mass_name)).font(theme::bold(13.0)));
        grid(ui, &th, "g_rotor_case", |g| {
            g.info("Altitude", format!("{:.0} m", c.def.altitude));
            g.info("Airspeed", format!("{:.1} m/s   (advance ratio {:.3})", c.def.speed, c.mu));
            g.info("Load factor", format!("{:+.2} g", c.def.nz));
            if c.def.gust != 0.0 {
                g.info("Vertical gust", format!("{:+.1} m/s", c.def.gust));
            }
            if !c.def.rotor.is_empty() {
                g.info("Rotor", c.def.rotor.clone());
            }
            g.info("Rotor speed", format!("{:.0} rpm   (tip Mach {:.3})", c.rpm, c.tip_mach));
            g.info("Thrust", format!("{}   (demand {})", force_text(c.thrust), force_text(c.thrust_demand)));
            if c.capped {
                g.info("Load factor reached", format!("{:+.2} g", c.nz_reached));
            }
            g.info("Shaft power", power_text(c.power));
            g.info("Collective", format!("{:.2} deg", c.collective_deg));
            if c.cyclic_1c_deg != 0.0 || c.cyclic_1s_deg != 0.0 {
                g.info("Cyclic 1c / 1s", format!("{:+.2} / {:+.2} deg", c.cyclic_1c_deg, c.cyclic_1s_deg));
            }
            g.info("Blade loading CT / sigma", format!("{:.3}", c.ct_sigma));
            if c.figure_of_merit.is_finite() {
                g.info("Figure of merit", format!("{:.3}", c.figure_of_merit));
            }
            g.info("Coning", format!("{:.2} deg", c.coning_deg));
            g.info("Peak tip deflection", format!("{:.1} mm", c.tip_deflection * 1000.0));
            g.info("Centrifugal force at root", force_text(c.cf_root));
            g.info("Hub moment (1/rev)", format!("{} N m", sig(c.hub_moment)));
            g.info("Minimum blade margin", format!("{:+.2}", c.min_margin));
            if let Some(a) = &c.arm {
                g.info("Arm root stress", format!("{:.1} MPa", a.stress / 1.0e6));
                g.info("Arm margin", format!("{:+.2}", a.margin));
            }
        });
        if c.limited {
            note(ui, &th, th.warn, icon::WARNING, "Thrust-limited: the rotor cannot deliver the thrust this case demands, so the point cannot be flown. It is excluded from the blade load envelope.");
        } else if c.capped {
            note(ui, &th, th.warn, icon::WARNING, &format!("Rotor-limited: the rotor cannot deliver {:+.2} g here. The case is solved at the {:+.2} g it reaches, which is the hardest the blades can be loaded in this condition, and it stays in the loads envelope.", c.def.nz, c.nz_reached));
        } else if c.stall_frac > 0.1 {
            note(ui, &th, th.info, icon::INFO, &format!("{:.0} % of the disc is beyond the section maximum lift in this case. Loads in stalled regions are indicative.", c.stall_frac * 100.0));
        }
    }

    pub(super) fn rotor_case_table(&mut self, ui: &mut Ui) {
        let th = self.th;
        let Some(res) = self.results.clone() else {
            ui.add_space(12.0);
            ui.label(RichText::new("No load cases yet. Run the envelope (F5).").color(th.muted));
            return;
        };
        let Some(r) = res.rotor.as_ref() else { return };
        // Order: filter, then sort. Rebuilt every frame; the list is short.
        let critical: std::collections::HashSet<usize> = if self.critical_only { r.critical_case_ids().into_iter().collect() } else { Default::default() };
        let filter = self.case_filter.to_lowercase();
        let mut order: Vec<usize> = (0..r.cases.len())
            .filter(|&i| {
                let c = &r.cases[i];
                if self.critical_only && !critical.contains(&c.id) {
                    return false;
                }
                let hay = format!("lc{} {} {} {} {}", c.id, c.def.label, c.def.kind.name(), c.def.mass_name, c.def.rotor).to_lowercase();
                filter.split_whitespace().all(|t| hay.contains(t))
            })
            .collect();
        let key = self.sort_key;
        let value = |i: usize| -> f64 {
            let c = &r.cases[i];
            match key {
                SortKey::Id => c.id as f64,
                SortKey::Altitude => c.def.altitude,
                SortKey::Veas => c.def.speed,
                SortKey::Nz => c.def.nz,
                SortKey::RootShear => c.thrust,
                SortKey::RootBending => c.bend_max.iter().zip(&c.bend_min).map(|(a, b)| a.abs().max(b.abs())).fold(0.0, f64::max),
                SortKey::RootTorque => c.power,
                SortKey::TipDeflection => c.tip_deflection,
                SortKey::Margin => {
                    if c.limited || !c.min_margin.is_finite() {
                        f64::INFINITY
                    } else {
                        c.min_margin
                    }
                }
            }
        };
        order.sort_by(|&a, &b| value(a).partial_cmp(&value(b)).unwrap_or(std::cmp::Ordering::Equal));
        if self.sort_desc {
            order.reverse();
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon::SEARCH).font(theme::icon_font(13.0)).color(th.muted));
            ui.add(egui::TextEdit::singleline(&mut self.case_filter).hint_text("Filter: gust hover ...").desired_width(220.0));
            ui.checkbox(&mut self.critical_only, "Envelope-governing cases only");
            ui.label(RichText::new(format!("{} of {} shown.  Click a row to select the case, a column header to sort.", order.len(), r.cases.len())).color(th.muted).size(12.0));
        });
        let current = self.current_case;
        let mut select = None;
        let mut sort_click = None;
        let (sort_key, sort_desc) = (self.sort_key, self.sort_desc);
        let has_arms = r.cases.iter().any(|c| c.arm.is_some());
        let columns: [(&str, f32, Option<SortKey>); 16] = [
            ("LC", 44.0, Some(SortKey::Id)),
            ("Case", 150.0, None),
            ("Type", 78.0, None),
            ("Mass case", 120.0, None),
            ("Alt [m]", 58.0, Some(SortKey::Altitude)),
            ("V [m/s]", 60.0, Some(SortKey::Veas)),
            ("nz [g]", 54.0, Some(SortKey::Nz)),
            ("Speed [rpm]", 82.0, None),
            ("Thrust [N]", 82.0, Some(SortKey::RootShear)),
            ("Power [W]", 82.0, Some(SortKey::RootTorque)),
            ("Coll [deg]", 70.0, None),
            ("Blade M [N m]", 96.0, Some(SortKey::RootBending)),
            ("Tip defl [mm]", 88.0, Some(SortKey::TipDeflection)),
            ("Blade MS", 68.0, Some(SortKey::Margin)),
            ("Arm MS", 62.0, None),
            ("Flags", 170.0, None),
        ];
        let mut table = TableBuilder::new(ui).striped(true).resizable(true).sense(Sense::click()).cell_layout(egui::Layout::left_to_right(egui::Align::Center)).min_scrolled_height(0.0);
        for (i, (_, w, _)) in columns.iter().enumerate() {
            table = table.column(if i + 1 == columns.len() { Column::remainder().at_least(*w) } else { Column::initial(*w).at_least(36.0) });
        }
        table
            .header(22.0, |mut header| {
                for (name, _, key) in columns {
                    header.col(|ui| {
                        let arrow = if key.is_some() && key == Some(sort_key) { if sort_desc { "  v" } else { "  ^" } } else { "" };
                        let text = RichText::new(format!("{}{}", name, arrow)).font(theme::bold(12.0));
                        if let Some(k) = key {
                            if ui.add(egui::Label::new(text).sense(Sense::click())).on_hover_text("Sort by this column").clicked() {
                                sort_click = Some(k);
                            }
                        } else {
                            ui.label(text);
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(20.0, order.len(), |mut row| {
                    let c = &r.cases[order[row.index()]];
                    row.set_selected(current == Some(c.id));
                    let ms_color = |m: f64, dead: bool| {
                        if dead || !m.is_finite() {
                            th.muted
                        } else if m < 0.0 {
                            th.error
                        } else if m < 0.1 {
                            th.warn
                        } else {
                            th.text
                        }
                    };
                    let peak = c.bend_max.iter().zip(&c.bend_min).map(|(a, b)| a.abs().max(b.abs())).fold(0.0, f64::max);
                    let mut flags = String::new();
                    if c.limited {
                        flags.push_str("thrust-limited (not flyable)");
                    } else if c.capped {
                        flags.push_str(&format!("rotor-limited, reaches {:+.2} g", c.nz_reached));
                    } else if c.stall_frac > 0.1 {
                        flags.push_str(&format!("{:.0} % of disc stalled", c.stall_frac * 100.0));
                    }
                    if !c.def.rotor.is_empty() {
                        if !flags.is_empty() {
                            flags.push_str("   ");
                        }
                        flags.push_str(&c.def.rotor);
                    }
                    let arm = c.arm.as_ref();
                    let cells: [(String, Color32); 16] = [
                        (format!("{}", c.id), th.muted),
                        (c.def.label.clone(), th.text),
                        (c.def.kind.name().into(), th.text),
                        (c.def.mass_name.clone(), th.text),
                        (format!("{:.0}", c.def.altitude), th.text),
                        (format!("{:.1}", c.def.speed), th.text),
                        (format!("{:+.2}", c.def.nz), th.text),
                        (format!("{:.0}", c.rpm), th.text),
                        (sig(c.thrust), th.text),
                        (sig(c.power), th.text),
                        (format!("{:.2}", c.collective_deg), th.text),
                        (sig(peak), th.text),
                        (format!("{:.1}", c.tip_deflection * 1000.0), th.text),
                        (if c.min_margin.is_finite() { format!("{:+.2}", c.min_margin) } else { "-".into() }, ms_color(c.min_margin, c.limited)),
                        (arm.map(|a| format!("{:+.2}", a.margin)).unwrap_or_else(|| if has_arms { "-".into() } else { "n/a".into() }), arm.map(|a| ms_color(a.margin, c.limited)).unwrap_or(th.muted)),
                        (flags, th.muted),
                    ];
                    for (text, color) in cells {
                        row.col(|ui| {
                            ui.add(egui::Label::new(RichText::new(text).color(color).size(12.5)).selectable(false).truncate());
                        });
                    }
                    if row.response().clicked() {
                        select = Some(c.id);
                    }
                });
            });
        if let Some(id) = select {
            self.current_case = Some(id);
            if let Some(c) = r.case(id) {
                self.station = c.min_margin_node;
            }
        }
        if let Some(k) = sort_click {
            if self.sort_key == k {
                self.sort_desc = !self.sort_desc;
            } else {
                self.sort_key = k;
                self.sort_desc = matches!(k, SortKey::RootBending | SortKey::RootShear | SortKey::RootTorque | SortKey::TipDeflection | SortKey::Nz);
            }
        }
    }
}
