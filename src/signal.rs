// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2024 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/signal.mjs>
//! Continuous waves and random numbers. The random numbers come from the time, so a score gives the same ones every run (and the same as Strudel)
use crate::{js::V, pattern::*};
use std::{cell::Cell, f64::consts::PI};
thread_local! { static SEED: Cell<f64> = const { Cell::new(0.0) }; pub static PRECISE: Cell<bool> = const { Cell::new(false) } } // the number of seed(…), and useRNG('precise')
fn number_of(f: impl Fn(f64) -> f64 + 'static) -> Pat {
    Pat::new_buffer(move |t| V::Num(f(t.f())))
}
fn modulo(x: f64, m: f64) -> f64 {
    (x % m + m) % m
}
fn xorwise(x: i32) -> i32 {
    let a = x.wrapping_shl(13) ^ x;
    let b = (a >> 17) ^ a;
    b.wrapping_shl(5) ^ b
}
fn blend(t: f64, i: u32, seed_of: f64) -> f64 {
    let t = (t * 536870912.0).floor();
    let lo = t.rem_euclid(4294967296.0) as u32;
    let hi = (t / 4294967296.0).floor() as i64 as u32;
    let k = lo
        ^ (hi ^ 0x85ebca6b).wrapping_mul(0xc2b2ae35)
        ^ (i ^ 0x7f4a7c15).wrapping_mul(0x9e3779b9)
        ^ (seed_of as i64 as u32 ^ 0x165667b1).wrapping_mul(0x27d4eb2d);
    let mut x = k;
    x ^= x >> 16;
    x = x.wrapping_mul(0x85ebca6b);
    x ^= x >> 13;
    x = x.wrapping_mul(0xc2b2ae35);
    x ^= x >> 16;
    x as f64 / 4294967296.0
}
/// n random numbers at time t (0 to 1 for a single one; two or more can be negative)
pub fn rands(t: f64, n: usize) -> Vec<f64> {
    let seed_of = SEED.get();
    if PRECISE.get() {
        return (0..n).map(|i| blend(t, i as u32, seed_of)).collect();
    }
    let x = (t + seed_of) / 300.0;
    let mut s = xorwise(((x - x.trunc()) * 536870912.0).trunc() as i64 as i32);
    let r = |s: i32| (s % 536870912) as f64 / 536870912.0;
    if n == 1 {
        return vec![r(s).abs()];
    }
    (0..n)
        .map(|_| {
            let v = r(s);
            s = xorwise(s);
            v
        })
        .collect()
}
fn r1(t: f64) -> f64 {
    rands(t, 1)[0]
}
pub fn rand() -> Pat {
    number_of(r1)
}
pub fn irand(n: f64) -> Pat {
    number_of(move |t| (r1(t) * n).trunc())
}
/// seed(n): switches to another set of random numbers
pub fn seed_of(p: &Pat, f: impl Fn(f64) -> f64 + 'static) -> Pat {
    let (p, k) = (p.clone(), p.to_num);
    Pat::new(move |s| {
        let m = SEED.get();
        SEED.set(f(m));
        let o = p.query(s.0, s.1);
        SEED.set(m);
        o
    })
    .with_steps(k)
}
/// Removes the parts where the value of `with` is x or less
pub fn thin_out(p: &Pat, with: &Pat, x: f64) -> Pat {
    p.join_with(&with.keep(move |h| h.v.num().is_some_and(|v| v > x)), false, |a, _| Some(a.clone()))
}
/// Picks one of the patterns by a value from 0 to 1
pub fn choose(p: &Pat, v: Vec<Pat>, t: Join) -> Pat {
    if v.is_empty() {
        return Pat::silence();
    }
    p.bind_join(t, move |x| v[((x.num().unwrap_or(0.0) * v.len() as f64).floor().max(0.0) as usize).min(v.len() - 1)].clone())
}
pub fn can_change(p: &Pat, f: impl Fn(f64) -> f64 + 'static) -> Pat {
    p.map(move |v| v.num().map_or(V::Undef, |x| V::Num(f(x))))
}
pub fn run(n: &Pat) -> Pat {
    let n = n.clone();
    let k = n.to_num;
    n.unwrap_pat(|v| {
        let n = v.num().unwrap_or(0.0);
        can_change(&number_of(|t| modulo(t, 1.0)), move |x| (x * n + 0.5).floor()).segment(Frac::from_val(n))
    })
    .with_steps(k)
}
pub fn randrun(n: i128) -> Pat {
    if n < 1 {
        return Pat::silence();
    }
    Pat::new_buffer(move |t| {
        let r = rands(t.floor_time().f() + 0.5, n as usize);
        let mut j: Vec<usize> = (0..n as usize).collect();
        j.sort_by(|a, b| r[*a].total_cmp(&r[*b]));
        V::Num(j[(t.rest_of() * Frac(n, 1)).floor_time().0.rem_euclid(n) as usize] as f64)
    })
    .segment(Frac(n, 1))
}
fn perlin(t: f64) -> f64 {
    let a = t.floor();
    let x = t - a;
    let s = 6.0 * x.powi(5) - 15.0 * x.powi(4) + 10.0 * x.powi(3);
    let (p, q) = (r1(a), r1(a + 1.0));
    p + s * (q - p)
}
fn berlin(t: f64) -> f64 {
    let a = t.floor();
    let p = r1(a);
    (p + (t - a) * r1(a + 1.0)) / 2.0
}
/// Waves that have a name
pub fn new_buffer(n: &str) -> Option<Pat> {
    if let Some(b) = n.strip_suffix('2')
        && !["log"].contains(&b)
    {
        return new_buffer(b).filter(|_| ["saw", "isaw", "sine", "cosine", "square", "isquare", "tri", "itri", "rand"].contains(&b)).map(
            |p| {
                if b == "sine" {
                    number_of(|t| (PI * 2.0 * t).sin())
                } else if b == "cosine" {
                    number_of(|t| (PI * 2.0 * t).sin()).early(Frac(1, 4))
                } else {
                    can_change(&p, |x| x * 2.0 - 1.0)
                }
            },
        );
    }
    let length = |f: fn(Frac) -> f64| Pat::new(move |s| vec![Hap { whole: None, part: s, v: V::Num(f(s.1 - s.0)), tags: None }]);
    Some(match n {
        "saw" => number_of(|t| modulo(t, 1.0)),
        "isaw" => number_of(|t| 1.0 - modulo(t, 1.0)),
        "sine" => number_of(|t| ((PI * 2.0 * t).sin() + 1.0) / 2.0),
        "cosine" => new_buffer("sine")?.early(Frac(1, 4)),
        "square" => number_of(|t| modulo(t * 2.0, 2.0).floor()),
        "isquare" => number_of(|t| 1.0 - modulo(t * 2.0, 2.0).floor()),
        "tri" => Pat::sequence(vec![new_buffer("saw")?, new_buffer("isaw")?]),
        "itri" => Pat::sequence(vec![new_buffer("isaw")?, new_buffer("saw")?]),
        "time" => number_of(|t| t),
        "rand" => rand(),
        "perlin" => number_of(perlin),
        "berlin" => number_of(berlin),
        "brand" => Pat::new_buffer(|t| V::Bool(r1(t.f()) < 0.5)),
        "cyclesPer" => length(|d| d.f()),
        "secondsPer" | "sper" => length(|d| d.f() / crate::functions::CPS.get()),
        "per" | "perCycle" => length(|d| 1.0 / d.f()),
        "perx" => length(|d| (1.0 / d.f()).ln() / 2f64.ln() + 1.0),
        "open" => number_of(|t| t.min(1.0)),
        "close" => number_of(|t| (1.0 - t).max(0.0)),
        _ => return None,
    })
}
/// Interpolates smoothly between notes
pub fn smooth(p: &Pat) -> Pat {
    let p = p.clone();
    Pat::new(move |s| {
        let h = p.query(s.0, s.1);
        let Some(finish_at) = h.iter().filter_map(|h| h.whole.map(|w| w.1)).max() else { return h };
        let postfix = p.query(finish_at, finish_at);
        let a = |v: &V, i: usize| {
            let v = if let V::List(l) = v { l.get(i).cloned().unwrap_or(V::Undef) } else { v.clone() };
            crate::functions::to_num(&v).unwrap_or(f64::NAN)
        };
        h.iter()
            .filter_map(|x| {
                let w = x.whole?;
                let step_expr = h.iter().chain(&postfix).rev().find(|y| y.whole.is_some_and(|z| z.0 == w.1));
                let p = a(&x.v, 0);
                let q = if let V::List(_) = x.v { a(&x.v, 1) } else { step_expr.map_or(p, |y| a(&y.v, 0)) };
                let k = ((s.0 - w.0) / (w.1 - w.0)).f().max(0.0);
                Some(Hap { v: V::Num(p + (q - p) * k), ..x.clone() })
            })
            .collect()
    })
}
pub fn bits(n: &Pat, k: Option<Pat>) -> Pat {
    let k = k.unwrap_or(Pat::pure(V::Num(16.0)));
    let n = n.clone();
    let pos = {
        let r = run(&k);
        can_change(&r, |x| -x).join_with(&can_change(&k, |x| x - 1.0), false, |a, b| Some(V::Num(a.num()? + b.num()?)))
    };
    let ks = k.clone();
    let seg = ks.unwrap_pat(move |v| n.segment(Frac::from_val(v.num().unwrap_or(0.0))));
    seg.join_with(&pos, false, |a, b| Some(V::Num((((a.num()? as i64) >> (b.num()? as i64).clamp(0, 63)) & 1) as f64)))
}
