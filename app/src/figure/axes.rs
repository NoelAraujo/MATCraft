// SPDX-License-Identifier: AGPL-3.0-or-later

use super::analysis::fmt_g;

/// Limites com números "redondos" e as marcas: passo 1, 2 ou 5 × 10^k, o menor que dá até 10
/// intervalos (assim 1..40 → 0:5:40 e 5..10 → 5:0.5:10, como nas capturas).
pub fn nice_ticks(lo: f64, hi: f64) -> (f64, f64, Vec<f64>) {
    let (mut lo, mut hi) = (lo, hi);
    if !(hi > lo) {
        let c = lo;
        lo = c - 1.0;
        hi = c + 1.0;
    }
    let range = hi - lo;
    let mut e = range.log10().floor() as i32 - 1;
    let step = loop {
        let p = 10f64.powi(e);
        if let Some(s) = [1.0, 2.0, 5.0].iter().map(|m| m * p).find(|s| ((hi / s).ceil() - (lo / s).floor()) <= 10.0 + 1e-9) {
            break s;
        }
        e += 1;
    };
    let a = (lo / step).floor() * step;
    let b = (hi / step).ceil() * step;
    let ticks = ticks_between(a, b, step);
    (a, b, ticks)
}

fn ticks_between(a: f64, b: f64, step: f64) -> Vec<f64> {
    let k0 = (a / step - 1e-9).ceil() as i64;
    let k1 = (b / step + 1e-9).floor() as i64;
    (k0..=k1)
        .take(60)
        .map(|k| {
            let v = k as f64 * step;
            if v.abs() < step * 1e-9 { 0.0 } else { v }
        })
        .collect()
}

pub(super) fn log_limits(lo: f64, hi: f64) -> (f64, f64) {
    let lo = lo.max(1e-300);
    let a = 10f64.powf(lo.log10().floor());
    let mut b = 10f64.powf(hi.max(lo).log10().ceil());
    if b <= a {
        b = a * 10.0;
    }
    (a, b)
}

pub(super) fn tick_values(lo: f64, hi: f64, log: bool) -> Vec<f64> {
    if log {
        let (a, b) = (lo.max(1e-300).log10().ceil() as i32, hi.log10().floor() as i32);
        (a..=b).map(|k| 10f64.powi(k)).collect()
    } else {
        let (_, _, t) = nice_ticks(lo, hi);
        let eps = 1e-9 * (hi - lo).abs();
        t.into_iter().filter(|v| *v >= lo - eps && *v <= hi + eps).collect()
    }
}

pub fn tick_label(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    fmt_g(v, 5)
}
