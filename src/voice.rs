// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdough.mjs>
//! Plays one note. The parameter names and formulas mean the same as in Strudel's synth (superdough)
use crate::{
    dsp::*,
    modulate::*,
    params::{ParamVal, Params, n, s},
    source::*,
};
use std::{
    collections::{BTreeSet, HashMap},
    f32::consts::PI,
    f64::consts::TAU,
    fs,
    sync::Arc,
};

pub struct Zone {
    pub font: bool,
    pub lo: f64,
    pub hi: f64,
    pub base: f64,
    pub ls: f64,
    pub le: f64,
    pub ch: [Arc<Vec<f32>>; 2],
}
/// From name to sound. Soundfonts and drums come from sound_dir/index.txt. Recordings of the score and processed sounds come from the cache under "#key@original pitch"
pub struct Samples(pub HashMap<String, Vec<Zone>>, pub HashMap<String, Stereo>); // the second one holds the mixes of the buses
impl Samples {
    pub fn read_in(dir: &str, expect: &BTreeSet<String>) -> Self {
        let mut m: HashMap<String, Vec<Zone>> = HashMap::new();
        for l in fs::read_to_string(format!("{dir}/index.txt")).unwrap_or_default().lines() {
            let w: Vec<&str> = l.split(' ').collect();
            let name = w[0].to_lowercase();
            if !expect.contains(&name) {
                continue;
            }
            let g = |i: usize| w[i].parse::<f64>().unwrap();
            let d: Vec<f32> = fs::read(format!("{dir}/{}", w[8]))
                .unwrap_or_default()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
            let ch = if w[7] == "2" {
                [0, 1].map(|c| Arc::new(d.iter().skip(c).step_by(2).copied().collect::<Vec<f32>>()))
            } else {
                let a = Arc::new(d);
                [a.clone(), a]
            };
            m.entry(name).or_default().push(Zone {
                font: w[1] == "font",
                lo: g(2),
                hi: g(3),
                base: g(4),
                ls: g(5) * SR as f64,
                le: g(6) * SR as f64,
                ch,
            });
        }
        for n in expect {
            if let Some((k, b)) = n.strip_prefix('#').and_then(|x| x.split_once('@'))
                && let Some(ch) = u64::from_str_radix(k, 16).ok().and_then(crate::assets::fetch)
            {
                m.insert(n.clone(), vec![Zone { font: false, lo: 0.0, hi: 127.0, base: b.parse().unwrap(), ls: 0.0, le: 0.0, ch }]);
            }
        }
        Samples(m, HashMap::new())
    }
}
/// A filter that sets its frequency like WebAudio (Q in decibels)
pub fn wf(kind: &str, f: f32, q: f32) -> Biq {
    Biq::new(kind, f, if kind == "bp" { q } else { 10f32.powf(q / 20.0) }, 0.0)
}
/// Vowel shapes: frequency, gain and sharpness of five peaks
fn formants(s: &str) -> Option<[[f32; 3]; 5]> {
    let (f, g, q) = match s {
        "a" => ([660, 1120, 2750, 3000, 3350], [1.0, 0.5012, 0.0708, 0.0631, 0.0126], [80, 90, 120, 130, 140]),
        "e" => ([440, 1800, 2700, 3000, 3300], [1.0, 0.1995, 0.1259, 0.1, 0.1], [70, 80, 100, 120, 120]),
        "i" => ([270, 1850, 2900, 3350, 3590], [1.0, 0.0631, 0.0631, 0.0158, 0.0158], [40, 90, 100, 120, 120]),
        "o" => ([430, 820, 2700, 3000, 3300], [1.0, 0.3162, 0.0501, 0.0794, 0.01995], [40, 80, 100, 120, 120]),
        "u" => ([370, 630, 2750, 3000, 3400], [1.0, 0.1, 0.0708, 0.0316, 0.01995], [40, 60, 100, 120, 120]),
        "ae" | "æ" => ([650, 1515, 2400, 3000, 3350], [1.0, 0.5, 0.1008, 0.0631, 0.0126], [80, 90, 120, 130, 140]),
        "aa" | "ɑ" | "å" => ([560, 900, 2570, 3000, 3300], [1.0, 0.5, 0.0708, 0.0631, 0.0126], [80, 90, 120, 130, 140]),
        "oe" | "ø" | "ö" => ([500, 1430, 2300, 3000, 3300], [1.0, 0.2, 0.0708, 0.0316, 0.01995], [40, 60, 100, 120, 120]),
        "ue" | "ü" => ([250, 1750, 2150, 3200, 3300], [1.0, 0.1, 0.0708, 0.0316, 0.01995], [40, 60, 100, 120, 120]),
        "y" | "ı" => ([400, 1460, 2400, 3000, 3300], [1.0, 0.2, 0.0708, 0.0316, 0.02995], [40, 60, 100, 120, 120]),
        "uh" => ([600, 1250, 2100, 3100, 3500], [1.0, 0.3, 0.0608, 0.0316, 0.01995], [40, 70, 100, 120, 130]),
        "un" => ([500, 1240, 2280, 3000, 3500], [1.0, 0.1, 0.1708, 0.0216, 0.02995], [40, 60, 100, 120, 120]),
        "en" => ([600, 1480, 2450, 3200, 3300], [1.0, 0.15, 0.0708, 0.0316, 0.02995], [40, 60, 100, 120, 120]),
        "an" => ([700, 1050, 2500, 3000, 3300], [1.0, 0.1, 0.0708, 0.0316, 0.02995], [40, 60, 100, 120, 120]),
        "on" => ([500, 1080, 2350, 3000, 3300], [1.0, 0.1, 0.0708, 0.0316, 0.02995], [40, 60, 100, 120, 120]),
        _ => return None,
    };
    Some([0, 1, 2, 3, 4].map(|i| [f[i] as f32, g[i], q[i] as f32]))
}

/// How late the first sample is against the real start (seconds). Rounded to 1/16 of a sample so that equal notes can be reused
pub fn quantize(i0: usize, t0: f64) -> f64 {
    ((i0 as f64 - t0 * SR as f64) * 16.0).round().clamp(0.0, 15.0) / 16.0 / SR as f64
}
/// First sample
pub fn start_index(v: &Params, t0: f64) -> usize {
    let t0 = if v.contains_key("stretch") { t0 - 0.04 } else { t0 };
    (t0 * SR as f64).ceil().max(0.0) as usize
}
/// When reusing a note, the waveform is the same if all of this is the same
pub fn placement(v: &Params, t0: f64) -> (i64, usize, usize) {
    let (i0, t0) = (start_index(v, t0), if v.contains_key("stretch") { t0 - 0.04 } else { t0 });
    let t = Timing::new(t0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, i0);
    ((quantize(i0, t0) * SR as f64 * 16.0).round() as i64, t.inner(0), t.reset())
}
/// Plays a note at t0 seconds. bar = bars from the start of the song (for lfo phases). Returns the first sample, the sound, and the changing amounts sent to delay and reverb. None if there is no sound
pub fn play_name(sz: &Samples, v: &Params, t0: f64, dur: f64, cycle_pos: f64, cps: f64) -> Option<(usize, Stereo, [Option<Vec<f32>>; 2])> {
    let (i0, t0) = (start_index(v, t0), if v.contains_key("stretch") { t0 - 0.04 } else { t0 });
    let sub = quantize(i0, t0);
    let fxr = n(v, "FXrelease").unwrap_or(0.0);
    let rel = n(v, "release").unwrap_or(0.01);
    let t = Timing::new(t0, sub, dur, DrawCurve::new(v, dur, 1.0, ENV_DEFAULTS).end(), dur + rel.max(fxr), cycle_pos, cps, i0);
    let span_len = ((t.finish_at.max(t.end) + 0.1) * SR as f64) as usize + tail_len(v);
    let (mut l, mut r, modulation) = origin(sz, v, &t, span_len)?;
    if l.is_empty() {
        return Some((i0, Stereo::new(0), [None, None]));
    }
    let st = !r.is_empty();
    if let Some(k) = n(v, "_cut_at") {
        for c in [&mut l, &mut r] {
            for (i, x) in c.iter_mut().enumerate() {
                let a = t.t(i) - k;
                if a > 0.0 {
                    *x *= (1.0 - a / 0.01).max(0.0) as f32
                }
            }
        }
    } // cut: fade out within 10 ms when the next note comes
    l.resize(l.len() + tail_len(v) + (fxr * SR as f64) as usize, 0.0);
    if st {
        r.resize(l.len(), 0.0)
    }
    // the FX(…) in order, then the outer controls
    if let Some(ParamVal::List(f)) = v.get("FX") {
        for (i, f) in f.iter().enumerate() {
            if let ParamVal::Obj(f) = f {
                apply_fx(sz, &f.iter().cloned().collect(), &t, &modulation, Some(i), s(v, "ftype"), &mut l, &mut r)
            }
        }
    }
    apply_fx(sz, v, &t, &modulation, None, None, &mut l, &mut r);
    if fxr > rel {
        let (a, b) = (((dur + rel - sub) * SR as f64) as usize, ((dur + fxr - sub) * SR as f64) as usize);
        for c in [&mut l, &mut r] {
            for (i, x) in c.iter_mut().enumerate().skip(a) {
                *x *= 1.0 - ((i - a) as f32 / (b - a) as f32).min(1.0)
            }
        }
    }
    let post = n(v, "postgain").unwrap_or(1.0);
    let k = post as f32 * n(v, "_level").unwrap_or(1.0) as f32;
    if let Some(y) = modulation.curve_of(None, &["postgain"], post, false) {
        for c in [&mut l, &mut r] {
            for (x, y) in c.iter_mut().zip(&y) {
                *x *= 1.0 + y / post as f32
            }
        }
    }
    for c in [&mut l, &mut r] {
        for x in c.iter_mut() {
            *x *= k
        }
    }
    let r = if r.is_empty() { l.clone() } else { r };
    let place = ["delay", "room"].map(|k| modulation.curve_of(None, &[k], n(v, k).unwrap_or(0.0), false));
    Some((i0, Stereo { l, r }, place))
}
/// After a note ends, sharp filters and echoes ring on for a while. This is that length in samples
fn tail_len(v: &Params) -> usize {
    let (mut b, mut k) = (0f64, 0f64);
    let mut inspect = |v: &Params, inner: bool| {
        for (k, q, db) in [("cutoff", "resonance", true), ("hcutoff", "hresonance", true), ("bandf", "bandq", false)] {
            if let Some(f) = n(v, k) {
                let q = n(v, q).unwrap_or(1.0);
                b = b.max((if db { 10f64.powf(q.min(40.0) / 20.0) } else { q }) / f.max(20.0))
            }
        }
        if v.contains_key("vowel") {
            b = b.max(0.13)
        }
        if v.contains_key("stretch") {
            k += 0.05
        }
        if inner {
            if n(v, "delay").is_some_and(|w| w > 0.0) {
                let (d, f) = (n(v, "delaytime").unwrap_or(0.4), n(v, "delayfeedback").unwrap_or(0.5).clamp(0.0, 0.98));
                k += (d * (1.0 + (0.001f64.ln() / f.max(1e-3).ln()).max(0.0))).min(20.0)
            }
            if n(v, "room").is_some_and(|w| w > 0.0) {
                k += n(v, "roomsize").unwrap_or(2.0) * 1.5
            }
        }
    };
    inspect(v, false);
    if let Some(ParamVal::List(f)) = v.get("FX") {
        for f in f {
            if let ParamVal::Obj(f) = f {
                inspect(&f.iter().cloned().collect(), true)
            }
        }
    }
    ((7.0 * b / std::f64::consts::PI * SR as f64) as usize).clamp(2400, SR) + (k * SR as f64) as usize
}
/// The effects of a note, in Strudel's order. If r is empty, left and right are the same. fx = which FX(…) this is (None for the outer controls)
fn apply_fx(
    sz: &Samples,
    v: &Params,
    t: &Timing,
    modulation: &Modulation,
    fx: Option<usize>,
    ftype: Option<String>,
    l: &mut Vec<f32>,
    r: &mut Vec<f32>,
) {
    let y = |name: &[&str], now_val: f64, sh: bool| modulation.curve_of(fx, name, now_val, sh);
    let block_phase = |y: &Option<Vec<f32>>, i: usize| y.as_ref().map_or(0.0, |y| y[t.block_phase(i)] as f64);
    if let Some(p) = n(v, "stretch") {
        let y = y(&["stretch"], p, false);
        for c in [&mut *l, &mut *r] {
            if !c.is_empty() {
                *c = stretch(c, t.program(0), &|i| p + y.as_ref().map_or(0.0, |y| y[i.min(y.len() - 1)] as f64))
            }
        }
    }
    if let Some(a) = n(v, "transient") {
        transient(a, n(v, "transsustain").unwrap_or(0.0), t, l, r)
    }
    let g = n(v, "gain").unwrap_or(0.8) * n(v, "velocity").unwrap_or(1.0);
    let gy = y(&["gain"], g, false);
    for c in [&mut *l, &mut *r] {
        if c.is_empty() {
            continue;
        }
        match &gy {
            Some(y) => {
                for (x, y) in c.iter_mut().zip(y) {
                    *x *= g as f32 + y
                }
            }
            None => {
                for x in c.iter_mut() {
                    *x *= g as f32
                }
            }
        }
    }
    let ftype = s(v, "ftype").or(ftype);
    for name in &FILTERS {
        filter_stage(v, t, modulation, fx, ftype.as_deref(), name, l, r)
    }
    if let Some(k) = s(v, "vowel")
        && let Some(k) = formants(&k)
    {
        let y = y(&["vowel"], k[0][0] as f64, true);
        for c in [&mut *l, &mut *r] {
            if c.is_empty() {
                continue;
            }
            if let Some(y) = &y {
                let mut z = vec![Moving::default(); 5];
                for (x, y) in c.iter_mut().zip(y) {
                    let a = *x as f64;
                    *x = z
                        .iter_mut()
                        .zip(&k)
                        .map(|(z, k)| z.go(&Moving::coeffs("bp", k[0] as f64 + *y as f64, k[2] as f64), a) * k[1] as f64 * 8.0)
                        .sum::<f64>() as f32
                }
            } else {
                let mut b = k.map(|x| (wf("bp", x[0], x[2]), x[1] * 8.0));
                for x in c.iter_mut() {
                    let y = *x;
                    *x = b.iter_mut().map(|b| b.0.go(y) * b.1).sum()
                }
            }
        }
    }
    let (yc, yk, ys, yd) = (
        y(&["coarse"], n(v, "coarse").unwrap_or(1.0), false),
        y(&["crush"], n(v, "crush").unwrap_or(0.0), false),
        y(&["shape"], n(v, "shape").unwrap_or(0.0), false),
        y(&["distort", "distorttype"], n(v, "distort").unwrap_or(0.0), false),
    );
    for c in [&mut *l, &mut *r] {
        if c.is_empty() {
            continue;
        }
        if let Some(k) = n(v, "coarse") {
            let mut z = 0.0;
            for (i, x) in c.iter_mut().enumerate() {
                let k = (k + block_phase(&yc, i)).max(1.0);
                if t.inner(i) as f64 % k < 1.0 {
                    z = *x
                }
                *x = z
            }
        }
        if let Some(k) = n(v, "crush") {
            for (i, x) in c.iter_mut().enumerate() {
                let k = 2f32.powf((k + block_phase(&yk, i)).max(1.0) as f32 - 1.0);
                *x = (*x * k + 0.5).floor() / k
            }
        }
        if let Some(k) = n(v, "shape") {
            let pg = n(v, "shapevol").unwrap_or(1.0).clamp(0.001, 1.0);
            for (i, x) in c.iter_mut().enumerate() {
                let k = (k + block_phase(&ys, i)).min(1.0 - 4e-10);
                let k = 2.0 * k / (1.0 - k);
                let a = *x as f64;
                *x = ((1.0 + k) * a / (1.0 + k * a.abs()) * pg) as f32
            }
        }
        if let Some(d) = n(v, "distort") {
            let pg = (n(v, "distortvol").unwrap_or(1.0) as f32).clamp(0.001, 1.0);
            let pat_kind = shape_index(v.get("distorttype"));
            let k0 = d.exp_m1() as f32;
            for (i, x) in c.iter_mut().enumerate() {
                let k = yd.as_ref().map_or(k0, |y| (d + y[i] as f64).exp_m1() as f32);
                *x = pg * distortion(pat_kind, *x, k)
            }
        }
    }
    let trem_rate = n(v, "tremolosync").map(|x| x * t.cps).or(n(v, "tremolo"));
    if let Some(f) = trem_rate {
        let (dp, ph) = (n(v, "tremolodepth").unwrap_or(1.0), n(v, "tremolophase").unwrap_or(0.0));
        let pat_kind = v.get("tremoloshape");
        let sk = n(v, "tremoloskew").unwrap_or(if pat_kind.is_some() { 0.5 } else { 1.0 });
        let pat_kind = shape_no(pat_kind);
        let (yf, yg) = (y(&["tremolo", "tremolosync"], f, true), y(&["tremolodepth"], (1.0 - dp).max(0.0), false));
        let lf = Lfo {
            pat_kind,
            rate: &|i| f + yf.as_ref().map_or(0.0, |y| y[i] as f64),
            depth: &|_| dp,
            dc: 0.0,
            skew: sk,
            iso: t.cycle_pos() / t.cps * f + ph,
            curve: 1.5,
            width: Some((0.0, 1.0)),
        }
        .curve_of(t, l.len());
        for i in 0..l.len() {
            let g = (1.0 - dp).max(0.0) as f32 + lf[i] + yg.as_ref().map_or(0.0, |y| y[i]);
            l[i] *= g;
            if !r.is_empty() {
                r[i] *= g
            }
        }
    }
    if v.contains_key("compressor") {
        compressor(v, l, r)
    }
    if let Some(p) = n(v, "pan") {
        let yp = y(&["pan"], 2.0 * p - 1.0, false);
        let sp = |x: f32| (x * PI / 2.0).sin_cos();
        if let Some(y) = yp {
            let mono_src = r.is_empty();
            if mono_src {
                *r = l.clone()
            }
            for i in 0..l.len() {
                let p = ((2.0 * p - 1.0) as f32 + y[i]).clamp(-1.0, 1.0);
                let (a, b) = (l[i], r[i]);
                if mono_src {
                    let (s, c) = sp((p + 1.0) / 2.0);
                    l[i] = a * c;
                    r[i] = a * s
                } else if p <= 0.0 {
                    let (s, c) = sp(p + 1.0);
                    l[i] = a + b * c;
                    r[i] = b * s
                } else {
                    let (s, c) = sp(p);
                    l[i] = a * c;
                    r[i] = b + a * s
                }
            }
        } else {
            let p = ((2.0 * p - 1.0) as f32).clamp(-1.0, 1.0);
            if r.is_empty() {
                let (b, a) = sp((p + 1.0) / 2.0);
                *r = l.iter().map(|x| x * b).collect();
                for x in l.iter_mut() {
                    *x *= a
                }
            } else if p <= 0.0 {
                let (b, a) = sp(p + 1.0);
                for (x, y) in l.iter_mut().zip(r.iter_mut()) {
                    *x += *y * a;
                    *y *= b
                }
            } else {
                let (b, a) = sp(p);
                for (x, y) in l.iter_mut().zip(r.iter_mut()) {
                    *y += *x * b;
                    *x *= a
                }
            }
        }
    }
    if let Some(f) = n(v, "phaserrate") {
        let d = n(v, "phaserdepth").unwrap_or(0.75);
        if d > 0.0 {
            let (c0, sw) = (n(v, "phasercenter").unwrap_or(1000.0) + 282.0, n(v, "phasersweep").unwrap_or(2000.0));
            let q = 2.0 - (d * 2.0).clamp(0.0, 1.9);
            let (yf, yd, yc, yq) = (
                y(&["phaserrate"], f, true),
                y(&["phasersweep"], sw * 2.0, false),
                y(&["phasercenter"], c0, true),
                y(&["phaserdepth"], q, false),
            );
            let e = |y: &Option<Vec<f32>>, i: usize| y.as_ref().map_or(0.0, |y| y[i] as f64);
            let lf = Lfo {
                pat_kind: 0,
                rate: &|i| f + e(&yf, i),
                depth: &|i| sw * 2.0 + e(&yd, i),
                dc: -0.5,
                skew: 0.5,
                iso: t.t0() * f,
                curve: 1.0,
                width: Some((-sw, sw)),
            }
            .curve_of(t, l.len());
            // the curve is the same left and right, so compute it once and use it for both
            let mut z = [Moving::default(), Moving::default()];
            for i in 0..l.len() {
                let k = Moving::coeffs("no", (c0 + e(&yc, i)) * 2f64.powf(lf[i] as f64 / 1200.0), q + e(&yq, i));
                l[i] = z[0].go(&k, l[i] as f64) as f32;
                if !r.is_empty() {
                    r[i] = z[1].go(&k, r[i] as f64) as f32
                }
            }
        }
    }
    if fx.is_none() {
        return;
    }
    // from here on only inside FX. The outer delay and reverb are applied per orbit
    if let Some(w) = n(v, "delay").filter(|w| *w > 0.0) {
        let (d, fb, dry) = (
            n(v, "delaytime").unwrap_or(n(v, "delaysync").unwrap_or(0.1875) / t.cps).min(1.0),
            n(v, "delayfeedback").unwrap_or(0.5).clamp(0.0, 0.98) as f32,
            n(v, "dry").unwrap_or(1.0) as f32,
        );
        if d > 0.0 && fb > 0.0 {
            let (yd, yf, yw) = (y(&["delaytime", "delaysync"], d, false), y(&["delayfeedback"], fb as f64, false), y(&["delay"], w, false));
            if r.is_empty() {
                *r = l.clone()
            } // a delay always has a stereo output, which changes how a later pan works
            for c in [&mut *l, &mut *r] {
                let mut u = vec![0f32; c.len()];
                for i in 0..c.len() {
                    let k = i as f64 - ((d + yd.as_ref().map_or(0.0, |y| y[i] as f64)) * SR as f64).max(128.0);
                    let z = if k >= 0.0 {
                        let j = k as usize;
                        let f = (k - j as f64) as f32;
                        u[j] + (u[j + 1] - u[j]) * f
                    } else {
                        0.0
                    };
                    u[i] = c[i] + (fb + yf.as_ref().map_or(0.0, |y| y[i])) * z;
                    c[i] = c[i] * dry + (w as f32 + yw.as_ref().map_or(0.0, |y| y[i])) * z
                }
            }
        }
    }
    if let Some(w) = n(v, "room").filter(|w| *w > 0.0) {
        let ir = reverb_ir(sz, v, 7);
        if r.is_empty() {
            *r = l.clone()
        }
        let dry = n(v, "dry").unwrap_or(1.0) as f32;
        let yw = y(&["room"], w, false);
        for (c, h) in [&mut *l, &mut *r].into_iter().zip(&ir) {
            let mut o = zero(c.len());
            convolve(c, h, &mut o);
            for (i, (x, o)) in c.iter_mut().zip(o).enumerate() {
                *x = *x * dry + o * (w as f32 + yw.as_ref().map_or(0.0, |y| y[i]))
            }
        }
    }
}
/// The impulse response: the recording (ir) if there is one, otherwise a computed room
pub fn reverb_ir(sz: &Samples, v: &Params, seed_of: u32) -> [Vec<f32>; 2] {
    let d = n(v, "roomsize").unwrap_or(2.0);
    if let Some(z) = s(v, "ir").and_then(|x| sz.0.get(&x)) {
        return clip_ir(&z[0].ch, d, n(v, "irspeed").unwrap_or(1.0), n(v, "irbegin").unwrap_or(0.0));
    }
    room_ir(d, n(v, "roomfade").unwrap_or(0.1), n(v, "roomlp").unwrap_or(15000.0), n(v, "roomdim").unwrap_or(1000.0), seed_of)
}
/// The three kinds of filter: type and control names
type Name = [&'static str; 14];
const FILTERS: [(&str, Name); 3] = [
    (
        "lp",
        [
            "cutoff",
            "resonance",
            "lpattack",
            "lpdecay",
            "lpsustain",
            "lprelease",
            "lpenv",
            "lprate",
            "lpsync",
            "lpdepth",
            "lpdepthfrequency",
            "lpshape",
            "lpdc",
            "lpskew",
        ],
    ),
    (
        "hp",
        [
            "hcutoff",
            "hresonance",
            "hpattack",
            "hpdecay",
            "hpsustain",
            "hprelease",
            "hpenv",
            "hprate",
            "hpsync",
            "hpdepth",
            "hpdepthfrequency",
            "hpshape",
            "hpdc",
            "hpskew",
        ],
    ),
    (
        "bp",
        [
            "bandf",
            "bandq",
            "bpattack",
            "bpdecay",
            "bpsustain",
            "bprelease",
            "bpenv",
            "bprate",
            "bpsync",
            "bpdepth",
            "bpdepthfrequency",
            "bpshape",
            "bpdc",
            "bpskew",
        ],
    ),
];
/// Cuts highs or lows. ftype: 12db, ladder (lowpass only), 24db (applied twice). Moves if there are env or lfo controls
fn filter_stage(
    v: &Params,
    t: &Timing,
    modulation: &Modulation,
    fx: Option<usize>,
    ftype: Option<&str>,
    name: &(&str, Name),
    l: &mut [f32],
    r: &mut [f32],
) {
    let (kind, name) = (name.0, &name.1);
    let Some(f) = n(v, name[0]) else { return };
    let q = n(v, name[1]).unwrap_or(1.0);
    let pat_kind = ftype.map_or(0, |x| match x {
        "ladder" => 1,
        "24db" => 2,
        x => crate::js::parse_num(x).map_or(0, |x| x.rem_euclid(3.0) as usize),
    });
    let e = adsr4(v, [name[2], name[3], name[4], name[5]]);
    let cycle_pos = if pat_kind == 2 { 2 } else { 1 };
    let lad = pat_kind == 1 && kind == "lp";
    let curve_of = if e.iter().all(|x| x.is_none()) && n(v, name[6]).is_none() {
        None
    } else {
        let env = n(v, name[6]).unwrap_or(1.0);
        let fanchor_amt = env.abs() * n(v, "fanchor").unwrap_or(0.0);
        let (mut a, mut b) =
            ((2f64.powf(-fanchor_amt) * f).clamp(0.0, 20000.0), (2f64.powf(env.abs() - fanchor_amt) * f).clamp(0.0, 20000.0));
        if env < 0.0 {
            (a, b) = (b, a)
        }
        Some(Line::new(adsr(e, [0.005, 0.14, 0.0, 0.1]), a, b, t.dur, true))
    };
    let rate = n(v, name[8]).map(|x| x * t.cps).or(n(v, name[7]));
    let lf = if rate.is_some() || [name[9], name[10], name[11], name[13]].iter().any(|k| v.contains_key(*k)) {
        let d = n(v, name[10]).unwrap_or(n(v, name[9]).unwrap_or(1.0) * f);
        let rate = rate.unwrap_or(t.cps);
        Some(
            Lfo {
                pat_kind: shape_no(v.get(name[11])),
                rate: &|_| rate,
                depth: &|_| d,
                dc: n(v, name[12]).unwrap_or(-0.5),
                skew: n(v, name[13]).unwrap_or(0.5),
                iso: t.cycle_pos() / t.cps * rate,
                curve: 1.0,
                width: Some((30.0 - f, 20000.0 - f)),
            }
            .curve_of(&t.finish_at(t.dur), l.len()),
        )
    } else {
        None
    };
    let (yf, yq) = (modulation.curve_of(fx, &[name[0]], f, true), if lad { None } else { modulation.curve_of(fx, &[name[1]], q, false) });
    if curve_of.is_none() && lf.is_none() && yf.is_none() && yq.is_none() && !lad {
        for c in [l, r] {
            for _ in 0..cycle_pos {
                let mut b = wf(kind, f as f32, q as f32);
                for x in c.iter_mut() {
                    *x = b.go(*x)
                }
            }
        }
        return;
    }
    let now_val = |i: usize| {
        curve_of.as_ref().map_or(f, |e| e.at(t.t(i))) + lf.as_ref().map_or(0.0, |y| y[i] as f64) + yf.as_ref().map_or(0.0, |y| y[i] as f64)
    };
    if lad {
        let dr = n(v, "drive").unwrap_or(0.69).exp().clamp(0.1, 2000.0);
        let k = (q * 0.13).min(8.0);
        let mk = 1.0 / dr * (1.0 + k).min(1.75);
        let th = |x: f64| {
            let y = x * x;
            x * (27.0 + y) / (27.0 + 9.0 * y)
        };
        for c in [l, r] {
            let (mut p, mut z, mut w) = ([0f64; 4], [0f64; 3], 0.0);
            for i in 0..c.len() {
                if i == 0 || t.inner(i) == 0 {
                    w = (now_val(i) * TAU / SR as f64).min(1.0)
                }
                let o = p[3] * 0.360891 + z[0] * 0.41729 + z[1] * 0.177896 + z[2] * 0.0439725;
                z = [p[3], z[0], z[1]];
                p[0] += (th(c[i] as f64 * dr - k * o) - th(p[0])) * w;
                for j in 1..4 {
                    p[j] += (th(p[j - 1]) - th(p[j])) * w
                }
                c[i] = (o * mk) as f32
            }
        }
        return;
    }
    let ks: Vec<[f64; 5]> = (0..l.len()).map(|i| Moving::coeffs(kind, now_val(i), q + yq.as_ref().map_or(0.0, |y| y[i] as f64))).collect();
    for c in [l, r] {
        let mut z = [Moving::default(), Moving::default()];
        for (x, k) in c.iter_mut().zip(&ks) {
            for z in &mut z[..cycle_pos] {
                *x = z.go(k, *x as f64) as f32
            }
        }
    }
}
/// Ways to distort
fn shape_index(v: Option<&ParamVal>) -> usize {
    match v {
        Some(ParamVal::Str(s)) => {
            ["scurve", "soft", "hard", "cubic", "diode", "asym", "fold", "sinefold", "chebyshev"].iter().position(|x| x == s).unwrap_or(0)
        }
        Some(x) => x.num().unwrap_or(0.0) as usize % 9,
        None => 0,
    }
}
fn distortion(pat_kind: usize, x: f32, k: f32) -> f32 {
    let soft = |x: f64, k: f64| (x * (1.0 + k)).tanh();
    let fold = |x: f64, k: f64| 1.0 - (((1.0 + 0.5 * k) * x + 1.0).rem_euclid(4.0) - 2.0).abs();
    let sq = |x: f64| x / (1.0 + x);
    let (a, b) = (x as f64, k as f64);
    match pat_kind {
        0 => (1.0 + k) * x / (1.0 + k * x.abs()),
        1 => (x * (1.0 + k)).tanh(),
        2 => ((1.0 + k) * x).clamp(-1.0, 1.0),
        6 => fold(a, b) as f32,
        7 => (std::f64::consts::FRAC_PI_2 * fold(a, b)).sin() as f32,
        3 => {
            let t = sq(b.ln_1p());
            soft((a - t / 3.0 * a * a * a) / (1.0 - t / 3.0), b) as f32
        }
        4 | 5 => {
            let g = 1.0 + 2.0 * b;
            let bi = 0.07 * sq(b.ln_1p());
            let y = soft(a + bi, 2.0 * b) - soft(if pat_kind == 5 { bi } else { bi - a }, 2.0 * b);
            let h = 1.0 / (g * bi).cosh();
            soft(y / (if pat_kind == 5 { 1.0 } else { 2.0 } * g * h * h).max(1e-8), b) as f32
        }
        _ => {
            let kl = 10.0 * b.ln_1p();
            let (mut p, mut q, mut y) = (1.0, a, a);
            for i in 2..64 {
                let z = 2.0 * a * p - q;
                q = p;
                p = z;
                if i % 2 == 0 {
                    y += (1.3 * kl / i as f64).min(2.0) * z
                }
            }
            soft(y, kl / 20.0) as f32
        }
    }
}
/// Holds down loud parts (WebAudio's DynamicsCompressor). The output is 6 ms late
fn compressor(v: &Params, l: &mut [f32], r: &mut [f32]) {
    let g = |k: &str, d: f64| n(v, k).unwrap_or(d) as f32;
    let (th, ra, kn, at, re) = (
        g("compressor", -3.0).clamp(-100.0, 0.0),
        g("compressorRatio", 10.0).clamp(1.0, 20.0),
        g("compressorKnee", 10.0).clamp(0.0, 40.0),
        g("compressorAttack", 0.005),
        g("compressorRelease", 0.05),
    );
    let db = |x: f32| if x == 0.0 { -1000.0 } else { 20.0 * x.log10() };
    let lin = |x: f32| 10f32.powf(x / 20.0);
    let th = if kn > 0.0 { th + kn / 2.0 } else { th };
    let (h, kp) = (kn / 2.0, (1.0 / ra - 1.0) / (2.0 * kn));
    let tau = |x: f32| (-1.0 / (x * F)).exp();
    let (at, re) = (tau(at), tau(re));
    let mk = db((1.0 / lin(th - th / ra)).powf(0.6));
    let mut z = 0f32;
    let m = l.len();
    let place = (0.006 * F / 128.0).ceil() as usize * 128;
    let g: Vec<f32> = (0..m)
        .map(|i| {
            let x = db(l[i].abs().max(r.get(i).map_or(0.0, |x| x.abs())));
            let y = if x <= th - h {
                x
            } else if x <= th + h {
                x + (x - th + h).powi(2) * kp
            } else {
                th + (x - th) / ra
            };
            let a = x - y;
            let c = if a > z { at } else { re };
            z = c * z + (1.0 - c) * a;
            lin(mk - z)
        })
        .collect();
    for c in [l, r] {
        for i in (0..c.len()).rev() {
            c[i] = if i >= place { c[i - place] * g[i] } else { 0.0 }
        }
    }
}
/// Changes the strength of attack and sustain
fn transient(a: f64, get_num: f64, t: &Timing, l: &mut [f32], r: &mut [f32]) {
    let coef = |x: f64| 1.0 - (-1.0 / SR as f64 / x).exp();
    let (automated, ks, kg) = (coef(0.003), coef(0.08), coef(0.2));
    let (a, get_num) = (a.clamp(-1.0, 1.0), get_num.clamp(-1.0, 1.0));
    let mut avg = 1f64;
    let mut z = [[0f64; 2]; 2];
    let m = l.len();
    let b0 = t.reset();
    for c in [&mut *l, &mut *r] {
        for x in c.iter_mut().take(b0) {
            *x = 0.0
        }
    }
    for k in (b0..m).step_by(128) {
        let finish_at = t.is_past(k);
        for (c, z) in [&mut *l, &mut *r].into_iter().zip(&mut z) {
            if c.is_empty() {
                continue;
            }
            for x in &mut c[k..(k + 128).min(m)] {
                if finish_at {
                    *x = 0.0;
                    continue;
                }
                let y = *x as f64;
                z[0] += (y.abs() - z[0]) * automated;
                z[1] += (y.abs() - z[1]) * ks;
                let p = ((z[0] - z[1]) / (z[1] + 1e-6)).clamp(-1.5, 1.5);
                let g = 10f64.powf((a * p.max(0.0) * 18.0 + get_num * (-p).max(0.0) * 36.0) / 20.0).clamp(0.0, 8.0);
                avg += (g - avg) * kg;
                let w = y * g * if avg > 1e-3 { 1.0 / avg } else { 1.0 };
                *x = (w / (1.0 + w.abs())) as f32
            }
        }
    }
}
/// Changes the pitch without changing the length (stretch). Overlaps windows of 2048 samples with shifted peaks
fn stretch(x: &[f32], i0: usize, p: &dyn Fn(usize) -> f64) -> Vec<f32> {
    const N: usize = 2048;
    let ff = Fft::new(N);
    let w: Vec<f32> = (0..N).map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / N as f32).cos()) * 1.62).collect();
    let m = x.len();
    let mut o = vec![0f32; m + N];
    let iso = (i0 % 128) as i64;
    let mut k = -iso;
    while k < m as i64 {
        let mut re: Vec<f32> = (0..N)
            .map(|i| {
                let j = k + 128 - N as i64 + i as i64;
                if j >= 0 && (j as usize) < m { x[j as usize] * w[i] } else { 0.0 }
            })
            .collect();
        if re.iter().all(|x| *x == 0.0) {
            k += 128;
            continue;
        }
        let mut im = vec![0f32; N];
        ff.go(&mut re, &mut im);
        let mut f = p(k.max(0) as usize);
        if f < 0.0 {
            f *= 0.25
        }
        let f = (f + 1.0).max(0.0);
        let h = N / 2 + 1;
        let mg: Vec<f32> = (0..h).map(|i| re[i] * re[i] + im[i] * im[i]).collect();
        let mut arrow = vec![];
        let mut i = 2;
        while i < h - 2 {
            let a = mg[i];
            if mg[i - 1] >= a || mg[i - 2] >= a || mg[i + 1] >= a || mg[i + 2] >= a {
                i += 1
            } else {
                arrow.push(i);
                i += 2
            }
        }
        let (mut a, mut b) = (vec![0f32; N], vec![0f32; N]);
        let cur = (i0 as i64 + k) as f64;
        let r5 = |x: f64| (x + 0.5) as i64;
        for (j, &pk) in arrow.iter().enumerate() {
            let q = r5(pk as f64 * f);
            if q > h as i64 {
                break;
            }
            let s = if j > 0 { pk as i64 - r5((pk - arrow[j - 1]) as f64 / 2.0) } else { 0 };
            let e = if j + 1 < arrow.len() { pk as i64 + ((arrow[j + 1] - pk) as f64 / 2.0 + 1.0) as i64 } else { N as i64 };
            let (si, co) = ((TAU / N as f64 * (q - pk as i64) as f64 * cur) % TAU).sin_cos();
            let (si, co) = (si as f32, co as f32);
            for g in s - pk as i64..e - pk as i64 {
                let (u, z) = ((pk as i64 + g) as usize, q + g);
                if z >= h as i64 {
                    break;
                }
                if z < 0 {
                    continue;
                }
                let z = z as usize;
                a[z] += re[u] * co - im[u] * si;
                b[z] += re[u] * si + im[u] * co
            }
        }
        for i in 1..N / 2 {
            a[N - i] = a[i];
            b[N - i] = -b[i]
        }
        for x in &mut b {
            *x = -*x
        }
        ff.go(&mut a, &mut b);
        for i in 0..N {
            let j = k + i as i64;
            if j >= 0 {
                o[j as usize] += a[i] / N as f32 * w[i] / 16.0
            }
        }
        k += 128
    }
    o.truncate(m);
    o
}
