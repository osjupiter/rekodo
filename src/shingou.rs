// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2024 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/signal.mjs>
//! 切れ目のない波と乱数。乱数は時刻から決まるので、同じ譜面なら毎回同じ (Strudelと同じ値になる)
use crate::{js::V, pat::*};
use std::{cell::Cell, f64::consts::PI};
thread_local! { static TANE: Cell<f64> = const { Cell::new(0.0) }; pub static SEIMITSU: Cell<bool> = const { Cell::new(false) } } // seed(…) の番号, useRNG('precise')
fn suu(f: impl Fn(f64) -> f64 + 'static) -> Pat {
    Pat::nami(move |t| V::Num(f(t.f())))
}
fn amari(x: f64, m: f64) -> f64 {
    (x % m + m) % m
}
fn xorwise(x: i32) -> i32 {
    let a = x.wrapping_shl(13) ^ x;
    let b = (a >> 17) ^ a;
    b.wrapping_shl(5) ^ b
}
fn maze(t: f64, i: u32, tane: f64) -> f64 {
    let t = (t * 536870912.0).floor();
    let lo = t.rem_euclid(4294967296.0) as u32;
    let hi = (t / 4294967296.0).floor() as i64 as u32;
    let k = lo
        ^ (hi ^ 0x85ebca6b).wrapping_mul(0xc2b2ae35)
        ^ (i ^ 0x7f4a7c15).wrapping_mul(0x9e3779b9)
        ^ (tane as i64 as u32 ^ 0x165667b1).wrapping_mul(0x27d4eb2d);
    let mut x = k;
    x ^= x >> 16;
    x = x.wrapping_mul(0x85ebca6b);
    x ^= x >> 13;
    x = x.wrapping_mul(0xc2b2ae35);
    x ^= x >> 16;
    x as f64 / 4294967296.0
}
/// 時刻 t の乱数を n 個 (1個のときは 0〜1、2個以上はマイナスも出る)
pub fn rands(t: f64, n: usize) -> Vec<f64> {
    let tane = TANE.get();
    if SEIMITSU.get() {
        return (0..n).map(|i| maze(t, i as u32, tane)).collect();
    }
    let x = (t + tane) / 300.0;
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
    suu(r1)
}
pub fn irand(n: f64) -> Pat {
    suu(move |t| (r1(t) * n).trunc())
}
/// seed(n): 中の乱数を別のものにする
pub fn tane(p: &Pat, f: impl Fn(f64) -> f64 + 'static) -> Pat {
    let (p, k) = (p.clone(), p.kazu);
    Pat::new(move |s| {
        let m = TANE.get();
        TANE.set(f(m));
        let o = p.kiku(s.0, s.1);
        TANE.set(m);
        o
    })
    .ho(k)
}
/// with の値が x 以下の所を消す
pub fn herasu(p: &Pat, with: &Pat, x: f64) -> Pat {
    p.awase(&with.nokosu(move |h| h.v.num().is_some_and(|v| v > x)), false, |a, _| Some(a.clone()))
}
/// 0〜1の値で、並びのどれかを選ぶ
pub fn erabu(p: &Pat, v: Vec<Pat>, t: Tsunagi) -> Pat {
    if v.is_empty() {
        return Pat::mu();
    }
    p.musubu(t, move |x| v[((x.num().unwrap_or(0.0) * v.len() as f64).floor().max(0.0) as usize).min(v.len() - 1)].clone())
}
pub fn kaeru(p: &Pat, f: impl Fn(f64) -> f64 + 'static) -> Pat {
    p.map(move |v| v.num().map_or(V::Nai, |x| V::Num(f(x))))
}
pub fn run(n: &Pat) -> Pat {
    let n = n.clone();
    let k = n.kazu;
    n.hiraku(|v| {
        let n = v.num().unwrap_or(0.0);
        kaeru(&suu(|t| amari(t, 1.0)), move |x| (x * n + 0.5).floor()).segment(Bu::kara(n))
    })
    .ho(k)
}
pub fn randrun(n: i128) -> Pat {
    if n < 1 {
        return Pat::mu();
    }
    Pat::nami(move |t| {
        let r = rands(t.yuka().f() + 0.5, n as usize);
        let mut j: Vec<usize> = (0..n as usize).collect();
        j.sort_by(|a, b| r[*a].total_cmp(&r[*b]));
        V::Num(j[(t.nokori() * Bu(n, 1)).yuka().0.rem_euclid(n) as usize] as f64)
    })
    .segment(Bu(n, 1))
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
/// 名前のついた波
pub fn nami(n: &str) -> Option<Pat> {
    if let Some(b) = n.strip_suffix('2')
        && !["log"].contains(&b)
    {
        return nami(b).filter(|_| ["saw", "isaw", "sine", "cosine", "square", "isquare", "tri", "itri", "rand"].contains(&b)).map(|p| {
            if b == "sine" {
                suu(|t| (PI * 2.0 * t).sin())
            } else if b == "cosine" {
                suu(|t| (PI * 2.0 * t).sin()).early(Bu(1, 4))
            } else {
                kaeru(&p, |x| x * 2.0 - 1.0)
            }
        });
    }
    let nagasa = |f: fn(Bu) -> f64| Pat::new(move |s| vec![Hap { whole: None, part: s, v: V::Num(f(s.1 - s.0)), fuda: None }]);
    Some(match n {
        "saw" => suu(|t| amari(t, 1.0)),
        "isaw" => suu(|t| 1.0 - amari(t, 1.0)),
        "sine" => suu(|t| ((PI * 2.0 * t).sin() + 1.0) / 2.0),
        "cosine" => nami("sine")?.early(Bu(1, 4)),
        "square" => suu(|t| amari(t * 2.0, 2.0).floor()),
        "isquare" => suu(|t| 1.0 - amari(t * 2.0, 2.0).floor()),
        "tri" => Pat::retsu(vec![nami("saw")?, nami("isaw")?]),
        "itri" => Pat::retsu(vec![nami("isaw")?, nami("saw")?]),
        "time" => suu(|t| t),
        "rand" => rand(),
        "perlin" => suu(perlin),
        "berlin" => suu(berlin),
        "brand" => Pat::nami(|t| V::Bool(r1(t.f()) < 0.5)),
        "cyclesPer" => nagasa(|d| d.f()),
        "secondsPer" | "sper" => nagasa(|d| d.f() / crate::kansuu::HAYASA.get()),
        "per" | "perCycle" => nagasa(|d| 1.0 / d.f()),
        "perx" => nagasa(|d| (1.0 / d.f()).ln() / 2f64.ln() + 1.0),
        "open" => suu(|t| t.min(1.0)),
        "close" => suu(|t| (1.0 - t).max(0.0)),
        _ => return None,
    })
}
/// 音と音のあいだを、なめらかにつなぐ
pub fn smooth(p: &Pat) -> Pat {
    let p = p.clone();
    Pat::new(move |s| {
        let h = p.kiku(s.0, s.1);
        let Some(owari) = h.iter().filter_map(|h| h.whole.map(|w| w.1)).max() else { return h };
        let ato = p.kiku(owari, owari);
        let a = |v: &V, i: usize| {
            let v = if let V::List(l) = v { l.get(i).cloned().unwrap_or(V::Nai) } else { v.clone() };
            crate::kansuu::kazu(&v).unwrap_or(f64::NAN)
        };
        h.iter()
            .filter_map(|x| {
                let w = x.whole?;
                let tsugi = h.iter().chain(&ato).rev().find(|y| y.whole.is_some_and(|z| z.0 == w.1));
                let p = a(&x.v, 0);
                let q = if let V::List(_) = x.v { a(&x.v, 1) } else { tsugi.map_or(p, |y| a(&y.v, 0)) };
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
        kaeru(&r, |x| -x).awase(&kaeru(&k, |x| x - 1.0), false, |a, b| Some(V::Num(a.num()? + b.num()?)))
    };
    let ks = k.clone();
    let seg = ks.hiraku(move |v| n.segment(Bu::kara(v.num().unwrap_or(0.0))));
    seg.awase(&pos, false, |a, b| Some(V::Num((((a.num()? as i64) >> (b.num()? as i64).clamp(0, 63)) & 1) as f64)))
}
