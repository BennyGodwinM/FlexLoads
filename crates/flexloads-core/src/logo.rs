//! The FlexLoads logo: a cantilever wing bent upward by its load, drawn over the outline of its
//! unloaded shape, on a dark tile.
//!
//! The mark is defined once, as geometry on a unit square, and rendered two ways: as pixels for
//! window icons and shortcuts, and as SVG for the guide site and the README. No image file or
//! resource compiler is involved in the build.

/// Centre line of the bent wing: a quadratic Bezier that leaves the root horizontally.
const P0: (f64, f64) = (0.235, 0.665);
const P1: (f64, f64) = (0.560, 0.665);
const P2: (f64, f64) = (0.815, 0.285);
/// Half thickness at the root and at the tip.
const R_ROOT: f64 = 0.074;
const R_TIP: f64 = 0.030;
/// The unloaded wing, a thin straight line from the root.
const GHOST_END: (f64, f64) = (0.830, 0.665);
const GHOST_R: f64 = 0.016;
/// The clamp at the root: a rounded upright bar.
const CLAMP: (f64, f64, f64, f64) = (0.150, 0.500, 0.215, 0.830);
const CLAMP_R: f64 = 0.022;
/// The tile.
const TILE_INSET: f64 = 0.035;
const TILE_R: f64 = 0.215;
const RIM: f64 = 0.016;

const TILE_TOP: [f64; 3] = [16.0, 34.0, 72.0];
const TILE_BOTTOM: [f64; 3] = [2.0, 6.0, 20.0];
const RIM_COLOR: [f64; 3] = [45.0, 108.0, 196.0];
const GHOST_COLOR: [f64; 3] = [92.0, 112.0, 148.0];
const CLAMP_COLOR: [f64; 3] = [226.0, 232.0, 240.0];
const BLADE_ROOT: [f64; 3] = [37.0, 99.0, 235.0];
const BLADE_TIP: [f64; 3] = [34.0, 211.0, 238.0];

fn bezier(t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    (u * u * P0.0 + 2.0 * u * t * P1.0 + t * t * P2.0, u * u * P0.1 + 2.0 * u * t * P1.1 + t * t * P2.1)
}

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Signed distance to a rounded box given by its corners.
fn rounded_box(x: f64, y: f64, b: (f64, f64, f64, f64), r: f64) -> f64 {
    let (cx, cy) = ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
    let (hx, hy) = ((b.2 - b.0) / 2.0 - r, (b.3 - b.1) / 2.0 - r);
    let (dx, dy) = ((x - cx).abs() - hx, (y - cy).abs() - hy);
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r
}

/// Colour and opacity of the logo at a point of the unit square.
fn sample(x: f64, y: f64) -> ([f64; 3], f64) {
    let tile = rounded_box(x, y, (TILE_INSET, TILE_INSET, 1.0 - TILE_INSET, 1.0 - TILE_INSET), TILE_R);
    if tile > 0.0 {
        return ([0.0; 3], 0.0);
    }
    // Bent wing: nearest point of the centre line, with the thickness that belongs to it.
    let mut best = (f64::MAX, 0.0);
    for k in 0..=64 {
        let t = k as f64 / 64.0;
        let (bx, by) = bezier(t);
        let d = ((x - bx).powi(2) + (y - by).powi(2)).sqrt() - (R_ROOT + (R_TIP - R_ROOT) * t);
        if d < best.0 {
            best = (d, t);
        }
    }
    if rounded_box(x, y, CLAMP, CLAMP_R) <= 0.0 {
        return (CLAMP_COLOR, 1.0);
    }
    if best.0 <= 0.0 {
        return (mix(BLADE_ROOT, BLADE_TIP, best.1), 1.0);
    }
    let gx = x.clamp(P0.0, GHOST_END.0);
    if ((x - gx).powi(2) + (y - GHOST_END.1).powi(2)).sqrt() <= GHOST_R {
        return (GHOST_COLOR, 1.0);
    }
    if tile > -RIM {
        return (RIM_COLOR, 1.0);
    }
    (mix(TILE_TOP, TILE_BOTTOM, y), 1.0)
}

/// The logo as `n` x `n` RGBA pixels (straight alpha), 4 x 4 supersampled.
pub fn rgba(n: usize) -> Vec<u8> {
    const S: usize = 4;
    let mut out = Vec::with_capacity(n * n * 4);
    for py in 0..n {
        for px in 0..n {
            let (mut c, mut a) = ([0.0; 3], 0.0);
            for sy in 0..S {
                for sx in 0..S {
                    let x = (px as f64 + (sx as f64 + 0.5) / S as f64) / n as f64;
                    let y = (py as f64 + (sy as f64 + 0.5) / S as f64) / n as f64;
                    let (col, alpha) = sample(x, y);
                    for i in 0..3 {
                        c[i] += col[i] * alpha;
                    }
                    a += alpha;
                }
            }
            for v in c {
                out.push(if a > 0.0 { (v / a).round().clamp(0.0, 255.0) as u8 } else { 0 });
            }
            out.push((a / (S * S) as f64 * 255.0).round() as u8);
        }
    }
    out
}

fn hex(c: [f64; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0] as u8, c[1] as u8, c[2] as u8)
}

/// The same logo as a stand-alone SVG document, `size` pixels square.
pub fn svg(size: u32) -> String {
    // Outline of the bent wing: along one side, round the tip, back along the other.
    let n = 32;
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for k in 0..=n {
        let t = k as f64 / n as f64;
        let (x, y) = bezier(t);
        let (tx, ty) = (2.0 * (1.0 - t) * (P1.0 - P0.0) + 2.0 * t * (P2.0 - P1.0), 2.0 * (1.0 - t) * (P1.1 - P0.1) + 2.0 * t * (P2.1 - P1.1));
        let len = (tx * tx + ty * ty).sqrt();
        let r = R_ROOT + (R_TIP - R_ROOT) * t;
        let (nx, ny) = (ty / len * r, -tx / len * r);
        upper.push((x + nx, y + ny));
        lower.push((x - nx, y - ny));
    }
    let p = |(x, y): (f64, f64)| format!("{:.2} {:.2}", x * 100.0, y * 100.0);
    let mut path = format!("M{}", p(upper[0]));
    for q in &upper[1..] {
        path += &format!(" L{}", p(*q));
    }
    path += &format!(" A{r:.2} {r:.2} 0 0 1 {}", p(lower[n]), r = R_TIP * 100.0);
    for q in lower[..n].iter().rev() {
        path += &format!(" L{}", p(*q));
    }
    path += &format!(" A{r:.2} {r:.2} 0 0 1 {} Z", p(upper[0]), r = R_ROOT * 100.0);
    let tile = (1.0 - 2.0 * TILE_INSET - RIM) * 100.0;
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 100 100\" role=\"img\" aria-label=\"FlexLoads\">\
<defs><linearGradient id=\"fl-tile\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"{tt}\"/><stop offset=\"1\" stop-color=\"{tb}\"/></linearGradient>\
<linearGradient id=\"fl-wing\" gradientUnits=\"userSpaceOnUse\" x1=\"{x0:.1}\" y1=\"{y0:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\"><stop offset=\"0\" stop-color=\"{br}\"/><stop offset=\"1\" stop-color=\"{bt}\"/></linearGradient></defs>\
<rect x=\"{ti:.2}\" y=\"{ti:.2}\" width=\"{tile:.2}\" height=\"{tile:.2}\" rx=\"{tr:.2}\" fill=\"url(#fl-tile)\" stroke=\"{rim}\" stroke-width=\"{rw:.2}\"/>\
<line x1=\"{x0:.1}\" y1=\"{y0:.1}\" x2=\"{gx:.1}\" y2=\"{gy:.1}\" stroke=\"{ghost}\" stroke-width=\"{gw:.2}\" stroke-linecap=\"round\"/>\
<path d=\"{path}\" fill=\"url(#fl-wing)\"/>\
<rect x=\"{cx:.1}\" y=\"{cy:.1}\" width=\"{cw:.1}\" height=\"{ch:.1}\" rx=\"{cr:.1}\" fill=\"{clamp}\"/></svg>",
        tt = hex(TILE_TOP),
        tb = hex(TILE_BOTTOM),
        br = hex(BLADE_ROOT),
        bt = hex(BLADE_TIP),
        rim = hex(RIM_COLOR),
        ghost = hex(GHOST_COLOR),
        clamp = hex(CLAMP_COLOR),
        ti = (TILE_INSET + RIM / 2.0) * 100.0,
        tr = (TILE_R - RIM / 2.0) * 100.0,
        rw = RIM * 100.0,
        x0 = P0.0 * 100.0,
        y0 = P0.1 * 100.0,
        x2 = P2.0 * 100.0,
        y2 = P2.1 * 100.0,
        gx = GHOST_END.0 * 100.0,
        gy = GHOST_END.1 * 100.0,
        gw = GHOST_R * 200.0,
        cx = CLAMP.0 * 100.0,
        cy = CLAMP.1 * 100.0,
        cw = (CLAMP.2 - CLAMP.0) * 100.0,
        ch = (CLAMP.3 - CLAMP.1) * 100.0,
        cr = CLAMP_R * 100.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_has_a_transparent_corner_an_opaque_centre_and_a_wing() {
        let n = 64;
        let px = rgba(n);
        assert_eq!(px.len(), n * n * 4);
        assert_eq!(px[3], 0, "the corner outside the rounded tile is transparent");
        let at = |x: usize, y: usize| &px[(y * n + x) * 4..(y * n + x) * 4 + 4];
        assert_eq!(at(32, 32)[3], 255);
        // The root of the wing is blue, well away from the dark tile colour.
        let root = at((0.30 * n as f64) as usize, (0.665 * n as f64) as usize);
        assert!(root[2] > 200 && root[0] < 80, "{:?}", root);
        assert!(svg(64).starts_with("<svg") && svg(64).ends_with("</svg>"));
    }
}
