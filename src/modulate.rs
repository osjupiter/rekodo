// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdough.mjs>
// Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/modulators.mjs>
//! How controls move: envelopes, lfo, env and buses. All by the same rules as WebAudio and superdough
use crate::{
    dsp::*,
    params::{ParamVal, Params, n},
};
use std::f64::consts::TAU;
/// From the start of a note until it has faded out
pub struct DrawCurve {
    a: f64,
    d: f64,
    s: f64,
    pub r: f64,
    hold: f64,
    top: f64,
}
impl DrawCurve {
    pub fn new(v: &Params, hold: f64, top: f64, with_default: [f64; 4]) -> Self {
        let q = [n(v, "attack"), n(v, "decay"), n(v, "sustain"), n(v, "release")];
        let [a, d, s, r] = if q.iter().all(|x| x.is_none()) {
            with_default
        } else {
            let s = q[2].unwrap_or(if q[1].is_none() { 1.0 } else { 0.001 });
            [q[0].unwrap_or(0.0).max(0.001), q[1].unwrap_or(0.0).max(0.001), s.min(1.0), q[3].unwrap_or(0.0).max(0.01)]
        };
        DrawCurve { a, d, s, r, hold, top }
    }
    pub fn inner(&self, t: f64) -> f64 {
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
            self.inner(t)
        } else {
            self.inner(self.hold) * (1.0 - (t - self.hold) / self.r).max(0.0)
        } * self.top) as f32
    }
    pub fn end(&self) -> f64 {
        self.hold + self.r + 0.01
    }
}
/// A line scheduled as in WebAudio. Moves from point to point, linearly or exponentially
pub struct Line {
    pub p: Vec<(f64, f64)>,
    pub exp: bool,
}
impl Line {
    /// Attack, decay, sustain, release. [a, d, s, r] moves from min to max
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
        Line { p, exp }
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
/// Fills in what is missing. Uses with_default if none of the four is written
pub fn adsr(q: [Option<f64>; 4], with_default: [f64; 4]) -> [f64; 4] {
    if q.iter().all(|x| x.is_none()) {
        return with_default;
    }
    let s = q[2].unwrap_or(if q[1].is_none() { 1.0 } else { 0.001 });
    [q[0].unwrap_or(0.0).max(0.001), q[1].unwrap_or(0.0).max(0.001), s.min(1.0), q[3].unwrap_or(0.0).max(0.01)]
}
pub fn adsr4(v: &Params, k: [&str; 4]) -> [Option<f64>; 4] {
    k.map(|k| n(v, k))
}
/// Timing of one note: sample offset of its start, length, when the sound ends, when the effects end, bar and sample from the start of the song
pub struct Timing {
    t0: f64,
    pub sub: f64,
    pub dur: f64,
    pub end: f64,
    pub finish_at: f64,
    cycle_pos: f64,
    pub cps: f64,
    i0: usize,
}
thread_local!(static RELIES_ON: std::cell::Cell<u8> = const { std::cell::Cell::new(0) });
/// What a note depended on about where in the song it plays. Decides whether another note with the same controls can reuse it
pub const BLOCK_PHASE: u8 = 1; // where in the 128-sample block it starts
pub const CLOCK: u8 = 2; // the time itself (phase of a free-running lfo, random seeds)
pub fn reset_reliance() {
    RELIES_ON.set(0)
}
pub fn reliance() -> u8 {
    RELIES_ON.get()
}
fn rely_on(x: u8) {
    RELIES_ON.set(RELIES_ON.get() | x)
}
impl Timing {
    pub fn new(t0: f64, sub: f64, dur: f64, end: f64, finish_at: f64, cycle_pos: f64, cps: f64, i0: usize) -> Self {
        Timing { t0, sub, dur, end, finish_at, cycle_pos, cps, i0 }
    }
    /// The same with another end for the effects
    pub fn finish_at(&self, finish_at: f64) -> Self {
        Timing { finish_at, ..*self }
    }
    /// Seconds from the start of the song
    pub fn t0(&self) -> f64 {
        rely_on(CLOCK);
        self.t0
    }
    /// Bars from the start of the song
    pub fn cycle_pos(&self) -> f64 {
        rely_on(CLOCK);
        self.cycle_pos
    }
    /// Position within the 128-sample block
    pub fn inner(&self, i: usize) -> usize {
        rely_on(BLOCK_PHASE);
        (self.i0 + i) % 128
    }
    /// Samples from the start of the song
    pub fn program(&self, i: usize) -> usize {
        rely_on(CLOCK);
        self.i0 + i
    }
    /// Are we past the end of the effects?
    pub fn is_past(&self, k: usize) -> bool {
        self.t(k) >= self.finish_at
    }
    /// Where the parts that work in 128-sample blocks start
    pub fn reset(&self) -> usize {
        rely_on(BLOCK_PHASE);
        (((self.t0 * SR as f64 / 128.0).floor() as i64 + 1) * 128 - self.i0 as i64).max(0) as usize
    }
    pub fn t(&self, i: usize) -> f64 {
        self.sub + i as f64 / SR as f64
    }
    /// First sample of that block
    pub fn block_phase(&self, i: usize) -> usize {
        rely_on(BLOCK_PHASE);
        let a = self.i0 + i;
        (a - a % 128).max(self.i0) - self.i0
    }
}
/// Lfo shapes, in superdough's order
pub fn lfo_shape(k: usize, p: f64, skew: f64) -> f64 {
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
pub fn shape_no(v: Option<&ParamVal>) -> usize {
    match v {
        Some(ParamVal::Str(s)) => ["tri", "sine", "ramp", "saw", "square"].iter().position(|x| x == s).unwrap_or(0),
        Some(x) => x.num().unwrap_or(0.0).rem_euclid(5.0) as usize,
        None => 0,
    }
}
/// An lfo. rate, depth and so on may move too
pub struct Lfo<'a> {
    pub pat_kind: usize,
    pub rate: &'a dyn Fn(usize) -> f64,
    pub depth: &'a dyn Fn(usize) -> f64,
    pub dc: f64,
    pub skew: f64,
    pub iso: f64,
    pub curve: f64,
    pub width: Option<(f64, f64)>,
}
impl Lfo<'_> {
    /// The phase it starts at (in turns), or the swing itself if there is no width
    pub fn curve_of(&self, t: &Timing, m: usize) -> Vec<f32> {
        let mut o = vec![0f32; m];
        let mut p = self.iso.rem_euclid(1.0);
        let b0 = t.reset();
        for k in (b0..m).step_by(128) {
            if t.is_past(k) {
                break;
            }
            let (f, d) = ((self.rate)(k), (self.depth)(k));
            let (lo, hi) = self.width.unwrap_or((self.dc * d, self.dc * d + d));
            let (lo, hi) = (lo.min(hi), lo.max(hi));
            for y in &mut o[k..(k + 128).min(m)] {
                let v = (lfo_shape(self.pat_kind, p, self.skew) + self.dc) * d;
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
/// lfo({…}), env({…}) and bmod({…}) of the score. The control they move is found by name
pub struct Modulation<'a> {
    v: Vec<(&'static str, &'a str, &'a ParamVal, Option<usize>)>,
    bus: &'a std::collections::HashMap<String, Stereo>,
    t: &'a Timing,
    m: usize,
}
impl<'a> Modulation<'a> {
    pub fn new(v: &'a Params, t: &'a Timing, bus: &'a std::collections::HashMap<String, Stereo>, m: usize) -> Self {
        let mut o = vec![];
        let mut put = |k: &'static str, x: Option<&'a ParamVal>, fx: Option<usize>| {
            if let Some(ParamVal::Obj(x)) = x {
                for (id, x) in x {
                    o.push((k, id.as_str(), x, x.n("fxi").map(|i| i as usize).or(fx)))
                }
            }
        };
        if let Some(ParamVal::List(f)) = v.get("FX") {
            for (i, f) in f.iter().enumerate() {
                for k in ["lfo", "env", "bmod"] {
                    put(k, f.get(k), Some(i))
                }
            }
        }
        for k in ["lfo", "env", "bmod"] {
            put(k, v.get(k), None)
        }
        Modulation { v: o, bus, t, m }
    }
    /// The sum of everything that moves one of these names, given the current value and whether it is a frequency
    pub fn curve_of(&self, fx: Option<usize>, name: &[&str], now_val: f64, is_freq: bool) -> Option<Vec<f32>> {
        self.deep(fx, name, now_val, is_freq, 0)
    }
    fn deep(&self, fx: Option<usize>, name: &[&str], now_val: f64, is_freq: bool, fk: usize) -> Option<Vec<f32>> {
        if self.v.is_empty() || fk > 3 {
            return None;
        }
        let now_val = if now_val == 0.0 { 1.0 } else { now_val };
        let mut o: Option<Vec<f32>> = None;
        for (k, id, x, f) in &self.v {
            let target = x.get("control").map_or(String::new(), |c| c.str());
            let sub = x.get("subControl").map_or(String::new(), |c| c.str());
            let target = if target.starts_with("lfo") || target.starts_with("env") || target.starts_with("bmod") {
                format!("{target}/{sub}")
            } else {
                target
            };
            if *f != fx || !name.contains(&target.as_str()) {
                continue;
            }
            let depth = x.n("depthabs").unwrap_or(x.n("depth").unwrap_or(1.0) * now_val);
            let width = if is_freq && now_val >= 30.0 { Some((20.0 - now_val, 24000.0 - now_val)) } else { None };
            let read_mod = |s: &[&str], b: f64, sh: bool| {
                let a: Vec<String> = s.iter().map(|s| format!("{k}_{id}/{s}")).collect();
                self.deep(None, &a.iter().map(|x| x.as_str()).collect::<Vec<_>>(), b, sh, fk + 1)
            };
            let append_to = |b: f64, y: Option<Vec<f32>>| move |i: usize| b + y.as_ref().map_or(0.0, |y| y[i] as f64);
            let y: Vec<f32> = match *k {
                "lfo" => {
                    let rate = x.n("sync").map(|s| s * self.t.cps).or(x.n("rate")).unwrap_or(1.0);
                    let map_time = if x.n("retrig").unwrap_or(0.0) > 0.5 { 0.0 } else { self.t.cycle_pos() / self.t.cps };
                    let (r, d) = (
                        append_to(rate, read_mod(&["", "rate", "sync"], rate, true)),
                        append_to(depth, read_mod(&["depth", "depthabs"], depth, false)),
                    );
                    Lfo {
                        pat_kind: shape_no(x.get("shape")),
                        rate: &r,
                        depth: &d,
                        dc: x.n("dcoffset").unwrap_or(-0.5),
                        skew: x.n("skew").unwrap_or(0.5),
                        iso: map_time * rate + x.n("phaseoffset").unwrap_or(0.0),
                        curve: x.n("curve").unwrap_or(1.0),
                        width,
                    }
                    .curve_of(self.t, self.m)
                }
                "env" => env(x, depth, &append_to(0.0, read_mod(&["", "depth", "depthabs"], depth, false)), width, self.t, self.m),
                _ => {
                    let Some(b) = self.bus.get(&x.get("bus").map_or("0".into(), |b| b.str())) else { continue };
                    let dc = x.n("dc").unwrap_or(0.0);
                    (0..self.m)
                        .map(|i| {
                            let j = self.t.program(i);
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
/// Controls that lfo, env and bmod can move (real names)
const MODULATABLE: &str = " stretch gain postgain pan tremolo tremolosync tremolodepth cutoff resonance hcutoff hresonance bandf bandq vowel coarse crush shape distort distorttype phaserrate phasersweep phasercenter phaserdepth delay room s note freq detune spread wt warp wtrate wtsync wtdepth warprate warpsync warpdepth pw pwrate pwsweep vib vibmod fmi fmi2 fmi3 fmi4 fmi5 fmi6 fmi7 fmi8 fmh fmh2 fmh3 fmh4 fmh5 fmh6 fmh7 fmh8 lfo env bmod ";
/// The error for trying to move something that cannot move
pub fn cannot_modulate(v: &Params) -> Option<String> {
    let inspect = |v: &dyn Fn(&str) -> Option<ParamVal>, inner: bool| {
        ["lfo", "env", "bmod"].iter().find_map(|k| {
            if let Some(ParamVal::Obj(l)) = v(k) {
                l.iter().find_map(|(_, x)| {
                    let c = x.get("control").map_or(String::new(), |c| c.str());
                    let m = c.split('_').next().unwrap();
                    let sub = x.get("subControl").map_or(String::new(), |c| c.str());
                    let ok = MODULATABLE.contains(&format!(" {m} ")) || inner && ["delaytime", "delaysync", "delayfeedback"].contains(&m);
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
    if let Some(ParamVal::List(f)) = v.get("FX") {
        for f in f {
            if let Some(e) = inspect(&|k| f.get(k).cloned(), true) {
                return Some(e);
            }
        }
    }
    inspect(&|k| v.get(k).cloned(), false)
}
/// The line of env({…}). Its value is set every 128 samples
fn env(x: &ParamVal, depth: f64, dy: &dyn Fn(usize) -> f64, width: Option<(f64, f64)>, t: &Timing, m: usize) -> Vec<f32> {
    let g = |k: &str, d: f64| x.n(k).unwrap_or(d);
    let (a, d, s) = (g("attack", 0.005).max(0.0), g("decay", 0.14).max(0.0), g("sustain", 0.0).clamp(0.0, 1.0));
    let bend = |p: f64, c: f64| {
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
    for k in (t.reset()..m).step_by(128) {
        let e = t.t(k);
        if e >= t.finish_at {
            break;
        }
        let now_val = |st: i32| {
            let v = match st {
                0 => {
                    if a == 0.0 {
                        1.0
                    } else {
                        bend((e / a).min(1.0), g("acurve", 0.0))
                    }
                }
                1 => {
                    if a + d == 0.0 || s == 1.0 {
                        s
                    } else {
                        1.0 + (s - 1.0) * bend((e / (a + d)).min(1.0), g("dcurve", 0.0))
                    }
                }
                _ => s,
            } * (depth + dy(k));
            width.map_or(v, |h| v.clamp(h.0, h.1)) as f32
        };
        o[k] = now_val(st);
        if st == 0 && e >= a {
            st = 1
        }
        if st == 1 && e >= a + d {
            st = 2
        }
        let v = now_val(st);
        for y in &mut o[k + 1..(k + 128).min(m)] {
            *y = v
        }
    }
    o
}
/// A filter whose frequency moves (new coefficients every sample)
#[derive(Default, Clone)]
pub struct Moving([f64; 4]);
impl Moving {
    pub fn coeffs(kind: &str, f: f64, q: f64) -> [f64; 5] {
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
