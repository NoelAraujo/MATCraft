// SPDX-License-Identifier: AGPL-3.0-or-later

use super::analysis::fmt_g;
use super::model::{AxisProps, AxisScale};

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
    if !range.is_finite() || range <= 0.0 {
        return if lo < hi { (lo, hi, vec![lo, hi]) } else { (-1.0, 1.0, vec![-1.0, 0.0, 1.0]) };
    }
    let mut e = range.log10().floor() as i32 - 1;
    let step = loop {
        let p = 10f64.powf(f64::from(e));
        if !p.is_finite() {
            return (lo, hi, vec![lo, hi]);
        }
        if let Some(s) = [1.0, 2.0, 5.0].iter().map(|m| m * p).find(|s| ((hi / s).ceil() - (lo / s).floor()) <= 10.0 + 1e-9) {
            break s;
        }
        e += 1;
    };
    let a = ((lo / step).floor() * step).max(-f64::MAX);
    let b = ((hi / step).ceil() * step).min(f64::MAX);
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
    let lo = if lo > 0.0 { lo } else { 1e-300 };
    let a = 10f64.powf(lo.log10().floor()).max(f64::from_bits(1));
    let mut b = 10f64.powf(hi.max(lo).log10().ceil()).min(f64::MAX);
    if b <= a {
        b = (a * 10.0).min(f64::MAX);
    }
    (a, b)
}

pub(super) fn tick_values(lo: f64, hi: f64, log: bool) -> Vec<f64> {
    if log {
        if !(0.0 < lo && lo <= hi && hi.is_finite()) {
            return vec![];
        }
        let (a, b) = ((lo.log10() - 1e-12).ceil() as i32, (hi.log10() + 1e-12).floor() as i32);
        (a..=b).map(|k| 10f64.powf(f64::from(k))).collect()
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

#[derive(Clone, Copy)]
pub(super) struct Axis {
    pub limits: [f64; 2],
    pub log: bool,
}

impl Axis {
    pub fn new(
        props: &AxisProps,
        default_log: bool,
        auto: [f64; 2],
        view: Option<[f64; 2]>,
        data: impl IntoIterator<Item = f64>,
    ) -> Self {
        let log = props.scale.map_or(default_log, |scale| scale == AxisScale::Log);
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut closest_negative = f64::NEG_INFINITY;
        let mut least_positive = f64::INFINITY;
        if log {
            for v in data.into_iter().filter(|v| v.is_finite()) {
                lo = lo.min(v);
                hi = hi.max(v);
                if v > 0.0 {
                    least_positive = least_positive.min(v);
                } else if v < 0.0 {
                    closest_negative = closest_negative.max(v);
                }
            }
        }
        let negative = log && hi <= 0.0 && lo < 0.0;
        let valid = |[a, b]: [f64; 2]| {
            a.is_finite() && b.is_finite() && a < b
                && (!log || if negative { b < 0.0 } else { a > 0.0 })
                && (!log || log_coordinate(a) < log_coordinate(b))
        };
        let limits = view.filter(|v| valid(*v))
            .or_else(|| props.limits.filter(|v| valid(*v)))
            .unwrap_or_else(|| {
                if !log {
                    auto
                } else if negative {
                    let (a, b) = log_limits(-closest_negative, -lo);
                    [-b.min(f64::MAX), -a]
                } else if least_positive.is_finite() {
                    let (a, b) = log_limits(least_positive, hi);
                    [a, b.min(f64::MAX)]
                } else {
                    [1.0, 10.0]
                }
            });
        Self { limits, log }
    }

    pub fn accepts(self, value: f64) -> bool {
        value.is_finite() && (!self.log || value.signum() == self.limits[0].signum() && value != 0.0)
    }

    pub fn fraction(self, value: f64) -> f64 {
        let [lo, hi] = self.limits;
        if !self.accepts(value) {
            return f64::NAN;
        }
        if self.log {
            (log_coordinate(value) - log_coordinate(lo)) / (log_coordinate(hi) - log_coordinate(lo))
        } else {
            (value - lo) / (hi - lo)
        }
    }

    pub fn value(self, fraction: f64) -> f64 {
        let [lo, hi] = self.limits;
        if self.log {
            let coordinate = log_coordinate(lo) + fraction * (log_coordinate(hi) - log_coordinate(lo));
            lo.signum() * 10f64.powf(lo.signum() * coordinate)
        } else {
            lo + fraction * (hi - lo)
        }
    }

    pub fn ticks(self, manual: Option<&[f64]>, auto: impl FnOnce() -> Vec<f64>) -> Vec<f64> {
        let values = manual.map_or_else(auto, <[f64]>::to_vec);
        values.into_iter().filter(|&v| {
            let t = self.fraction(v);
            (-1e-9..=1.0 + 1e-9).contains(&t)
        }).collect()
    }

    pub fn auto_ticks(self) -> Vec<f64> {
        let [lo, hi] = self.limits;
        if self.log && hi < 0.0 {
            tick_values(-hi, -lo, true).into_iter().rev().map(|v| -v).collect()
        } else {
            tick_values(lo, hi, self.log)
        }
    }
}

fn log_coordinate(v: f64) -> f64 {
    v.signum() * v.abs().log10()
}
