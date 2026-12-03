//! Geometry: squarified treemaps and SVG path strings. Pure and tested.

use std::fmt::Write as _;

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left.
    pub x: f64,
    /// Top.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

/// A point, with its polar angle and radius when laid out radially.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct P {
    /// X.
    pub x: f64,
    /// Y.
    pub y: f64,
    /// Angle (radial layouts).
    pub a: f64,
    /// Radius (radial layouts).
    pub r: f64,
}

impl P {
    /// A cartesian point.
    #[must_use]
    pub const fn xy(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            a: 0.0,
            r: 0.0,
        }
    }

    /// A polar point.
    #[must_use]
    pub fn polar(a: f64, r: f64) -> Self {
        Self {
            x: r * a.cos(),
            y: r * a.sin(),
            a,
            r,
        }
    }
}

/// A number for an SVG attribute: one decimal, no `-0.0`.
#[must_use]
pub fn n(v: f64) -> String {
    let s = format!("{v:.1}");
    let s = s.strip_suffix(".0").map_or(s.clone(), str::to_owned);
    if s == "-0" { "0".to_owned() } else { s }
}

fn worst(row: &[f64], side: f64) -> f64 {
    let t: f64 = row.iter().sum();
    let mx = row.iter().copied().fold(f64::MIN, f64::max);
    let mn = row.iter().copied().fold(f64::MAX, f64::min);
    if t <= 0.0 || mn <= 0.0 || side <= 0.0 {
        return f64::MAX;
    }
    f64::max((side * side * mx) / (t * t), (t * t) / (side * side * mn))
}

/// Squarified treemap of `values` (any order) in `w × h`. Returns one rect per
/// value, in input order.
#[must_use]
pub fn squarify(values: &[f64], w: f64, h: f64) -> Vec<Rect> {
    let sum: f64 = values.iter().copied().filter(|v| *v > 0.0).sum();
    let mut out = vec![
        Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0
        };
        values.len()
    ];
    if sum <= 0.0 {
        return out;
    }
    let mut order: Vec<usize> = (0..values.len())
        .filter(|&i| values.get(i).is_some_and(|v| *v > 0.0))
        .collect();
    order.sort_by(|&a, &b| {
        values
            .get(b)
            .partial_cmp(&values.get(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let areas: Vec<(usize, f64)> = order
        .iter()
        .map(|&i| (i, values.get(i).copied().unwrap_or(0.0) * w * h / sum))
        .collect();
    let mut r = Rect {
        x: 0.0,
        y: 0.0,
        w,
        h,
    };
    let mut rest: &[(usize, f64)] = &areas;
    while !rest.is_empty() {
        let side = r.w.min(r.h);
        let mut take = 1;
        while take < rest.len() {
            let a: Vec<f64> = rest.iter().take(take).map(|z| z.1).collect();
            let b: Vec<f64> = rest.iter().take(take + 1).map(|z| z.1).collect();
            if worst(&b, side) <= worst(&a, side) {
                take += 1;
            } else {
                break;
            }
        }
        let (row, tail) = rest.split_at(take);
        let t: f64 = row.iter().map(|z| z.1).sum();
        if r.w >= r.h {
            let cw = if r.h > 0.0 { t / r.h } else { 0.0 };
            let mut yy = r.y;
            for &(i, a) in row {
                let hh = if cw > 0.0 { a / cw } else { 0.0 };
                if let Some(o) = out.get_mut(i) {
                    *o = Rect {
                        x: r.x,
                        y: yy,
                        w: cw,
                        h: hh,
                    };
                }
                yy += hh;
            }
            r = Rect {
                x: r.x + cw,
                y: r.y,
                w: r.w - cw,
                h: r.h,
            };
        } else {
            let ch = if r.w > 0.0 { t / r.w } else { 0.0 };
            let mut xx = r.x;
            for &(i, a) in row {
                let ww = if ch > 0.0 { a / ch } else { 0.0 };
                if let Some(o) = out.get_mut(i) {
                    *o = Rect {
                        x: xx,
                        y: r.y,
                        w: ww,
                        h: ch,
                    };
                }
                xx += ww;
            }
            r = Rect {
                x: r.x,
                y: r.y + ch,
                w: r.w,
                h: r.h - ch,
            };
        }
        rest = tail;
    }
    out
}

/// A horizontal S-curve from `a` to `b` (tree), or a curve through the
/// mid-radius (radial).
#[must_use]
pub fn edge(a: P, b: P, radial: bool) -> String {
    if !radial {
        let mx = f64::midpoint(a.x, b.x);
        return format!(
            "M{},{} C{},{} {},{} {},{}",
            n(a.x),
            n(a.y),
            n(mx),
            n(a.y),
            n(mx),
            n(b.y),
            n(b.x),
            n(b.y)
        );
    }
    let m = f64::midpoint(a.r, b.r);
    format!(
        "M{},{} C{},{} {},{} {},{}",
        n(a.x),
        n(a.y),
        n(m * a.a.cos()),
        n(m * a.a.sin()),
        n(m * b.a.cos()),
        n(m * b.a.sin()),
        n(b.x),
        n(b.y)
    )
}

/// `M x,y L x,y …` through `pts`.
#[must_use]
pub fn polyline(pts: &[(f64, f64)]) -> String {
    let mut s = String::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        let _ = write!(s, "{}{},{}", if i == 0 { "M" } else { " L" }, n(*x), n(*y));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squarify_fills_the_box_and_keeps_proportions() {
        let v = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
        let r = squarify(&v, 600.0, 400.0);
        let area: f64 = r.iter().map(|q| q.w * q.h).sum();
        assert!((area - 240_000.0).abs() < 1e-6);
        let total: f64 = v.iter().sum();
        for (q, val) in r.iter().zip(v) {
            assert!((q.w * q.h - val / total * 240_000.0).abs() < 1e-6);
            assert!(
                q.x >= -1e-9
                    && q.y >= -1e-9
                    && q.x + q.w <= 600.0 + 1e-6
                    && q.y + q.h <= 400.0 + 1e-6
            );
        }
    }

    #[test]
    fn squarify_skips_zero_and_empty() {
        assert_eq!(squarify(&[], 10.0, 10.0).len(), 0);
        let r = squarify(&[0.0, 5.0], 10.0, 10.0);
        assert!(r.first().is_some_and(|q| q.w == 0.0));
        assert!(r.get(1).is_some_and(|q| (q.w * q.h - 100.0).abs() < 1e-9));
    }

    #[test]
    fn numbers_are_compact() {
        assert_eq!(n(3.0), "3");
        assert_eq!(n(-0.04), "0");
        assert_eq!(n(2.25), "2.2");
        assert_eq!(
            edge(P::xy(0.0, 0.0), P::xy(10.0, 4.0), false),
            "M0,0 C5,0 5,4 10,4"
        );
    }
}
