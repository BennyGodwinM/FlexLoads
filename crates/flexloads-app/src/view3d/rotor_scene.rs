//! 3D view of helicopters and multi-rotors: airframe, arms, rotors with blade load contours.

use super::{cross, dot, sub, tool_bg, tube, unit, Legend, Quad, Seg, P3};
use crate::app::{Action, App, Contour, ViewPreset};
use crate::theme::{self, icon};
use eframe::egui::{self, Align2, Color32, FontId, PointerButton, Pos2, Rect, Rounding, Sense, Shape, Stroke, Ui, Vec2};
use flexloads_core::model::VehicleKind;
use flexloads_core::rotor::HubType;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Closed frustum between two points (arms, masts, motors, the centre body).
fn frustum(quads: &mut Vec<Quad>, a: P3, b: P3, ra: f32, rb: f32, segments: usize, color: Color32) {
    let axis = unit(sub(b, a));
    let helper: P3 = if axis[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let u = unit(cross(axis, helper));
    let v = cross(axis, u);
    let pt = |c: P3, r: f32, k: usize| -> P3 {
        let (s, co) = (TAU * k as f32 / segments as f32).sin_cos();
        [c[0] + r * (co * u[0] + s * v[0]), c[1] + r * (co * u[1] + s * v[1]), c[2] + r * (co * u[2] + s * v[2])]
    };
    for k in 0..segments {
        quads.push(Quad { p: [pt(a, ra, k), pt(b, rb, k), pt(b, rb, k + 1), pt(a, ra, k + 1)], color, closed: true, edge: false });
        quads.push(Quad { p: [a, pt(a, ra, k), pt(a, ra, k + 1), pt(a, ra, k + 1)], color, closed: true, edge: false });
        quads.push(Quad { p: [b, pt(b, rb, k + 1), pt(b, rb, k), pt(b, rb, k)], color, closed: true, edge: false });
    }
}

impl App {
    pub(super) fn view3d_rotor(&mut self, ui: &mut Ui) {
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
        let results = self.results.clone().filter(|r| !self.stale && r.rotor.is_some());
        let rr = results.as_ref().and_then(|r| r.rotor.as_ref());
        let case = rr.and_then(|r| self.current_case.and_then(|id| r.case(id)));
        let p = &self.project;
        let sys = &p.rotor;
        let blade = &sys.blade;
        let multi = p.kind == VehicleKind::Multirotor;
        let rad = blade.radius.max(1e-3) as f32;
        let r0 = (blade.root_cutout.clamp(0.0, 0.9) as f32) * rad;
        let time = ui.input(|i| i.time) as f32;
        let contour = self.view.contour;
        let n = rr.map(|r| r.r_node.len().saturating_sub(1)).filter(|&n| n >= 2).unwrap_or(sys.elements.clamp(4, 60));
        let r_node: Vec<f32> = match rr {
            Some(r) if r.r_node.len() == n + 1 => r.r_node.iter().map(|&v| v as f32).collect(),
            _ => (0..=n).map(|k| r0 + (rad - r0) * k as f32 / n as f32).collect(),
        };
        let chord: Vec<f32> = r_node.iter().map(|&r| blade.section(r as f64).chord as f32).collect();

        let mut value = vec![f32::NAN; n + 1];
        let mut legend: Option<Legend> = None;
        if let Some(c) = case {
            let at = |v: &[f64], k: usize| v.get(k).copied().unwrap_or(f64::NAN);
            for (k, val) in value.iter_mut().enumerate() {
                *val = match contour {
                    Contour::Bending => at(&c.bend_max, k).abs().max(at(&c.bend_min, k).abs()),
                    Contour::Margin => at(&c.margin, k),
                    Contour::Shear => at(&c.strain, k) * 1.0e6,
                    Contour::Lift => {
                        if c.lift.is_empty() {
                            f64::NAN
                        } else if k == 0 {
                            c.lift[0]
                        } else if k >= c.lift.len() {
                            c.lift[c.lift.len() - 1]
                        } else {
                            0.5 * (c.lift[k - 1] + c.lift[k])
                        }
                    }
                    _ => f64::NAN,
                } as f32;
            }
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
                legend = Some(Legend { title: contour.rotor_label().to_string(), min: lo, max: hi, reversed: contour == Contour::Margin });
            }
        }
        let color_of = |v: f32, lg: &Legend| {
            let t = ((v - lg.min) / (lg.max - lg.min)).clamp(0.0, 1.0);
            theme::rainbow(if lg.reversed { 1.0 - t } else { t })
        };

        // Blade bending: schematic shape scaled to the computed tip deflection at each azimuth.
        let mut scale_w = if self.view.deform { self.view.deform_scale } else { 0.0 };
        if self.view.animate && case.is_none() {
            scale_w = 0.0;
        }
        let hingeless = blade.hub == HubType::Hingeless;
        let shape = |s: f32| if hingeless { 1.5 * s * s - 0.5 * s * s * s } else { s };
        let tip_at = |psi: f32| -> f32 {
            match case {
                Some(c) if !c.tip_psi.is_empty() => {
                    let m = c.tip_psi.len();
                    let t = psi.rem_euclid(TAU) / TAU * m as f32;
                    let i = (t.floor() as usize) % m;
                    let f = t - t.floor();
                    c.tip_psi[i] as f32 * (1.0 - f) + c.tip_psi[(i + 1) % m] as f32 * f
                }
                _ => 0.0,
            }
        };

        // ---- build the scene -------------------------------------------------------------------
        let blade_col = if th.dark { Color32::from_rgb(0xb9, 0xc4, 0xd4) } else { Color32::from_rgb(0xdd, 0xe4, 0xee) };
        let body_col = if th.dark { Color32::from_rgb(0xa9, 0xb1, 0xbd) } else { Color32::from_rgb(0xec, 0xef, 0xf3) };
        let arm_col = if th.dark { Color32::from_rgb(0x8f, 0xa3, 0xbd) } else { Color32::from_rgb(0xb8, 0xc8, 0xdc) };
        let dark_col = if th.dark { Color32::from_rgb(0x7c, 0x86, 0x95) } else { Color32::from_rgb(0x9a, 0xa5, 0xb4) };
        let outline = if th.dark { Color32::from_black_alpha(140) } else { Color32::from_black_alpha(90) };
        let mut quads: Vec<Quad> = Vec::with_capacity(1600);
        let mut segs: Vec<Seg> = Vec::new();

        let mounts: Vec<(P3, bool)> = if sys.rotors.is_empty() { vec![([0.0, 0.0, 0.0], false)] } else { sys.rotors.iter().map(|m| ([m.x as f32, m.y as f32, m.z as f32], m.clockwise)).collect() };
        let z_mean = mounts.iter().map(|m| m.0[2]).sum::<f32>() / mounts.len() as f32;
        let mut extent = 1.25 * rad;
        for (m, _) in &mounts {
            extent = extent.max(m[0].hypot(m[1]) + rad);
        }
        let z_low;
        if multi {
            let hub_r = (sys.arm.hub_radius as f32).max(0.04 * extent);
            let arm_r = (0.5 * sys.arm.outer_diameter as f32).max(0.008 * extent);
            let motor_h = 0.14 * rad;
            let zb = z_mean - motor_h;
            frustum(&mut quads, [0.0, 0.0, zb - 0.9 * hub_r], [0.0, 0.0, zb + 0.35 * hub_r], 0.85 * hub_r, hub_r, 16, body_col);
            for (m, _) in &mounts {
                if m[0].hypot(m[1]) > 1e-3 {
                    frustum(&mut quads, [0.0, 0.0, zb - 0.2 * hub_r], [m[0], m[1], m[2] - motor_h], arm_r, arm_r, 8, arm_col);
                }
                frustum(&mut quads, [m[0], m[1], m[2] - motor_h - arm_r], [m[0], m[1], m[2] - 0.02 * rad], (0.09 * rad).max(1.6 * arm_r), (0.08 * rad).max(1.4 * arm_r), 12, dark_col);
            }
            // Landing legs.
            for side in [1.0f32, -1.0] {
                let foot = zb - 2.4 * hub_r;
                segs.push(Seg { a: [0.0, side * 0.6 * hub_r, zb - 0.8 * hub_r], b: [0.0, side * 1.5 * hub_r, foot], color: dark_col, width: 2.5 });
                segs.push(Seg { a: [-1.4 * hub_r, side * 1.5 * hub_r, foot], b: [1.4 * hub_r, side * 1.5 * hub_r, foot], color: dark_col, width: 2.5 });
            }
            z_low = zb - 2.4 * hub_r;
        } else if mounts.len() == 1 {
            let m = mounts[0].0;
            let rc = 0.14 * rad;
            let zb = m[2] - 0.32 * rad;
            let rings = [
                (m[0] - 0.56 * rad, m[1], zb - 0.02 * rad, 0.03 * rad),
                (m[0] - 0.50 * rad, m[1], zb - 0.01 * rad, 0.08 * rad),
                (m[0] - 0.38 * rad, m[1], zb, 0.125 * rad),
                (m[0] - 0.22 * rad, m[1], zb, rc),
                (m[0] + 0.12 * rad, m[1], zb, rc),
                (m[0] + 0.28 * rad, m[1], zb + 0.02 * rad, 0.10 * rad),
                (m[0] + 0.42 * rad, m[1], zb + 0.05 * rad, 0.045 * rad),
                (m[0] + 1.16 * rad, m[1], zb + 0.09 * rad, 0.022 * rad),
            ];
            tube(&mut quads, &rings, 14, body_col, false);
            frustum(&mut quads, [m[0], m[1], zb + 0.9 * rc], [m[0], m[1], m[2] - 0.02 * rad], 0.022 * rad, 0.018 * rad, 8, dark_col);
            // Fin and tail rotor disc (not analysed, drawn for orientation).
            let (xt, zt) = (m[0] + 1.16 * rad, zb + 0.09 * rad);
            quads.push(Quad { p: [[xt - 0.14 * rad, m[1], zt], [xt - 0.02 * rad, m[1], zt + 0.24 * rad], [xt + 0.05 * rad, m[1], zt + 0.24 * rad], [xt + 0.02 * rad, m[1], zt]], color: body_col, closed: false, edge: true });
            let tr = 0.17 * rad;
            for k in 0..28 {
                let (a0, a1) = (TAU * k as f32 / 28.0, TAU * (k + 1) as f32 / 28.0);
                segs.push(Seg { a: [xt + tr * a0.cos(), m[1] + 0.03 * rad, zt + 0.08 * rad + tr * a0.sin()], b: [xt + tr * a1.cos(), m[1] + 0.03 * rad, zt + 0.08 * rad + tr * a1.sin()], color: th.muted, width: 1.0 });
            }
            // Skids.
            let zs = zb - 1.55 * rc;
            for side in [1.0f32, -1.0] {
                let y = m[1] + side * 0.95 * rc;
                segs.push(Seg { a: [m[0] - 0.36 * rad, y, zs], b: [m[0] + 0.16 * rad, y, zs], color: dark_col, width: 2.5 });
                for x in [-0.24f32, 0.06] {
                    segs.push(Seg { a: [m[0] + x * rad, y, zs], b: [m[0] + x * rad, m[1] + side * 0.6 * rc, zb - 0.75 * rc], color: dark_col, width: 2.0 });
                }
            }
            extent = extent.max(1.3 * rad);
            z_low = zs;
        } else {
            // Several rotors on one body: a plain fuselage spanning them, a pylon to each hub.
            let (x0, x1) = mounts.iter().fold((f32::MAX, f32::MIN), |a, m| (a.0.min(m.0[0]), a.1.max(m.0[0])));
            let y = mounts.iter().map(|m| m.0[1]).sum::<f32>() / mounts.len() as f32;
            let z_min = mounts.iter().map(|m| m.0[2]).fold(f32::MAX, f32::min);
            let rc = 0.14 * rad;
            let zb = z_min - 0.32 * rad;
            let rings = [
                (x0 - 0.50 * rad, y, zb - 0.01 * rad, 0.04 * rad),
                (x0 - 0.38 * rad, y, zb, 0.115 * rad),
                (x0 - 0.20 * rad, y, zb, rc),
                (x1 + 0.20 * rad, y, zb, rc),
                (x1 + 0.38 * rad, y, zb + 0.01 * rad, 0.10 * rad),
                (x1 + 0.50 * rad, y, zb + 0.02 * rad, 0.04 * rad),
            ];
            tube(&mut quads, &rings, 14, body_col, false);
            for (m, _) in &mounts {
                frustum(&mut quads, [m[0], y, zb + 0.5 * rc], [m[0], m[1], m[2] - 0.02 * rad], 0.03 * rad, 0.02 * rad, 8, dark_col);
            }
            let zs = zb - 1.55 * rc;
            let xm = 0.5 * (x0 + x1);
            for side in [1.0f32, -1.0] {
                let ys = y + side * 0.95 * rc;
                segs.push(Seg { a: [xm - 0.3 * rad, ys, zs], b: [xm + 0.3 * rad, ys, zs], color: dark_col, width: 2.5 });
                for x in [-0.18f32, 0.18] {
                    segs.push(Seg { a: [xm + x * rad, ys, zs], b: [xm + x * rad, y + side * 0.6 * rc, zb - 0.75 * rc], color: dark_col, width: 2.0 });
                }
            }
            z_low = zs;
        }

        let several = mounts.len() > 1;
        let hot_rotor = case.filter(|_| several).map(|c| c.def.rotor_index);
        let nb = blade.n_blades.clamp(1, 12);
        let thrust_ref = rr.map(|r| r.cases.iter().filter(|c| !c.limited).map(|c| c.thrust).fold(1e-9, f64::max)).unwrap_or(1.0);
        for (i, (m, clockwise)) in mounts.iter().enumerate() {
            let dir = if *clockwise { -1.0f32 } else { 1.0 };
            let psi0 = if self.view.animate { 1.3 * time } else { 0.35 + 0.5 * i as f32 };
            // Disc outline.
            let ring_col = if hot_rotor == Some(i) { th.accent } else { th.muted.gamma_multiply(0.75) };
            for k in 0..56 {
                let (a0, a1) = (TAU * k as f32 / 56.0, TAU * (k + 1) as f32 / 56.0);
                segs.push(Seg { a: [m[0] + rad * a0.cos(), m[1] + rad * a0.sin(), m[2]], b: [m[0] + rad * a1.cos(), m[1] + rad * a1.sin(), m[2]], color: ring_col, width: if hot_rotor == Some(i) { 1.8 } else { 1.0 } });
            }
            frustum(&mut quads, [m[0], m[1], m[2] - 0.025 * rad], [m[0], m[1], m[2] + 0.025 * rad], (0.5 * r0).max(0.035 * rad), (0.4 * r0).max(0.03 * rad), 10, dark_col);
            for j in 0..nb {
                let psi = psi0 + TAU * j as f32 / nb as f32;
                let (s, c) = psi.sin_cos();
                let d: P3 = [c, dir * s, 0.0];
                let t: P3 = [-s, dir * c, 0.0];
                let tip_w = tip_at(psi) * scale_w;
                let point = |k: usize, side: f32, deformed: bool| -> P3 {
                    let r = r_node[k];
                    let w = if deformed { tip_w * shape(((r - r0) / (rad - r0).max(1e-6)).clamp(0.0, 1.0)) } else { 0.0 };
                    let off = side * 0.5 * chord[k];
                    [m[0] + r * d[0] + off * t[0], m[1] + r * d[1] + off * t[1], m[2] + w]
                };
                segs.push(Seg { a: [m[0], m[1], m[2]], b: point(0, 0.0, true), color: dark_col, width: 3.0 });
                for k in 0..n {
                    let v = 0.5 * (value[k] + value[k + 1]);
                    let color = match &legend {
                        Some(lg) if v.is_finite() => color_of(v, lg),
                        Some(_) => th.muted,
                        None => blade_col,
                    };
                    quads.push(Quad { p: [point(k, -1.0, true), point(k + 1, -1.0, true), point(k + 1, 1.0, true), point(k, 1.0, true)], color, closed: false, edge: false });
                    if self.view.edges {
                        for side in [-1.0f32, 1.0] {
                            segs.push(Seg { a: point(k, side, true), b: point(k + 1, side, true), color: outline, width: 1.0 });
                        }
                    }
                    if self.view.ghost && tip_w.abs() > 1e-6 {
                        segs.push(Seg { a: point(k, 0.0, false), b: point(k + 1, 0.0, false), color: th.muted.gamma_multiply(0.8), width: 1.0 });
                    }
                }
                if self.view.edges {
                    segs.push(Seg { a: point(n, -1.0, true), b: point(n, 1.0, true), color: outline, width: 1.0 });
                }
            }
            if self.view.arrows {
                if let Some(c) = case {
                    if !several || hot_rotor == Some(i) {
                        let len = (c.thrust / thrust_ref) as f32 * 0.9 * rad;
                        segs.push(Seg { a: [m[0], m[1], m[2] + 0.03 * rad], b: [m[0], m[1], m[2] + 0.03 * rad + len], color: th.ok, width: 2.2 });
                    }
                }
            }
        }

        // ---- camera and projection -------------------------------------------------------------
        let (az, el) = (self.view.yaw - FRAC_PI_2, self.view.pitch);
        let cam: P3 = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
        let right: P3 = [-az.sin(), az.cos(), 0.0];
        let up: P3 = cross(cam, right);
        let x_mid = if multi { 0.0 } else { mounts[0].0[0] + 0.3 * rad };
        let centre: P3 = [x_mid, 0.0, 0.5 * (z_mean + z_low)];
        let radius = (1.05 * extent).max(1e-3);
        let scale = 0.46 * rect.width().min(rect.height() * if multi { 1.05 } else { 1.6 }) / radius * self.view.zoom;
        let origin = rect.center() + self.view.pan;
        let project = |q: P3| -> Pos2 {
            let d = sub(q, centre);
            Pos2::new(origin.x + scale * dot(d, right), origin.y - scale * dot(d, up))
        };
        let depth = |q: P3| dot(sub(q, centre), cam);
        let light = unit([cam[0] + 0.5 * up[0] + 0.35 * right[0], cam[1] + 0.5 * up[1] + 0.35 * right[1], cam[2] + 0.5 * up[2] + 0.35 * right[2]]);

        // Quads and line segments are depth-sorted together so that arms do not show through blades.
        enum Item {
            Quad(usize),
            Seg(usize),
        }
        let mut order: Vec<(f32, Item)> = Vec::with_capacity(quads.len() + segs.len());
        let mut normals: Vec<P3> = Vec::with_capacity(quads.len());
        for (i, q) in quads.iter().enumerate() {
            let nrm = unit(cross(sub(q.p[3], q.p[0]), sub(q.p[1], q.p[0])));
            normals.push(nrm);
            if q.closed && dot(nrm, cam) <= 0.0 {
                continue;
            }
            order.push((0.25 * (depth(q.p[0]) + depth(q.p[1]) + depth(q.p[2]) + depth(q.p[3])), Item::Quad(i)));
        }
        for (i, s) in segs.iter().enumerate() {
            order.push((0.5 * (depth(s.a) + depth(s.b)) + 0.004 * radius, Item::Seg(i)));
        }
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut shapes: Vec<Shape> = Vec::with_capacity(order.len());
        for (_, item) in &order {
            match item {
                Item::Quad(i) => {
                    let q = &quads[*i];
                    let fill = theme::shade(q.color, 0.60 + 0.40 * dot(normals[*i], light).abs());
                    let pts: [Pos2; 4] = [project(q.p[0]), project(q.p[1]), project(q.p[2]), project(q.p[3])];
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
                                shapes.push(Shape::line_segment([a, b], Stroke::new(0.7_f32, outline)));
                            }
                        }
                    }
                }
                Item::Seg(i) => {
                    let s = &segs[*i];
                    shapes.push(Shape::line_segment([project(s.a), project(s.b)], Stroke::new(s.width, s.color)));
                }
            }
        }
        painter.extend(shapes);
        if self.view.arrows {
            for s in segs.iter().filter(|s| s.color == th.ok) {
                let (a, b) = (project(s.a), project(s.b));
                let d = b - a;
                if d.length() > 6.0 {
                    let u = d.normalized();
                    let nrm = Vec2::new(-u.y, u.x);
                    painter.add(Shape::convex_polygon(vec![b, b - u * 8.0 + nrm * 4.0, b - u * 8.0 - nrm * 4.0], th.ok, Stroke::NONE));
                }
            }
        }
        // Rotor names.
        if multi && mounts.len() == sys.rotors.len() {
            for (i, (m, clockwise)) in mounts.iter().enumerate() {
                let pos = project([m[0], m[1], m[2] + 0.10 * rad]);
                let text = format!("{}  {}", sys.rotors[i].name, if *clockwise { "CW" } else { "CCW" });
                painter.text(pos - Vec2::new(0.0, 6.0), Align2::CENTER_BOTTOM, text, FontId::proportional(11.5), if hot_rotor == Some(i) { th.accent } else { th.muted });
            }
        }

        // ---- overlays --------------------------------------------------------------------------
        let text_col = th.text;
        let mut y = rect.min.y + 12.0;
        let mut line = |text: String, font: FontId, color: Color32| {
            painter.text(Pos2::new(rect.min.x + 14.0, y), Align2::LEFT_TOP, text, font.clone(), color);
            y += font.size + 5.0;
        };
        line(p.name.clone(), theme::bold(15.0), text_col);
        if let Some(c) = case {
            line(format!("LC{}  {}  -  {}", c.id, c.def.label, c.def.mass_name), FontId::proportional(13.0), text_col);
            line(
                format!("{:.0} m   {:.1} m/s   nz {:+.2} g   {:.0} rpm   thrust {:.1} N   coning {:.2} deg   tip deflection {:.1} mm", c.def.altitude, c.def.speed, c.def.nz, c.rpm, c.thrust, c.coning_deg, c.tip_deflection * 1000.0),
                FontId::proportional(12.5),
                th.muted,
            );
            if self.view.deform {
                line(format!("Blade bending drawn schematically from the computed tip deflection, scaled x {:.1}", self.view.deform_scale), FontId::proportional(12.0), if (self.view.deform_scale - 1.0).abs() > 0.01 { th.warn } else { th.muted });
            }
            if c.limited {
                line("Thrust-limited case: the rotor cannot deliver this thrust.".into(), FontId::proportional(12.5), th.warn);
            }
        } else if self.results.is_some() && self.stale {
            line("The model changed since the last run. Press F5 to update the results.".into(), FontId::proportional(13.0), th.warn);
        } else if self.results.is_none() {
            line("Geometry only. Press F5 (Run Envelope) to compute rotor loads.".into(), FontId::proportional(13.0), th.muted);
        }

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

        let o = Pos2::new(rect.min.x + 46.0, rect.max.y - 44.0);
        for (axis, name, color) in [([1.0, 0.0, 0.0], "X aft", th.error), ([0.0, 1.0, 0.0], "Y", th.ok), ([0.0, 0.0, 1.0], "Z up", th.info)] {
            let tip = o + Vec2::new(dot(axis, right), -dot(axis, up)) * 30.0;
            painter.line_segment([o, tip], Stroke::new(2.0_f32, color));
            painter.text(tip + (tip - o).normalized() * 9.0, Align2::CENTER_CENTER, name, FontId::proportional(11.0), color);
        }
        painter.text(Pos2::new(rect.center().x, rect.max.y - 10.0), Align2::CENTER_BOTTOM, "Drag: rotate    Right-drag: pan    Wheel: zoom    Double-click: fit", FontId::proportional(11.5), th.muted);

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
                    (icon::LAYERS, "Blade bending", &mut self.view.deform),
                    (icon::STRUCTURE, "Undeformed blade axis", &mut self.view.ghost),
                    (icon::TABLE, "Blade outlines", &mut self.view.edges),
                    (icon::EXPORT, "Thrust vector", &mut self.view.arrows),
                    (icon::PLAY, "Turn the rotors", &mut self.view.animate),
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
