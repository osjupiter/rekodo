//! ブラウザの音の部品 (WebAudio) を、曲を鳴らす前に全部計算してしまう形で。OfflineAudioContext で作る素材と、曲全体にかける加工の両方に使う
//! 部品を線でつないだ図を、入り口から順に計算する。輪になった所(こだまの戻りなど)だけは、ブラウザと同じ128こまずつ
use crate::{
    buhin,
    js::R,
    oto::{Naga, SR, hibikasu},
    ugoku::*,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    f64::consts::{PI, TAU},
    rc::Rc,
};
#[derive(Clone)]
pub enum Mado {
    Ba(Rc<Ba>),
    Fushi(Rc<Fushi>),
    Tsumami(Rc<Tsumami>),
    Nami(Rc<Nami>),
}
/// 計算する場。n = 何こま計算するか(曲全体のものは0)
pub struct Ba {
    sr: f64,
    n: usize,
    owari: J,
}
/// 部品1つ。iri = (つながってくる部品, その何番目の出口, こっちの何番目の入り口)
pub struct Fushi {
    na: &'static str,
    sr: f64,
    t: Vec<(&'static str, Rc<Tsumami>)>,
    z: RefCell<HashMap<String, J>>,
    iri: RefCell<Vec<(Rc<Fushi>, usize, usize)>>,
    saki: RefCell<Vec<Saki>>,
    kuchi: usize,
    toki: Cell<(f64, f64, f64, f64)>,
}
#[derive(Clone)]
enum Saki {
    F(Rc<Fushi>),
    T(Rc<Tsumami>),
}
pub struct Tsumami {
    v: Cell<f64>,
    yo: RefCell<Vec<Yotei>>,
    iri: RefCell<Vec<(Rc<Fushi>, usize)>>,
}
#[derive(Clone)]
enum Yotei {
    Oku(f64, f64),
    Naname(f64, f64),
    Beki(f64, f64),
    Chikazuku(f64, f64, f64),
    Sen(f64, f64, Vec<f32>),
}
/// 計算ずみの波形 (AudioBuffer)
pub struct Nami {
    sr: f64,
    ch: Vec<J>,
    n: usize,
}
thread_local! { static ZENTAI: RefCell<Option<(J, Rc<Ba>, Rc<Fushi>)>> = const { RefCell::new(None) }; pub static IMA: Cell<f64> = const { Cell::new(0.0) }; }
fn tj(m: Mado) -> J {
    hako(Naka::Mado(m), [])
}
fn ta(x: &J) -> R<Rc<Ta>> {
    if let J::Ta(t) = x { Ok(t.clone()) } else { Err("expected a Float32Array".into()) }
}
fn fushi(na: &'static str, sr: f64, kuchi: usize, t: &[(&'static str, f64)]) -> Rc<Fushi> {
    Rc::new(Fushi {
        na,
        sr,
        t: t.iter().map(|(n, v)| (*n, Rc::new(Tsumami { v: Cell::new(*v), yo: RefCell::default(), iri: RefCell::default() }))).collect(),
        z: RefCell::default(),
        iri: RefCell::default(),
        saki: RefCell::default(),
        kuchi,
        toki: Cell::new((f64::INFINITY, 0.0, f64::INFINITY, f64::INFINITY)),
    })
}
fn nami(sr: f64, ch: Vec<Vec<f32>>) -> J {
    let n = ch.first().map_or(0, |c| c.len());
    tj(Mado::Nami(Rc::new(Nami { sr, n, ch: ch.iter().map(|c| Ta::f32s(c)).collect() })))
}
/// 曲全体の出口。getSuperdoughAudioController().output.destinationGain と getAudioContext()
fn zentai() -> (J, Rc<Ba>, Rc<Fushi>) {
    ZENTAI.with_borrow_mut(|z| {
        z.get_or_insert_with(|| {
            let sr = SR as f64;
            let g = fushi("Zentai", sr, 1, &[("gain", 1.0)]);
            let o = fushi("Owari", sr, 2, &[]);
            tsunagu(&g, &o, 0, 0);
            let ba = Rc::new(Ba { sr, n: 0, owari: tj(Mado::Fushi(o)) });
            g.z.borrow_mut().insert("context".into(), tj(Mado::Ba(ba.clone())));
            (obj([("output", obj([("destinationGain", tj(Mado::Fushi(g.clone())))]))]), ba, g)
        })
        .clone()
    })
}
pub fn seigyo() -> J {
    zentai().0
}
pub fn hajime() {
    ZENTAI.set(None);
    IMA.set(0.0)
}
fn tsunagu(a: &Rc<Fushi>, b: &Rc<Fushi>, o: usize, i: usize) {
    if !b.iri.borrow().iter().any(|x| Rc::ptr_eq(&x.0, a) && x.1 == o && x.2 == i) {
        b.iri.borrow_mut().push((a.clone(), o, i));
        a.saki.borrow_mut().push(Saki::F(b.clone()))
    }
}
pub fn tsukuru(n: &str, a: &[J]) -> R<J> {
    if n == "AudioContext" {
        return Ok(tj(Mado::Ba(zentai().1)));
    }
    let g = |i: usize, k: &str, d: f64| -> R<f64> {
        if let Some(x @ J::Obj(_)) = a.first() {
            let v = toru(x, k)?;
            return if v.nashi() { Ok(d) } else { v.suu() };
        }
        kaz(a, i, d)
    };
    let (ch, k, sr) = (g(0, "numberOfChannels", 1.0)?, g(1, "length", 0.0)?, g(2, "sampleRate", SR as f64)?);
    if !((1.0..2e8).contains(&k) && (1.0..=32.0).contains(&ch) && (3000.0..=768000.0).contains(&sr)) {
        return nageru("OfflineAudioContext(channels, length, sampleRate) got invalid numbers");
    }
    let owari = tj(Mado::Fushi(fushi("Owari", sr, ch as usize, &[])));
    Ok(tj(Mado::Ba(Rc::new(Ba { sr, n: k as usize, owari }))))
}
impl Mado {
    pub fn kata(&self) -> &'static str {
        match self {
            Mado::Ba(_) => "OfflineAudioContext",
            Mado::Fushi(_) => "AudioNode",
            Mado::Tsumami(_) => "AudioParam",
            Mado::Nami(_) => "AudioBuffer",
        }
    }
    pub fn toru(&self, n: &str) -> R<J> {
        Ok(match self {
            Mado::Ba(b) => match n {
                "sampleRate" => J::Num(b.sr),
                "length" => J::Num(b.n as f64),
                "destination" => b.owari.clone(),
                "currentTime" => J::Num(if b.n == 0 { IMA.get() } else { 0.0 }),
                "state" => J::str("running"),
                _ => J::Nai,
            },
            Mado::Fushi(f) => {
                if let Some((_, t)) = f.t.iter().find(|x| x.0 == n) {
                    return Ok(tj(Mado::Tsumami(t.clone())));
                }
                f.z.borrow().get(n).cloned().unwrap_or(J::Nai)
            }
            Mado::Tsumami(t) => {
                if n == "value" {
                    J::Num(t.v.get())
                } else {
                    J::Nai
                }
            }
            Mado::Nami(b) => match n {
                "length" => J::Num(b.n as f64),
                "sampleRate" => J::Num(b.sr),
                "duration" => J::Num(b.n as f64 / b.sr),
                "numberOfChannels" => J::Num(b.ch.len() as f64),
                _ => J::Nai,
            },
        })
    }
    /// つまみや type を書きかえる。知らない名前なら止まる
    pub fn ireru(&self, n: &str, v: &J) -> R<()> {
        match self {
            Mado::Tsumami(t) if n == "value" => t.v.set(v.suu()?),
            Mado::Fushi(f) => {
                if !matches!(
                    n,
                    "type"
                        | "buffer"
                        | "curve"
                        | "normalize"
                        | "loop"
                        | "loopStart"
                        | "loopEnd"
                        | "onended"
                        | "channelCount"
                        | "channelCountMode"
                        | "channelInterpretation"
                        | "oversample"
                ) {
                    return Err(format!("setting .{n} on {} is not supported yet", f.na));
                }
                if n == "oversample" && v.moji() != "none" {
                    return Err("WaveShaper oversample is not supported yet".into());
                }
                f.z.borrow_mut().insert(n.into(), v.clone());
            }
            Mado::Ba(_) if n == "oncomplete" => {}
            _ => return Err(format!("setting .{n} is not supported yet")),
        }
        Ok(())
    }
    pub fn yobu(&self, x: &J, n: &str, a: &[J]) -> R<Option<J>> {
        let k = |i: usize, d: f64| kaz(a, i, d);
        let hen = |v: &J| -> R<Mado> {
            if let J::Obj(o) = v
                && let Naka::Mado(m) = &o.n
            {
                Ok(m.clone())
            } else {
                nageru("expected an audio node")
            }
        };
        Ok(Some(match self {
            Mado::Ba(b) => {
                let f = |na, kuchi, t: &[(&'static str, f64)]| tj(Mado::Fushi(fushi(na, b.sr, kuchi, t)));
                match n {
                    "createGain" => f("Gain", 1, &[("gain", 1.0)]),
                    "createBiquadFilter" => f("BiquadFilter", 1, &[("frequency", 350.0), ("detune", 0.0), ("Q", 1.0), ("gain", 0.0)]),
                    "createDelay" => {
                        let d = k(0, 1.0)?;
                        let j = f("Delay", 1, &[("delayTime", 0.0)]);
                        if let J::Obj(o) = &j
                            && let Naka::Mado(Mado::Fushi(f)) = &o.n
                        {
                            f.z.borrow_mut().insert("max".into(), J::Num(d));
                        }
                        j
                    }
                    "createStereoPanner" => f("StereoPanner", 1, &[("pan", 0.0)]),
                    "createConvolver" => f("Convolver", 1, &[]),
                    "createWaveShaper" => f("WaveShaper", 1, &[]),
                    "createOscillator" => f("Oscillator", 1, &[("frequency", 440.0), ("detune", 0.0)]),
                    "createBufferSource" => f("BufferSource", 1, &[("playbackRate", 1.0), ("detune", 0.0)]),
                    "createConstantSource" => f("ConstantSource", 1, &[("offset", 1.0)]),
                    "createChannelSplitter" => f("ChannelSplitter", k(0, 6.0)? as usize, &[]),
                    "createChannelMerger" => f("ChannelMerger", k(0, 6.0)? as usize, &[]),
                    "createBuffer" => nami(k(2, b.sr)?, vec![vec![0.0; k(1, 0.0)?.max(0.0) as usize]; k(0, 1.0)?.max(1.0) as usize]),
                    "decodeAudioData" => {
                        let J::Obj(o) = aru(a, 0) else { return nageru("decodeAudioData needs an ArrayBuffer") };
                        let Naka::Buf(z) = &o.n else { return nageru("decodeAudioData needs an ArrayBuffer") };
                        let r = match buhin::hodoku(z.b(), b.sr as usize) {
                            Ok(c) => nami(b.sr, c),
                            Err(e) => return nageru(&e),
                        };
                        if !aru(a, 1).nashi() {
                            yobu(&a[1], std::slice::from_ref(&r))?;
                        }
                        r
                    }
                    "startRendering" => {
                        if b.n == 0 {
                            return Ok(None);
                        }
                        let J::Obj(o) = &b.owari else { return Ok(None) };
                        let Naka::Mado(Mado::Fushi(f)) = &o.n else { return Ok(None) };
                        nami(b.sr, keisan(f, b.n, None)?)
                    }
                    "resume" | "suspend" | "close" => J::Nai,
                    _ => return Ok(None),
                }
            }
            Mado::Fushi(f) => match n {
                "connect" => match hen(&aru(a, 0))? {
                    Mado::Fushi(g) => {
                        let (o, i) = (k(1, 0.0)? as usize, k(2, 0.0)? as usize);
                        if f.na == "ChannelSplitter" && o >= f.kuchi
                            || f.na != "ChannelSplitter" && o > 0
                            || g.na == "ChannelMerger" && i >= g.kuchi
                        {
                            return nageru("connect: no input or output with that number");
                        }
                        tsunagu(f, &g, o, i);
                        a[0].clone()
                    }
                    Mado::Tsumami(t) => {
                        t.iri.borrow_mut().push((f.clone(), k(1, 0.0)? as usize));
                        f.saki.borrow_mut().push(Saki::T(t));
                        J::Nai
                    }
                    _ => return nageru("connect: invalid destination"),
                },
                "disconnect" => {
                    let dake = if aru(a, 0).nashi() { None } else { Some(hen(&a[0])?) };
                    f.saki.borrow_mut().retain(|s| {
                        let kore = match (&dake, s) {
                            (None, _) => true,
                            (Some(Mado::Fushi(g)), Saki::F(h)) => Rc::ptr_eq(g, h),
                            (Some(Mado::Tsumami(g)), Saki::T(h)) => Rc::ptr_eq(g, h),
                            _ => false,
                        };
                        if kore {
                            match s {
                                Saki::F(g) => g.iri.borrow_mut().retain(|x| !Rc::ptr_eq(&x.0, f)),
                                Saki::T(g) => g.iri.borrow_mut().retain(|x| !Rc::ptr_eq(&x.0, f)),
                            }
                        }
                        !kore
                    });
                    J::Nai
                }
                "start" if matches!(f.na, "BufferSource" | "Oscillator" | "ConstantSource") => {
                    let t = f.toki.get();
                    f.toki.set((k(0, 0.0)?.max(0.0), k(1, 0.0)?, k(2, f64::INFINITY)?, t.3));
                    J::Nai
                }
                "stop" if matches!(f.na, "BufferSource" | "Oscillator" | "ConstantSource") => {
                    let t = f.toki.get();
                    f.toki.set((t.0, t.1, t.2, k(0, 0.0)?));
                    J::Nai
                }
                "addEventListener" => J::Nai,
                _ => return Ok(None),
            },
            Mado::Tsumami(t) => {
                let y = match n {
                    "setValueAtTime" => Yotei::Oku(k(1, 0.0)?, k(0, 0.0)?),
                    "linearRampToValueAtTime" => Yotei::Naname(k(1, 0.0)?, k(0, 0.0)?),
                    "exponentialRampToValueAtTime" => Yotei::Beki(k(1, 0.0)?, k(0, 0.0)?),
                    "setTargetAtTime" => Yotei::Chikazuku(k(1, 0.0)?, k(0, 0.0)?, k(2, 0.0)?),
                    "setValueCurveAtTime" => {
                        Yotei::Sen(k(1, 0.0)?, k(2, 0.0)?, narabe(&aru(a, 0))?.iter().map(|x| x.suu().map(|x| x as f32)).collect::<R<_>>()?)
                    }
                    "cancelScheduledValues" | "cancelAndHoldAtTime" => {
                        let i = k(0, 0.0)?;
                        t.yo.borrow_mut().retain(|y| y.toki() < i);
                        return Ok(Some(x.clone()));
                    }
                    _ => return Ok(None),
                };
                let mut v = t.yo.borrow_mut();
                let i = v.iter().position(|z| z.toki() > y.toki()).unwrap_or(v.len());
                v.insert(i, y);
                x.clone()
            }
            Mado::Nami(b) => match n {
                "getChannelData" => match b.ch.get(k(0, 0.0)? as usize) {
                    Some(c) => c.clone(),
                    None => return nageru("getChannelData: no such channel"),
                },
                "copyToChannel" | "copyFromChannel" => {
                    let (s, c, z) = (ta(&aru(a, 0))?, ta(b.ch.get(k(1, 0.0)? as usize).unwrap_or(&J::Nai))?, k(2, 0.0)? as usize);
                    if n == "copyToChannel" {
                        for i in 0..s.n {
                            c.set(i + z, s.get(i))
                        }
                    } else {
                        for i in 0..s.n.min(c.n.saturating_sub(z)) {
                            s.set(i, c.get(i + z))
                        }
                    }
                    J::Nai
                }
                _ => return Ok(None),
            },
        }))
    }
    pub fn mazeru(&self) -> Option<Vec<u64>> {
        if let Mado::Nami(b) = self {
            let mut v = vec![b.sr.to_bits(), b.n as u64];
            for c in &b.ch {
                v.push(buhin::kagi(0xcbf29ce484222325, ta(c).ok()?.b()))
            }
            Some(v)
        } else {
            None
        }
    }
    pub fn kaku(&self, o: &mut Vec<u8>) -> Option<()> {
        let Mado::Nami(b) = self else { return None };
        for x in [b.sr as u64, b.n as u64, b.ch.len() as u64] {
            o.extend(x.to_le_bytes())
        }
        for c in &b.ch {
            o.extend(ta(c).ok()?.b())
        }
        Some(())
    }
}
pub fn yomu(b: &[u8], i: &mut usize) -> Option<J> {
    let mut g = || {
        *i += 8;
        Some(u64::from_le_bytes(b.get(*i - 8..*i)?.try_into().ok()?) as usize)
    };
    let (sr, n, c) = (g()?, g()?, g()?);
    let mut v = vec![];
    for _ in 0..c {
        v.push(b.get(*i..*i + n * 4)?.as_chunks::<4>().0.iter().map(|x| f32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect());
        *i += n * 4
    }
    Some(nami(sr as f64, v))
}
impl Yotei {
    fn toki(&self) -> f64 {
        match self {
            Yotei::Oku(t, _) | Yotei::Naname(t, _) | Yotei::Beki(t, _) | Yotei::Chikazuku(t, ..) | Yotei::Sen(t, ..) => *t,
        }
    }
}
impl Tsumami {
    /// 予定にそって動いた、時刻 t の値
    fn at(&self, t: f64) -> f64 {
        let yo = self.yo.borrow();
        let (mut v, mut t0) = (self.v.get(), 0.0);
        let mut chika: Option<(f64, f64, f64)> = None;
        let f = |c: Option<(f64, f64, f64)>, v: f64, t: f64| match c {
            Some((s, m, k)) if k > 0.0 => m + (v - m) * (-(t - s) / k).exp(),
            Some((_, m, _)) => m,
            None => v,
        };
        for y in yo.iter() {
            if y.toki() > t {
                let a = f(chika, v, t0);
                return match y {
                    Yotei::Naname(t1, w) => a + (w - a) * (t - t0) / (t1 - t0),
                    Yotei::Beki(t1, w) if a * w > 0.0 => a * (w / a).powf((t - t0) / (t1 - t0)),
                    _ => f(chika, v, t),
                };
            }
            v = f(chika, v, y.toki());
            chika = None;
            t0 = y.toki();
            match y {
                Yotei::Oku(_, w) | Yotei::Naname(_, w) | Yotei::Beki(_, w) => v = *w,
                Yotei::Chikazuku(s, m, k) => chika = Some((*s, *m, *k)),
                Yotei::Sen(s, d, c) => {
                    if t < s + d {
                        let p = (t - s) / d * (c.len() - 1) as f64;
                        let i = p as usize;
                        let q = c[i] as f64;
                        return q + (c[(i + 1).min(c.len() - 1)] as f64 - q) * p.fract();
                    }
                    v = *c.last().unwrap_or(&0.0) as f64;
                    t0 = s + d
                }
            }
        }
        f(chika, v, t)
    }
}
// ---------- 図の計算 ----------
type Nagare = Vec<Vec<f32>>; // チャンネルごとの波形
/// 計算中の部品。de = 出口ごとの波形, ire = 入ってきた波形(遅らせる部品だけ), z = フィルターの覚え, p = 発振器の位置
struct Naka2 {
    f: Rc<Fushi>,
    ch: usize,
    de: Vec<Nagare>,
    ire: Nagare,
    z: Vec<[f64; 2]>,
    p: f64,
}
fn keisan(owari: &Rc<Fushi>, n: usize, moto: Option<&Naga>) -> R<Nagare> {
    let mut v: Vec<Rc<Fushi>> = vec![owari.clone()];
    let doko = |v: &[Rc<Fushi>], f: &Rc<Fushi>| v.iter().position(|x| Rc::ptr_eq(x, f));
    let oya = |f: &Fushi| -> Vec<Rc<Fushi>> {
        f.iri
            .borrow()
            .iter()
            .map(|x| x.0.clone())
            .chain(f.t.iter().flat_map(|t| t.1.iri.borrow().iter().map(|x| x.0.clone()).collect::<Vec<_>>()))
            .collect()
    };
    let mut i = 0;
    while i < v.len() {
        for f in oya(&v[i].clone()) {
            if doko(&v, &f).is_none() {
                v.push(f)
            }
        }
        i += 1
    }
    let e: Vec<Vec<usize>> = v.iter().map(|f| oya(f).iter().map(|x| doko(&v, x).unwrap()).collect()).collect();
    let kumi = wa(&e);
    let mut s: Vec<Naka2> = v.iter().map(|f| Naka2 { f: f.clone(), ch: 1, de: vec![], ire: vec![], z: vec![], p: 0.0 }).collect();
    // チャンネルの数を決める。輪があるので、変わらなくなるまで
    let zz = |f: &Fushi, k: &str| f.z.borrow().get(k).cloned().unwrap_or(J::Nai);
    let bufch = |f: &Fushi| match zz(f, "buffer") {
        J::Obj(o) => match &o.n {
            Naka::Mado(Mado::Nami(b)) => b.ch.len(),
            _ => 1,
        },
        _ => 1,
    };
    for _ in 0..v.len() + 1 {
        for i in 0..v.len() {
            let m = v[i].iri.borrow().iter().map(|x| s[doko(&v, &x.0).unwrap()].ch).max().unwrap_or(1);
            s[i].ch = match v[i].na {
                "Zentai" | "StereoPanner" => 2,
                "BufferSource" => bufch(&v[i]),
                "Convolver" => m.min(2).max(bufch(&v[i]).min(2)),
                "ChannelMerger" | "Owari" => v[i].kuchi,
                "ChannelSplitter" | "Oscillator" | "ConstantSource" => 1,
                _ => m,
            }
        }
    }
    for x in &mut s {
        x.de = vec![vec![vec![0.0; n]; x.ch]; if x.f.na == "ChannelSplitter" { x.f.kuchi } else { 1 }];
        x.z = vec![[0.0; 2]; x.ch];
        if x.f.na == "Zentai"
            && let Some(m) = moto
        {
            x.de[0] = vec![m.l.clone(), m.r.clone()]
        }
    }
    // 部品 i の入り口 k に来る波形を足し合わせる。c = いくつのチャンネルにするか
    let iru = |s: &[Naka2], iri: &[(usize, usize)], c: usize, a: usize, b: usize, bara: bool| -> Nagare {
        let mut o = vec![vec![0f32; b - a]; c];
        for (j, d) in iri {
            let w = &s[*j].de[(*d).min(s[*j].de.len() - 1)];
            let k = w.len();
            for (q, y) in o.iter_mut().enumerate() {
                if bara {
                    if q < k {
                        for (y, x) in y.iter_mut().zip(&w[q][a..b]) {
                            *y += x
                        }
                    }
                } else if k == 1 && c <= 2 {
                    for (y, x) in y.iter_mut().zip(&w[0][a..b]) {
                        *y += x
                    }
                } else if c == 1 && k == 2 {
                    for (i, y) in y.iter_mut().enumerate() {
                        *y += 0.5 * (w[0][a + i] + w[1][a + i])
                    }
                } else if q < k {
                    for (y, x) in y.iter_mut().zip(&w[q][a..b]) {
                        *y += x
                    }
                }
            }
        }
        o
    };
    let nn = |t: &Rc<Tsumami>, s: &[Naka2], a: usize, b: usize, sr: f64| -> Result<Vec<f64>, f64> {
        let iri: Vec<(usize, usize)> = t.iri.borrow().iter().map(|x| (doko(&v, &x.0).unwrap(), x.1)).collect();
        if iri.is_empty() && t.yo.borrow().is_empty() {
            return Err(t.v.get());
        }
        let ka = if t.yo.borrow().is_empty() { None } else { Some(()) };
        let w = iru(s, &iri, 1, a, b, false);
        Ok((a..b).map(|i| ka.map_or(t.v.get(), |_| t.at(i as f64 / sr)) + w[0][i - a] as f64).collect())
    };
    let susumu = |s: &mut Vec<Naka2>, i: usize, a: usize, b: usize, wa: bool| -> R<()> {
        let f = v[i].clone();
        let sr = f.sr;
        let t = |s: &[Naka2], k: &str| nn(&f.t.iter().find(|x| x.0 == k).unwrap().1, s, a, b, sr);
        let g = |t: &Result<Vec<f64>, f64>, i: usize| match t {
            Ok(v) => v[i],
            Err(x) => *x,
        };
        let iri: Vec<(usize, usize, usize)> = f.iri.borrow().iter().map(|x| (doko(&v, &x.0).unwrap(), x.1, x.2)).collect();
        let zen: Vec<(usize, usize)> = iri.iter().map(|x| (x.0, x.1)).collect();
        let c = s[i].ch;
        let de: Vec<Nagare> = match f.na {
            "Zentai" => {
                let k = t(s, "gain");
                for y in &mut s[i].de[0] {
                    for (i, y) in y[a..b].iter_mut().enumerate() {
                        *y *= g(&k, i) as f32
                    }
                }
                return Ok(());
            }
            "Owari" => vec![iru(s, &zen, c, a, b, c > 2)],
            "Gain" => {
                let mut x = iru(s, &zen, c, a, b, false);
                let k = t(s, "gain");
                for y in &mut x {
                    for (i, y) in y.iter_mut().enumerate() {
                        *y *= g(&k, i) as f32
                    }
                }
                vec![x]
            }
            "ChannelSplitter" => {
                let m = zen.iter().map(|x| s[x.0].ch).max().unwrap_or(1);
                let x = iru(s, &zen, m, a, b, false);
                (0..f.kuchi).map(|k| vec![x.get(k).cloned().unwrap_or(vec![0.0; b - a])]).collect()
            }
            "ChannelMerger" => vec![
                (0..f.kuchi)
                    .map(|k| iru(s, &iri.iter().filter(|x| x.2 == k).map(|x| (x.0, x.1)).collect::<Vec<_>>(), 1, a, b, false).remove(0))
                    .collect(),
            ],
            "WaveShaper" => {
                let mut x = iru(s, &zen, c, a, b, false);
                if let J::Ta(k) = zz(&f, "curve") {
                    let k = k.vec32();
                    let m = k.len();
                    for y in x.iter_mut().flatten() {
                        let p = (m as f32 - 1.0) / 2.0 * (*y + 1.0);
                        *y = if p <= 0.0 {
                            k[0]
                        } else if p >= m as f32 - 1.0 {
                            k[m - 1]
                        } else {
                            let i = p as usize;
                            let q = p - i as f32;
                            (1.0 - q) * k[i] + q * k[i + 1]
                        }
                    }
                }
                vec![x]
            }
            "BiquadFilter" => {
                let mut x = iru(s, &zen, c, a, b, false);
                let ty = zz(&f, "type");
                let ty = if ty.nashi() { "lowpass".to_string() } else { ty.moji() };
                let (h, d, q, db) = (t(s, "frequency"), t(s, "detune"), t(s, "Q"), t(s, "gain"));
                let ugoku = [&h, &d, &q, &db].iter().any(|x| x.is_ok());
                let k = |i: usize| roka(&ty, g(&h, i) * 2f64.powf(g(&d, i) / 1200.0), g(&q, i), g(&db, i), sr);
                let mut e = k(0)?;
                let ks = if ugoku { (0..b - a).map(k).collect::<R<Vec<_>>>()? } else { vec![] };
                for (y, z) in x.iter_mut().zip(&mut s[i].z) {
                    for (i, y) in y.iter_mut().enumerate() {
                        if ugoku {
                            e = ks[i]
                        }
                        let p = *y as f64;
                        let o = e[0] * p + z[0];
                        z[0] = e[1] * p - e[3] * o + z[1];
                        z[1] = e[2] * p - e[4] * o;
                        *y = o as f32
                    }
                }
                vec![x]
            }
            "Delay" => {
                let k = t(s, "delayTime");
                let ue = zz(&f, "max").suu().unwrap_or(1.0) * sr;
                if !wa {
                    s[i].ire = iru(s, &zen, c, a, b, false)
                }
                let x = &s[i].ire;
                vec![
                    (0..c)
                        .map(|q| {
                            let w: &[f32] = x.get(q).or(x.first()).map_or(&[], |x| x);
                            (0..b - a)
                                .map(|i| {
                                    let d = (g(&k, i) * sr).clamp(if wa { 128.0 } else { 0.0 }, ue.max(128.0));
                                    let p = (a + i) as f64 - d;
                                    if p <= -1.0 {
                                        return 0.0;
                                    }
                                    let l = p.floor();
                                    let r = (p - l) as f32;
                                    let at = |j: f64| if j < 0.0 { 0.0 } else { w.get(j as usize).copied().unwrap_or(0.0) };
                                    if r == 0.0 { at(l) } else { (1.0 - r) * at(l) + r * at(l + 1.0) }
                                })
                                .collect()
                        })
                        .collect(),
                ]
            }
            "StereoPanner" => {
                let k = t(s, "pan");
                let m = zen.iter().map(|x| s[x.0].ch).max().unwrap_or(1).min(2);
                let x = iru(s, &zen, m, a, b, false);
                let mut o = vec![vec![0f32; b - a]; 2];
                for i in 0..b - a {
                    let p = g(&k, i).clamp(-1.0, 1.0);
                    if m == 1 {
                        let q = (p + 1.0) / 2.0 * PI / 2.0;
                        o[0][i] = x[0][i] * q.cos() as f32;
                        o[1][i] = x[0][i] * q.sin() as f32
                    } else {
                        let q = if p <= 0.0 { p + 1.0 } else { p } * PI / 2.0;
                        let (l, r) = (q.cos() as f32, q.sin() as f32);
                        let (y, z) = (x[0][i], x[1][i]);
                        if p <= 0.0 {
                            o[0][i] = y + z * l;
                            o[1][i] = z * r
                        } else {
                            o[0][i] = y * l;
                            o[1][i] = z + y * r
                        }
                    }
                }
                vec![o]
            }
            "Convolver" => {
                if wa {
                    return Err("a Convolver cannot be part of a loop".into());
                }
                let J::Obj(o) = zz(&f, "buffer") else { return Ok(()) };
                let Naka::Mado(Mado::Nami(h)) = &o.n else { return Ok(()) };
                if h.sr != sr {
                    return nageru("the sample rate of the Convolver buffer does not match");
                }
                let mut h = h.ch.iter().map(|c| Ok(ta(c)?.vec32())).collect::<R<Nagare>>()?;
                if h.len() > 2 {
                    return Err("a Convolver buffer can have at most 2 channels".into());
                }
                let nz = zz(&f, "normalize");
                if matches!(nz, J::Nai) || nz.shin() {
                    let p = h.iter().flatten().map(|x| (*x as f64).powi(2)).sum::<f64>() / (h.len() * h[0].len()).max(1) as f64;
                    let k = (1.0 / p.sqrt().max(0.000125) * 0.00125 * 44100.0 / sr) as f32;
                    h.iter_mut().flatten().for_each(|x| *x *= k)
                }
                let m = zen.iter().map(|x| s[x.0].ch).max().unwrap_or(1).min(2);
                let x = iru(s, &zen, m, a, b, false);
                vec![
                    (0..c)
                        .map(|q| {
                            let mut o = vec![0f32; b - a];
                            hibikasu(&x[q.min(m - 1)], &h[q.min(h.len() - 1)], &mut o);
                            o
                        })
                        .collect(),
                ]
            }
            "BufferSource" => {
                let J::Obj(o) = zz(&f, "buffer") else { return Ok(()) };
                let Naka::Mado(Mado::Nami(h)) = &o.n else { return Ok(()) };
                let (t0, at, naga, t1) = f.toki.get();
                let (k, d) = (t(s, "playbackRate"), t(s, "detune"));
                let l = zz(&f, "loop").shin();
                let (l0, l1) = (zz(&f, "loopStart").suu()?, zz(&f, "loopEnd").suu()?);
                let nh = h.n as f64;
                let (l0, l1) = if l1 > l0 && l0 >= 0.0 { (l0 * h.sr, (l1 * h.sr).min(nh)) } else { (0.0, nh) };
                let h2 = h.ch.iter().map(|c| Ok(ta(c)?.vec32())).collect::<R<Nagare>>()?;
                let mut o = vec![vec![0f32; b - a]; c];
                let mut p = if a == 0 { f64::NAN } else { s[i].p };
                for i in 0..b - a {
                    let tt = (a + i) as f64 / sr;
                    if tt < t0 - 1e-12 || tt >= t1 {
                        continue;
                    }
                    if p.is_nan() {
                        p = at * h.sr + (tt - t0).max(0.0) * h.sr;
                        if (p - p.round()).abs() < 1e-6 {
                            p = p.round()
                        }
                    }
                    if tt - t0 >= naga || !l && p >= nh {
                        break;
                    }
                    let j = p.floor();
                    let r = (p - j) as f32;
                    for (o, w) in o.iter_mut().zip(&h2) {
                        let e = |j: f64| {
                            let j = if l && j >= l1 { j - (l1 - l0) } else { j };
                            w.get(j as usize).copied().unwrap_or(0.0)
                        };
                        o[i] = if r == 0.0 { e(j) } else { (1.0 - r) * e(j) + r * e(j + 1.0) }
                    }
                    p += g(&k, i) * 2f64.powf(g(&d, i) / 1200.0) * h.sr / sr;
                    if l {
                        while p >= l1 && l1 > l0 {
                            p -= l1 - l0
                        }
                    }
                }
                s[i].p = p;
                vec![o]
            }
            "Oscillator" => {
                let (t0, _, _, t1) = f.toki.get();
                let (k, d) = (t(s, "frequency"), t(s, "detune"));
                let ty = zz(&f, "type");
                let ty = if ty.nashi() { "sine".to_string() } else { ty.moji() };
                let mut p = s[i].p;
                let mut o = vec![0f32; b - a];
                for (i, y) in o.iter_mut().enumerate() {
                    let tt = (a + i) as f64 / sr;
                    if tt < t0 || tt >= t1 {
                        continue;
                    }
                    let h = g(&k, i) * 2f64.powf(g(&d, i) / 1200.0) / sr;
                    *y = if ty == "sine" {
                        (TAU * p).sin()
                    } else {
                        crate::moto::hakei(&ty, p, h.abs(), &[]).ok_or(format!("Oscillator type {ty} is not supported yet"))?
                    } as f32;
                    p = (p + h).rem_euclid(1.0)
                }
                s[i].p = p;
                vec![vec![o]]
            }
            "ConstantSource" => {
                let (t0, _, _, t1) = f.toki.get();
                let k = t(s, "offset");
                vec![vec![
                    (0..b - a)
                        .map(|i| {
                            let tt = (a + i) as f64 / sr;
                            if tt < t0 || tt >= t1 { 0.0 } else { g(&k, i) as f32 }
                        })
                        .collect(),
                ]]
            }
            n => return Err(format!("{n} is not supported yet")),
        };
        for (d, w) in s[i].de.iter_mut().zip(de) {
            for (d, w) in d.iter_mut().zip(w) {
                d[a..b].copy_from_slice(&w)
            }
        }
        Ok(())
    };
    for k in &kumi {
        if k.len() == 1 && !e[k[0]].contains(&k[0]) {
            susumu(&mut s, k[0], 0, n, false)?;
            continue;
        }
        // 輪: 遅らせる部品は前の回までの音だけで先に出し、残りを順番に、最後に入り口をためる
        let (oso, hoka): (Vec<usize>, Vec<usize>) = k.iter().partition(|i| v[**i].na == "Delay");
        if oso.is_empty() {
            return nageru("a loop of nodes needs a Delay");
        }
        let e2: Vec<Vec<usize>> = hoka.iter().map(|i| e[*i].iter().filter_map(|j| hoka.iter().position(|x| x == j)).collect()).collect();
        let jun: Vec<usize> = wa(&e2).into_iter().flatten().map(|i| hoka[i]).collect();
        for i in &oso {
            s[*i].ire = vec![vec![0.0; n]; s[*i].ch]
        }
        let mut a = 0;
        while a < n {
            let b = (a + 128).min(n);
            for i in &oso {
                susumu(&mut s, *i, a, b, true)?
            }
            for i in &jun {
                susumu(&mut s, *i, a, b, true)?
            }
            for i in &oso {
                let z: Vec<(usize, usize)> = v[*i].iri.borrow().iter().map(|x| (doko(&v, &x.0).unwrap(), x.1)).collect();
                let c = s[*i].ch;
                for (d, w) in iru(&s, &z, c, a, b, false).into_iter().enumerate() {
                    s[*i].ire[d][a..b].copy_from_slice(&w)
                }
            }
            a = b
        }
    }
    Ok(s.swap_remove(0).de.swap_remove(0))
}
/// 輪になっている所をひとまとめにして、入り口から順に並べる
fn wa(e: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct S<'a> {
        e: &'a [Vec<usize>],
        ban: Vec<usize>,
        hiku: Vec<usize>,
        tsumi: Vec<usize>,
        noru: Vec<bool>,
        k: usize,
        o: Vec<Vec<usize>>,
    }
    fn go(s: &mut S, i: usize) {
        s.k += 1;
        s.ban[i] = s.k;
        s.hiku[i] = s.k;
        s.tsumi.push(i);
        s.noru[i] = true;
        let e = s.e;
        for &j in &e[i] {
            if s.ban[j] == 0 {
                go(s, j);
                s.hiku[i] = s.hiku[i].min(s.hiku[j])
            } else if s.noru[j] {
                s.hiku[i] = s.hiku[i].min(s.ban[j])
            }
        }
        if s.hiku[i] == s.ban[i] {
            let mut v = vec![];
            loop {
                let j = s.tsumi.pop().unwrap();
                s.noru[j] = false;
                v.push(j);
                if j == i {
                    break;
                }
            }
            s.o.push(v)
        }
    }
    let n = e.len();
    let mut s = S { e, ban: vec![0; n], hiku: vec![0; n], tsumi: vec![], noru: vec![false; n], k: 0, o: vec![] };
    for i in 0..n {
        if s.ban[i] == 0 {
            go(&mut s, i)
        }
    }
    s.o
}
/// フィルターの係数。lowpass と highpass の Q はデシベル
fn roka(ty: &str, hz: f64, q: f64, db: f64, sr: f64) -> R<[f64; 5]> {
    let w = PI * (hz / (sr / 2.0)).clamp(0.0, 1.0);
    let (s, c) = w.sin_cos();
    let a = 10f64.powf(db / 40.0);
    let al = s / (2.0 * q);
    let ad = s / (2.0 * 10f64.powf(q / 20.0));
    let asd = s / 2.0 * 2f64.sqrt();
    let k = 2.0 * a.sqrt() * asd;
    let (b0, b1, b2, a0, a1, a2) = match ty {
        "lowpass" => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + ad, -2.0 * c, 1.0 - ad),
        "highpass" => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + ad, -2.0 * c, 1.0 - ad),
        "bandpass" => (al, 0.0, -al, 1.0 + al, -2.0 * c, 1.0 - al),
        "notch" => (1.0, -2.0 * c, 1.0, 1.0 + al, -2.0 * c, 1.0 - al),
        "allpass" => (1.0 - al, -2.0 * c, 1.0 + al, 1.0 + al, -2.0 * c, 1.0 - al),
        "peaking" => (1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a),
        "lowshelf" => (
            a * (a + 1.0 - (a - 1.0) * c + k),
            2.0 * a * (a - 1.0 - (a + 1.0) * c),
            a * (a + 1.0 - (a - 1.0) * c - k),
            a + 1.0 + (a - 1.0) * c + k,
            -2.0 * (a - 1.0 + (a + 1.0) * c),
            a + 1.0 + (a - 1.0) * c - k,
        ),
        "highshelf" => (
            a * (a + 1.0 + (a - 1.0) * c + k),
            -2.0 * a * (a - 1.0 + (a + 1.0) * c),
            a * (a + 1.0 + (a - 1.0) * c - k),
            a + 1.0 - (a - 1.0) * c + k,
            2.0 * (a - 1.0 - (a + 1.0) * c),
            a + 1.0 - (a - 1.0) * c - k,
        ),
        _ => return nageru(&format!("there is no filter type {ty}")),
    };
    Ok([b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0])
}
/// 譜面が曲全体の出口に加工をつないでいたら、できあがった曲をそこに通す
pub fn toosu(o: Naga) -> R<Naga> {
    let Some((_, ba, g)) = ZENTAI.with_borrow(|z| z.clone()) else { return Ok(o) };
    let J::Obj(w) = &ba.owari else { return Ok(o) };
    let Naka::Mado(Mado::Fushi(f)) = &w.n else { return Ok(o) };
    if f.iri.borrow().len() == 1 && Rc::ptr_eq(&f.iri.borrow()[0].0, &g) && g.t[0].1.v.get() == 1.0 && g.t[0].1.yo.borrow().is_empty() {
        return Ok(o);
    }
    let n = o.len();
    let mut v = keisan(f, n, Some(&o))?;
    let r = v.pop().unwrap();
    Ok(Naga { l: v.pop().unwrap(), r })
}
