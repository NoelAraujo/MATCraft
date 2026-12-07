// SPDX-License-Identifier: AGPL-3.0-or-later




// ───────────────────────────── ajuste de curvas ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FitKind {
    Spline,
    Pchip,
    Poly(usize),
}

impl FitKind {
    /// Lista da janela Basic Fitting, na ordem de duas colunas.
    pub const ALL: [FitKind; 12] = [
        FitKind::Poly(1), FitKind::Poly(2), FitKind::Poly(3), FitKind::Spline, FitKind::Poly(4), FitKind::Poly(5),
        FitKind::Pchip, FitKind::Poly(6), FitKind::Poly(7), FitKind::Poly(8), FitKind::Poly(9), FitKind::Poly(10),
    ];

    pub fn label(self) -> String {
        match self {
            FitKind::Spline => "Spline interpolant".into(),
            FitKind::Pchip => "Shape-preserving interpolant".into(),
            FitKind::Poly(1) => "Linear".into(),
            FitKind::Poly(2) => "Quadratic".into(),
            FitKind::Poly(3) => "Cubic".into(),
            FitKind::Poly(n) => format!("{n}th degree polynomial"),
        }
    }

    /// Nome curto da legenda.
    pub fn legend(self) -> String {
        match self {
            FitKind::Spline => "spline".into(),
            FitKind::Pchip => "shape-preserving".into(),
            FitKind::Poly(1) => "linear".into(),
            FitKind::Poly(2) => "quadratic".into(),
            FitKind::Poly(3) => "cubic".into(),
            FitKind::Poly(n) => format!("{n}th degree"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Fit {
    pub kind: FitKind,
    /// Coeficientes do maior grau para o menor (como `polyfit`); vazio nos interpolantes.
    pub coef: Vec<f64>,
    /// Centrar e escalar: z = (x - mu) / sigma.
    pub mu: f64,
    pub sigma: f64,
    pub r2: f64,
    pub norm_resid: f64,
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// derivadas nos nós (spline/pchip)
    d: Vec<f64>,
}

impl Fit {
    pub fn eval(&self, x: f64) -> f64 {
        match self.kind {
            FitKind::Poly(_) => {
                let z = (x - self.mu) / self.sigma;
                self.coef.iter().fold(0.0, |acc, c| acc * z + c)
            }
            FitKind::Spline | FitKind::Pchip => hermite(&self.xs, &self.ys, &self.d, x),
        }
    }

    /// "y = 0.1282*x + 4.872" com `digits` algarismos significativos.
    pub fn equation(&self, digits: usize) -> String {
        match self.kind {
            FitKind::Spline | FitKind::Pchip => "interpolante por partes (sem equação única)".into(),
            FitKind::Poly(_) => {
                let var = if self.mu == 0.0 && self.sigma == 1.0 { "x" } else { "z" };
                let n = self.coef.len().saturating_sub(1);
                let mut s = String::from("y =");
                for (i, c) in self.coef.iter().enumerate() {
                    let p = n - i;
                    let mag = fmt_g(c.abs(), digits);
                    let sign = if i == 0 { if *c < 0.0 { " -" } else { "" } } else if *c < 0.0 { " -" } else { " +" };
                    let term = match p {
                        0 => mag,
                        1 => format!("{mag}*{var}"),
                        _ => format!("{mag}*{var}^{p}"),
                    };
                    s.push_str(sign);
                    s.push(' ');
                    s.push_str(&term);
                }
                if var == "z" {
                    s.push_str(&format!("   onde z = (x - {})/{}", fmt_g(self.mu, digits), fmt_g(self.sigma, digits)));
                }
                s
            }
        }
    }
}

/// Ajusta `kind` aos pontos (x, y). `None` quando faltam pontos para o grau pedido.
pub fn fit(kind: FitKind, x: &[f64], y: &[f64], center: bool) -> Option<Fit> {
    let n = x.len().min(y.len());
    if n < 2 {
        return None;
    }
    let (x, y) = (&x[..n], &y[..n]);
    let (mut mu, mut sigma) = (0.0, 1.0);
    let mut fit = match kind {
        FitKind::Poly(deg) => {
            if n <= deg {
                return None;
            }
            if center {
                mu = x.iter().sum::<f64>() / n as f64;
                sigma = (x.iter().map(|v| (v - mu).powi(2)).sum::<f64>() / (n as f64 - 1.0)).sqrt();
                if sigma == 0.0 {
                    sigma = 1.0;
                }
            }
            let z: Vec<f64> = x.iter().map(|v| (v - mu) / sigma).collect();
            let coef = polyfit(&z, y, deg)?;
            Fit { kind, coef, mu, sigma, r2: 0.0, norm_resid: 0.0, xs: vec![], ys: vec![], d: vec![] }
        }
        FitKind::Spline | FitKind::Pchip => {
            let mut pts: Vec<(f64, f64)> = x.iter().copied().zip(y.iter().copied()).collect();
            pts.sort_by(|a, b| a.0.total_cmp(&b.0));
            pts.dedup_by(|a, b| a.0 == b.0);
            if pts.len() < 2 {
                return None;
            }
            let xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
            let ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
            let d = if kind == FitKind::Spline { spline_slopes(&xs, &ys) } else { pchip_slopes(&xs, &ys) };
            Fit { kind, coef: vec![], mu, sigma, r2: 0.0, norm_resid: 0.0, xs, ys, d }
        }
    };
    let mean = y.iter().sum::<f64>() / n as f64;
    let ss_tot: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
    let ss_res: f64 = x.iter().zip(y).map(|(a, b)| (b - fit.eval(*a)).powi(2)).sum();
    fit.norm_resid = ss_res.sqrt();
    fit.r2 = if ss_tot > 0.0 { 1.0 - ss_res / ss_tot } else { 1.0 };
    Some(fit)
}

/// Mínimos quadrados por QR (Householder) sobre a matriz de Vandermonde. Coeficientes do maior
/// grau para o menor.
pub fn polyfit(x: &[f64], y: &[f64], deg: usize) -> Option<Vec<f64>> {
    let m = x.len();
    let n = deg + 1;
    if m < n {
        return None;
    }
    let mut a: Vec<Vec<f64>> = x.iter().map(|xi| (0..n).map(|j| xi.powi((deg - j) as i32)).collect()).collect();
    let mut b = y.to_vec();
    for k in 0..n {
        let norm = (k..m).map(|i| a[i][k] * a[i][k]).sum::<f64>().sqrt();
        if norm == 0.0 {
            return None;
        }
        let alpha = if a[k][k] > 0.0 { -norm } else { norm };
        let mut v: Vec<f64> = (k..m).map(|i| a[i][k]).collect();
        v[0] -= alpha;
        let vn = v.iter().map(|t| t * t).sum::<f64>();
        if vn == 0.0 {
            continue;
        }
        for j in k..n {
            let dot: f64 = (k..m).map(|i| v[i - k] * a[i][j]).sum();
            let f = 2.0 * dot / vn;
            for i in k..m {
                a[i][j] -= f * v[i - k];
            }
        }
        let dot: f64 = (k..m).map(|i| v[i - k] * b[i]).sum();
        let f = 2.0 * dot / vn;
        for i in k..m {
            b[i] -= f * v[i - k];
        }
    }
    let mut c = vec![0.0; n];
    for k in (0..n).rev() {
        if a[k][k].abs() < 1e-300 {
            return None;
        }
        let s: f64 = (k + 1..n).map(|j| a[k][j] * c[j]).sum();
        c[k] = (b[k] - s) / a[k][k];
    }
    Some(c)
}

/// Spline cúbica de extremos naturais (derivadas nos nós por um sistema tridiagonal).
fn spline_slopes(x: &[f64], y: &[f64]) -> Vec<f64> {
    let n = x.len();
    if n == 2 {
        let s = (y[1] - y[0]) / (x[1] - x[0]);
        return vec![s, s];
    }
    let h: Vec<f64> = (0..n - 1).map(|i| x[i + 1] - x[i]).collect();
    let dl: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
    let mut a = vec![0.0; n];
    let mut b = vec![0.0; n];
    let mut c = vec![0.0; n];
    let mut r = vec![0.0; n];
    b[0] = 2.0;
    c[0] = 1.0;
    r[0] = 3.0 * dl[0];
    for i in 1..n - 1 {
        a[i] = h[i];
        b[i] = 2.0 * (h[i - 1] + h[i]);
        c[i] = h[i - 1];
        r[i] = 3.0 * (h[i] * dl[i - 1] + h[i - 1] * dl[i]);
    }
    a[n - 1] = 1.0;
    b[n - 1] = 2.0;
    r[n - 1] = 3.0 * dl[n - 2];
    for i in 1..n {
        let m = a[i] / b[i - 1];
        b[i] -= m * c[i - 1];
        r[i] -= m * r[i - 1];
    }
    let mut d = vec![0.0; n];
    d[n - 1] = r[n - 1] / b[n - 1];
    for i in (0..n - 1).rev() {
        d[i] = (r[i] - c[i] * d[i + 1]) / b[i];
    }
    d
}

/// Derivadas de Fritsch-Carlson (interpolante que preserva a forma, como `pchip`).
fn pchip_slopes(x: &[f64], y: &[f64]) -> Vec<f64> {
    let n = x.len();
    let h: Vec<f64> = (0..n - 1).map(|i| x[i + 1] - x[i]).collect();
    let dl: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
    if n == 2 {
        return vec![dl[0], dl[0]];
    }
    let mut d = vec![0.0; n];
    for i in 1..n - 1 {
        if dl[i - 1] * dl[i] > 0.0 {
            let w1 = 2.0 * h[i] + h[i - 1];
            let w2 = h[i] + 2.0 * h[i - 1];
            d[i] = (w1 + w2) / (w1 / dl[i - 1] + w2 / dl[i]);
        }
    }
    let end = |h0: f64, h1: f64, d0: f64, d1: f64| {
        let mut v = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
        if v.signum() != d0.signum() {
            v = 0.0;
        } else if d0.signum() != d1.signum() && v.abs() > 3.0 * d0.abs() {
            v = 3.0 * d0;
        }
        v
    };
    d[0] = end(h[0], h[1], dl[0], dl[1]);
    d[n - 1] = end(h[n - 2], h[n - 3], dl[n - 2], dl[n - 3]);
    d
}

fn hermite(x: &[f64], y: &[f64], d: &[f64], t: f64) -> f64 {
    let n = x.len();
    let i = match x.iter().position(|v| *v > t) {
        Some(0) => 0,
        Some(k) => k - 1,
        None => n - 2,
    }
    .min(n - 2);
    let h = x[i + 1] - x[i];
    let s = (t - x[i]) / h;
    let h00 = 2.0 * s * s * s - 3.0 * s * s + 1.0;
    let h10 = s * s * s - 2.0 * s * s + s;
    let h01 = -2.0 * s * s * s + 3.0 * s * s;
    let h11 = s * s * s - s * s;
    h00 * y[i] + h10 * h * d[i] + h01 * y[i + 1] + h11 * h * d[i + 1]
}

/// Como `%.Ng` do C: N algarismos significativos, sem zeros à direita.
pub fn fmt_g(v: f64, digits: usize) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v.is_finite() { "0".into() } else { format!("{v}") };
    }
    let digits = digits.clamp(1, 15);
    let e = v.abs().log10().floor() as i32;
    if e < -4 || e >= digits as i32 {
        let s = format!("{:.*e}", digits - 1, v);
        let (m, ex) = s.split_once('e').unwrap_or((&s, "0"));
        let m = trim_zeros(m);
        let exn: i32 = ex.parse().unwrap_or(0);
        format!("{m}e{}{:02}", if exn < 0 { '-' } else { '+' }, exn.abs())
    } else {
        let dec = (digits as i32 - 1 - e).max(0) as usize;
        trim_zeros(&format!("{v:.dec$}"))
    }
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

// ───────────────────────────── estatísticas ─────────────────────────────

pub const STAT_NAMES: [&str; 7] = ["min", "max", "mean", "median", "mode", "std", "range"];

pub fn stats(v: &[f64]) -> [f64; 7] {
    if v.is_empty() {
        return [f64::NAN; 7];
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let mean = s.iter().sum::<f64>() / n as f64;
    let median = if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 };
    // moda: o valor mais repetido; empate → o menor (como o MATLAB)
    let (mut best, mut best_n, mut i) = (s[0], 0, 0);
    while i < n {
        let mut j = i;
        while j < n && s[j] == s[i] {
            j += 1;
        }
        if j - i > best_n {
            best_n = j - i;
            best = s[i];
        }
        i = j;
    }
    let std = if n > 1 { (s.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n as f64 - 1.0)).sqrt() } else { 0.0 };
    [s[0], s[n - 1], mean, median, best, std, s[n - 1] - s[0]]
}

/// Bins do histograma pela regra de Scott, com largura arredondada.
pub fn histogram(vals: &[f64]) -> (Vec<f64>, Vec<f64>) {
    if vals.is_empty() {
        return (vec![0.0, 1.0], vec![0.0]);
    }
    let st = stats(vals);
    let (lo, hi, sd) = (st[0], st[1], st[5]);
    let n = vals.len() as f64;
    let mut w = if sd > 0.0 { 3.5 * sd * n.powf(-1.0 / 3.0) } else { 1.0 };
    let p = 10f64.powf(w.log10().floor());
    w = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * p).find(|c| *c >= w).unwrap_or(w);
    let start = (lo / w).floor() * w;
    let mut edges = vec![start];
    while *edges.last().unwrap() <= hi && edges.len() < 200 {
        let next = edges.last().unwrap() + w;
        edges.push(next);
    }
    if edges.len() < 2 {
        edges.push(start + w);
    }
    let mut counts = vec![0.0; edges.len() - 1];
    for v in vals {
        let i = (((v - start) / w).floor() as usize).min(counts.len() - 1);
        counts[i] += 1.0;
    }
    (edges, counts)
}
