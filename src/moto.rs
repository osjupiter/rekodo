// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdough.mjs>
//! 音のもと。波、雑音、録音、サウンドフォント、波形の表。名前と計算は superdough と同じ
use crate::{
    atai::{Atai, Ne, n, s},
    koe::{Sozai, Zone},
    oto::*,
    ugoki::*,
};
use std::{
    f64::consts::TAU,
    sync::{Arc, OnceLock},
};
/// 計算で作る音の名前
pub const HAKEI: [&str; 27] = [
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
/// 立ち上がりなどを書いてないときの形 (波と雑音)
pub const KEI: [f64; 4] = [0.001, 0.05, 0.6, 0.01];
/// 音の高さの動き (半音の100分の1)。penv と vib と、譜面の lfo など
struct Takasa {
    env: Option<Sen>,
    vb: f64,
    vm: f64,
    y: Option<Vec<f32>>,
    yv: Option<Vec<f32>>,
    ym: Option<Vec<f32>>,
    p: f64,
}
impl Takasa {
    fn new(v: &Atai, hold: f64, yure: &Yure, saki: &[&str]) -> Self {
        let q = yon(v, ["pattack", "pdecay", "psustain", "prelease"]);
        let env = if q.iter().any(|x| x.is_some()) || n(v, "penv").is_some() {
            let exp = n(v, "pcurve").unwrap_or(0.0) == 1.0;
            let k = adsr(q, [0.2, 0.001, 1.0, 0.001]);
            let c = n(v, "penv").unwrap_or(1.0) * 100.0;
            let a = n(v, "panchor").unwrap_or(k[2]);
            Some(Sen::new(k, -c * a, c - c * a, hold, exp))
        } else {
            None
        };
        let (vb, vm) = (n(v, "vib").unwrap_or(0.0), n(v, "vibmod").unwrap_or(0.5));
        let (yv, ym) =
            if vb > 0.0 { (yure.sen(None, &["vib"], vb, true), yure.sen(None, &["vibmod"], vm * 100.0, false)) } else { (None, None) };
        Takasa { env, vb, vm, y: yure.sen(None, saki, 0.0, false), yv, ym, p: 0.0 }
    }
    fn nashi(&self) -> bool {
        self.env.is_none() && self.vb <= 0.0 && self.y.is_none()
    }
    fn bai(&mut self, t: f64, i: usize) -> f64 {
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
/// 周波数を揺らす波の組み合わせ。w = 揺らす波, g = [揺らす側, 揺らされる側(0=音そのもの), 深さ]
struct Fm {
    w: Vec<Nami>,
    g: Vec<(usize, usize, f64, Option<Vec<f32>>)>,
    tan: bool,
    ft: f64,
}
struct Nami {
    no: usize,
    kata: String,
    f: f64,
    env: Option<Sen>,
    p: f64,
    y: Option<Vec<f32>>,
}
impl Fm {
    fn new(v: &Atai, f0: f64, t: &Toki, yure: &Yure) -> Option<Self> {
        let na = |k: &str, i: usize| if i == 1 { k.to_string() } else { format!("{k}{i}") };
        let mut g = vec![];
        for i in 1..=8 {
            for j in 0..=8 {
                let k = na("fmi", i);
                if let Some(a) = (if i == j + 1 { n(v, &k) } else { None }).or_else(|| n(v, &format!("fmi{i}{j}"))).filter(|a| *a != 0.0) {
                    g.push((i, j, a, if i == j + 1 { yure.sen(None, &[&k], a, false) } else { None }))
                }
            }
        }
        if g.is_empty() {
            return None;
        }
        let ft = t.t0() - (t.t0().floor() - 1.0).max(0.0); // 揺らす側は音の頭より前から回っている
        let w: Vec<Nami> = (1..=8)
            .filter(|i| g.iter().any(|x| x.0 == *i || x.1 == *i))
            .map(|i| {
                let q = ["fmattack", "fmdecay", "fmsustain", "fmrelease"].map(|k| n(v, &na(k, i)));
                let env = if q.iter().any(|x| x.is_some()) {
                    Some(Sen::new(adsr(q, [0.0; 4]), 0.0, 1.0, t.dur, s(v, &na("fmenv", i)).is_none_or(|x| x == "exp")))
                } else {
                    None
                };
                let f = f0 * n(v, &na("fmh", i)).unwrap_or(1.0);
                Nami {
                    no: i,
                    kata: s(v, &na("fmwave", i)).unwrap_or("sine".into()),
                    f,
                    env,
                    p: (f * (ft + t.sub)).rem_euclid(1.0),
                    y: yure.sen(None, &[&na("fmh", i)], f, true),
                }
            })
            .collect();
        let tan = g.len() == 1 && g[0].1 == 0 && g[0].3.is_none() && w[0].kata == "sine" && w[0].y.is_none();
        Some(Fm { w, g, tan, ft })
    }
    /// 音そのものの周波数に足す分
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
                    if let Some(z) = zatsuon(&w.kata) {
                        z[i % z.len()] as f64
                    } else {
                        hakei(&w.kata, w.p, (w.f * dt).abs().max(1e-9), &[]).unwrap_or(0.0)
                    } * w.f
                        * w.env.as_ref().map_or(1.0, |e| e.at(t)),
                )
            })
            .collect();
        let g = &self.g;
        let tasu = |j: usize| {
            g.iter()
                .filter(|x| x.1 == j)
                .map(|x| (x.2 + x.3.as_ref().map_or(0.0, |y| y[i] as f64)) * y.iter().find(|y| y.0 == x.0).unwrap().1)
                .sum::<f64>()
        };
        let o = tasu(0);
        let d: Vec<f64> = self.w.iter().map(|w| tasu(w.no)).collect();
        for (w, d) in self.w.iter_mut().zip(d) {
            w.p = (w.p + (w.f + d + w.y.as_ref().map_or(0.0, |y| y[i] as f64)) * dt).rem_euclid(1.0)
        }
        o
    }
}
fn hz(m: f64) -> f64 {
    440.0 * 2f64.powf((m - 69.0) / 12.0)
}
/// 音の周波数。freq があればそれ、なければ note から
fn shuhasu(v: &Atai, kihon: f64) -> f64 {
    let f = n(v, "freq").filter(|x| *x != 0.0).unwrap_or_else(|| hz(n(v, "note").filter(|x| *x != 0.0).unwrap_or(kihon)));
    n(v, "octave").map_or(f, |o| f * 2f64.powf(o))
}
fn tone(v: &Atai) -> Option<f64> {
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
/// 位置 p (0〜1) の波の高さ。d = 1サンプルで進む量
pub fn hakei(s: &str, p: f64, d: f64, tb: &[f32]) -> Option<f64> {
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
/// 2秒ぶんの雑音。Strudelと同じで、どの音も同じ雑音の頭から鳴る
fn zatsuon(s: &str) -> Option<&'static [f32]> {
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
/// 倍音の表から波を1周ぶん作る。いちばん高い所が1になるようにそろえる
fn hyou(v: &Atai, kata: &str, f0: f64) -> Option<Vec<f32>> {
    let retsu =
        |x: &Ne| if let Ne::List(l) = x { l.iter().map(|x| x.num().unwrap_or(0.0)).collect() } else { vec![x.num().unwrap_or(0.0)] };
    let q = match v.get("partials") {
        Some(x) => retsu(x),
        None => match v.get("n") {
            Some(Ne::List(l)) => l.iter().map(|x| x.num().unwrap_or(0.0)).collect(),
            Some(x) => vec![1.0; x.num().unwrap_or(0.0).max(0.0) as usize],
            None => return None,
        },
    };
    if q.is_empty() {
        return None;
    }
    let ph: Vec<f64> = v.get("phases").map_or(vec![], retsu);
    let k: Vec<(f64, f64, f64)> = q
        .iter()
        .enumerate()
        .filter(|(h, _)| *h == 0 || (*h + 1) as f64 * f0 < SR as f64 / 2.0)
        .map(|(h, a)| {
            let m = (h + 1) as f64;
            let (r, i) = match kata {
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
/// 音のもとを作る。返り値は 左, 右(左右同じなら空), 揺れ
pub fn moto<'a>(sz: &'a Sozai, v: &'a Atai, t: &'a Toki, nagai: usize) -> Option<(Vec<f32>, Vec<f32>, Yure<'a>)> {
    let na = s(v, "oto").or(s(v, "s")).unwrap_or("triangle".into());
    let s = na.as_str();
    let dur = t.dur;
    let yure = Yure::new(v, t, &sz.1, nagai);
    let nashi = vec![];
    let kaku = |top: f64, k: [f64; 4]| {
        let e = Kaku::new(v, dur, top, k);
        let m = (e.end() * SR as f64) as usize;
        (e, m.min(nagai))
    };
    let (l, r) = match s {
        "bus" => {
            let Some(b) = sz.1.get(&crate::atai::s(v, "n").unwrap_or("0".into())) else { return Some((nashi.clone(), nashi, yure)) };
            let (e, m) = kaku(1.0, [0.001, 0.05, 1.0, 0.01]);
            let f = |c: &[f32]| (0..m).map(|i| c.get(t.zenbu(i)).map_or(0.0, |x| x * e.at(t.t(i)))).collect();
            (f(&b.l), f(&b.r))
        }
        "white" | "pink" | "brown" => {
            let (e, m) = kaku(0.3, KEI);
            let z = zatsuon(s)?;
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
                nashi,
            )
        }
        "crackle" => {
            let (e, m) = kaku(0.3, KEI);
            let p = n(v, "density").unwrap_or(0.03) * 0.01;
            let mut g = Rng((t.t0() * 9973.0) as u32 ^ 0x2545f491 | 1);
            ((0..m).map(|i| if (g.f() as f64) < p { (g.f() * 2.0 - 1.0) * e.at(t.t(i)) } else { 0.0 }).collect(), nashi)
        }
        "supersaw" => supersaw(v, t, &yure, nagai),
        "pulse" => pulse(v, t, &yure, nagai),
        "bytebeat" => bytebeat(v, t, nagai)?,
        "sbd" => sbd(v, t),
        "goabd" => goabd(v, t),
        _ if s == "zzfx" || s.starts_with("z_") => (zzfx(v, s, t), nashi),
        "one" => {
            let (e, m) = kaku(0.3, KEI);
            ((0..m).map(|i| e.at(t.t(i))).collect(), nashi)
        }
        _ if HAKEI.contains(&s) => {
            let (e, m) = kaku(0.3, KEI);
            let f0 = shuhasu(v, 36.0);
            let kata = match s {
                "saw" => "sawtooth",
                "sqr" => "square",
                "tri" => "triangle",
                "sin" => "sine",
                s => s,
            };
            let tb = if kata == "sine" { None } else { hyou(v, kata, f0) };
            let kata = if tb.is_some() {
                "user"
            } else if kata == "user" {
                "triangle"
            } else {
                kata
            };
            let tb = tb.unwrap_or_default();
            let mut tk = Takasa::new(v, dur, &yure, &[]);
            let mut fm = Fm::new(v, f0, t, &yure);
            let yf = yure.sen(None, &["s", "note", "freq"], f0, true);
            let mut p = (t.sub * f0).fract();
            let mut l = vec![0f32; m];
            let dt = 1.0 / SR as f64;
            let no = n(v, "noise").filter(|x| *x != 0.0);
            let fade = |d: f64| if d < 0.5 { 1.0 } else { 1.0 - (d - 0.5) / 0.5 };
            let z = zatsuon("pink")?;
            for i in 0..m {
                let x = t.t(i);
                let mut f = f0;
                if let Some(q) = &mut fm {
                    f += q.at(x, i)
                }
                if let Some(y) = &yf {
                    f += y[i] as f64
                }
                f *= tk.bai(x, i);
                let d = (f * dt).abs().max(1e-9);
                let mut y = hakei(kata, p, d, &tb)?;
                if let Some(w) = no {
                    y = y * fade(w) + z[i % z.len()] as f64 * fade(1.0 - w)
                }
                l[i] = y as f32 * e.at(x);
                p = (p + f * dt).rem_euclid(1.0)
            }
            (l, nashi)
        }
        _ => {
            let z = sz.0.get(s)?;
            if let Some(w) = n(v, "_wt") { wavetable(v, &z[0], w as usize, t, &yure, nagai) } else { rokuon(v, z, t, &yure, nagai)? }
        }
    };
    Some((l, r, yure))
}
/// 録音とサウンドフォント
fn rokuon(v: &Atai, z: &[Zone], t: &Toki, yure: &Yure, nagai: usize) -> Option<(Vec<f32>, Vec<f32>)> {
    let font = z[0].font;
    let midi = tone(v);
    let dur = t.dur;
    let g = |k: &str, d: f64| n(v, k).unwrap_or(d);
    let sp = if font { 1.0 } else { g("speed", 1.0) };
    if sp == 0.0 {
        return Some((vec![], vec![]));
    }
    let (zz, mut rate) = if font {
        let m = midi.unwrap_or(48.0);
        let z = z.iter().find(|z| z.lo <= m && z.hi + 1.0 >= m)?;
        (z, 2f64.powf((m - z.base) / 12.0))
    } else {
        let m = midi.unwrap_or(36.0);
        let z = z.iter().fold(None::<&Zone>, |a, z| if a.is_none_or(|a| (z.base - m).abs() < (a.base - m).abs()) { Some(z) } else { a })?;
        (z, 2f64.powf((m - z.base) / 12.0) * sp.abs())
    };
    let (a, b) = (&zz.ch[0], &zz.ch[1]);
    let len = a.len();
    if len == 0 {
        return Some((vec![], vec![]));
    }
    let st = !Arc::ptr_eq(a, b);
    let byou = len as f64 / SR as f64;
    let (beg, en) = if font { (0.0, 1.0) } else { (g("begin", 0.0), g("end", 1.0)) };
    if !font && s(v, "unit").is_some_and(|u| u == "c") {
        rate *= byou
    }
    let lon = !font && n(v, "loop").is_some_and(|x| x != 0.0);
    let hold = if !font && n(v, "clip").is_none() && n(v, "loop").is_none() && n(v, "release").is_none() {
        (en - beg) * len as f64 / SR as f64 / rate
    } else {
        dur
    };
    let e = Kaku::new(v, hold, if font { 0.3 } else { 1.0 }, [0.001, 0.001, 1.0, 0.01]);
    let nud = if font { 0.0 } else { g("nudge", 0.0) };
    let (ls, le) = if lon { (g("loopBegin", 0.0) * len as f64, (g("loopEnd", 1.0) * len as f64).min(len as f64)) } else { (zz.ls, zz.le) };
    let lp = le > ls && le > 0.0 && (font || lon);
    let m = (e.end().max(0.0) * SR as f64) as usize;
    let m = m.min(nagai.max(m));
    let mut l = vec![0.0; m];
    let mut r = if st { vec![0.0; m] } else { vec![] };
    let gyaku = sp < 0.0;
    let mut p = (t.sub - nud) * SR as f64 * rate;
    let zu = beg * len as f64;
    let mut tk = Takasa::new(v, hold, yure, &["s", "note", "freq"]);
    let nashi = tk.nashi();
    let mut bai = 1.0;
    let yo = |c: &[f32], j: usize| if gyaku { c[len - 1 - j] } else { c[j] };
    let ym = |c: &[f32], j: usize| if gyaku { if j == 0 { 0.0 } else { c[len - j] } } else { c[j] }; // 逆再生は、Strudelの書きまちがいで右だけ1サンプル遅れる
    for i in 0..m {
        if p >= 0.0 {
            let mut q = p + zu;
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
            l[i] = (yo(a, j) + (yo(a, k) - yo(a, j)) * f) * g;
            if st {
                r[i] = (ym(b, j) + (ym(b, k) - ym(b, j)) * f) * g
            }
        }
        if !nashi && i < nagai && (i == 0 || t.naka(i) == 0) {
            bai = if t.naka(i) == 0 { tk.bai(t.t(i), i) } else { 1.0 }
        }
        p += rate * bai; // 録音の速さは128サンプルごとに決まる
    }
    Some((l, r))
}
/// のこぎり波を何本か、少しずつずらして左右に散らす。頭の位置は本物では毎回ちがう。ここでは音ごとに決まった乱数
fn supersaw(v: &Atai, t: &Toki, yure: &Yure, nagai: usize) -> (Vec<f32>, Vec<f32>) {
    let e = Kaku::new(v, t.dur, 0.3, KEI);
    let m = ((e.end() * SR as f64) as usize).min(nagai);
    let f0 = shuhasu(v, 36.0);
    let mut tk = Takasa::new(v, t.dur, yure, &[]);
    let mut fm = Fm::new(v, f0, t, yure);
    let k = n(v, "unison").unwrap_or(5.0).clamp(1.0, 100.0);
    let zu = n(v, "detune").or(n(v, "n")).unwrap_or(0.18);
    let sp = if k > 1.0 { n(v, "spread").unwrap_or(0.6).clamp(0.0, 1.0) } else { 0.0 };
    let (yf, yz, yp) =
        (yure.sen(None, &["s", "note", "freq"], f0, true), yure.sen(None, &["detune"], zu, false), yure.sen(None, &["spread"], sp, false));
    let mut g = Rng((t.t0() * 9973.0) as u32 ^ (f0 * 65537.0) as u32 ^ 0x51ed270b | 1);
    for _ in 0..4 {
        g.f();
    }
    let mut ph: Vec<f64> = (0..k.ceil() as usize).map(|_| g.f() as f64).collect();
    let dt = 1.0 / SR as f64;
    let zurasu = |zu: f64| {
        (0..k.ceil() as usize)
            .map(|i| if k < 2.0 { 1.0 } else { 2f64.powf((i as f64 * zu / (k - 1.0) - zu / 2.0) / 12.0) })
            .collect::<Vec<f64>>()
    };
    let mut bai = zurasu(zu);
    let haba = |s: f64| {
        let p = s * 0.5 + 0.5;
        ((1.0 - p).max(0.0).sqrt(), p.sqrt())
    };
    let mut lr = haba(sp);
    let top = 1.0 / k.sqrt();
    // 1サンプルで進む量と、角をなめらかにする幅。高さが動かない音なら、はじめに1回だけ計算する
    let susumu = |f: f64, z: f64| {
        let d = f * z * dt;
        let d = d - d.floor();
        (d, d.min(1.0 - d).max(1e-9))
    };
    let tomaru = fm.is_none() && yf.is_none() && yz.is_none() && tk.nashi();
    let mut hon: Vec<(f64, f64)> = bai.iter().map(|z| susumu(f0, *z)).collect();
    let (mut l, mut r) = (vec![0f32; m], vec![0f32; m]);
    for i in t.hajime()..m {
        let x = t.t(i);
        let mut f = f0;
        if let Some(q) = &mut fm {
            f += q.at(x, i)
        }
        if let Some(y) = &yf {
            f += y[i] as f64
        }
        f *= tk.bai(x, i);
        if let Some(y) = &yz {
            bai = zurasu(zu + y[i] as f64)
        }
        if let Some(y) = &yp {
            lr = haba(sp + y[i] as f64)
        }
        if !tomaru {
            for (h, z) in hon.iter_mut().zip(&bai) {
                *h = susumu(f, *z)
            }
        }
        let (mut a, mut b, mut u, mut w) = (lr.0, lr.1, 0.0, 0.0);
        for (p, (d, db)) in ph.iter_mut().zip(&hon) {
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
/// 幅の変わる四角い波
fn pulse(v: &Atai, t: &Toki, yure: &Yure, nagai: usize) -> (Vec<f32>, Vec<f32>) {
    let e = Kaku::new(v, t.dur, 1.0, KEI);
    let m = ((e.end() * SR as f64) as usize).min(nagai);
    let f0 = shuhasu(v, 36.0);
    let mut tk = Takasa::new(v, t.dur, yure, &[]);
    let mut fm = Fm::new(v, f0, t, yure);
    let sw = n(v, "pwsweep").unwrap_or(if v.contains_key("pwrate") { 0.3 } else { 0.0 });
    let ra = n(v, "pwrate").unwrap_or(1.0);
    let pw = n(v, "pw").unwrap_or(0.5);
    let (yf, yw, yr, yd) = (
        yure.sen(None, &["s", "note", "freq"], f0, true),
        yure.sen(None, &["pw"], pw, false),
        yure.sen(None, &["pwrate"], ra, true),
        yure.sen(None, &["pwsweep"], sw, false),
    );
    let g = |y: &Option<Vec<f32>>, i: usize| y.as_ref().map_or(0.0, |y| y[i] as f64);
    let lf = if sw != 0.0 {
        Lfo {
            kata: 0,
            rate: &|i| ra + g(&yr, i),
            depth: &|i| sw + g(&yd, i),
            dc: -0.5,
            skew: 0.5,
            iso: t.t0() * ra,
            curve: 1.0,
            haba: Some((-sw.abs() / 2.0, sw.abs() / 2.0)),
        }
        .sen(t, m)
    } else {
        vec![0.0; m]
    };
    let pi = std::f64::consts::PI;
    let (mut phi, mut y0, mut y1, mut df, mut ef, mut en) = (-pi, 0.0, 0.0, 0.0, 0.0, 1.0);
    let mut l = vec![0f32; m];
    for i in t.hajime()..m {
        let x = t.t(i);
        if t.naka(i) == 0 {
            en = 1.0
        }
        let mut f = f0;
        if let Some(q) = &mut fm {
            f += q.at(x, i)
        }
        f = (f + g(&yf, i)) * tk.bai(x, i);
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
/// 式で作る音。t を1秒に 256×周波数 ずつ進めて、答えの下8桁を音にする
fn bytebeat(v: &Atai, t: &Toki, nagai: usize) -> Option<(Vec<f32>, Vec<f32>)> {
    const KIHON: [&str; 15] = [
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
    let e = Kaku::new(v, t.dur, 1.0, KEI);
    let m = ((e.end() * SR as f64) as usize).min(nagai);
    let siki = s(v, "byteBeatExpression").unwrap_or(KIHON[n(v, "n").unwrap_or(0.0).max(0.0) as usize % 15].into());
    let mut f = crate::js::shiki(&siki).map_err(|x| eprintln!("cannot read the bytebeat expression: {x}")).ok()?;
    let f0 = shuhasu(v, 36.0) as f32 as f64;
    let b0 = t.hajime();
    let (mut k, zu) = match n(v, "byteBeatStartTime") {
        Some(b) => (0.0, b.floor()),
        None => (t.t0() as f32 as f64 * SR as f64, 0.0),
    };
    let mut l = vec![0f32; m];
    for i in b0..m {
        let y = f(256.0 / SR as f64 * f0 * k + zu);
        k += 1.0;
        l[i] = (((crate::js::i32w(y) & 255) as f64 / 127.5 - 1.0) * 0.2).clamp(-0.4, 0.4) as f32 * e.at(t.t(i))
    }
    Some((l, vec![]))
}
/// 作りもののバスドラム
fn sbd(v: &Atai, t: &Toki) -> (Vec<f32>, Vec<f32>) {
    let d = n(v, "decay").unwrap_or(0.5);
    let owari = if v.contains_key("clip") { (n(v, "clip").unwrap() * t.dur).min(d + 0.01) } else { d + 0.01 };
    let m = (owari * SR as f64) as usize;
    let f0 = shuhasu(v, 29.0);
    let pi = Sen { p: vec![(0.0, n(v, "penv").unwrap_or(36.0) * 100.0), (n(v, "pdecay").unwrap_or(0.5), 0.001)], exp: true };
    let g = Sen { p: vec![(0.0, 1.0), (0.02, 1.0), (0.02 + d, 0.001)], exp: true };
    let zg = Sen { p: vec![(0.0, 1.2), (0.025, 0.001)], exp: true };
    let z = zatsuon("brown").unwrap();
    let mut p = (t.sub * f0 * 2f64.powf(pi.at(0.0) / 1200.0)).fract();
    (
        (0..m)
            .map(|i| {
                let x = t.t(i);
                let y = (hakei("triangle", p, 0.01, &[]).unwrap() * 2.0).tanh() * g.at(x) + z[i % z.len()] as f64 * zg.at(x);
                p = (p + f0 * 2f64.powf(pi.at(x) / 1200.0) / SR as f64).fract();
                (y * ((owari - x) / 0.01).clamp(0.0, 1.0)) as f32
            })
            .collect(),
        vec![],
    )
}
/// ゴア風のバスドラム
fn goabd(v: &Atai, t: &Toki) -> (Vec<f32>, Vec<f32>) {
    let q = |k: &str, d: f64| n(v, k).unwrap_or(d);
    let (a, h, d, su, r, pd, c) =
        (q("attack", 0.0), q("hold", 0.2), q("decay", 0.25), q("sustain", 0.0), q("release", 0.0), q("pdecay", 1.0), q("pcurve", 0.85));
    let f1 = shuhasu(v, 24.0);
    let f0 = f1 * 2f64.powf(q("penv", 84.0) / 12.0);
    let nagai = if su > 0.0 { (a + h + d).max(t.dur) + r } else { a + h + d };
    let owari = if v.contains_key("clip") { (q("clip", 1.0) * t.dur).min(nagai) } else { nagai };
    let mut p = if a > 0.0 { vec![(0.0, 0.0001), (a, 0.5)] } else { vec![(0.0, 0.5)] };
    if h > 0.0 {
        p.push((a + h, 0.5))
    }
    p.push((nagai - r, su.max(0.0001)));
    if r > 0.0 {
        p.push((nagai, 0.0001))
    }
    let g = Sen { p, exp: true };
    let k = (1.0 - c) * 0.006699687 + c * 0.00001884606;
    let (mut ph, mut x) = (0f64, 0f64);
    let b0 = t.hajime();
    let dt = 1.0 / SR as f64;
    (
        (0..(owari * SR as f64).max(0.0) as usize)
            .map(|i| {
                let y = (TAU * ph).sin() * g.at(t.t(i)) * ((owari - t.t(i)) / 0.01).clamp(0.0, 1.0);
                if i >= b0 && t.t(i - t.naka(i)) < pd {
                    ph = (ph + (f1 + (f0 - f1) / (1.0 + x / k)) * dt).fract();
                    x += dt / pd
                }
                y as f32
            })
            .collect(),
        vec![],
    )
}
/// ゲームの効果音のような小さい音源 (ZzFX)
fn zzfx(v: &Atai, na: &str, t: &Toki) -> Vec<f32> {
    let q = |k: &str, d: f64| n(v, k).unwrap_or(d);
    let (at, de, su) = (q("attack", 0.0), q("decay", 0.0), q("sustain", 0.8));
    let s = na.trim_start_matches("z_");
    let kata = ["sine", "triangle", "sawtooth", "tan", "noise"].iter().position(|x| *x == s).map_or(-1.0, |x| x as f64);
    let lfo = if let Some(Ne::Num(x)) = v.get("lfo") { *x } else { 0.0 };
    let mut a = [
        0.25,
        q("zrand", 0.0),
        shuhasu(&v.iter().filter(|x| x.0 != "octave").map(|x| (x.0.clone(), x.1.clone())).collect(), 36.0),
        at,
        (t.dur - at - de).max(0.0),
        q("release", 0.1),
        kata,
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
        su,
        de,
        q("tremolo", 0.0),
    ];
    if let Some(Ne::List(l)) = v.get("zzfx") {
        a = [1.0, 0.05, 220.0, 0.0, 0.0, 0.1, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        for (x, y) in a.iter_mut().zip(l) {
            if let Some(y) = y.num() {
                *x = y
            }
        }
    }
    let sr = SR as f64;
    let [vol, rnd, fr, at, su, re, kata, kc, sl, ds, pj, pt, rt, no, mo, bc, dl, sv, de, tr] = a;
    let mut g = Rng((t.t0() * 9973.0) as u32 ^ 0x6d2b79f5 | 1);
    for _ in 0..4 {
        g.f();
    }
    let mut slide = sl * 500.0 * TAU / sr / sr;
    let s0 = slide;
    let mut f = fr * (1.0 + rnd * 2.0 * g.f() as f64 - rnd) * TAU / sr;
    let mut f1 = f;
    let (at, de, su, re, dl) = (at * sr + 9.0, de * sr, su * sr, re * sr, dl * sr);
    let ds = ds * 500.0 * TAU / sr.powi(3);
    let mo = mo * TAU / sr;
    let pj = pj * TAU / sr;
    let pt = pt * sr;
    let rt = (rt * sr) as i64;
    let len = (at + de + su + re + dl) as usize;
    let bc = (bc * 100.0) as i64;
    let (mut b, mut x, mut j, mut r, mut y) = (Vec::<f64>::with_capacity(len), 0f64, 1f64, 0i64, 0f64);
    for i in 0..len {
        let k = i as f64;
        if bc == 0 || (i as i64 + 1) % bc == 0 {
            y = if kata == 0.0 {
                x.sin()
            } else if kata > 3.0 {
                (x % TAU).powi(3).sin()
            } else if kata > 2.0 {
                x.tan().clamp(-1.0, 1.0)
            } else if kata > 1.0 {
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
                } else if k < at + de + su {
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
/// 波形の表を読む音源。wt で表の中を動き、warp で波を曲げる
fn wavetable(v: &Atai, z: &Zone, koma: usize, t: &Toki, yure: &Yure, nagai: usize) -> (Vec<f32>, Vec<f32>) {
    let q = |k: &str, d: f64| n(v, k).unwrap_or(d);
    let dur = if v.contains_key("clip") { (q("clip", 1.0) * t.dur).min(t.dur) } else { t.dur };
    let e = Kaku::new(v, dur, 0.3, [0.001, 0.001, 1.0, 0.01]);
    let m = ((e.end() * SR as f64) as usize).min(nagai);
    let f0 = shuhasu(v, 36.0);
    let tb = &z.ch[0];
    let kazu = (tb.len() / koma).max(1);
    let mut tk = Takasa::new(v, dur, yure, &[]);
    let mut fm = Fm::new(v, f0, t, yure);
    let ko = q("unison", 1.0).max(1.0);
    let zu = q("detune", 0.18);
    let sp = if ko > 1.0 { q("spread", 0.7).clamp(0.0, 1.0) } else { 0.0 };
    let ran = v.get("wtphaserand").map_or(ko > 1.0, |x| x.num().unwrap_or(1.0) != 0.0);
    let mode = match v.get("warpmode") {
        Some(Ne::Str(s)) => [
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
    let ugoku = |k: &str| {
        let na = |x: &str| format!("{k}{x}");
        let b = q(k, 0.0);
        let es = [n(v, &na("attack")), n(v, &na("decay")), n(v, &na("sustain")), n(v, &na("release"))];
        let am = n(v, &na("env")).unwrap_or(if es.iter().any(|x| x.is_some()) { 0.5 } else { 0.0 });
        let sen = if am != 0.0 { Some(Sen::new(adsr(es, [0.0, 0.5, 0.0, 0.1]), b, b + am, dur, false)) } else { None };
        let ra = n(v, &na("sync")).map(|x| x * t.cps).or(n(v, &na("rate")));
        let aru = ra.is_some() || v.contains_key(&na("shape")) || v.contains_key(&na("skew"));
        let dp = n(v, &na("depth")).unwrap_or(if aru { 0.5 } else { 0.0 });
        let ra = ra.unwrap_or(1.0);
        let y = yure.sen(None, &[k], b, false);
        let (yr, yd) = (yure.sen(None, &[&na("rate"), &na("sync")], ra, true), yure.sen(None, &[&na("depth")], dp, false));
        let g = |y: &Option<Vec<f32>>, i: usize| y.as_ref().map_or(0.0, |y| y[i] as f64);
        let dc = q(&na("dc"), 0.0);
        let lf = if dp != 0.0 {
            let tt = t.owari(dur + e.r);
            Some(
                Lfo {
                    kata: katachi_no(v.get(&na("shape"))),
                    rate: &|i| ra + g(&yr, i),
                    depth: &|i| dp + g(&yd, i),
                    dc,
                    skew: q(&na("skew"), 0.5),
                    iso: t.t0() * ra,
                    curve: 1.0,
                    haba: Some((dc * dp, dc * dp + dp)),
                }
                .sen(&tt, m),
            )
        } else {
            None
        };
        (0..m).map(|i| (sen.as_ref().map_or(b, |e| e.at(t.t(i))) + g(&lf, i) + g(&y, i)).clamp(0.0, 1.0)).collect::<Vec<f64>>()
    };
    let (ichi, mage) = (ugoku("wt"), ugoku("warp"));
    let (yf, yz) = (yure.sen(None, &["s", "note", "freq"], f0, true), yure.sen(None, &["detune"], zu, false));
    let mut g = Rng((t.t0() * 9973.0) as u32 ^ (f0 * 65537.0) as u32 ^ 0x51ed270b | 1);
    for _ in 0..4 {
        g.f();
    }
    let mut ph: Vec<f64> = (0..ko.ceil() as usize).map(|_| if ran { g.f() as f64 } else { 0.0 }).collect();
    let (a, b) = ((0.5 - 0.5 * sp).sqrt(), (0.5 + 0.5 * sp).sqrt());
    let top = 1.0 / ko.sqrt();
    let (mut l, mut r) = (vec![0f32; m], vec![0f32; m]);
    let bai = |i: usize, zu: f64| if ko < 2.0 { 1.0 } else { 2f64.powf((i as f64 * zu / (ko - 1.0) - zu / 2.0) / 12.0) };
    let kb: Vec<f64> = (0..ph.len()).map(|i| bai(i, zu)).collect();
    let yomu = |k: usize, p: f64| {
        let x = p * koma as f64;
        let i = if x as usize >= koma { 0 } else { x as usize };
        let f = x - i as f64;
        let c = |i: usize| tb.get(k * koma + i % koma).copied().unwrap_or(0.0) as f64;
        c(i) + (c(i + 1) - c(i)) * f
    };
    for i in t.hajime()..m {
        let x = t.t(i);
        let mut f = f0;
        if let Some(q) = &mut fm {
            f += q.at(x, i)
        }
        if let Some(y) = &yf {
            f += y[i] as f64
        }
        f *= tk.bai(x, i);
        let k = ichi[i] * (kazu - 1) as f64;
        let (k0, kt) = (k as usize, k.fract());
        let w = mage[i];
        let (mut u, mut z) = (0.0, 0.0);
        for (j, p) in ph.iter_mut().enumerate() {
            let q = mageru(*p, w, mode);
            let mut y = yomu(k0, q);
            y += (yomu((k0 + 1).min(kazu - 1), q) - y) * kt;
            if mode == 21 && *p < w {
                y = -y
            }
            let (gl, gr) = if j % 2 == 1 { (b, a) } else { (a, b) };
            u += y * gl;
            z += y * gr;
            *p = (*p + f * yz.as_ref().map_or(kb[j], |y| bai(j, zu + y[i] as f64)) / SR as f64).rem_euclid(1.0)
        }
        let g = e.at(x) as f64 * top;
        l[i] = (u * g) as f32;
        r[i] = (z * g) as f32
    }
    (l, r)
}
/// 波の曲げ方22種類
fn mageru(p: f64, a: f64, mode: usize) -> f64 {
    let maru = |x: f64| (x + 0.5).floor();
    let bit = |lo: f64, hi: f64| {
        let b = hi + (lo - hi) * a;
        (b, maru(2f64.powf(b)))
    };
    let fr = |x: f64| x - x.floor();
    match mode {
        1 => {
            let a = 0.01 + 0.99 * a;
            if p < a { 0.5 * p / a } else { 0.5 + 0.5 * (p - a) / (1.0 - a) }
        }
        2 => 1.0 - (2.0 * mageru(p, a, 1) - 1.0).abs(),
        3 => p.powf(1.0 + 3.0 * a),
        4 => p.powf(1.0 / (1.0 + 3.0 * a)),
        5 => {
            if a < 0.5 {
                mageru(p, 1.0 - 2.0 * a, 3)
            } else {
                mageru(p, 2.0 * a - 1.0, 2)
            }
        }
        6 => (p * 16f64.powf(a * a)) % 1.0,
        7 => {
            let n = bit(2.0, 12.0).1;
            (p * n).floor() / n
        }
        8 => {
            let k = 1.0 + maru(7.0 * a).max(1.0);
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
            let b = maru(bit(3.0, 12.0).0) as u32;
            let n = 1u32 << b;
            let i = (p * n as f64) as u32;
            (i.reverse_bits() >> (32 - b)) as f64 / n as f64
        }
        15 => {
            let (mut am, mut s, mut nm, mut f) = (0.5, 0.0, 0.0, 1.0);
            for _ in 0..4 {
                let x = 64.0 * p * f;
                let i = x.floor();
                let (u, w) = (kakimaze(i as i64), kakimaze(i as i64 + 1));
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
            for _ in 0..1 + maru(2.0 * a) as i32 {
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
/// superdough の hash32。途中が32桁をこえる足し算も、そのとおりに
fn kakimaze(i: i64) -> f64 {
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
