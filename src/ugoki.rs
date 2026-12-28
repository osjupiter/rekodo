// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdough.mjs>
// Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/modulators.mjs>
//! つまみの動き。立ち上がりや減り方の線、揺れ(lfo)、env、bus で動かすもの。どれも WebAudio / superdough と同じ決まり
use crate::{
    atai::{Atai, Ne, n},
    oto::*,
};
use std::f64::consts::TAU;
/// 音の立ち上がりから消えるまで
pub struct Kaku {
    a: f64,
    d: f64,
    s: f64,
    pub r: f64,
    hold: f64,
    top: f64,
}
impl Kaku {
    pub fn new(v: &Atai, hold: f64, top: f64, kihon: [f64; 4]) -> Self {
        let q = [n(v, "attack"), n(v, "decay"), n(v, "sustain"), n(v, "release")];
        let [a, d, s, r] = if q.iter().all(|x| x.is_none()) {
            kihon
        } else {
            let s = q[2].unwrap_or(if q[1].is_none() { 1.0 } else { 0.001 });
            [q[0].unwrap_or(0.0).max(0.001), q[1].unwrap_or(0.0).max(0.001), s.min(1.0), q[3].unwrap_or(0.0).max(0.01)]
        };
        Kaku { a, d, s, r, hold, top }
    }
    pub fn naka(&self, t: f64) -> f64 {
        if t < self.a {
            t / self.a
        } else if t < self.a + self.d {
            1.0 + (t - self.a) * (self.s - 1.0) / self.d
        } else {
            self.s
        }
    }
    #[inline]
    pub fn at(&self, t: f64) -> f32 {
        (if t < 0.0 {
            0.0
        } else if t < self.hold {
            self.naka(t)
        } else {
            self.naka(self.hold) * (1.0 - (t - self.hold) / self.r).max(0.0)
        } * self.top) as f32
    }
    pub fn end(&self) -> f64 {
        self.hold + self.r + 0.01
    }
}
/// WebAudio の予約した線。点から点へ、まっすぐか、かけ算の曲線で動く
pub struct Sen {
    pub p: Vec<(f64, f64)>,
    pub exp: bool,
}
impl Sen {
    /// 立ち上がり・減り・伸ばし・余韻。[a, d, s, r] で min から max へ
    pub fn new(k: [f64; 4], mut min: f64, mut max: f64, hold: f64, exp: bool) -> Self {
        if exp {
            if min == 0.0 {
                min = 0.001
            }
            if max == 0.0 {
                max = 0.001
            }
        }
        let [a, d, s, r] = k;
        let sus = min + s * (max - min);
        let at = |t: f64| {
            let v = if a > t {
                t * (max - min) / a + min
            } else if d == 0.0 {
                max
            } else {
                (t - a) * (sus - max) / d + max
            };
            if exp && v == 0.0 { 0.001 } else { v }
        };
        let mut p = vec![(0.0, min)];
        if a > hold {
            p.push((hold, at(hold)))
        } else if a + d > hold {
            p.extend([(a, at(a)), (hold, at(hold))])
        } else {
            p.extend([(a, at(a)), (a + d, at(a + d)), (hold, sus)])
        }
        p.push((hold + r, min));
        Sen { p, exp }
    }
    pub fn at(&self, t: f64) -> f64 {
        let i = self.p.partition_point(|x| x.0 <= t);
        if i == 0 {
            return self.p[0].1;
        }
        if i == self.p.len() {
            return self.p[i - 1].1;
        }
        let ((t0, a), (t1, b)) = (self.p[i - 1], self.p[i]);
        let k = (t - t0) / (t1 - t0);
        if !self.exp {
            a + (b - a) * k
        } else if a * b > 0.0 {
            a * (b / a).powf(k)
        } else {
            a
        }
    }
}
/// 決まっていない所をうめる。4つとも書いてなければ kihon
pub fn adsr(q: [Option<f64>; 4], kihon: [f64; 4]) -> [f64; 4] {
    if q.iter().all(|x| x.is_none()) {
        return kihon;
    }
    let s = q[2].unwrap_or(if q[1].is_none() { 1.0 } else { 0.001 });
    [q[0].unwrap_or(0.0).max(0.001), q[1].unwrap_or(0.0).max(0.001), s.min(1.0), q[3].unwrap_or(0.0).max(0.01)]
}
pub fn yon(v: &Atai, k: [&str; 4]) -> [Option<f64>; 4] {
    k.map(|k| n(v, k))
}
/// 1音の時刻まわり。sub=頭のサンプルのずれ, dur=長さ, end=音が消えるまで, owari=効果が止まるまで, kai=曲の頭からの小節, i0=曲の頭からのサンプル
pub struct Toki {
    t0: f64,
    pub sub: f64,
    pub dur: f64,
    pub end: f64,
    pub owari: f64,
    kai: f64,
    pub cps: f64,
    i0: usize,
}
thread_local!(static TAYORI: std::cell::Cell<u8> = const { std::cell::Cell::new(0) });
/// 音が「曲のどこで鳴るか」のどれに頼ったか。同じつまみの音を使い回してよいかを決める
pub const KUGIRI: u8 = 1; // 128サンプルの区切りの、どこから始まるか
pub const JIKOKU: u8 = 2; // 時刻そのもの (止まらない揺れの位置、乱数の種)
pub fn tayori_hajime() {
    TAYORI.set(0)
}
pub fn tayori() -> u8 {
    TAYORI.get()
}
fn tayoru(x: u8) {
    TAYORI.set(TAYORI.get() | x)
}
impl Toki {
    pub fn new(t0: f64, sub: f64, dur: f64, end: f64, owari: f64, kai: f64, cps: f64, i0: usize) -> Self {
        Toki { t0, sub, dur, end, owari, kai, cps, i0 }
    }
    /// 効果が止まる所だけ変えたもの
    pub fn owari(&self, owari: f64) -> Self {
        Toki { owari, ..*self }
    }
    /// 曲の頭からの秒
    pub fn t0(&self) -> f64 {
        tayoru(JIKOKU);
        self.t0
    }
    /// 曲の頭からの小節
    pub fn kai(&self) -> f64 {
        tayoru(JIKOKU);
        self.kai
    }
    /// 128サンプルの区切りの中で何番目か
    pub fn naka(&self, i: usize) -> usize {
        tayoru(KUGIRI);
        (self.i0 + i) % 128
    }
    /// 曲の頭から数えたサンプル
    pub fn zenbu(&self, i: usize) -> usize {
        tayoru(JIKOKU);
        self.i0 + i
    }
    /// 効果が止まる所をすぎたか
    pub fn sugita(&self, k: usize) -> bool {
        self.t(k) >= self.owari
    }
    /// 128サンプルずつの区切りで動く部品が、動き始める所
    pub fn hajime(&self) -> usize {
        tayoru(KUGIRI);
        (((self.t0 * SR as f64 / 128.0).floor() as i64 + 1) * 128 - self.i0 as i64).max(0) as usize
    }
    pub fn t(&self, i: usize) -> f64 {
        self.sub + i as f64 / SR as f64
    }
    /// その区切りの頭のサンプル
    pub fn kugiri(&self, i: usize) -> usize {
        tayoru(KUGIRI);
        let a = self.i0 + i;
        (a - a % 128).max(self.i0) - self.i0
    }
}
/// 揺れの形。並びは superdough と同じ
pub fn katachi(k: usize, p: f64, skew: f64) -> f64 {
    match k {
        1 => (TAU * p).sin() * 0.5 + 0.5,
        2 => p,
        3 => 1.0 - p,
        4 => {
            if p >= skew {
                0.0
            } else {
                1.0
            }
        }
        _ => {
            if p >= skew {
                let x = 1.0 - skew;
                1.0 / x - p / x
            } else {
                p / skew
            }
        }
    }
}
pub fn katachi_no(v: Option<&Ne>) -> usize {
    match v {
        Some(Ne::Str(s)) => ["tri", "sine", "ramp", "saw", "square"].iter().position(|x| x == s).unwrap_or(0),
        Some(x) => x.num().unwrap_or(0.0).rem_euclid(5.0) as usize,
        None => 0,
    }
}
/// 揺れの線。rate, depth などは途中で動いてもいい
pub struct Lfo<'a> {
    pub kata: usize,
    pub rate: &'a dyn Fn(usize) -> f64,
    pub depth: &'a dyn Fn(usize) -> f64,
    pub dc: f64,
    pub skew: f64,
    pub iso: f64,
    pub curve: f64,
    pub haba: Option<(f64, f64)>,
}
impl Lfo<'_> {
    /// iso = 動き始めの位置 (何回転め)。haba がなければ、揺れの幅そのもの
    pub fn sen(&self, t: &Toki, m: usize) -> Vec<f32> {
        let mut o = vec![0f32; m];
        let mut p = self.iso.rem_euclid(1.0);
        let b0 = t.hajime();
        for k in (b0..m).step_by(128) {
            if t.sugita(k) {
                break;
            }
            let (f, d) = ((self.rate)(k), (self.depth)(k));
            let (lo, hi) = self.haba.unwrap_or((self.dc * d, self.dc * d + d));
            let (lo, hi) = (lo.min(hi), lo.max(hi));
            for y in &mut o[k..(k + 128).min(m)] {
                let v = (katachi(self.kata, p, self.skew) + self.dc) * d;
                let v = if self.curve == 1.0 { v } else { v.powf(self.curve) };
                *y = if v.is_nan() { 0.0 } else { v.max(lo).min(hi) as f32 };
                p += f / SR as f64;
                if p > 1.0 {
                    p -= 1.0
                }
            }
        }
        o
    }
}
/// 譜面の lfo({…}), env({…}), bmod({…})。どのつまみを動かすか名前で探す
pub struct Yure<'a> {
    v: Vec<(&'static str, &'a str, &'a Ne, Option<usize>)>,
    bus: &'a std::collections::HashMap<String, Naga>,
    t: &'a Toki,
    m: usize,
}
impl<'a> Yure<'a> {
    pub fn new(v: &'a Atai, t: &'a Toki, bus: &'a std::collections::HashMap<String, Naga>, m: usize) -> Self {
        let mut o = vec![];
        let mut ireru = |k: &'static str, x: Option<&'a Ne>, fx: Option<usize>| {
            if let Some(Ne::Obj(x)) = x {
                for (id, x) in x {
                    o.push((k, id.as_str(), x, x.n("fxi").map(|i| i as usize).or(fx)))
                }
            }
        };
        if let Some(Ne::List(f)) = v.get("FX") {
            for (i, f) in f.iter().enumerate() {
                for k in ["lfo", "env", "bmod"] {
                    ireru(k, f.get(k), Some(i))
                }
            }
        }
        for k in ["lfo", "env", "bmod"] {
            ireru(k, v.get(k), None)
        }
        Yure { v: o, bus, t, m }
    }
    /// na のどれかを動かす線を全部足したもの。ima=いまの値, shuha=周波数のつまみか
    pub fn sen(&self, fx: Option<usize>, na: &[&str], ima: f64, shuha: bool) -> Option<Vec<f32>> {
        self.fukai(fx, na, ima, shuha, 0)
    }
    fn fukai(&self, fx: Option<usize>, na: &[&str], ima: f64, shuha: bool, fuka: usize) -> Option<Vec<f32>> {
        if self.v.is_empty() || fuka > 3 {
            return None;
        }
        let ima = if ima == 0.0 { 1.0 } else { ima };
        let mut o: Option<Vec<f32>> = None;
        for (k, id, x, f) in &self.v {
            let saki = x.get("control").map_or(String::new(), |c| c.str());
            let sub = x.get("subControl").map_or(String::new(), |c| c.str());
            let saki =
                if saki.starts_with("lfo") || saki.starts_with("env") || saki.starts_with("bmod") { format!("{saki}/{sub}") } else { saki };
            if *f != fx || !na.contains(&saki.as_str()) {
                continue;
            }
            let depth = x.n("depthabs").unwrap_or(x.n("depth").unwrap_or(1.0) * ima);
            let haba = if shuha && ima >= 30.0 { Some((20.0 - ima, 24000.0 - ima)) } else { None };
            let me = |s: &[&str], b: f64, sh: bool| {
                let a: Vec<String> = s.iter().map(|s| format!("{k}_{id}/{s}")).collect();
                self.fukai(None, &a.iter().map(|x| x.as_str()).collect::<Vec<_>>(), b, sh, fuka + 1)
            };
            let tasu = |b: f64, y: Option<Vec<f32>>| move |i: usize| b + y.as_ref().map_or(0.0, |y| y[i] as f64);
            let y: Vec<f32> = match *k {
                "lfo" => {
                    let rate = x.n("sync").map(|s| s * self.t.cps).or(x.n("rate")).unwrap_or(1.0);
                    let jikan = if x.n("retrig").unwrap_or(0.0) > 0.5 { 0.0 } else { self.t.kai() / self.t.cps };
                    let (r, d) = (tasu(rate, me(&["", "rate", "sync"], rate, true)), tasu(depth, me(&["depth", "depthabs"], depth, false)));
                    Lfo {
                        kata: katachi_no(x.get("shape")),
                        rate: &r,
                        depth: &d,
                        dc: x.n("dcoffset").unwrap_or(-0.5),
                        skew: x.n("skew").unwrap_or(0.5),
                        iso: jikan * rate + x.n("phaseoffset").unwrap_or(0.0),
                        curve: x.n("curve").unwrap_or(1.0),
                        haba,
                    }
                    .sen(self.t, self.m)
                }
                "env" => env(x, depth, &tasu(0.0, me(&["", "depth", "depthabs"], depth, false)), haba, self.t, self.m),
                _ => {
                    let Some(b) = self.bus.get(&x.get("bus").map_or("0".into(), |b| b.str())) else { continue };
                    let dc = x.n("dc").unwrap_or(0.0);
                    (0..self.m)
                        .map(|i| {
                            let j = self.t.zenbu(i);
                            let b = if j < b.l.len() { (b.l[j] + b.r[j]) as f64 / 2.0 } else { 0.0 };
                            ((b + dc) * depth / 0.3) as f32
                        })
                        .collect()
                }
            };
            match &mut o {
                Some(o) => {
                    for (a, b) in o.iter_mut().zip(y) {
                        *a += b
                    }
                }
                None => o = Some(y),
            }
        }
        o
    }
}
/// lfo, env, bmod で動かせるつまみ (本名)
const YURERU: &str = " stretch gain postgain pan tremolo tremolosync tremolodepth cutoff resonance hcutoff hresonance bandf bandq vowel coarse crush shape distort distorttype phaserrate phasersweep phasercenter phaserdepth delay room s note freq detune spread wt warp wtrate wtsync wtdepth warprate warpsync warpdepth pw pwrate pwsweep vib vibmod fmi fmi2 fmi3 fmi4 fmi5 fmi6 fmi7 fmi8 fmh fmh2 fmh3 fmh4 fmh5 fmh6 fmh7 fmh8 lfo env bmod ";
/// 動かせないものを動かそうとしていたら、その言いわけ
pub fn yurasenai(v: &Atai) -> Option<String> {
    let miru = |v: &dyn Fn(&str) -> Option<Ne>, naka: bool| {
        ["lfo", "env", "bmod"].iter().find_map(|k| {
            if let Some(Ne::Obj(l)) = v(k) {
                l.iter().find_map(|(_, x)| {
                    let c = x.get("control").map_or(String::new(), |c| c.str());
                    let m = c.split('_').next().unwrap();
                    let sub = x.get("subControl").map_or(String::new(), |c| c.str());
                    let ok = YURERU.contains(&format!(" {m} ")) || naka && ["delaytime", "delaysync", "delayfeedback"].contains(&m);
                    if c.is_empty()
                        || !ok
                        || ["lfo", "env", "bmod"].contains(&m) && !["", "rate", "sync", "depth", "depthabs"].contains(&sub.as_str())
                    {
                        Some(format!(
                            "{k} cannot control {}",
                            if c.is_empty() {
                                "(no control given)".into()
                            } else if sub.is_empty() {
                                c
                            } else {
                                format!("{sub} of {c}")
                            }
                        ))
                    } else {
                        None
                    }
                })
            } else {
                None
            }
        })
    };
    if let Some(Ne::List(f)) = v.get("FX") {
        for f in f {
            if let Some(e) = miru(&|k| f.get(k).cloned(), true) {
                return Some(e);
            }
        }
    }
    miru(&|k| v.get(k).cloned(), false)
}
/// env({…}) の線。128サンプルごとに値が決まる
fn env(x: &Ne, depth: f64, dy: &dyn Fn(usize) -> f64, haba: Option<(f64, f64)>, t: &Toki, m: usize) -> Vec<f32> {
    let g = |k: &str, d: f64| x.n(k).unwrap_or(d);
    let (a, d, s) = (g("attack", 0.005).max(0.0), g("decay", 0.14).max(0.0), g("sustain", 0.0).clamp(0.0, 1.0));
    let mage = |p: f64, c: f64| {
        if p == 0.0 || p == 1.0 {
            p
        } else if c > 0.0 {
            1.0 - (1.0 - p).powf(1.0 + 8.0 * c)
        } else {
            p.powf(1.0 - 8.0 * c)
        }
    };
    let mut o = vec![0f32; m];
    let mut st = 0;
    for k in (t.hajime()..m).step_by(128) {
        let e = t.t(k);
        if e >= t.owari {
            break;
        }
        let ima = |st: i32| {
            let v = match st {
                0 => {
                    if a == 0.0 {
                        1.0
                    } else {
                        mage((e / a).min(1.0), g("acurve", 0.0))
                    }
                }
                1 => {
                    if a + d == 0.0 || s == 1.0 {
                        s
                    } else {
                        1.0 + (s - 1.0) * mage((e / (a + d)).min(1.0), g("dcurve", 0.0))
                    }
                }
                _ => s,
            } * (depth + dy(k));
            haba.map_or(v, |h| v.clamp(h.0, h.1)) as f32
        };
        o[k] = ima(st);
        if st == 0 && e >= a {
            st = 1
        }
        if st == 1 && e >= a + d {
            st = 2
        }
        let v = ima(st);
        for y in &mut o[k + 1..(k + 128).min(m)] {
            *y = v
        }
    }
    o
}
/// 周波数が動くフィルター (係数を1サンプルごとに作り直す)
#[derive(Default, Clone)]
pub struct Ugoku([f64; 4]);
impl Ugoku {
    pub fn keisu(kind: &str, f: f64, q: f64) -> [f64; 5] {
        let w = std::f64::consts::PI * (2.0 * f / SR as f64).clamp(1e-6, 0.99999);
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * if kind == "bp" || kind == "no" { q.max(1e-6) } else { 10f64.powf(q / 20.0) });
        let a0 = 1.0 + al;
        let (b0, b1, b2) = match kind {
            "lp" => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0),
            "hp" => ((1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0),
            "no" => (1.0, -2.0 * c, 1.0),
            _ => (al, 0.0, -al),
        };
        [b0 / a0, b1 / a0, b2 / a0, -2.0 * c / a0, (1.0 - al) / a0]
    }
    #[inline]
    pub fn go(&mut self, k: &[f64; 5], x: f64) -> f64 {
        let z = &mut self.0;
        let y = k[0] * x + k[1] * z[0] + k[2] * z[1] - k[3] * z[2] - k[4] * z[3];
        *z = [x, z[0], y, z[2]];
        y
    }
}
