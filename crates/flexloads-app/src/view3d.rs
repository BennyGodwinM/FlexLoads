//! 3D viewport: the aircraft with its deformed wing, result contours, mode shapes and air loads.
//!
//! A small software renderer: orthographic camera, flat-shaded quads sorted back to front
//! (painter's algorithm) and drawn with egui's polygon painter. A few hundred panels are plenty
//! for a stick-model aircraft, so no GPU pipeline is needed.

use crate::app::{Action, App, Contour, ViewPreset};
use crate::theme::{self, icon, Theme};
use eframe::egui::{self, Align2, Color32, FontId, PointerButton, Pos2, Rect, Rounding, Sense, Shape, Stroke, Ui, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

mod rotor_scene;

type P3 = [f32; 3];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: P3) -> P3 {
    let l = dot(a, a).sqrt().max(1e-9);
    [a[0] / l, a[1] / l, a[2] / l]
}

struct Quad {
    p: [P3; 4],
    color: Color32,
    /// Part of a closed body (fuselage, nacelle): faces pointing away from the camera are skipped.
    closed: bool,
    edge: bool,
}

struct Seg {
    a: P3,
    b: P3,
    color: Color32,
    width: f32,
}

/// One spanwise station of the (deformed) wing.
#[derive(Clone, Copy)]
struct Station {
    y: f32,
    chord: f32,
    xle: f32,
    xea: f32,
    w: f32,
    tw: f32,
    val: f32,
}

impl Station {
    fn point(&self, f: f32, side: f32) -> P3 {
        let x = self.xle + f * self.chord;
        [x, side * self.y, self.w - (x - self.xea) * self.tw]
    }
    fn lerp(a: &Station, b: &Station, t: f32) -> Station {
        let l = |p: f32, q: f32| p + (q - p) * t;
        Station { y: l(a.y, b.y), chord: l(a.chord, b.chord), xle: l(a.xle, b.xle), xea: l(a.xea, b.xea), w: l(a.w, b.w), tw: l(a.tw, b.tw), val: l(a.val, b.val) }
    }
}

struct Legend {
    title: String,
    min: f32,
    max: f32,
    reversed: bool,
}

fn tube(quads: &mut Vec<Quad>, rings: &[(f32, f32, f32, f32)], segments: usize, color: Color32, edge: bool) {
    // rings: (x, centre y, centre z, radius)
    for j in 0..rings.len() - 1 {
        for s in 0..segments {
            let pt = |ring: (f32, f32, f32, f32), k: usize| {
                let a = TAU * k as f32 / segments as f32;
                [ring.0, ring.1 + ring.3 * a.cos(), ring.2 + ring.3 * a.sin()]
            };
            quads.push(Quad { p: [pt(rings[j], s), pt(rings[j + 1], s), pt(rings[j + 1], s + 1), pt(rings[j], s + 1)], color, closed: true, edge });
        }
    }
    // End caps (triangle fans), wound so that their normals point out of the body.
    let (first, last) = (rings[0], rings[rings.len() - 1]);
    for s in 0..segments {
        let pt = |ring: (f32, f32, f32, f32), k: usize| {
            let a = TAU * k as f32 / segments as f32;
            [ring.0, ring.1 + ring.3 * a.cos(), ring.2 + ring.3 * a.sin()]
        };
        let (cf, cl) = ([first.0, first.1, first.2], [last.0, last.1, last.2]);
        quads.push(Quad { p: [cf, pt(first, s), pt(first, s + 1), pt(first, s + 1)], color, closed: true, edge: false });
        quads.push(Quad { p: [cl, pt(last, s + 1), pt(last, s), pt(last, s)], color, closed: true, edge: false });
    }
}

impl App {
    pub fn view3d(&mut self, ui: &mut Ui) {
        if self.is_rotor() {
            return self.view3d_rotor(ui);
        }
        let th = self.th;
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        theme::gradient_rect(&painter, rect, th.view_top, th.view_bottom);

        // ---- camera interaction ---------------------------------------------------------------
        if resp.dragged_by(PointerButton::Primary) {
            let d = resp.drag_delta();
            self.view.yaw -= d.x * 0.008;
            self.view.pitch = (self.view.pitch + d.y * 0.008).clamp(-FRAC_PI_2, FRAC_PI_2);
        }
        if resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) {
            self.view.pan += resp.drag_delta();
        }
        if resp.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            self.view.zoom = (self.view.zoom * (scroll * 0.0025).exp() * pinch).clamp(0.2, 14.0);
        }
        if resp.double_clicked() || self.view.fit {
            self.view.zoom = 1.0;
            self.view.pan = Vec2::ZERO;
            self.view.fit = false;
        }

        // ---- what to show ----------------------------------------------------------------------
        let results = self.results.clone().filter(|_| !self.stale);
        let case = results.as_ref().and_then(|r| self.current_case.and_then(|id| r.case(id)));
        let p = &self.project;
        let g = &p.wing;
        let n = results.as_ref().map(|r| r.mesh().n).unwrap_or(p.settings.strips.clamp(4, 80));
        let semi = g.semi_span() as f32;
        let time = ui.input(|i| i.time) as f32;
        let contour = self.view.contour;

        let mut defl = vec![0.0f32; n + 1];
        let mut twist = vec![0.0f32; n + 1];
        let mut value = vec![f32::NAN; n + 1];
        let mut legend: Option<Legend> = None;
        let mut mode_note = String::new();

        if contour == Contour::Mode {
            if let Some(res) = &results {
                let fuel = case.map(|c| c.case.wing_fuel).unwrap_or_else(|| res.project().mass_cases.first().map(|m| m.wing_fuel).unwrap_or(0.0));
                let mesh = res.mesh();
                if let Ok(modes) = res.solver.mass(fuel).modes(mesh, res.project().settings.modes) {
                    let m = self.view.mode_index.min(modes.omega.len().saturating_sub(1));
                    let mut peak = 1e-12f64;
                    for k in 1..=n {
                        let (w, ph, t) = (modes.phi[(3 * (k - 1), m)], modes.phi[(3 * (k - 1) + 1, m)], modes.phi[(3 * (k - 1) + 2, m)]);
                        let a = mesh.cos_l * t - mesh.sin_l * ph;
                        defl[k] = w as f32;
                        twist[k] = a as f32;
                        peak = peak.max(w.abs()).max((a * mesh.chord_node[k] * 0.5).abs());
                    }
                    let phase = if self.view.animate { (TAU * 0.7 * time).sin() } else { 1.0 };
                    let amp = 0.12 * semi * self.view.deform_scale.min(3.0) / peak as f32;
                    for k in 0..=n {
                        value[k] = (defl[k] / peak as f32).abs();
                        defl[k] *= amp * phase;
                        twist[k] *= amp * phase;
                    }
                    legend = Some(Legend { title: format!("Mode {} shape (normalised)", m + 1), min: 0.0, max: 1.0, reversed: false });
                    mode_note = format!("Normal mode {} of {}:  {:.2} Hz   (wing fuel {:.0} kg)", m + 1, modes.omega.len(), modes.omega[m] / std::f64::consts::TAU, fuel);
                }
            }
        } else if let Some(c) = case {
            let mut s = if self.view.deform { self.view.deform_scale } else { 0.0 };
            if self.view.animate {
                s *= 0.5 - 0.5 * (TAU * 0.5 * time).cos();
            }
            let strip_to_node = |v: &[f64], k: usize| -> f64 {
                if k == 0 {
                    v[0]
                } else if k >= v.len() {
                    v[v.len() - 1]
                } else {
                    0.5 * (v[k - 1] + v[k])
                }
            };
            for k in 0..=n {
                defl[k] = (c.deflection[k] as f32) * s;
                twist[k] = (c.node_twist[k] as f32) * s;
                value[k] = match contour {
                    Contour::Deflection => c.deflection[k],
                    Contour::Twist => c.node_twist[k].to_degrees(),
                    Contour::Lift => strip_to_node(&c.cl_section, k),
                    Contour::Shear => c.shear[k] / 1000.0,
                    Contour::Bending => c.bending[k] / 1000.0,
                    Contour::Torque => c.torque[k] / 1000.0,
                    Contour::Margin => c.margin[k],
                    Contour::None | Contour::Mode => f64::NAN,
                } as f32;
            }
            if contour != Contour::None {
                let finite: Vec<f32> = value.iter().cloned().filter(|v| v.is_finite()).collect();
                if !finite.is_empty() {
                    let (mut lo, mut hi) = finite.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
                    if contour == Contour::Margin {
                        hi = hi.min(2.0);
                        lo = lo.min(0.0);
                    }
                    if hi - lo < 1e-9 {
                        hi = lo + 1.0;
                    }
                    legend = Some(Legend { title: contour.label().to_string(), min: lo, max: hi, reversed: contour == Contour::Margin });
                }
            }
        }

        let stations: Vec<Station> = (0..=n)
            .map(|k| {
                let eta = k as f64 / n as f64;
                Station { y: eta as f32 * semi, chord: g.chord(eta) as f32, xle: g.x_le(eta) as f32, xea: g.x_ea(eta) as f32, w: defl[k], tw: twist[k], val: value[k] }
            })
            .collect();
        let flat: Vec<Station> = stations.iter().map(|s| Station { w: 0.0, tw: 0.0, ..*s }).collect();
        let at_eta = |list: &[Station], eta: f32| -> Station {
            let x = (eta.clamp(0.0, 1.0)) * n as f32;
            let k = (x.floor() as usize).min(n - 1);
            Station::lerp(&list[k], &list[k + 1], x - k as f32)
        };

        // ---- build the scene -------------------------------------------------------------------
        let wing_col = if th.dark { Color32::from_rgb(0xb9, 0xc4, 0xd4) } else { Color32::from_rgb(0xdd, 0xe4, 0xee) };
        let box_col = if th.dark { Color32::from_rgb(0x8f, 0xa3, 0xbd) } else { Color32::from_rgb(0xb8, 0xc8, 0xdc) };
        let body_col = if th.dark { Color32::from_rgb(0xa9, 0xb1, 0xbd) } else { Color32::from_rgb(0xec, 0xef, 0xf3) };
        let ail_col = Color32::from_rgb(0xf2, 0x9e, 0x3d);
        let mass_col = if th.dark { Color32::from_rgb(0x7c, 0x86, 0x95) } else { Color32::from_rgb(0x9a, 0xa5, 0xb4) };
        let color_of = |v: f32, lg: &Legend| {
            let t = ((v - lg.min) / (lg.max - lg.min)).clamp(0.0, 1.0);
            theme::rainbow(if lg.reversed { 1.0 - t } else { t })
        };

        let mut quads: Vec<Quad> = Vec::with_capacity(900);
        let mut segs: Vec<Seg> = Vec::new();

        let st = &p.structure;
        let (front, rear) = if st.mode == flexloads_core::model::StructureMode::WingBox {
            let f = (g.elastic_axis_frac - 0.45 * st.box_chord_frac).clamp(0.06, 0.5);
            (f as f32, ((f + st.box_chord_frac).min(0.85)) as f32)
        } else {
            (0.15, 0.65)
        };
        for i in 0..n {
            let (a, b) = (&stations[i], &stations[i + 1]);
            let eta_mid = (i as f64 + 0.5) / n as f64;
            let aileron = p.aileron.enabled && eta_mid >= p.aileron.eta_inboard && eta_mid <= p.aileron.eta_outboard;
            let hinge = 1.0 - p.aileron.chord_frac as f32;
            let mut cuts = vec![0.0, front, rear];
            if aileron && hinge > rear + 0.02 {
                cuts.push(hinge);
            }
            cuts.push(1.0);
            let v = 0.5 * (a.val + b.val);
            for c in 0..cuts.len() - 1 {
                let (f0, f1) = (cuts[c], cuts[c + 1]);
                let is_aileron = aileron && f0 >= hinge - 1e-4;
                let color = match &legend {
                    Some(lg) if v.is_finite() => color_of(v, lg),
                    Some(_) => th.muted,
                    None if is_aileron => ail_col,
                    None if c == 1 => box_col,
                    None => wing_col,
                };
                for side in [1.0f32, -1.0] {
                    quads.push(Quad { p: [a.point(f0, side), b.point(f0, side), b.point(f1, side), a.point(f1, side)], color, closed: false, edge: self.view.edges });
                }
            }
        }

        // Fuselage, tail surfaces.
        let t = &p.tail;
        let (fl, fd, apex) = (t.fuselage_length as f32, t.fuselage_diameter as f32, t.wing_apex_x as f32);
        let zc = 0.22 * fd;
        let mut x_min = 0.0f32;
        let mut x_max = stations.iter().map(|s| s.xle + s.chord).fold(0.0, f32::max);
        if fl > 0.5 && fd > 0.05 {
            let r0 = 0.5 * fd;
            let mut rings = Vec::new();
            let nr = 18;
            for j in 0..=nr {
                let s = j as f32 / nr as f32;
                let (radius, lift) = if s < 0.14 {
                    let u = 1.0 - s / 0.14;
                    (r0 * (1.0 - u * u).max(0.0).sqrt().max(0.04), -0.12 * r0 * u * u)
                } else if s > 0.68 {
                    let u = (s - 0.68) / 0.32;
                    (r0 * (1.0 - 0.86 * u * u), 0.75 * r0 * u * u)
                } else {
                    (r0, 0.0)
                };
                rings.push((-apex + s * fl, 0.0, zc + lift, radius));
            }
            tube(&mut quads, &rings, 14, body_col, false);
            x_min = -apex;
            x_max = x_max.max(fl - apex);

            if t.area > 0.01 {
                // Horizontal tail: aspect ratio 4.5, taper 0.45, aerodynamic centre at the tail arm.
                let x_ac = (g.x_le_mac() + 0.25 * g.mac() + t.arm) as f32;
                let (ar, lam) = (4.5f32, 0.45f32);
                let bt = (ar * t.area as f32).sqrt();
                let cr = 2.0 * t.area as f32 / (bt * (1.0 + lam));
                let sweep = ((g.sweep_qc_deg as f32 + 6.0).clamp(0.0, 40.0)).to_radians();
                let x0 = x_ac - 0.35 * cr;
                let zt = zc + 0.25 * fd;
                for side in [1.0f32, -1.0] {
                    let (yt, xt) = (side * 0.5 * bt, x0 + 0.5 * bt * sweep.tan());
                    quads.push(Quad { p: [[x0, 0.0, zt], [xt, yt, zt], [xt + lam * cr, yt, zt], [x0 + cr, 0.0, zt]], color: wing_col, closed: false, edge: true });
                }
                // Vertical fin.
                let sv = 0.8 * t.area as f32;
                let hv = (1.5 * sv).sqrt();
                let crv = 2.0 * sv / (hv * 1.4);
                let xv = x_ac - 0.45 * crv;
                let zv = zc + 0.3 * fd;
                let xtip = xv + hv * 0.75;
                quads.push(Quad { p: [[xv, 0.0, zv], [xtip, 0.0, zv + hv], [xtip + 0.4 * crv, 0.0, zv + hv], [xv + crv, 0.0, zv]], color: wing_col, closed: false, edge: true });
                x_max = x_max.max(xtip + 0.4 * crv).max(x0 + 0.5 * bt * sweep.tan() + lam * cr);
            }
        }

        // Point masses as nacelles under the wing.
        for pm in &p.point_masses {
            let s = at_eta(&stations, pm.eta as f32);
            let len = (0.9 * s.chord).max(0.3);
            let radius = ((pm.mass as f32 / (700.0 * len * PI)).sqrt()).clamp(0.07 * s.chord, 0.28 * s.chord);
            let xc = s.xea + pm.x_offset as f32;
            let zc_m = s.w - (xc - s.xea) * s.tw - radius - 0.04 * s.chord;
            for side in [1.0f32, -1.0] {
                let y = side * s.y;
                let rings = [
                    (xc - 0.55 * len, y, zc_m, 0.75 * radius),
                    (xc - 0.4 * len, y, zc_m, radius),
                    (xc + 0.2 * len, y, zc_m, radius),
                    (xc + 0.5 * len, y, zc_m, 0.45 * radius),
                ];
                tube(&mut quads, &rings, 8, mass_col, false);
                // Pylon.
                segs.push(Seg { a: [xc, y, zc_m + radius], b: [xc, y, s.w - (xc - s.xea) * s.tw], color: mass_col, width: 3.0 });
            }
        }

        // Undeformed outline, elastic axis, selected station, air-load vectors.
        let deformed = stations.iter().any(|s| s.w.abs() > 1e-6 || s.tw.abs() > 1e-7);
        if self.view.ghost && deformed {
            let ghost = th.muted.gamma_multiply(0.8);
            for side in [1.0f32, -1.0] {
                for k in 0..n {
                    for f in [0.0, 1.0] {
                        segs.push(Seg { a: flat[k].point(f, side), b: flat[k + 1].point(f, side), color: ghost, width: 1.0 });
                    }
                }
                segs.push(Seg { a: flat[n].point(0.0, side), b: flat[n].point(1.0, side), color: ghost, width: 1.0 });
            }
        }
        let ea_f = g.elastic_axis_frac as f32;
        for side in [1.0f32, -1.0] {
            for k in 0..n {
                segs.push(Seg { a: stations[k].point(ea_f, side), b: stations[k + 1].point(ea_f, side), color: th.accent.gamma_multiply(0.75), width: 1.2 });
            }
        }
        if case.is_some() && self.station <= n {
            let s = &stations[self.station];
            segs.push(Seg { a: s.point(0.0, 1.0), b: s.point(1.0, 1.0), color: th.error, width: 2.5 });
        }
        if self.view.arrows && contour != Contour::Mode {
            if let (Some(c), Some(res)) = (case, &results) {
                let dy = res.mesh().dy;
                let peak = c.lift.iter().fold(1e-9f64, |m, v| m.max(v.abs())) / dy;
                for i in 0..n {
                    let s = Station::lerp(&stations[i], &stations[i + 1], 0.5);
                    let len = (c.lift[i] / dy / peak) as f32 * 0.16 * semi;
                    for side in [1.0f32, -1.0] {
                        let a = s.point(0.25, side);
                        segs.push(Seg { a, b: [a[0], a[1], a[2] + len], color: th.ok, width: 1.6 });
                    }
                }
            }
        }

        // ---- camera and projection -------------------------------------------------------------
        let (az, el) = (self.view.yaw - FRAC_PI_2, self.view.pitch);
        let cam: P3 = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
        let right: P3 = [-az.sin(), az.cos(), 0.0];
        let up: P3 = cross(cam, right);
        let centre: P3 = [0.5 * (x_min + x_max), 0.0, zc * 0.5];
        let radius = (0.25 * (x_max - x_min).powi(2) + semi * semi).sqrt().max(1.0);
        // Fit the model's bounding box as the camera sees it, so that a top or front view
        // uses the pane as well as the isometric view does.
        let (mut ext_r, mut ext_u) = (1e-3f32, 1e-3f32);
        for &x in &[x_min, x_max] {
            for &y in &[-semi, semi] {
                for &z in &[-0.08 * semi, 0.22 * semi] {
                    let d: P3 = [x - centre[0], y - centre[1], z - centre[2]];
                    ext_r = ext_r.max((d[0] * right[0] + d[1] * right[1] + d[2] * right[2]).abs());
                    ext_u = ext_u.max((d[0] * up[0] + d[1] * up[1] + d[2] * up[2]).abs());
                }
            }
        }
        let _ = radius;
        let scale = 0.45 * (rect.width() / ext_r).min((rect.height() - 70.0) / ext_u) * self.view.zoom;
        let origin = rect.center() + self.view.pan;
        let project = |q: P3| -> Pos2 {
            let d = sub(q, centre);
            Pos2::new(origin.x + scale * dot(d, right), origin.y - scale * dot(d, up))
        };
        let depth = |q: P3| dot(sub(q, centre), cam);
        let light = unit([cam[0] + 0.5 * up[0] + 0.35 * right[0], cam[1] + 0.5 * up[1] + 0.35 * right[1], cam[2] + 0.5 * up[2] + 0.35 * right[2]]);

        let mut order: Vec<(f32, usize)> = Vec::with_capacity(quads.len());
        let mut normals: Vec<P3> = Vec::with_capacity(quads.len());
        for (i, q) in quads.iter().enumerate() {
            let nrm = unit(cross(sub(q.p[3], q.p[0]), sub(q.p[1], q.p[0])));
            normals.push(nrm);
            if q.closed && dot(nrm, cam) <= 0.0 {
                continue;
            }
            order.push((0.25 * (depth(q.p[0]) + depth(q.p[1]) + depth(q.p[2]) + depth(q.p[3])), i));
        }
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let edge_col = if th.dark { Color32::from_black_alpha(110) } else { Color32::from_black_alpha(70) };
        let mut shapes: Vec<Shape> = Vec::with_capacity(order.len() + segs.len());
        for (_, i) in order {
            let q = &quads[i];
            let lum = 0.60 + 0.40 * dot(normals[i], light).abs();
            let fill = theme::shade(q.color, lum);
            let pts: [Pos2; 4] = [project(q.p[0]), project(q.p[1]), project(q.p[2]), project(q.p[3])];
            // Plain triangles instead of a stroked polygon: no anti-aliasing seams between
            // neighbouring panels, and no mitre spikes when a panel is seen edge-on.
            let mut mesh = egui::Mesh::default();
            for pt in pts {
                mesh.colored_vertex(pt, fill);
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            shapes.push(Shape::mesh(mesh));
            if q.edge {
                for e in 0..4 {
                    let (a, b) = (pts[e], pts[(e + 1) % 4]);
                    if (b - a).length_sq() > 0.25 {
                        shapes.push(Shape::line_segment([a, b], Stroke::new(0.7_f32, edge_col)));
                    }
                }
            }
        }
        for s in &segs {
            shapes.push(Shape::line_segment([project(s.a), project(s.b)], Stroke::new(s.width, s.color)));
        }
        painter.extend(shapes);
        if self.view.arrows {
            // Arrow heads for the air-load vectors (drawn in screen space).
            for s in segs.iter().filter(|s| s.color == th.ok) {
                let (a, b) = (project(s.a), project(s.b));
                let d = b - a;
                if d.length() > 6.0 {
                    let u = d.normalized();
                    let nrm = Vec2::new(-u.y, u.x);
                    painter.add(Shape::convex_polygon(vec![b, b - u * 6.0 + nrm * 3.0, b - u * 6.0 - nrm * 3.0], th.ok, Stroke::NONE));
                }
            }
        }

        // ---- hover probe: nearest spanwise station ---------------------------------------------
        if let (Some(c), Some(pos)) = (case, resp.hover_pos()) {
            let mut best: Option<(f32, usize)> = None;
            for (k, s) in stations.iter().enumerate() {
                for side in [1.0f32, -1.0] {
                    let (le, te) = (project(s.point(0.0, side)), project(s.point(1.0, side)));
                    let ab = te - le;
                    let tt = ((pos - le).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    let d = (le + ab * tt - pos).length();
                    if d < 14.0 && best.map(|b| d < b.0).unwrap_or(true) {
                        best = Some((d, k));
                    }
                }
            }
            if let Some((_, k)) = best {
                let s = &stations[k];
                for side in [1.0f32, -1.0] {
                    painter.line_segment([project(s.point(0.0, side)), project(s.point(1.0, side))], Stroke::new(2.0_f32, th.accent));
                }
                let mut text = format!(
                    "Station {} of {}   y = {:.2} m ({:.0} %)\nDeflection {:.3} m   twist {:.2} deg\nShear {:.1} kN   bending {:.1} kN m   torque {:.1} kN m",
                    k,
                    n,
                    s.y,
                    100.0 * k as f32 / n as f32,
                    c.deflection[k],
                    c.node_twist[k].to_degrees(),
                    c.shear[k] / 1000.0,
                    c.bending[k] / 1000.0,
                    c.torque[k] / 1000.0
                );
                if c.margin[k].is_finite() {
                    text.push_str(&format!("\nMargin of safety {:+.2}", c.margin[k]));
                }
                let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), th.text);
                let mut box_rect = Rect::from_min_size(pos + Vec2::new(16.0, 16.0), galley.size() + Vec2::splat(12.0));
                if box_rect.max.x > rect.max.x {
                    box_rect = box_rect.translate(Vec2::new(-(box_rect.width() + 32.0), 0.0));
                }
                if box_rect.max.y > rect.max.y {
                    box_rect = box_rect.translate(Vec2::new(0.0, -(box_rect.height() + 32.0)));
                }
                painter.rect(box_rect, Rounding::same(4.0), th.panel, Stroke::new(1.0_f32, th.border));
                painter.galley(box_rect.min + Vec2::splat(6.0), galley, th.text);
                if resp.clicked() {
                    self.station = k;
                }
            }
        }

        // ---- overlays --------------------------------------------------------------------------
        let text_col = th.text;
        let mut y = rect.min.y + 12.0;
        let mut line = |text: String, font: FontId, color: Color32| {
            painter.text(Pos2::new(rect.min.x + 14.0, y), Align2::LEFT_TOP, text, font.clone(), color);
            y += font.size + 5.0;
        };
        line(self.project.name.clone(), theme::bold(15.0), text_col);
        if contour == Contour::Mode && !mode_note.is_empty() {
            line(mode_note, FontId::proportional(13.0), text_col);
        } else if let Some(c) = case {
            line(format!("LC{}  {}  -  {}", c.case.id, c.case.label, c.case.mass_name), FontId::proportional(13.0), text_col);
            line(
                format!("{:.0} m   {:.1} m/s EAS   Mach {:.3}   nz {:+.2} g   tip deflection {:.3} m   tip twist {:.2} deg", c.case.altitude, c.case.veas, c.mach, c.case.nz, c.tip_deflection, c.tip_twist_deg),
                FontId::proportional(12.5),
                th.muted,
            );
            if self.view.deform && (self.view.deform_scale - 1.0).abs() > 0.01 {
                line(format!("Deformation scaled x {:.1}", self.view.deform_scale), FontId::proportional(12.5), th.warn);
            }
        } else if self.results.is_some() && self.stale {
            line("The model changed since the last run. Press F5 to update the results.".into(), FontId::proportional(13.0), th.warn);
        } else if self.results.is_none() {
            line("Undeformed geometry. Press F5 (Run Envelope) to compute loads and deflections.".into(), FontId::proportional(13.0), th.muted);
        }

        // Colour legend.
        if let Some(lg) = &legend {
            let bar = Rect::from_min_size(Pos2::new(rect.max.x - 46.0, rect.center().y - 110.0), Vec2::new(16.0, 220.0));
            let steps = 22;
            for i in 0..steps {
                let t0 = i as f32 / steps as f32;
                let r = Rect::from_min_max(Pos2::new(bar.min.x, bar.max.y - (t0 + 1.0 / steps as f32) * bar.height()), Pos2::new(bar.max.x, bar.max.y - t0 * bar.height()));
                let t = t0 + 0.5 / steps as f32;
                painter.rect_filled(r, Rounding::ZERO, theme::rainbow(if lg.reversed { 1.0 - t } else { t }));
            }
            painter.rect_stroke(bar, Rounding::ZERO, Stroke::new(1.0_f32, th.border));
            for i in 0..=4 {
                let t = i as f32 / 4.0;
                let v = lg.min + t * (lg.max - lg.min);
                let yy = bar.max.y - t * bar.height();
                painter.line_segment([Pos2::new(bar.min.x - 4.0, yy), Pos2::new(bar.min.x, yy)], Stroke::new(1.0_f32, th.text));
                painter.text(Pos2::new(bar.min.x - 7.0, yy), Align2::RIGHT_CENTER, theme::eng(v as f64), FontId::proportional(12.0), th.text);
            }
            painter.text(Pos2::new(bar.max.x, bar.min.y - 10.0), Align2::RIGHT_BOTTOM, &lg.title, theme::bold(12.5), th.text);
        }

        // Axis triad.
        let o = Pos2::new(rect.min.x + 46.0, rect.max.y - 44.0);
        for (axis, name, color) in [([1.0, 0.0, 0.0], "X aft", th.error), ([0.0, 1.0, 0.0], "Y", th.ok), ([0.0, 0.0, 1.0], "Z up", th.info)] {
            let tip = o + Vec2::new(dot(axis, right), -dot(axis, up)) * 30.0;
            painter.line_segment([o, tip], Stroke::new(2.0_f32, color));
            painter.text(tip + (tip - o).normalized() * 9.0, Align2::CENTER_CENTER, name, FontId::proportional(11.0), color);
        }
        painter.text(
            Pos2::new(rect.center().x, rect.max.y - 10.0),
            Align2::CENTER_BOTTOM,
            "Drag: rotate    Right-drag: pan    Wheel: zoom    Double-click: fit    Hover the wing to probe a station",
            FontId::proportional(11.5),
            th.muted,
        );

        // Viewport toolbar.
        let bar = Rect::from_min_size(Pos2::new(rect.max.x - 10.0 - 11.0 * 28.0, rect.min.y + 8.0), Vec2::new(11.0 * 28.0, 28.0));
        let mut acts = Vec::new();
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bar), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                tool_bg(ui, &th, bar);
                for (glyph, tip, preset) in [
                    (icon::VIEW3D, "Isometric view", ViewPreset::Iso),
                    (icon::WING, "Top view", ViewPreset::Top),
                    (icon::AIRPLANE, "Front view", ViewPreset::Front),
                    (icon::TAIL, "Side view", ViewPreset::Side),
                    (icon::FIT, "Fit to window", ViewPreset::Fit),
                ] {
                    if theme::tool_button(ui, &th, glyph, tip, false).clicked() {
                        acts.push(Action::View(preset));
                    }
                }
                for (glyph, tip, flag) in [
                    (icon::LAYERS, "Deformed shape", &mut self.view.deform),
                    (icon::STRUCTURE, "Undeformed outline", &mut self.view.ghost),
                    (icon::TABLE, "Panel edges", &mut self.view.edges),
                    (icon::EXPORT, "Air-load vectors", &mut self.view.arrows),
                    (icon::PLAY, "Animate", &mut self.view.animate),
                ] {
                    if theme::tool_button(ui, &th, glyph, tip, *flag).clicked() {
                        *flag = !*flag;
                    }
                }
            });
        });
        self.actions.extend(acts);
    }
}

fn tool_bg(ui: &mut Ui, th: &Theme, bar: Rect) {
    ui.painter().rect(bar.expand(3.0), Rounding::same(5.0), th.panel.gamma_multiply(0.92), Stroke::new(1.0_f32, th.border));
}
