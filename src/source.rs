// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdough.mjs>
//! Sound sources: waves, noise, recordings, soundfonts and wavetables. Names and formulas follow superdough
use crate::{
    dsp::*,
    modulate::*,
    params::{ParamVal, Params, n, s},
    voice::{Samples, Zone},
};
use std::{
    f64::consts::TAU,
    sync::{Arc, OnceLock},
};
/// Names of the computed sounds
pub const WAVEFORMS: [&str; 27] = [
    "sine",
    "sin",
    "sawtooth",
    "saw",
    "square",
    "sqr",
    "triangle",
    "tri",
    "user",
    "one",
    "white",
    "pink",
    "brown",
    "crackle",
    "supersaw",
    "pulse",
    "bytebeat",
    "sbd",
    "goabd",
    "bus",
    "zzfx",
    "z_sine",
    "z_sawtooth",
    "z_triangle",
    "z_square",
    "z_tan",
    "z_noise",
];
/// The envelope when none is written (waves and noise)
pub const ENV_DEFAULTS: [f64; 4] = [0.001, 0.05, 0.6, 0.01];
/// Pitch movement in cents: penv, vib, and lfo and the like from the score
struct Pitch {
    env: Option<Line>,
    vb: f64,
    vm: f64,
    y: Option<Vec<f32>>,
    yv: Option<Vec<f32>>,
    ym: Option<Vec<f32>>,
    p: f64,
}
impl Pitch {
    fn new(v: &Params, hold: f64, modulation: &Modulation, target: &[&str]) -> Self {
        let q = adsr4(v, ["pattack", "pdecay", "psustain", "prelease"]);
        let env = if q.iter().any(|x| x.is_some()) || n(v, "penv").is_some() {
            let exp = n(v, "pcurve").unwrap_or(0.0) == 1.0;
            let k = adsr(q, [0.2, 0.001, 1.0, 0.001]);
            let c = n(v, "penv").unwrap_or(1.0) * 100.0;
            let a = n(v, "panchor").unwrap_or(k[2]);
            Some(Line::new(k, -c * a, c - c * a, hold, exp))
        } else {
            None
        };
        let (vb, vm) = (n(v, "vib").unwrap_or(0.0), n(v, "vibmod").unwrap_or(0.5));
        let (yv, ym) = if vb > 0.0 {
            (modulation.curve_of(None, &["vib"], vb, true), modulation.curve_of(None, &["vibmod"], vm * 100.0, false))
        } else {
            (None, None)
        };
        Pitch { env, vb, vm, y: modulation.curve_of(None, target, 0.0, false), yv, ym, p: 0.0 }
    }
    fn absent(&self) -> bool {
        self.env.is_none() && self.vb <= 0.0 && self.y.is_none()
    }
    fn gain_at(&mut self, t: f64, i: usize) -> f64 {
        let v = if self.vb > 0.0 {
            let p = if let Some(y) = &self.yv {
                let p = self.p;
                self.p += (self.vb + y[i] as f64) / SR as f64;
                p
            } else {
                self.vb * t
            };
            (self.vm + self.ym.as_ref().map_or(0.0, |y| y[i] as f64 / 100.0)) * (TAU * p).sin() / 12.0
        } else {
            0.0
        } + self.y.as_ref().map_or(0.0, |y| y[i] as f64 / 1200.0);
        match &self.env {
            Some(e) => 2f64.powf(v + e.at(t) / 1200.0),
            None if v != 0.0 => 2f64.powf(v),
            None => 1.0,
        }
    }
}
/// Frequency modulation. w = modulator waves, g = [modulator, target (0 = the note itself), depth]
struct Fm {
    w: Vec<WaveBuf>,
    g: Vec<(usize, usize, f64, Option<Vec<f32>>)>,
    tan: bool,
    ft: f64,
}
struct WaveBuf {
    no: usize,
    pat_kind: String,
    f: f64,
    env: Option<Line>,
    p: f64,
    y: Option<Vec<f32>>,
}
impl Fm {
    fn new(v: &Params, f0: f64, t: &Timing, modulation: &Modulation) -> Option<Self> {
        let name = |k: &str, i: usize| if i == 1 { k.to_string() } else { format!("{k}{i}") };
        let mut g = vec![];
        for i in 1..=8 {
            for j in 0..=8 {
                let k = name("fmi", i);
                if let Some(a) = (if i == j + 1 { n(v, &k) } else { None }).or_else(|| n(v, &format!("fmi{i}{j}"))).filter(|a| *a != 0.0) {
                    g.push((i, j, a, if i == j + 1 { modulation.curve_of(None, &[&k], a, false) } else { None }))
                }
            }
        }
        if g.is_empty() {
            return None;
        }
        let ft = t.t0() - (t.t0().floor() - 1.0).max(0.0); // the modulator starts before the note does
        let w: Vec<WaveBuf> = (1..=8)
            .filter(|i| g.iter().any(|x| x.0 == *i || x.1 == *i))
            .map(|i| {
                let q = ["fmattack", "fmdecay", "fmsustain", "fmrelease"].map(|k| n(v, &name(k, i)));
                let env = if q.iter().any(|x| x.is_some()) {
                    Some(Line::new(adsr(q, [0.0; 4]), 0.0, 1.0, t.dur, s(v, &name("fmenv", i)).is_none_or(|x| x == "exp")))
                } else {
                    None
                };
                let f = f0 * n(v, &name("fmh", i)).unwrap_or(1.0);
                WaveBuf {
                    no: i,
                    pat_kind: s(v, &name("fmwave", i)).unwrap_or("sine".into()),
                    f,
                    env,
                    p: (f * (ft + t.sub)).rem_euclid(1.0),
                    y: modulation.curve_of(None, &[&name("fmh", i)], f, true),
                }
            })
            .collect();
        let tan = g.len() == 1 && g[0].1 == 0 && g[0].3.is_none() && w[0].pat_kind == "sine" && w[0].y.is_none();
        Some(Fm { w, g, tan, ft })
    }
    /// What is added to the frequency of the note itself
    fn at(&mut self, t: f64, i: usize) -> f64 {
        let dt = 1.0 / SR as f64;
        if self.tan {
            let w = &self.w[0];
            return self.g[0].2 * w.f * (TAU * w.f * (t + self.ft)).sin() * w.env.as_ref().map_or(1.0, |e| e.at(t));
        }
        let y: Vec<(usize, f64)> = self
            .w
            .iter()
            .map(|w| {
                (
                    w.no,
                    if let Some(z) = noise_table(&w.pat_kind) {
                        z[i % z.len()] as f64
                    } else {
                        waveform(&w.pat_kind, w.p, (w.f * dt).abs().max(1e-9), &[]).unwrap_or(0.0)
                    } * w.f
                        * w.env.as_ref().map_or(1.0, |e| e.at(t)),
                )
            })
            .collect();
        let g = &self.g;
        let append_to = |j: usize| {
            g.iter()
                .filter(|x| x.1 == j)
                .map(|x| (x.2 + x.3.as_ref().map_or(0.0, |y| y[i] as f64)) * y.iter().find(|y| y.0 == x.0).unwrap().1)
                .sum::<f64>()
        };
        let o = append_to(0);
        let d: Vec<f64> = self.w.iter().map(|w| append_to(w.no)).collect();
        for (w, d) in self.w.iter_mut().zip(d) {
            w.p = (w.p + (w.f + d + w.y.as_ref().map_or(0.0, |y| y[i] as f64)) * dt).rem_euclid(1.0)
        }
        o
    }
}
fn hz(m: f64) -> f64 {
    440.0 * 2f64.powf((m - 69.0) / 12.0)
}
/// Frequency of the note: freq if there is one, otherwise from note
fn frequency(v: &Params, with_default: f64) -> f64 {
    let f = n(v, "freq").filter(|x| *x != 0.0).unwrap_or_else(|| hz(n(v, "note").filter(|x| *x != 0.0).unwrap_or(with_default)));
    n(v, "octave").map_or(f, |o| f * 2f64.powf(o))
}
fn tone(v: &Params) -> Option<f64> {
    n(v, "freq").map(|f| 12.0 * (f / 440.0).log2() + 69.0).or(n(v, "note"))
}
fn blep(p: f64, d: f64) -> f64 {
    if p < d {
        let q = p / d;
        q + q - q * q - 1.0
    } else if p > 1.0 - d {
        let q = (p - 1.0) / d;
        q * q + q + q + 1.0
    } else {
        0.0
    }
}
/// Height of a wave at phase p (0 to 1). d = phase step per sample
pub fn waveform(s: &str, p: f64, d: f64, tb: &[f32]) -> Option<f64> {
    Some(match s {
        "sine" | "sin" => (TAU * p).sin(),
        "sawtooth" | "saw" => {
            let q = (p + 0.5).fract();
            (2.0 * q - 1.0 - blep(q, d)) * 0.848
        }
        "square" | "sqr" => {
            let q = (p + 0.5).fract();
            ((if p < 0.5 { 1.0 } else { -1.0 }) + blep(p, d) - blep(q, d)) * 0.848
        }
        "user" => {
            let q = p * 4096.0;
            let j = q as usize;
            (tb[j] + (tb[j + 1] - tb[j]) * (q - j as f64) as f32) as f64
        }
        "triangle" | "tri" => {
            let q = (p + 0.25).fract();
            1.0 - 4.0 * (q - 0.5).abs()
        }
        _ => return None,
    })
}
/// Two seconds of noise. As in Strudel, every note starts from the same noise
fn noise_table(s: &str) -> Option<&'static [f32]> {
    static Z: [OnceLock<Vec<f32>>; 3] = [const { OnceLock::new() }; 3];
    let i = ["white", "pink", "brown"].iter().position(|x| *x == s)?;
    Some(Z[i].get_or_init(|| {
        let mut g = Rng(0x9e3779b9);
        let (mut b, mut z) = ([0f32; 7], 0f32);
        (0..2 * SR)
            .map(|_| {
                let w = g.f() * 2.0 - 1.0;
                match i {
                    0 => w,
                    2 => {
                        z = (z + 0.02 * w) / 1.02;
                        z
                    }
                    _ => {
                        for (b, (a, c)) in b.iter_mut().zip([
                            (0.99886, 0.0555179),
                            (0.99332, 0.0750759),
                            (0.969, 0.153852),
                            (0.8665, 0.3104856),
                            (0.55, 0.5329522),
                            (-0.7616, -0.016898),
                        ]) {
                            *b = a * *b + w * c
                        }
                        let y = b.iter().sum::<f32>() + w * 0.5362;
                        b[6] = w * 0.115926;
                        y * 0.11
                    }
                }
            })
            .collect()
    }))
}
/// Builds one cycle from a table of partials, scaled so that the peak is 1
fn table(v: &Params, pat_kind: &str, f0: f64) -> Option<Vec<f32>> {
    let sequence = |x: &ParamVal| {
        if let ParamVal::List(l) = x { l.iter().map(|x| x.num().unwrap_or(0.0)).collect() } else { vec![x.num().unwrap_or(0.0)] }
    };
    let q = match v.get("partials") {
        Some(x) => sequence(x),
        None => match v.get("n") {
            Some(ParamVal::List(l)) => l.iter().map(|x| x.num().unwrap_or(0.0)).collect(),
            Some(x) => vec![1.0; x.num().unwrap_or(0.0).max(0.0) as usize],
            None => return None,
        },
    };
    if q.is_empty() {
        return None;
    }
    let ph: Vec<f64> = v.get("phases").map_or(vec![], sequence);
    let k: Vec<(f64, f64, f64)> = q
        .iter()
        .enumerate()
        .filter(|(h, _)| *h == 0 || (*h + 1) as f64 * f0 < SR as f64 / 2.0)
        .map(|(h, a)| {
            let m = (h + 1) as f64;
            let (r, i) = match pat_kind {
                "sawtooth" => (0.0, -1.0 / m),
                "square" => (0.0, if h % 2 == 1 { 0.0 } else { 1.0 / m }),
                "triangle" => (if h % 2 == 1 { 0.0 } else { 1.0 / (m * m) }, 0.0),
                _ => (0.0, 1.0),
            };
            let (r, i) = (r * a, i * a);
            let (s, c) = (TAU * ph.get(h).copied().unwrap_or(0.0)).sin_cos();
            (m, c * r - s * i, s * r + c * i)
        })
        .collect();
    let t: Vec<f64> = (0..4097)
        .map(|i| {
            let x = TAU * i as f64 / 4096.0;
            k.iter().map(|(h, r, i)| r * (h * x).cos() + i * (h * x).sin()).sum()
        })
        .collect();
    let mx = t.iter().fold(0f64, |a, x| a.max(x.abs())).max(1e-9);
    Some(t.iter().map(|x| (x / mx) as f32).collect())
}
/// Makes the source. Returns left, right (empty if the same) and modulation
pub fn origin<'a>(sz: &'a Samples, v: &'a Params, t: &'a Timing, span_len: usize) -> Option<(Vec<f32>, Vec<f32>, Modulation<'a>)> {
    let name = s(v, "_sound").or(s(v, "s")).unwrap_or("triangle".into());
    let s = name.as_str();
    let dur = t.dur;
    let modulation = Modulation::new(v, t, &sz.1, span_len);
    let absent = vec![];
    let write_out = |top: f64, k: [f64; 4]| {
        let e = DrawCurve::new(v, dur, top, k);
        let m = (e.end() * SR as f64) as usize;
        (e, m.min(span_len))
    };
    let (l, r) = match s {
        "bus" => {
            let Some(b) = sz.1.get(&crate::params::s(v, "n").unwrap_or("0".into())) else {
                return Some((absent.clone(), absent, modulation));
            };
            let (e, m) = write_out(1.0, [0.001, 0.05, 1.0, 0.01]);
            let f = |c: &[f32]| (0..m).map(|i| c.get(t.program(i)).map_or(0.0, |x| x * e.at(t.t(i)))).collect();
            (f(&b.l), f(&b.r))
        }
        "white" | "pink" | "brown" => {
            let (e, m) = write_out(0.3, ENV_DEFAULTS);
            let z = noise_table(s)?;
            let k = z.len();
            (
                (0..m)
                    .map(|i| {
                        let p = t.t(i) * SR as f64;
                        let j = p as usize;
                        let f = (p - j as f64) as f32;
                        (z[j % k] * (1.0 - f) + z[(j + 1) % k] * f) * e.at(t.t(i))
                    })
                    .collect(),
                absent,
            )
        }
        "crackle" => {
            let (e, m) = write_out(0.3, ENV_DEFAULTS);
            let p = n(v, "density").unwrap_or(0.03) * 0.01;
            let mut g = Rng((t.t0() * 9973.0) as u32 ^ 0x2545f491 | 1);
            ((0..m).map(|i| if (g.f() as f64) < p { (g.f() * 2.0 - 1.0) * e.at(t.t(i)) } else { 0.0 }).collect(), absent)
        }
        "supersaw" => supersaw(v, t, &modulation, span_len),
        "pulse" => pulse(v, t, &modulation, span_len),
        "bytebeat" => bytebeat(v, t, span_len)?,
        "sbd" => sbd(v, t),
        "goabd" => goabd(v, t),
        _ if s == "zzfx" || s.starts_with("z_") => (zzfx(v, s, t), absent),
        "one" => {
            let (e, m) = write_out(0.3, ENV_DEFAULTS);
            ((0..m).map(|i| e.at(t.t(i))).collect(), absent)
        }
        _ if WAVEFORMS.contains(&s) => {
            let (e, m) = write_out(0.3, ENV_DEFAULTS);
            let f0 = frequency(v, 36.0);
            let pat_kind = match s {
                "saw" => "sawtooth",
                "sqr" => "square",
                "tri" => "triangle",
                "sin" => "sine",
                s => s,
            };
            let tb = if pat_kind == "sine" { None } else { table(v, pat_kind, f0) };
            let pat_kind = if tb.is_some() {
                "user"
            } else if pat_kind == "user" {
                "triangle"
            } else {
                pat_kind
            };
            let tb = tb.unwrap_or_default();
            let mut tk = Pitch::new(v, dur, &modulation, &[]);
            let mut fm = Fm::new(v, f0, t, &modulation);
            let yf = modulation.curve_of(None, &["s", "note", "freq"], f0, true);
            let mut p = (t.sub * f0).fract();
            let mut l = vec![0f32; m];
            let dt = 1.0 / SR as f64;
            let no = n(v, "noise").filter(|x| *x != 0.0);
            let fade = |d: f64| if d < 0.5 { 1.0 } else { 1.0 - (d - 0.5) / 0.5 };
            let z = noise_table("pink")?;
            for i in 0..m {
                let x = t.t(i);
                let mut f = f0;
                if let Some(q) = &mut fm {
                    f += q.at(x, i)
                }
                if let Some(y) = &yf {
                    f += y[i] as f64
                }
                f *= tk.gain_at(x, i);
                let d = (f * dt).abs().max(1e-9);
                let mut y = waveform(pat_kind, p, d, &tb)?;
                if let Some(w) = no {
                    y = y * fade(w) + z[i % z.len()] as f64 * fade(1.0 - w)
                }
                l[i] = y as f32 * e.at(x);
                p = (p + f * dt).rem_euclid(1.0)
            }
            (l, absent)
        }
        _ => {
            let z = sz.0.get(s)?;
            if let Some(w) = n(v, "_wt") {
                wavetable(v, &z[0], w as usize, t, &modulation, span_len)
            } else {
                play_clip(v, z, t, &modulation, span_len)?
            }
        }
    };
    Some((l, r, modulation))
}
/// Recordings and soundfonts
fn play_clip(v: &Params, z: &[Zone], t: &Timing, modulation: &Modulation, span_len: usize) -> Option<(Vec<f32>, Vec<f32>)> {
    let font = z[0].font;
    let midi = tone(v);
    let dur = t.dur;
    let g = |k: &str, d: f64| n(v, k).unwrap_or(d);
    let sp = if font { 1.0 } else { g("speed", 1.0) };
    if sp == 0.0 {
        return Some((vec![], vec![]));
    }
    let (prop, mut rate) = if font {
        let m = midi.unwrap_or(48.0);
        let z = z.iter().find(|z| z.lo <= m && z.hi + 1.0 >= m)?;
        (z, 2f64.powf((m - z.base) / 12.0))
    } else {
        let m = midi.unwrap_or(36.0);
        let z = z.iter().fold(None::<&Zone>, |a, z| if a.is_none_or(|a| (z.base - m).abs() < (a.base - m).abs()) { Some(z) } else { a })?;
        (z, 2f64.powf((m - z.base) / 12.0) * sp.abs())
    };
    let (a, b) = (&prop.ch[0], &prop.ch[1]);
    let len = a.len();
    if len == 0 {
        return Some((vec![], vec![]));
    }
    let st = !Arc::ptr_eq(a, b);
    let secs = len as f64 / SR as f64;
    let (beg, en) = if font { (0.0, 1.0) } else { (g("begin", 0.0), g("end", 1.0)) };
    if !font && s(v, "unit").is_some_and(|u| u == "c") {
        rate *= secs
    }
    let lon = !font && n(v, "loop").is_some_and(|x| x != 0.0);
    let hold = if !font && n(v, "clip").is_none() && n(v, "loop").is_none() && n(v, "release").is_none() {
        (en - beg) * len as f64 / SR as f64 / rate
    } else {
        dur
    };
    let e = DrawCurve::new(v, hold, if font { 0.3 } else { 1.0 }, [0.001, 0.001, 1.0, 0.01]);
    let nudge_by = if font { 0.0 } else { g("nudge", 0.0) };
    let (ls, le) =
        if lon { (g("loopBegin", 0.0) * len as f64, (g("loopEnd", 1.0) * len as f64).min(len as f64)) } else { (prop.ls, prop.le) };
    let lp = le > ls && le > 0.0 && (font || lon);
    let m = (e.end().max(0.0) * SR as f64) as usize;
    let m = m.min(span_len.max(m));
    let mut l = vec![0.0; m];
    let mut r = if st { vec![0.0; m] } else { vec![] };
    let backwards = sp < 0.0;
    let mut p = (t.sub - nudge_by) * SR as f64 * rate;
    let fanchor_amt = beg * len as f64;
    let mut tk = Pitch::new(v, hold, modulation, &["s", "note", "freq"]);
    let absent = tk.absent();
    let mut gain_at = 1.0;
    let events = |c: &[f32], j: usize| if backwards { c[len - 1 - j] } else { c[j] };
    let ym = |c: &[f32], j: usize| if backwards { if j == 0 { 0.0 } else { c[len - j] } } else { c[j] }; // a typo in Strudel makes the right channel one sample late when played backwards
    for i in 0..m {
        if p >= 0.0 {
            let mut q = p + fanchor_amt;
            if lp && q >= le {
                q = ls + (q - ls) % (le - ls)
            }
            let j = q as usize;
            if j >= len {
                break;
            }
            let f = (q - j as f64) as f32;
            let g = e.at(t.t(i));
            let k = if j + 1 < len { j + 1 } else { j };
            l[i] = (events(a, j) + (events(a, k) - events(a, j)) * f) * g;
            if st {
                r[i] = (ym(b, j) + (ym(b, k) - ym(b, j)) * f) * g
            }
        }
        if !absent && i < span_len && (i == 0 || t.inner(i) == 0) {
            gain_at = if t.inner(i) == 0 { tk.gain_at(t.t(i), i) } else { 1.0 }
        }
        p += rate * gain_at; // the speed of a recording is set every 128 samples
    }
    Some((l, r))
}
/// Several sawtooths, slightly detuned and spread left and right. The real one starts at random phases. Here they come from a random number fixed per note
fn supersaw(v: &Params, t: &Timing, modulation: &Modulation, span_len: usize) -> (Vec<f32>, Vec<f32>) {
    let e = DrawCurve::new(v, t.dur, 0.3, ENV_DEFAULTS);
    let m = ((e.end() * SR as f64) as usize).min(span_len);
    let f0 = frequency(v, 36.0);
    let mut tk = Pitch::new(v, t.dur, modulation, &[]);
    let mut fm = Fm::new(v, f0, t, modulation);
    let k = n(v, "unison").unwrap_or(5.0).clamp(1.0, 100.0);
    let fanchor_amt = n(v, "detune").or(n(v, "n")).unwrap_or(0.18);
    let sp = if k > 1.0 { n(v, "spread").unwrap_or(0.6).clamp(0.0, 1.0) } else { 0.0 };
    let (yf, yz, yp) = (
        modulation.curve_of(None, &["s", "note", "freq"], f0, true),
        modulation.curve_of(None, &["detune"], fanchor_amt, false),
        modulation.curve_of(None, &["spread"], sp, false),
    );
    let mut g = Rng((t.t0() * 9973.0) as u32 ^ (f0 * 65537.0) as u32 ^ 0x51ed270b | 1);
    for _ in 0..4 {
        g.f();
    }
    let mut ph: Vec<f64> = (0..k.ceil() as usize).map(|_| g.f() as f64).collect();
    let dt = 1.0 / SR as f64;
    let nudge_time = |fanchor_amt: f64| {
        (0..k.ceil() as usize)
            .map(|i| if k < 2.0 { 1.0 } else { 2f64.powf((i as f64 * fanchor_amt / (k - 1.0) - fanchor_amt / 2.0) / 12.0) })
            .collect::<Vec<f64>>()
    };
    let mut gain_at = nudge_time(fanchor_amt);
    let width = |s: f64| {
        let p = s * 0.5 + 0.5;
        ((1.0 - p).max(0.0).sqrt(), p.sqrt())
    };
    let mut lr = width(sp);
    let top = 1.0 / k.sqrt();
    // step per sample and the width for smoothing the corner. Computed once if the pitch does not move
    let susumu = |f: f64, z: f64| {
        let d = f * z * dt;
        let d = d - d.floor();
        (d, d.min(1.0 - d).max(1e-9))
    };
    let is_steady = fm.is_none() && yf.is_none() && yz.is_none() && tk.absent();
    let mut whole_or_part: Vec<(f64, f64)> = gain_at.iter().map(|z| susumu(f0, *z)).collect();
    let (mut l, mut r) = (vec![0f32; m], vec![0f32; m]);
    for i in t.reset()..m {
        let x = t.t(i);
        let mut f = f0;
        if let Some(q) = &mut fm {
            f += q.at(x, i)
        }
        if let Some(y) = &yf {
            f += y[i] as f64
        }
        f *= tk.gain_at(x, i);
        if let Some(y) = &yz {
            gain_at = nudge_time(fanchor_amt + y[i] as f64)
        }
        if let Some(y) = &yp {
            lr = width(sp + y[i] as f64)
        }
        if !is_steady {
            for (h, z) in whole_or_part.iter_mut().zip(&gain_at) {
                *h = susumu(f, *z)
            }
        }
        let (mut a, mut b, mut u, mut w) = (lr.0, lr.1, 0.0, 0.0);
        for (p, (d, db)) in ph.iter_mut().zip(&whole_or_part) {
            let y = 2.0 * *p - 1.0 - blep(*p, *db);
            u += y * a;
            w += y * b;
            (a, b) = (b, a);
            *p += d;
            if *p >= 1.0 {
                *p -= 1.0
            }
        }
        let g = e.at(x) as f64 * top;
        l[i] = (u * g) as f32;
        r[i] = (w * g) as f32
    }
    (l, r)
}
/// A square wave with variable width
fn pulse(v: &Params, t: &Timing, modulation: &Modulation, span_len: usize) -> (Vec<f32>, Vec<f32>) {
    let e = DrawCurve::new(v, t.dur, 1.0, ENV_DEFAULTS);
    let m = ((e.end() * SR as f64) as usize).min(span_len);
    let f0 = frequency(v, 36.0);
    let mut tk = Pitch::new(v, t.dur, modulation, &[]);
    let mut fm = Fm::new(v, f0, t, modulation);
    let sw = n(v, "pwsweep").unwrap_or(if v.contains_key("pwrate") { 0.3 } else { 0.0 });
    let ra = n(v, "pwrate").unwrap_or(1.0);
    let pw = n(v, "pw").unwrap_or(0.5);
    let (yf, yw, yr, yd) = (
        modulation.curve_of(None, &["s", "note", "freq"], f0, true),
        modulation.curve_of(None, &["pw"], pw, false),
        modulation.curve_of(None, &["pwrate"], ra, true),
        modulation.curve_of(None, &["pwsweep"], sw, false),
    );
    let g = |y: &Option<Vec<f32>>, i: usize| y.as_ref().map_or(0.0, |y| y[i] as f64);
    let lf = if sw != 0.0 {
        Lfo {
            pat_kind: 0,
            rate: &|i| ra + g(&yr, i),
            depth: &|i| sw + g(&yd, i),
            dc: -0.5,
            skew: 0.5,
            iso: t.t0() * ra,
            curve: 1.0,
            width: Some((-sw.abs() / 2.0, sw.abs() / 2.0)),
        }
        .curve_of(t, m)
    } else {
        vec![0.0; m]
    };
    let pi = std::f64::consts::PI;
    let (mut phi, mut y0, mut y1, mut df, mut ef, mut en) = (-pi, 0.0, 0.0, 0.0, 0.0, 1.0);
    let mut l = vec![0f32; m];
    for i in t.reset()..m {
        let x = t.t(i);
        if t.inner(i) == 0 {
            en = 1.0
        }
        let mut f = f0;
        if let Some(q) = &mut fm {
            f += q.at(x, i)
        }
        f = (f + g(&yf, i)) * tk.gain_at(x, i);
        let w = (1.0 - (pw + lf[i] as f64 + g(&yw, i)).clamp(-0.99, 0.99)) * pi;
        df += 0.1 * (f * TAU / SR as f64 - df);
        en *= 0.9998;
        ef += 0.1 * (en - ef);
        let b = (2.3 * (1.0 - 0.0001 * f)).max(0.0);
        phi += df;
        if phi >= pi {
            phi -= TAU
        }
        let a = (phi + b * y0).cos();
        y0 = 0.5 * (a + y0);
        let c = (phi + b * y1 + w).cos();
        y1 = 0.5 * (c + y1);
        l[i] = (0.15 * (a - c) * ef) as f32 * e.at(x)
    }
    (l, vec![])
}
/// Sound from a formula. t advances by 256 times the frequency per second, and the low 8 bits of the answer are the sound
fn bytebeat(v: &Params, t: &Timing, span_len: usize) -> Option<(Vec<f32>, Vec<f32>)> {
    const DEFAULT_EXPRS: [&str; 15] = [
        "(t%255 >= t/255%255)*255",
        "(t*(t*8%60 <= 300)|(-t)*(t*4%512 < 256))+t/400",
        "t",
        "t*(t >> 10^t)",
        "t&128",
        "t&t>>8",
        "((t%255+t%128+t%64+t%32+t%16+t%127.8+t%64.8+t%32.8+t%16.8)/3)",
        "((t%64+t%63.8+t%64.15+t%64.35+t%63.5)/1.25)",
        "(t&(t>>7)-t)",
        "(sin(t*PI/128)*127+127)",
        "((t^t/2+t+64*(sin((t*PI/64)+(t*PI/32768))+64))%128*2)",
        "((t^t/2+t+64*(cos >> 0))%127.85*2)",
        "((t^t/2+t+64)%128*2)",
        "(((t * .25)^(t * .25)/100+(t * .25))%128)*2",
        "((t^t/2+t+64)%7 * 24)",
    ];
    let e = DrawCurve::new(v, t.dur, 1.0, ENV_DEFAULTS);
    let m = ((e.end() * SR as f64) as usize).min(span_len);
    let formula = s(v, "byteBeatExpression").unwrap_or(DEFAULT_EXPRS[n(v, "n").unwrap_or(0.0).max(0.0) as usize % 15].into());
    let mut f = crate::js::expr_of(&formula).map_err(|x| eprintln!("cannot read the bytebeat expression: {x}")).ok()?;
    let f0 = frequency(v, 36.0) as f32 as f64;
    let b0 = t.reset();
    let (mut k, fanchor_amt) = match n(v, "byteBeatStartTime") {
        Some(b) => (0.0, b.floor()),
        None => (t.t0() as f32 as f64 * SR as f64, 0.0),
    };
    let mut l = vec![0f32; m];
    for i in b0..m {
        let y = f(256.0 / SR as f64 * f0 * k + fanchor_amt);
        k += 1.0;
        l[i] = (((crate::js::i32w(y) & 255) as f64 / 127.5 - 1.0) * 0.2).clamp(-0.4, 0.4) as f32 * e.at(t.t(i))
    }
    Some((l, vec![]))
}
/// A synthetic bass drum
fn sbd(v: &Params, t: &Timing) -> (Vec<f32>, Vec<f32>) {
    let d = n(v, "decay").unwrap_or(0.5);
    let finish_at = if v.contains_key("clip") { (n(v, "clip").unwrap() * t.dur).min(d + 0.01) } else { d + 0.01 };
    let m = (finish_at * SR as f64) as usize;
    let f0 = frequency(v, 29.0);
    let pi = Line { p: vec![(0.0, n(v, "penv").unwrap_or(36.0) * 100.0), (n(v, "pdecay").unwrap_or(0.5), 0.001)], exp: true };
    let g = Line { p: vec![(0.0, 1.0), (0.02, 1.0), (0.02 + d, 0.001)], exp: true };
    let zg = Line { p: vec![(0.0, 1.2), (0.025, 0.001)], exp: true };
    let z = noise_table("brown").unwrap();
    let mut p = (t.sub * f0 * 2f64.powf(pi.at(0.0) / 1200.0)).fract();
    (
        (0..m)
            .map(|i| {
                let x = t.t(i);
                let y = (waveform("triangle", p, 0.01, &[]).unwrap() * 2.0).tanh() * g.at(x) + z[i % z.len()] as f64 * zg.at(x);
                p = (p + f0 * 2f64.powf(pi.at(x) / 1200.0) / SR as f64).fract();
                (y * ((finish_at - x) / 0.01).clamp(0.0, 1.0)) as f32
            })
            .collect(),
        vec![],
    )
}
/// A gabber bass drum
fn goabd(v: &Params, t: &Timing) -> (Vec<f32>, Vec<f32>) {
    let q = |k: &str, d: f64| n(v, k).unwrap_or(d);
    let (a, h, d, get_num, r, pd, c) =
        (q("attack", 0.0), q("hold", 0.2), q("decay", 0.25), q("sustain", 0.0), q("release", 0.0), q("pdecay", 1.0), q("pcurve", 0.85));
    let f1 = frequency(v, 24.0);
    let f0 = f1 * 2f64.powf(q("penv", 84.0) / 12.0);
    let span_len = if get_num > 0.0 { (a + h + d).max(t.dur) + r } else { a + h + d };
    let finish_at = if v.contains_key("clip") { (q("clip", 1.0) * t.dur).min(span_len) } else { span_len };
    let mut p = if a > 0.0 { vec![(0.0, 0.0001), (a, 0.5)] } else { vec![(0.0, 0.5)] };
    if h > 0.0 {
        p.push((a + h, 0.5))
    }
    p.push((span_len - r, get_num.max(0.0001)));
    if r > 0.0 {
        p.push((span_len, 0.0001))
    }
    let g = Line { p, exp: true };
    let k = (1.0 - c) * 0.006699687 + c * 0.00001884606;
    let (mut ph, mut x) = (0f64, 0f64);
    let b0 = t.reset();
    let dt = 1.0 / SR as f64;
    (
        (0..(finish_at * SR as f64).max(0.0) as usize)
            .map(|i| {
                let y = (TAU * ph).sin() * g.at(t.t(i)) * ((finish_at - t.t(i)) / 0.01).clamp(0.0, 1.0);
                if i >= b0 && t.t(i - t.inner(i)) < pd {
                    ph = (ph + (f1 + (f0 - f1) / (1.0 + x / k)) * dt).fract();
                    x += dt / pd
                }
                y as f32
            })
            .collect(),
        vec![],
    )
}
/// A tiny synth for sounds like game effects (ZzFX)
fn zzfx(v: &Params, name: &str, t: &Timing) -> Vec<f32> {
    let q = |k: &str, d: f64| n(v, k).unwrap_or(d);
    let (at, de, get_num) = (q("attack", 0.0), q("decay", 0.0), q("sustain", 0.8));
    let s = name.trim_start_matches("z_");
    let pat_kind = ["sine", "triangle", "sawtooth", "tan", "noise"].iter().position(|x| *x == s).map_or(-1.0, |x| x as f64);
    let lfo = if let Some(ParamVal::Num(x)) = v.get("lfo") { *x } else { 0.0 };
    let mut a = [
        0.25,
        q("zrand", 0.0),
        frequency(&v.iter().filter(|x| x.0 != "octave").map(|x| (x.0.clone(), x.1.clone())).collect(), 36.0),
        at,
        (t.dur - at - de).max(0.0),
        q("release", 0.1),
        pat_kind,
        if s == "square" { 0.0 } else { q("curve", 1.0) },
        q("slide", 0.0),
        q("deltaSlide", 0.0),
        q("pitchJump", 0.0),
        q("pitchJumpTime", 0.0),
        lfo,
        q("znoise", 0.0),
        q("zmod", 0.0),
        q("zcrush", 0.0),
        q("zdelay", 0.0),
        get_num,
        de,
        q("tremolo", 0.0),
    ];
    if let Some(ParamVal::List(l)) = v.get("zzfx") {
        a = [1.0, 0.05, 220.0, 0.0, 0.0, 0.1, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        for (x, y) in a.iter_mut().zip(l) {
            if let Some(y) = y.num() {
                *x = y
            }
        }
    }
    let sr = SR as f64;
    let [vol, rnd, fr, at, get_num, re, pat_kind, kc, sl, ds, pj, pt, rt, no, mo, bc, dl, sv, de, tr] = a;
    let mut g = Rng((t.t0() * 9973.0) as u32 ^ 0x6d2b79f5 | 1);
    for _ in 0..4 {
        g.f();
    }
    let mut slide = sl * 500.0 * TAU / sr / sr;
    let s0 = slide;
    let mut f = fr * (1.0 + rnd * 2.0 * g.f() as f64 - rnd) * TAU / sr;
    let mut f1 = f;
    let (at, de, get_num, re, dl) = (at * sr + 9.0, de * sr, get_num * sr, re * sr, dl * sr);
    let ds = ds * 500.0 * TAU / sr.powi(3);
    let mo = mo * TAU / sr;
    let pj = pj * TAU / sr;
    let pt = pt * sr;
    let rt = (rt * sr) as i64;
    let len = (at + de + get_num + re + dl) as usize;
    let bc = (bc * 100.0) as i64;
    let (mut b, mut x, mut j, mut r, mut y) = (Vec::<f64>::with_capacity(len), 0f64, 1f64, 0i64, 0f64);
    for i in 0..len {
        let k = i as f64;
        if bc == 0 || (i as i64 + 1) % bc == 0 {
            y = if pat_kind == 0.0 {
                x.sin()
            } else if pat_kind > 3.0 {
                (x % TAU).powi(3).sin()
            } else if pat_kind > 2.0 {
                x.tan().clamp(-1.0, 1.0)
            } else if pat_kind > 1.0 {
                1.0 - ((2.0 * x / TAU) % 2.0 + 2.0) % 2.0
            } else {
                1.0 - 4.0 * ((x / TAU + 0.5).floor() - x / TAU).abs()
            };
            let l = len as f64;
            y = (if rt != 0 { 1.0 - tr + tr * (TAU * k / rt as f64).sin() } else { 1.0 })
                * (if y > 0.0 { 1.0 } else { -1.0 })
                * y.abs().powf(kc)
                * vol
                * if k < at {
                    k / at
                } else if k < at + de {
                    1.0 - (k - at) / de * (1.0 - sv)
                } else if k < at + de + get_num {
                    sv
                } else if k < l - dl {
                    (l - k - dl) / re * sv
                } else {
                    0.0
                };
            if dl != 0.0 {
                y = y / 2.0 + if dl > k { 0.0 } else { (if k < l - dl { 1.0 } else { (l - k) / dl }) * b[(k - dl) as usize] / 2.0 }
            }
        }
        b.push(y);
        slide += ds;
        f += slide;
        let u = f * (mo * k).cos();
        x += u - u * no * (1.0 - (((k.sin() + 1.0) * 1e9) % 2.0));
        if j != 0.0 {
            j += 1.0;
            if j > pt {
                f += pj;
                f1 += pj;
                j = 0.0
            }
        }
        if rt != 0 {
            r += 1;
            if r % rt == 0 {
                f = f1;
                slide = s0;
                if j == 0.0 {
                    j = 1.0
                }
            }
        }
    }
    let z = b.len();
    (0..z)
        .map(|i| {
            let p = t.t(i) * sr;
            let j = p as usize;
            let f = p - j as f64;
            if j + 1 < z { (b[j] + (b[j + 1] - b[j]) * f) as f32 } else { 0.0 }
        })
        .collect()
}
/// Plays wavetables. wt moves through the table and warp bends the wave
fn wavetable(v: &Params, z: &Zone, frame: usize, t: &Timing, modulation: &Modulation, span_len: usize) -> (Vec<f32>, Vec<f32>) {
    let q = |k: &str, d: f64| n(v, k).unwrap_or(d);
    let dur = if v.contains_key("clip") { (q("clip", 1.0) * t.dur).min(t.dur) } else { t.dur };
    let e = DrawCurve::new(v, dur, 0.3, [0.001, 0.001, 1.0, 0.01]);
    let m = ((e.end() * SR as f64) as usize).min(span_len);
    let f0 = frequency(v, 36.0);
    let tb = &z.ch[0];
    let to_num = (tb.len() / frame).max(1);
    let mut tk = Pitch::new(v, dur, modulation, &[]);
    let mut fm = Fm::new(v, f0, t, modulation);
    let coef = q("unison", 1.0).max(1.0);
    let fanchor_amt = q("detune", 0.18);
    let sp = if coef > 1.0 { q("spread", 0.7).clamp(0.0, 1.0) } else { 0.0 };
    let rng_next = v.get("wtphaserand").map_or(coef > 1.0, |x| x.num().unwrap_or(1.0) != 0.0);
    let mode = match v.get("warpmode") {
        Some(ParamVal::Str(s)) => [
            "NONE",
            "ASYM",
            "MIRROR",
            "BENDP",
            "BENDM",
            "BENDMP",
            "SYNC",
            "QUANT",
            "FOLD",
            "PWM",
            "ORBIT",
            "SPIN",
            "CHAOS",
            "PRIMES",
            "BINARY",
            "BROWNIAN",
            "RECIPROCAL",
            "WORMHOLE",
            "LOGISTIC",
            "SIGMOID",
            "FRACTAL",
            "FLIP",
        ]
        .iter()
        .position(|x| *x == s.to_uppercase())
        .unwrap_or(0),
        Some(x) => x.num().unwrap_or(0.0) as usize,
        None => 0,
    };
    let run_loop = |k: &str| {
        let name = |x: &str| format!("{k}{x}");
        let b = q(k, 0.0);
        let es = [n(v, &name("attack")), n(v, &name("decay")), n(v, &name("sustain")), n(v, &name("release"))];
        let am = n(v, &name("env")).unwrap_or(if es.iter().any(|x| x.is_some()) { 0.5 } else { 0.0 });
        let curve_of = if am != 0.0 { Some(Line::new(adsr(es, [0.0, 0.5, 0.0, 0.1]), b, b + am, dur, false)) } else { None };
        let ra = n(v, &name("sync")).map(|x| x * t.cps).or(n(v, &name("rate")));
        let exists = ra.is_some() || v.contains_key(&name("shape")) || v.contains_key(&name("skew"));
        let dp = n(v, &name("depth")).unwrap_or(if exists { 0.5 } else { 0.0 });
        let ra = ra.unwrap_or(1.0);
        let y = modulation.curve_of(None, &[k], b, false);
        let (yr, yd) =
            (modulation.curve_of(None, &[&name("rate"), &name("sync")], ra, true), modulation.curve_of(None, &[&name("depth")], dp, false));
        let g = |y: &Option<Vec<f32>>, i: usize| y.as_ref().map_or(0.0, |y| y[i] as f64);
        let dc = q(&name("dc"), 0.0);
        let lf = if dp != 0.0 {
            let tt = t.finish_at(dur + e.r);
            Some(
                Lfo {
                    pat_kind: shape_no(v.get(&name("shape"))),
                    rate: &|i| ra + g(&yr, i),
                    depth: &|i| dp + g(&yd, i),
                    dc,
                    skew: q(&name("skew"), 0.5),
                    iso: t.t0() * ra,
                    curve: 1.0,
                    width: Some((dc * dp, dc * dp + dp)),
                }
                .curve_of(&tt, m),
            )
        } else {
            None
        };
        (0..m).map(|i| (curve_of.as_ref().map_or(b, |e| e.at(t.t(i))) + g(&lf, i) + g(&y, i)).clamp(0.0, 1.0)).collect::<Vec<f64>>()
    };
    let (unit, bend) = (run_loop("wt"), run_loop("warp"));
    let (yf, yz) =
        (modulation.curve_of(None, &["s", "note", "freq"], f0, true), modulation.curve_of(None, &["detune"], fanchor_amt, false));
    let mut g = Rng((t.t0() * 9973.0) as u32 ^ (f0 * 65537.0) as u32 ^ 0x51ed270b | 1);
    for _ in 0..4 {
        g.f();
    }
    let mut ph: Vec<f64> = (0..coef.ceil() as usize).map(|_| if rng_next { g.f() as f64 } else { 0.0 }).collect();
    let (a, b) = ((0.5 - 0.5 * sp).sqrt(), (0.5 + 0.5 * sp).sqrt());
    let top = 1.0 / coef.sqrt();
    let (mut l, mut r) = (vec![0f32; m], vec![0f32; m]);
    let gain_at = |i: usize, fanchor_amt: f64| {
        if coef < 2.0 { 1.0 } else { 2f64.powf((i as f64 * fanchor_amt / (coef - 1.0) - fanchor_amt / 2.0) / 12.0) }
    };
    let kb: Vec<f64> = (0..ph.len()).map(|i| gain_at(i, fanchor_amt)).collect();
    let read_in = |k: usize, p: f64| {
        let x = p * frame as f64;
        let i = if x as usize >= frame { 0 } else { x as usize };
        let f = x - i as f64;
        let c = |i: usize| tb.get(k * frame + i % frame).copied().unwrap_or(0.0) as f64;
        c(i) + (c(i + 1) - c(i)) * f
    };
    for i in t.reset()..m {
        let x = t.t(i);
        let mut f = f0;
        if let Some(q) = &mut fm {
            f += q.at(x, i)
        }
        if let Some(y) = &yf {
            f += y[i] as f64
        }
        f *= tk.gain_at(x, i);
        let k = unit[i] * (to_num - 1) as f64;
        let (k0, kt) = (k as usize, k.fract());
        let w = bend[i];
        let (mut u, mut z) = (0.0, 0.0);
        for (j, p) in ph.iter_mut().enumerate() {
            let q = warp(*p, w, mode);
            let mut y = read_in(k0, q);
            y += (read_in((k0 + 1).min(to_num - 1), q) - y) * kt;
            if mode == 21 && *p < w {
                y = -y
            }
            let (gl, gr) = if j % 2 == 1 { (b, a) } else { (a, b) };
            u += y * gl;
            z += y * gr;
            *p = (*p + f * yz.as_ref().map_or(kb[j], |y| gain_at(j, fanchor_amt + y[i] as f64)) / SR as f64).rem_euclid(1.0)
        }
        let g = e.at(x) as f64 * top;
        l[i] = (u * g) as f32;
        r[i] = (z * g) as f32
    }
    (l, r)
}
/// The 22 ways to bend a wave
fn warp(p: f64, a: f64, mode: usize) -> f64 {
    let round_half = |x: f64| (x + 0.5).floor();
    let bit = |lo: f64, hi: f64| {
        let b = hi + (lo - hi) * a;
        (b, round_half(2f64.powf(b)))
    };
    let fr = |x: f64| x - x.floor();
    match mode {
        1 => {
            let a = 0.01 + 0.99 * a;
            if p < a { 0.5 * p / a } else { 0.5 + 0.5 * (p - a) / (1.0 - a) }
        }
        2 => 1.0 - (2.0 * warp(p, a, 1) - 1.0).abs(),
        3 => p.powf(1.0 + 3.0 * a),
        4 => p.powf(1.0 / (1.0 + 3.0 * a)),
        5 => {
            if a < 0.5 {
                warp(p, 1.0 - 2.0 * a, 3)
            } else {
                warp(p, 2.0 * a - 1.0, 2)
            }
        }
        6 => (p * 16f64.powf(a * a)) % 1.0,
        7 => {
            let n = bit(2.0, 12.0).1;
            (p * n).floor() / n
        }
        8 => {
            let k = 1.0 + round_half(7.0 * a).max(1.0);
            (fr(k * p) - 0.5).abs() * 2.0
        }
        9 => {
            let w = (0.5 + 0.49 * (2.0 * a - 1.0)).clamp(0.0, 1.0);
            if p < w { p / w * 0.5 } else { 0.5 + (p - w) / (1.0 - w) * 0.5 }
        }
        10 => fr(p + 0.5 * a * (TAU * 3.0 * p).sin()),
        11 => {
            let n = bit(1.0, 6.0).1;
            fr(p + 0.5 * a * (TAU * n * p).sin())
        }
        12 => ((1.0 - a) * p + a * (3.7 + 0.3 * a) * p * (1.0 - p)).clamp(0.0, 1.0),
        13 => {
            let mut n = bit(3.0, 12.0).1 as u64;
            while !(n == 2 || n > 2 && n % 2 == 1 && (3..).step_by(2).take_while(|d| d * d <= n).all(|d| !n.is_multiple_of(d))) {
                n += 1
            }
            (p * n as f64).floor() / n as f64
        }
        14 => {
            let b = round_half(bit(3.0, 12.0).0) as u32;
            let n = 1u32 << b;
            let i = (p * n as f64) as u32;
            (i.reverse_bits() >> (32 - b)) as f64 / n as f64
        }
        15 => {
            let (mut am, mut s, mut nm, mut f) = (0.5, 0.0, 0.0, 1.0);
            for _ in 0..4 {
                let x = 64.0 * p * f;
                let i = x.floor();
                let (u, w) = (scramble32(i as i64), scramble32(i as i64 + 1));
                s += am * (u + (w - u) * (x - i));
                nm += am;
                am *= 0.5;
                f *= 2.0
            }
            fr(p + 0.25 * a * (s / nm * 2.0 - 1.0))
        }
        16 => {
            let g = 2.0 + 4.0 * a;
            let d = p + (1.0 - p) * g;
            if d > 1e-12 { (p * g / d).clamp(0.0, 1.0) } else { 0.0 }
        }
        17 => {
            let g = (0.8 * a).clamp(0.0, 1.0);
            let (u, w) = (0.5 * (1.0 - g), 0.5 * (1.0 + g));
            if p < u {
                p / u * 0.5
            } else if p > w {
                0.5 * (1.0 + (p - w) / (1.0 - w))
            } else {
                0.5
            }
        }
        18 => {
            let mut x = p;
            for _ in 0..1 + round_half(2.0 * a) as i32 {
                x = (3.6 + 0.4 * a) * x * (1.0 - x)
            }
            x.clamp(0.0, 1.0)
        }
        19 => {
            let k = 1.0 + 10.0 * a;
            let f = |x: f64| 1.0 / (1.0 + (-k * x).exp());
            (f(p - 0.5) - f(-0.5)) / (f(0.5) - f(-0.5))
        }
        20 => fr(p + 0.5 * (TAU * p).sin() * a),
        _ => p,
    }
}
/// superdough's hash32, including the additions that go past 32 bits
fn scramble32(i: i64) -> f64 {
    let w = |x: f64| crate::js::i32w(x);
    let mut u = i as f64;
    u = u + 0x7ed55d16u32 as f64 + w(u).wrapping_shl(12) as f64;
    let a = w(u);
    u = (a ^ 0xc761c23cu32 as i32 ^ ((a as u32) >> 19) as i32) as f64;
    u = u + 0x165667b1u32 as f64 + w(u).wrapping_shl(5) as f64;
    let a = w(u + 0xd3a2646cu32 as f64);
    u = (a ^ w(u).wrapping_shl(9)) as f64;
    u = u + 0xfd7046c5u32 as f64 + w(u).wrapping_shl(3) as f64;
    let a = w(u);
    ((a ^ 0xb55a4f09u32 as i32 ^ ((a as u32) >> 16) as i32) as u32 >> 8) as f64 / 16777216.0
}
