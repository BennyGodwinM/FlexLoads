//! Dense linear-algebra kernels for the aeroelastic solvers.
//!
//! Dependency-free on purpose: LU, a symmetric (Jacobi) eigen-solver for the structural
//! modes, a complex QR eigen-solver for flutter/divergence, and the Bessel functions
//! behind the Theodorsen function.

use std::ops::{Add, Div, Index, IndexMut, Mul, Neg, Sub};

/// Row-major dense matrix.
#[derive(Clone, Debug)]
pub struct Mat {
    pub r: usize,
    pub c: usize,
    pub d: Vec<f64>,
}

impl Mat {
    pub fn zeros(r: usize, c: usize) -> Mat {
        Mat { r, c, d: vec![0.0; r * c] }
    }

    pub fn identity(n: usize) -> Mat {
        let mut m = Mat::zeros(n, n);
        for i in 0..n {
            m[(i, i)] = 1.0;
        }
        m
    }

    pub fn mul(&self, b: &Mat) -> Mat {
        let mut out = Mat::zeros(self.r, b.c);
        for i in 0..self.r {
            for l in 0..self.c {
                let v = self[(i, l)];
                if v == 0.0 {
                    continue;
                }
                for j in 0..b.c {
                    out[(i, j)] += v * b[(l, j)];
                }
            }
        }
        out
    }

    pub fn mul_vec(&self, x: &[f64]) -> Vec<f64> {
        (0..self.r)
            .map(|i| (0..self.c).map(|j| self[(i, j)] * x[j]).sum())
            .collect()
    }

    pub fn row(&self, i: usize) -> &[f64] {
        &self.d[i * self.c..(i + 1) * self.c]
    }
}

impl Index<(usize, usize)> for Mat {
    type Output = f64;
    #[inline]
    fn index(&self, (i, j): (usize, usize)) -> &f64 {
        &self.d[i * self.c + j]
    }
}

impl IndexMut<(usize, usize)> for Mat {
    #[inline]
    fn index_mut(&mut self, (i, j): (usize, usize)) -> &mut f64 {
        &mut self.d[i * self.c + j]
    }
}

pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// LU factorisation with partial pivoting.
pub struct Lu {
    n: usize,
    a: Mat,
    piv: Vec<usize>,
    pub singular: bool,
}

impl Lu {
    pub fn new(m: &Mat) -> Lu {
        let n = m.r;
        let mut a = m.clone();
        let mut piv: Vec<usize> = (0..n).collect();
        let mut singular = false;
        for k in 0..n {
            let mut p = k;
            let mut max = a[(k, k)].abs();
            for i in k + 1..n {
                let v = a[(i, k)].abs();
                if v > max {
                    max = v;
                    p = i;
                }
            }
            if max < 1e-300 {
                singular = true;
                continue;
            }
            if p != k {
                for j in 0..n {
                    let t = a[(k, j)];
                    a[(k, j)] = a[(p, j)];
                    a[(p, j)] = t;
                }
                piv.swap(k, p);
            }
            let d = a[(k, k)];
            for i in k + 1..n {
                let f = a[(i, k)] / d;
                a[(i, k)] = f;
                if f != 0.0 {
                    for j in k + 1..n {
                        let v = a[(k, j)];
                        a[(i, j)] -= f * v;
                    }
                }
            }
        }
        Lu { n, a, piv, singular }
    }

    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.n;
        let mut x: Vec<f64> = (0..n).map(|i| b[self.piv[i]]).collect();
        for i in 0..n {
            let mut s = x[i];
            for j in 0..i {
                s -= self.a[(i, j)] * x[j];
            }
            x[i] = s;
        }
        for i in (0..n).rev() {
            let mut s = x[i];
            for j in i + 1..n {
                s -= self.a[(i, j)] * x[j];
            }
            x[i] = s / self.a[(i, i)];
        }
        x
    }

    pub fn solve_mat(&self, b: &Mat) -> Mat {
        let mut x = Mat::zeros(self.n, b.c);
        let mut col = vec![0.0; self.n];
        for c in 0..b.c {
            for i in 0..self.n {
                col[i] = b[(i, c)];
            }
            let s = self.solve(&col);
            for i in 0..self.n {
                x[(i, c)] = s[i];
            }
        }
        x
    }

    pub fn inverse(&self) -> Mat {
        self.solve_mat(&Mat::identity(self.n))
    }
}

/// Eigen-decomposition of a real symmetric matrix by cyclic Jacobi rotations.
/// Returns (eigenvalues, eigenvectors as columns).
pub fn jacobi(a0: &Mat) -> (Vec<f64>, Mat) {
    let n = a0.r;
    let mut a = a0.clone();
    let mut v = Mat::identity(n);
    for _sweep in 0..60 {
        let mut off = 0.0;
        let mut diag = 0.0;
        for i in 0..n {
            diag += a[(i, i)] * a[(i, i)];
            for j in i + 1..n {
                off += a[(i, j)] * a[(i, j)];
            }
        }
        if off <= 1e-26 * diag || off == 0.0 {
            break;
        }
        for p in 0..n.saturating_sub(1) {
            for q in p + 1..n {
                let apq = a[(p, q)];
                if apq.abs() < 1e-300 {
                    continue;
                }
                let theta = (a[(q, q)] - a[(p, p)]) / (2.0 * apq);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..n {
                    let (akp, akq) = (a[(k, p)], a[(k, q)]);
                    a[(k, p)] = c * akp - s * akq;
                    a[(k, q)] = s * akp + c * akq;
                }
                for k in 0..n {
                    let (apk, aqk) = (a[(p, k)], a[(q, k)]);
                    a[(p, k)] = c * apk - s * aqk;
                    a[(q, k)] = s * apk + c * aqk;
                }
                for k in 0..n {
                    let (vkp, vkq) = (v[(k, p)], v[(k, q)]);
                    v[(k, p)] = c * vkp - s * vkq;
                    v[(k, q)] = s * vkp + c * vkq;
                }
            }
        }
    }
    ((0..n).map(|i| a[(i, i)]).collect(), v)
}

/// Lowest modes of `K phi = w^2 M phi`. Returns (omega [rad/s], mass-normalised shapes as columns).
pub fn generalized_eig(k: &Mat, m: &Mat, n_modes: usize) -> Result<(Vec<f64>, Mat), String> {
    let n = k.r;
    // Cholesky M = L L'
    let mut l = Mat::zeros(n, n);
    for j in 0..n {
        let mut s = m[(j, j)];
        for p in 0..j {
            s -= l[(j, p)] * l[(j, p)];
        }
        if s <= 0.0 {
            return Err("Mass matrix is not positive definite (check mass inputs).".into());
        }
        l[(j, j)] = s.sqrt();
        for i in j + 1..n {
            let mut t = m[(i, j)];
            for p in 0..j {
                t -= l[(i, p)] * l[(j, p)];
            }
            l[(i, j)] = t / l[(j, j)];
        }
    }
    // X = L^-1 K
    let mut x = Mat::zeros(n, n);
    for c in 0..n {
        for i in 0..n {
            let mut s = k[(i, c)];
            for p in 0..i {
                s -= l[(i, p)] * x[(p, c)];
            }
            x[(i, c)] = s / l[(i, i)];
        }
    }
    // C = X L^-T
    let mut cm = Mat::zeros(n, n);
    for r in 0..n {
        for i in 0..n {
            let mut s = x[(r, i)];
            for p in 0..i {
                s -= l[(i, p)] * cm[(r, p)];
            }
            cm[(r, i)] = s / l[(i, i)];
        }
    }
    for i in 0..n {
        for j in i + 1..n {
            let avg = 0.5 * (cm[(i, j)] + cm[(j, i)]);
            cm[(i, j)] = avg;
            cm[(j, i)] = avg;
        }
    }
    let (d, z) = jacobi(&cm);
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| d[a].partial_cmp(&d[b]).unwrap_or(std::cmp::Ordering::Equal));
    let nm = n_modes.min(n);
    let mut omega = vec![0.0; nm];
    let mut phi = Mat::zeros(n, nm);
    for mo in 0..nm {
        let col = idx[mo];
        omega[mo] = d[col].max(0.0).sqrt();
        for i in (0..n).rev() {
            let mut s = z[(i, col)];
            for p in i + 1..n {
                s -= l[(p, i)] * phi[(p, mo)];
            }
            phi[(i, mo)] = s / l[(i, i)];
        }
    }
    Ok((omega, phi))
}

/// Minimal complex number.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct C64 {
    pub re: f64,
    pub im: f64,
}

impl C64 {
    pub const ZERO: C64 = C64 { re: 0.0, im: 0.0 };
    pub const ONE: C64 = C64 { re: 1.0, im: 0.0 };
    pub const I: C64 = C64 { re: 0.0, im: 1.0 };

    #[inline]
    pub fn new(re: f64, im: f64) -> C64 {
        C64 { re, im }
    }
    #[inline]
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    #[inline]
    pub fn conj(self) -> C64 {
        C64::new(self.re, -self.im)
    }
    /// Principal square root.
    pub fn sqrt(self) -> C64 {
        let r = self.abs();
        let re = ((r + self.re) * 0.5).max(0.0).sqrt();
        let im = ((r - self.re) * 0.5).max(0.0).sqrt();
        C64::new(re, if self.im < 0.0 { -im } else { im })
    }
}

impl From<f64> for C64 {
    fn from(v: f64) -> C64 {
        C64::new(v, 0.0)
    }
}
impl Add for C64 {
    type Output = C64;
    #[inline]
    fn add(self, o: C64) -> C64 {
        C64::new(self.re + o.re, self.im + o.im)
    }
}
impl Sub for C64 {
    type Output = C64;
    #[inline]
    fn sub(self, o: C64) -> C64 {
        C64::new(self.re - o.re, self.im - o.im)
    }
}
impl Mul for C64 {
    type Output = C64;
    #[inline]
    fn mul(self, o: C64) -> C64 {
        C64::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
}
impl Mul<f64> for C64 {
    type Output = C64;
    #[inline]
    fn mul(self, o: f64) -> C64 {
        C64::new(self.re * o, self.im * o)
    }
}
impl Div for C64 {
    type Output = C64;
    #[inline]
    fn div(self, o: C64) -> C64 {
        let d = o.re * o.re + o.im * o.im;
        C64::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
}
impl Neg for C64 {
    type Output = C64;
    #[inline]
    fn neg(self) -> C64 {
        C64::new(-self.re, -self.im)
    }
}

/// Eigenvalues of a real general matrix.
pub fn eigenvalues_real(a: &Mat) -> Vec<C64> {
    let n = a.r;
    let mut c = vec![C64::ZERO; n * n];
    for i in 0..n * n {
        c[i] = C64::new(a.d[i], 0.0);
    }
    eigenvalues_complex(&mut c, n)
}

/// Eigenvalues of a general complex matrix (row-major, destroyed): Hessenberg reduction + shifted QR.
pub fn eigenvalues_complex(h: &mut [C64], n: usize) -> Vec<C64> {
    let mut w = vec![C64::ZERO; n];
    if n == 0 {
        return w;
    }
    let ix = |i: usize, j: usize| i * n + j;
    let norm: f64 = h.iter().map(|z| z.abs()).sum();
    if norm == 0.0 {
        return w;
    }
    // Reduce to upper Hessenberg form by stabilised elementary similarity transforms.
    for m in 1..n.saturating_sub(1) {
        let mut p = m;
        let mut max = h[ix(m, m - 1)].abs();
        for i in m + 1..n {
            let v = h[ix(i, m - 1)].abs();
            if v > max {
                max = v;
                p = i;
            }
        }
        if max == 0.0 {
            continue;
        }
        if p != m {
            for j in 0..n {
                h.swap(ix(m, j), ix(p, j));
            }
            for j in 0..n {
                h.swap(ix(j, m), ix(j, p));
            }
        }
        for i in m + 1..n {
            let f = h[ix(i, m - 1)] / h[ix(m, m - 1)];
            if f == C64::ZERO {
                continue;
            }
            for j in 0..n {
                let v = h[ix(m, j)];
                h[ix(i, j)] = h[ix(i, j)] - f * v;
            }
            for j in 0..n {
                let v = h[ix(j, i)];
                h[ix(j, m)] = h[ix(j, m)] + f * v;
            }
        }
    }
    for i in 2..n {
        for j in 0..i - 1 {
            h[ix(i, j)] = C64::ZERO;
        }
    }

    let eps = 2.2e-16;
    let mut cs = vec![C64::ZERO; n];
    let mut sn = vec![C64::ZERO; n];
    let mut en = n as isize - 1;
    let mut iter = 0;
    while en >= 0 {
        let e = en as usize;
        let mut l = e;
        while l > 0 {
            let mut s = h[ix(l - 1, l - 1)].abs() + h[ix(l, l)].abs();
            if s == 0.0 {
                s = norm;
            }
            if h[ix(l, l - 1)].abs() < eps * s {
                h[ix(l, l - 1)] = C64::ZERO;
                break;
            }
            l -= 1;
        }
        if l == e {
            w[e] = h[ix(e, e)];
            en -= 1;
            iter = 0;
            continue;
        }
        // Wilkinson shift from the trailing 2x2 block.
        let (a, b, c, d) = (h[ix(e - 1, e - 1)], h[ix(e - 1, e)], h[ix(e, e - 1)], h[ix(e, e)]);
        let tr = a + d;
        let det = a * d - b * c;
        let disc = (tr * tr * 0.25 - det).sqrt();
        let mu1 = tr * 0.5 + disc;
        let mu2 = tr * 0.5 - disc;
        let mut shift = if (mu1 - d).abs() < (mu2 - d).abs() { mu1 } else { mu2 };
        iter += 1;
        if iter % 11 == 10 {
            let extra = if e > 1 { h[ix(e - 1, e - 2)].abs() } else { 0.0 };
            shift = C64::new(h[ix(e, e - 1)].abs() + extra, 0.0) + d;
        }
        if iter > 400 {
            for i in 0..=e {
                w[i] = h[ix(i, i)];
            }
            break;
        }
        for i in l..=e {
            h[ix(i, i)] = h[ix(i, i)] - shift;
        }
        for k in l..e {
            let (x, y) = (h[ix(k, k)], h[ix(k + 1, k)]);
            let r = (x.abs() * x.abs() + y.abs() * y.abs()).sqrt();
            let (ck, sk) = if r == 0.0 { (C64::ONE, C64::ZERO) } else { (x * (1.0 / r), y * (1.0 / r)) };
            cs[k] = ck;
            sn[k] = sk;
            let (cc, sc) = (ck.conj(), sk.conj());
            for j in k..=e {
                let (t1, t2) = (h[ix(k, j)], h[ix(k + 1, j)]);
                h[ix(k, j)] = cc * t1 + sc * t2;
                h[ix(k + 1, j)] = ck * t2 - sk * t1;
            }
        }
        for k in l..e {
            let (ck, sk) = (cs[k], sn[k]);
            let (cc, sc) = (ck.conj(), sk.conj());
            let top = (k + 1).min(e);
            for i in l..=top {
                let (t1, t2) = (h[ix(i, k)], h[ix(i, k + 1)]);
                h[ix(i, k)] = t1 * ck + t2 * sk;
                h[ix(i, k + 1)] = t2 * cc - t1 * sc;
            }
        }
        for i in l..=e {
            h[ix(i, i)] = h[ix(i, i)] + shift;
        }
    }
    w
}

const EULER_GAMMA: f64 = 0.577_215_664_901_532_9;

pub fn bessel_j0(x: f64) -> f64 {
    let q = x * x / 4.0;
    let (mut term, mut sum) = (1.0, 1.0);
    for m in 1..80 {
        let mf = m as f64;
        term *= -q / (mf * mf);
        sum += term;
        if term.abs() < 1e-17 * sum.abs() {
            break;
        }
    }
    sum
}

pub fn bessel_j1(x: f64) -> f64 {
    let q = x * x / 4.0;
    let (mut term, mut sum) = (1.0, 1.0);
    for m in 1..80 {
        let mf = m as f64;
        term *= -q / (mf * (mf + 1.0));
        sum += term;
        if term.abs() < 1e-17 * sum.abs() {
            break;
        }
    }
    0.5 * x * sum
}

pub fn bessel_y0(x: f64) -> f64 {
    let q = x * x / 4.0;
    let (mut term, mut sum, mut hm) = (1.0, 0.0, 0.0);
    for m in 1..80 {
        let mf = m as f64;
        term *= -q / (mf * mf);
        hm += 1.0 / mf;
        let add: f64 = -term * hm;
        sum += add;
        if add.abs() < 1e-17 * f64::abs(sum) && m > 3 {
            break;
        }
    }
    (2.0 / std::f64::consts::PI) * (((x / 2.0).ln() + EULER_GAMMA) * bessel_j0(x) + sum)
}

pub fn bessel_y1(x: f64) -> f64 {
    let q = x * x / 4.0;
    let (mut term, mut hm, mut hm1) = (1.0, 0.0, 1.0);
    // psi(m+1) + psi(m+2) = -2 gamma + H_m + H_{m+1}
    let mut sum: f64 = term * (-2.0 * EULER_GAMMA + hm + hm1);
    for m in 1..80 {
        let mf = m as f64;
        term *= -q / (mf * (mf + 1.0));
        hm += 1.0 / mf;
        hm1 += 1.0 / (mf + 1.0);
        let add: f64 = term * (-2.0 * EULER_GAMMA + hm + hm1);
        sum += add;
        if add.abs() < 1e-17 * sum.abs() && m > 3 {
            break;
        }
    }
    let pi = std::f64::consts::PI;
    -2.0 / (pi * x) + (2.0 / pi) * (x / 2.0).ln() * bessel_j1(x) - (1.0 / pi) * (x / 2.0) * sum
}

/// Theodorsen circulation function C(k) = H1(2)(k) / (H1(2)(k) + i H0(2)(k)).
/// Exact Bessel series up to k = 8, R. T. Jones' approximation beyond (error below 1 %).
pub fn theodorsen(k: f64) -> C64 {
    if k < 1e-9 {
        return C64::ONE;
    }
    if k > 8.0 {
        let ik = C64::new(0.0, 1.0 / k);
        return C64::ONE - C64::new(0.165, 0.0) / (C64::ONE - ik * 0.0455) - C64::new(0.335, 0.0) / (C64::ONE - ik * 0.3);
    }
    let h1 = C64::new(bessel_j1(k), -bessel_y1(k));
    let h0 = C64::new(bessel_j0(k), -bessel_y0(k));
    h1 / (h1 + C64::I * h0)
}
