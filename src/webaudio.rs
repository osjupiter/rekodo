//! The parts of the browser's audio system (WebAudio), computed ahead of playback. Used for sounds made with OfflineAudioContext and for effects on the whole song
//! Computes the graph of connected nodes from the inputs on. Only loops (such as the feedback of a delay) run in blocks of 128 samples, like the browser
use crate::{
    assets,
    dsp::{SR, Stereo, convolve},
    interp::*,
    js::R,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    f64::consts::{PI, TAU},
    rc::Rc,
};
#[derive(Clone)]
pub enum AudioObj {
    Context(Rc<Context>),
    Node(Rc<Node>),
    Param(Rc<Param>),
    WaveBuf(Rc<WaveBuf>),
}
/// Where the graph is computed. n = how many samples (0 for the whole song)
pub struct Context {
    sr: f64,
    n: usize,
    end: J,
}
/// One node. inputs = (the node it comes from, which output, which input here)
pub struct Node {
    name: &'static str,
    sr: f64,
    t: Vec<(&'static str, Rc<Param>)>,
    z: RefCell<HashMap<String, J>>,
    inputs: RefCell<Vec<(Rc<Node>, usize, usize)>>,
    target: RefCell<Vec<Dest>>,
    outputs: usize,
    when: Cell<(f64, f64, f64, f64)>,
}
#[derive(Clone)]
enum Dest {
    F(Rc<Node>),
    T(Rc<Param>),
}
pub struct Param {
    v: Cell<f64>,
    events: RefCell<Vec<Automation>>,
    inputs: RefCell<Vec<(Rc<Node>, usize)>>,
}
#[derive(Clone)]
enum Automation {
    Store(f64, f64),
    Ramp(f64, f64),
    Expo(f64, f64),
    Target(f64, f64, f64),
    Line(f64, f64, Vec<f32>),
}
/// A finished waveform (AudioBuffer)
pub struct WaveBuf {
    sr: f64,
    ch: Vec<J>,
    n: usize,
}
thread_local! { static MASTER: RefCell<Option<(J, Rc<Context>, Rc<Node>)>> = const { RefCell::new(None) }; pub static NOW: Cell<f64> = const { Cell::new(0.0) }; }
fn js_obj(m: AudioObj) -> J {
    object(Inner::AudioObj(m), [])
}
fn as_typed(x: &J) -> R<Rc<TypedArray>> {
    if let J::TypedArray(t) = x { Ok(t.clone()) } else { Err("expected a Float32Array".into()) }
}
fn new_node(name: &'static str, sr: f64, outs: usize, t: &[(&'static str, f64)]) -> Rc<Node> {
    Rc::new(Node {
        name,
        sr,
        t: t.iter()
            .map(|(n, v)| (*n, Rc::new(Param { v: Cell::new(*v), events: RefCell::default(), inputs: RefCell::default() })))
            .collect(),
        z: RefCell::default(),
        inputs: RefCell::default(),
        target: RefCell::default(),
        outputs: outs,
        when: Cell::new((f64::INFINITY, 0.0, f64::INFINITY, f64::INFINITY)),
    })
}
fn audio_buffer(sr: f64, ch: Vec<Vec<f32>>) -> J {
    let n = ch.first().map_or(0, |c| c.len());
    js_obj(AudioObj::WaveBuf(Rc::new(WaveBuf { sr, n, ch: ch.iter().map(|c| TypedArray::f32s(c)).collect() })))
}
/// The output of the whole song: getSuperdoughAudioController().output.destinationGain and getAudioContext()
fn master() -> (J, Rc<Context>, Rc<Node>) {
    MASTER.with_borrow_mut(|z| {
        z.get_or_insert_with(|| {
            let sr = SR as f64;
            let g = new_node("Master", sr, 1, &[("gain", 1.0)]);
            let o = new_node("Destination", sr, 2, &[]);
            connect(&g, &o, 0, 0);
            let base_url = Rc::new(Context { sr, n: 0, end: js_obj(AudioObj::Node(o)) });
            g.z.borrow_mut().insert("context".into(), js_obj(AudioObj::Context(base_url.clone())));
            (obj([("output", obj([("destinationGain", js_obj(AudioObj::Node(g.clone())))]))]), base_url, g)
        })
        .clone()
    })
}
pub fn controller() -> J {
    master().0
}
/// Did the score touch the output of the whole song?
pub fn has_master() -> bool {
    MASTER.with_borrow(|x| x.is_some())
}
pub fn reset() {
    MASTER.set(None);
    NOW.set(0.0)
}
fn connect(a: &Rc<Node>, b: &Rc<Node>, o: usize, i: usize) {
    if !b.inputs.borrow().iter().any(|x| Rc::ptr_eq(&x.0, a) && x.1 == o && x.2 == i) {
        b.inputs.borrow_mut().push((a.clone(), o, i));
        a.target.borrow_mut().push(Dest::F(b.clone()))
    }
}
pub fn construct(n: &str, a: &[J]) -> R<J> {
    if n == "AudioContext" {
        return Ok(js_obj(AudioObj::Context(master().1)));
    }
    let g = |i: usize, k: &str, d: f64| -> R<f64> {
        if let Some(x @ J::Obj(_)) = a.first() {
            let v = get_prop(x, k)?;
            return if v.absent() { Ok(d) } else { v.num() };
        }
        num_arg(a, i, d)
    };
    let (ch, k, sr) = (g(0, "numberOfChannels", 1.0)?, g(1, "length", 0.0)?, g(2, "sampleRate", SR as f64)?);
    if !((1.0..2e8).contains(&k) && (1.0..=32.0).contains(&ch) && (3000.0..=768000.0).contains(&sr)) {
        return throw("OfflineAudioContext(channels, length, sampleRate) got invalid numbers");
    }
    let end = js_obj(AudioObj::Node(new_node("Destination", sr, ch as usize, &[])));
    Ok(js_obj(AudioObj::Context(Rc::new(Context { sr, n: k as usize, end: end }))))
}
impl AudioObj {
    pub fn kind(&self) -> &'static str {
        match self {
            AudioObj::Context(_) => "OfflineAudioContext",
            AudioObj::Node(_) => "AudioNode",
            AudioObj::Param(_) => "AudioParam",
            AudioObj::WaveBuf(_) => "AudioBuffer",
        }
    }
    pub fn get(&self, n: &str) -> R<J> {
        Ok(match self {
            AudioObj::Context(b) => match n {
                "sampleRate" => J::Num(b.sr),
                "length" => J::Num(b.n as f64),
                "destination" => b.end.clone(),
                "currentTime" => J::Num(if b.n == 0 { NOW.get() } else { 0.0 }),
                "state" => J::str("running"),
                _ => J::Undef,
            },
            AudioObj::Node(f) => {
                if let Some((_, t)) = f.t.iter().find(|x| x.0 == n) {
                    return Ok(js_obj(AudioObj::Param(t.clone())));
                }
                f.z.borrow().get(n).cloned().unwrap_or(J::Undef)
            }
            AudioObj::Param(t) => {
                if n == "value" {
                    J::Num(t.v.get())
                } else {
                    J::Undef
                }
            }
            AudioObj::WaveBuf(b) => match n {
                "length" => J::Num(b.n as f64),
                "sampleRate" => J::Num(b.sr),
                "duration" => J::Num(b.n as f64 / b.sr),
                "numberOfChannels" => J::Num(b.ch.len() as f64),
                _ => J::Undef,
            },
        })
    }
    /// Changes a parameter or type. Stops on unknown names
    pub fn set(&self, n: &str, v: &J) -> R<()> {
        match self {
            AudioObj::Param(t) if n == "value" => t.v.set(v.num()?),
            AudioObj::Node(f) => {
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
                    return Err(format!("setting .{n} on {} is not supported yet", f.name));
                }
                if n == "oversample" && v.text() != "none" {
                    return Err("WaveShaper oversample is not supported yet".into());
                }
                f.z.borrow_mut().insert(n.into(), v.clone());
            }
            AudioObj::Context(_) if n == "oncomplete" => {}
            _ => return Err(format!("setting .{n} is not supported yet")),
        }
        Ok(())
    }
    pub fn call(&self, x: &J, n: &str, a: &[J]) -> R<Option<J>> {
        let k = |i: usize, d: f64| num_arg(a, i, d);
        let change = |v: &J| -> R<AudioObj> {
            if let J::Obj(o) = v
                && let Inner::AudioObj(m) = &o.n
            {
                Ok(m.clone())
            } else {
                throw("expected an audio node")
            }
        };
        Ok(Some(match self {
            AudioObj::Context(b) => {
                let f = |name, outs, t: &[(&'static str, f64)]| js_obj(AudioObj::Node(new_node(name, b.sr, outs, t)));
                match n {
                    "createGain" => f("Gain", 1, &[("gain", 1.0)]),
                    "createBiquadFilter" => f("BiquadFilter", 1, &[("frequency", 350.0), ("detune", 0.0), ("Q", 1.0), ("gain", 0.0)]),
                    "createDelay" => {
                        let d = k(0, 1.0)?;
                        let j = f("Delay", 1, &[("delayTime", 0.0)]);
                        if let J::Obj(o) = &j
                            && let Inner::AudioObj(AudioObj::Node(f)) = &o.n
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
                    "createBuffer" => {
                        audio_buffer(k(2, b.sr)?, vec![vec![0.0; k(1, 0.0)?.max(0.0) as usize]; k(0, 1.0)?.max(1.0) as usize])
                    }
                    "decodeAudioData" => {
                        let J::Obj(o) = arg(a, 0) else { return throw("decodeAudioData needs an ArrayBuffer") };
                        let Inner::Buf(z) = &o.n else { return throw("decodeAudioData needs an ArrayBuffer") };
                        let r = match assets::decode(z.b(), b.sr as usize) {
                            Ok(c) => audio_buffer(b.sr, c),
                            Err(e) => return throw(&e),
                        };
                        if !arg(a, 1).absent() {
                            call(&a[1], std::slice::from_ref(&r))?;
                        }
                        r
                    }
                    "startRendering" => {
                        if b.n == 0 {
                            return Ok(None);
                        }
                        let J::Obj(o) = &b.end else { return Ok(None) };
                        let Inner::AudioObj(AudioObj::Node(f)) = &o.n else { return Ok(None) };
                        audio_buffer(b.sr, render(f, b.n, None)?)
                    }
                    "resume" | "suspend" | "close" => J::Undef,
                    _ => return Ok(None),
                }
            }
            AudioObj::Node(f) => match n {
                "connect" => match change(&arg(a, 0))? {
                    AudioObj::Node(g) => {
                        let (o, i) = (k(1, 0.0)? as usize, k(2, 0.0)? as usize);
                        if f.name == "ChannelSplitter" && o >= f.outputs
                            || f.name != "ChannelSplitter" && o > 0
                            || g.name == "ChannelMerger" && i >= g.outputs
                        {
                            return throw("connect: no input or output with that number");
                        }
                        connect(f, &g, o, i);
                        a[0].clone()
                    }
                    AudioObj::Param(t) => {
                        t.inputs.borrow_mut().push((f.clone(), k(1, 0.0)? as usize));
                        f.target.borrow_mut().push(Dest::T(t));
                        J::Undef
                    }
                    _ => return throw("connect: invalid destination"),
                },
                "disconnect" => {
                    let only = if arg(a, 0).absent() { None } else { Some(change(&a[0])?) };
                    f.target.borrow_mut().retain(|s| {
                        let matching = match (&only, s) {
                            (None, _) => true,
                            (Some(AudioObj::Node(g)), Dest::F(h)) => Rc::ptr_eq(g, h),
                            (Some(AudioObj::Param(g)), Dest::T(h)) => Rc::ptr_eq(g, h),
                            _ => false,
                        };
                        if matching {
                            match s {
                                Dest::F(g) => g.inputs.borrow_mut().retain(|x| !Rc::ptr_eq(&x.0, f)),
                                Dest::T(g) => g.inputs.borrow_mut().retain(|x| !Rc::ptr_eq(&x.0, f)),
                            }
                        }
                        !matching
                    });
                    J::Undef
                }
                "start" if matches!(f.name, "BufferSource" | "Oscillator" | "ConstantSource") => {
                    let t = f.when.get();
                    f.when.set((k(0, 0.0)?.max(0.0), k(1, 0.0)?, k(2, f64::INFINITY)?, t.3));
                    J::Undef
                }
                "stop" if matches!(f.name, "BufferSource" | "Oscillator" | "ConstantSource") => {
                    let t = f.when.get();
                    f.when.set((t.0, t.1, t.2, k(0, 0.0)?));
                    J::Undef
                }
                "addEventListener" => J::Undef,
                _ => return Ok(None),
            },
            AudioObj::Param(t) => {
                let y = match n {
                    "setValueAtTime" => Automation::Store(k(1, 0.0)?, k(0, 0.0)?),
                    "linearRampToValueAtTime" => Automation::Ramp(k(1, 0.0)?, k(0, 0.0)?),
                    "exponentialRampToValueAtTime" => Automation::Expo(k(1, 0.0)?, k(0, 0.0)?),
                    "setTargetAtTime" => Automation::Target(k(1, 0.0)?, k(0, 0.0)?, k(2, 0.0)?),
                    "setValueCurveAtTime" => Automation::Line(
                        k(1, 0.0)?,
                        k(2, 0.0)?,
                        iterate(&arg(a, 0))?.iter().map(|x| x.num().map(|x| x as f32)).collect::<R<_>>()?,
                    ),
                    "cancelScheduledValues" | "cancelAndHoldAtTime" => {
                        let i = k(0, 0.0)?;
                        t.events.borrow_mut().retain(|y| y.when() < i);
                        return Ok(Some(x.clone()));
                    }
                    _ => return Ok(None),
                };
                let mut v = t.events.borrow_mut();
                let i = v.iter().position(|z| z.when() > y.when()).unwrap_or(v.len());
                v.insert(i, y);
                x.clone()
            }
            AudioObj::WaveBuf(b) => match n {
                "getChannelData" => match b.ch.get(k(0, 0.0)? as usize) {
                    Some(c) => c.clone(),
                    None => return throw("getChannelData: no such channel"),
                },
                "copyToChannel" | "copyFromChannel" => {
                    let (s, c, z) =
                        (as_typed(&arg(a, 0))?, as_typed(b.ch.get(k(1, 0.0)? as usize).unwrap_or(&J::Undef))?, k(2, 0.0)? as usize);
                    if n == "copyToChannel" {
                        for i in 0..s.n {
                            c.set(i + z, s.get(i))
                        }
                    } else {
                        for i in 0..s.n.min(c.n.saturating_sub(z)) {
                            s.set(i, c.get(i + z))
                        }
                    }
                    J::Undef
                }
                _ => return Ok(None),
            },
        }))
    }
    pub fn hash_into(&self) -> Option<Vec<u64>> {
        if let AudioObj::WaveBuf(b) = self {
            let mut v = vec![b.sr.to_bits(), b.n as u64];
            for c in &b.ch {
                v.push(assets::hash_key(0xcbf29ce484222325, as_typed(c).ok()?.b()))
            }
            Some(v)
        } else {
            None
        }
    }
    pub fn serialize(&self, o: &mut Vec<u8>) -> Option<()> {
        let AudioObj::WaveBuf(b) = self else { return None };
        for x in [b.sr as u64, b.n as u64, b.ch.len() as u64] {
            o.extend(x.to_le_bytes())
        }
        for c in &b.ch {
            o.extend(as_typed(c).ok()?.b())
        }
        Some(())
    }
}
pub fn deserialize(b: &[u8], i: &mut usize) -> Option<J> {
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
    Some(audio_buffer(sr as f64, v))
}
impl Automation {
    fn when(&self) -> f64 {
        match self {
            Automation::Store(t, _)
            | Automation::Ramp(t, _)
            | Automation::Expo(t, _)
            | Automation::Target(t, ..)
            | Automation::Line(t, ..) => *t,
        }
    }
}
impl Param {
    /// The value at time t, following the schedule
    fn at(&self, t: f64) -> f64 {
        let events = self.events.borrow();
        let (mut v, mut t0) = (self.v.get(), 0.0);
        let mut approach: Option<(f64, f64, f64)> = None;
        let f = |c: Option<(f64, f64, f64)>, v: f64, t: f64| match c {
            Some((s, m, k)) if k > 0.0 => m + (v - m) * (-(t - s) / k).exp(),
            Some((_, m, _)) => m,
            None => v,
        };
        for y in events.iter() {
            if y.when() > t {
                let a = f(approach, v, t0);
                return match y {
                    Automation::Ramp(t1, w) => a + (w - a) * (t - t0) / (t1 - t0),
                    Automation::Expo(t1, w) if a * w > 0.0 => a * (w / a).powf((t - t0) / (t1 - t0)),
                    _ => f(approach, v, t),
                };
            }
            v = f(approach, v, y.when());
            approach = None;
            t0 = y.when();
            match y {
                Automation::Store(_, w) | Automation::Ramp(_, w) | Automation::Expo(_, w) => v = *w,
                Automation::Target(s, m, k) => approach = Some((*s, *m, *k)),
                Automation::Line(s, d, c) => {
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
        f(approach, v, t)
    }
}
// ---------- computing the graph ----------
type Flow = Vec<Vec<f32>>; // one waveform per channel
/// A node being computed: waveforms per output, incoming waveforms (delays only), z = filter memory, p = oscillator phase
struct Running {
    f: Rc<Node>,
    ch: usize,
    de: Vec<Flow>,
    incoming: Flow,
    z: Vec<[f64; 2]>,
    p: f64,
}
fn find_index(v: &[Rc<Node>], f: &Rc<Node>) -> Option<usize> {
    v.iter().position(|x| Rc::ptr_eq(x, f))
}
/// All nodes that lead to this one, and for each of them the numbers of the nodes it hears
fn graph(end: &Rc<Node>) -> (Vec<Rc<Node>>, Vec<Vec<usize>>) {
    let mut v: Vec<Rc<Node>> = vec![end.clone()];
    let parents = |f: &Node| -> Vec<Rc<Node>> {
        f.inputs
            .borrow()
            .iter()
            .map(|x| x.0.clone())
            .chain(f.t.iter().flat_map(|t| t.1.inputs.borrow().iter().map(|x| x.0.clone()).collect::<Vec<_>>()))
            .collect()
    };
    let mut i = 0;
    while i < v.len() {
        for f in parents(&v[i].clone()) {
            if find_index(&v, &f).is_none() {
                v.push(f)
            }
        }
        i += 1
    }
    let e = v.iter().map(|f| parents(f).iter().map(|x| find_index(&v, x).unwrap()).collect()).collect();
    (v, e)
}
fn render(end: &Rc<Node>, n: usize, origin: Option<&Stereo>) -> R<Flow> {
    let (v, e) = graph(end);
    let tuple_fn = loop_order(&e);
    let mut s: Vec<Running> = v.iter().map(|f| Running { f: f.clone(), ch: 1, de: vec![], incoming: vec![], z: vec![], p: 0.0 }).collect();
    // settle the number of channels. There can be loops, so repeat until nothing changes
    let prop = |f: &Node, k: &str| f.z.borrow().get(k).cloned().unwrap_or(J::Undef);
    let bufch = |f: &Node| match prop(f, "buffer") {
        J::Obj(o) => match &o.n {
            Inner::AudioObj(AudioObj::WaveBuf(b)) => b.ch.len(),
            _ => 1,
        },
        _ => 1,
    };
    for _ in 0..v.len() + 1 {
        for i in 0..v.len() {
            let m = v[i].inputs.borrow().iter().map(|x| s[find_index(&v, &x.0).unwrap()].ch).max().unwrap_or(1);
            s[i].ch = match v[i].name {
                "Master" | "StereoPanner" => 2,
                "BufferSource" => bufch(&v[i]),
                "Convolver" => m.min(2).max(bufch(&v[i]).min(2)),
                "ChannelMerger" | "Destination" => v[i].outputs,
                "ChannelSplitter" | "Oscillator" | "ConstantSource" => 1,
                _ => m,
            }
        }
    }
    for x in &mut s {
        x.de = vec![vec![vec![0.0; n]; x.ch]; if x.f.name == "ChannelSplitter" { x.f.outputs } else { 1 }];
        x.z = vec![[0.0; 2]; x.ch];
        if x.f.name == "Master"
            && let Some(m) = origin
        {
            x.de[0] = vec![m.l.clone(), m.r.clone()]
        }
    }
    // sum the waveforms that arrive at input k of node i. c = number of channels wanted
    let gather = |s: &[Running], inputs: &[(usize, usize)], c: usize, a: usize, b: usize, separate: bool| -> Flow {
        let mut o = vec![vec![0f32; b - a]; c];
        for (j, d) in inputs {
            let w = &s[*j].de[(*d).min(s[*j].de.len() - 1)];
            let k = w.len();
            for (q, y) in o.iter_mut().enumerate() {
                if separate {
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
    let nn = |t: &Rc<Param>, s: &[Running], a: usize, b: usize, sr: f64| -> Result<Vec<f64>, f64> {
        let inputs: Vec<(usize, usize)> = t.inputs.borrow().iter().map(|x| (find_index(&v, &x.0).unwrap(), x.1)).collect();
        if inputs.is_empty() && t.events.borrow().is_empty() {
            return Err(t.v.get());
        }
        let automated = if t.events.borrow().is_empty() { None } else { Some(()) };
        let w = gather(s, &inputs, 1, a, b, false);
        Ok((a..b).map(|i| automated.map_or(t.v.get(), |_| t.at(i as f64 / sr)) + w[0][i - a] as f64).collect())
    };
    let step = |s: &mut Vec<Running>, i: usize, a: usize, b: usize, in_loop: bool| -> R<()> {
        let f = v[i].clone();
        let sr = f.sr;
        let t = |s: &[Running], k: &str| nn(&f.t.iter().find(|x| x.0 == k).unwrap().1, s, a, b, sr);
        let g = |t: &Result<Vec<f64>, f64>, i: usize| match t {
            Ok(v) => v[i],
            Err(x) => *x,
        };
        let inputs: Vec<(usize, usize, usize)> = f.inputs.borrow().iter().map(|x| (find_index(&v, &x.0).unwrap(), x.1, x.2)).collect();
        let total: Vec<(usize, usize)> = inputs.iter().map(|x| (x.0, x.1)).collect();
        let c = s[i].ch;
        let de: Vec<Flow> = match f.name {
            "Master" => {
                let k = t(s, "gain");
                for y in &mut s[i].de[0] {
                    for (i, y) in y[a..b].iter_mut().enumerate() {
                        *y *= g(&k, i) as f32
                    }
                }
                return Ok(());
            }
            "Destination" => vec![gather(s, &total, c, a, b, c > 2)],
            "Gain" => {
                let mut x = gather(s, &total, c, a, b, false);
                let k = t(s, "gain");
                for y in &mut x {
                    for (i, y) in y.iter_mut().enumerate() {
                        *y *= g(&k, i) as f32
                    }
                }
                vec![x]
            }
            "ChannelSplitter" => {
                let m = total.iter().map(|x| s[x.0].ch).max().unwrap_or(1);
                let x = gather(s, &total, m, a, b, false);
                (0..f.outputs).map(|k| vec![x.get(k).cloned().unwrap_or(vec![0.0; b - a])]).collect()
            }
            "ChannelMerger" => vec![
                (0..f.outputs)
                    .map(|k| {
                        gather(s, &inputs.iter().filter(|x| x.2 == k).map(|x| (x.0, x.1)).collect::<Vec<_>>(), 1, a, b, false).remove(0)
                    })
                    .collect(),
            ],
            "WaveShaper" => {
                let mut x = gather(s, &total, c, a, b, false);
                if let J::TypedArray(k) = prop(&f, "curve") {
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
                let mut x = gather(s, &total, c, a, b, false);
                let ty = prop(&f, "type");
                let ty = if ty.absent() { "lowpass".to_string() } else { ty.text() };
                let (h, d, q, db) = (t(s, "frequency"), t(s, "detune"), t(s, "Q"), t(s, "gain"));
                let process = [&h, &d, &q, &db].iter().any(|x| x.is_ok());
                let k = |i: usize| biquad_coeffs(&ty, g(&h, i) * 2f64.powf(g(&d, i) / 1200.0), g(&q, i), g(&db, i), sr);
                let mut e = k(0)?;
                let ks = if process { (0..b - a).map(k).collect::<R<Vec<_>>>()? } else { vec![] };
                for (y, z) in x.iter_mut().zip(&mut s[i].z) {
                    for (i, y) in y.iter_mut().enumerate() {
                        if process {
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
                let upper = prop(&f, "max").num().unwrap_or(1.0) * sr;
                if !in_loop {
                    s[i].incoming = gather(s, &total, c, a, b, false)
                }
                let x = &s[i].incoming;
                vec![
                    (0..c)
                        .map(|q| {
                            let w: &[f32] = x.get(q).or(x.first()).map_or(&[], |x| x);
                            (0..b - a)
                                .map(|i| {
                                    let d = (g(&k, i) * sr).clamp(if in_loop { 128.0 } else { 0.0 }, upper.max(128.0));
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
                let m = total.iter().map(|x| s[x.0].ch).max().unwrap_or(1).min(2);
                let x = gather(s, &total, m, a, b, false);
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
                if in_loop {
                    return Err("a Convolver cannot be part of a loop".into());
                }
                let J::Obj(o) = prop(&f, "buffer") else { return Ok(()) };
                let Inner::AudioObj(AudioObj::WaveBuf(h)) = &o.n else { return Ok(()) };
                if h.sr != sr {
                    return throw("the sample rate of the Convolver buffer does not match");
                }
                let mut h = h.ch.iter().map(|c| Ok(as_typed(c)?.vec32())).collect::<R<Flow>>()?;
                if h.len() > 2 {
                    return Err("a Convolver buffer can have at most 2 channels".into());
                }
                let nz = prop(&f, "normalize");
                if matches!(nz, J::Undef) || nz.truthy() {
                    let p = h.iter().flatten().map(|x| (*x as f64).powi(2)).sum::<f64>() / (h.len() * h[0].len()).max(1) as f64;
                    let k = (1.0 / p.sqrt().max(0.000125) * 0.00125 * 44100.0 / sr) as f32;
                    h.iter_mut().flatten().for_each(|x| *x *= k)
                }
                let m = total.iter().map(|x| s[x.0].ch).max().unwrap_or(1).min(2);
                let x = gather(s, &total, m, a, b, false);
                vec![
                    (0..c)
                        .map(|q| {
                            let mut o = vec![0f32; b - a];
                            convolve(&x[q.min(m - 1)], &h[q.min(h.len() - 1)], &mut o);
                            o
                        })
                        .collect(),
                ]
            }
            "BufferSource" => {
                let J::Obj(o) = prop(&f, "buffer") else { return Ok(()) };
                let Inner::AudioObj(AudioObj::WaveBuf(h)) = &o.n else { return Ok(()) };
                let (t0, at, offs_len, t1) = f.when.get();
                let (k, d) = (t(s, "playbackRate"), t(s, "detune"));
                let l = prop(&f, "loop").truthy();
                let (l0, l1) = (prop(&f, "loopStart").num()?, prop(&f, "loopEnd").num()?);
                let nh = h.n as f64;
                let (l0, l1) = if l1 > l0 && l0 >= 0.0 { (l0 * h.sr, (l1 * h.sr).min(nh)) } else { (0.0, nh) };
                let h2 = h.ch.iter().map(|c| Ok(as_typed(c)?.vec32())).collect::<R<Flow>>()?;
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
                    if tt - t0 >= offs_len || !l && p >= nh {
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
                let (t0, _, _, t1) = f.when.get();
                let (k, d) = (t(s, "frequency"), t(s, "detune"));
                let ty = prop(&f, "type");
                let ty = if ty.absent() { "sine".to_string() } else { ty.text() };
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
                        crate::source::waveform(&ty, p, h.abs(), &[]).ok_or(format!("Oscillator type {ty} is not supported yet"))?
                    } as f32;
                    p = (p + h).rem_euclid(1.0)
                }
                s[i].p = p;
                vec![vec![o]]
            }
            "ConstantSource" => {
                let (t0, _, _, t1) = f.when.get();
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
    for k in &tuple_fn {
        if k.len() == 1 && !e[k[0]].contains(&k[0]) {
            step(&mut s, k[0], 0, n, false)?;
            continue;
        }
        // a loop: delays first give out what they heard up to the last block, then the rest in order, and at the end the inputs are stored
        let (slow_nodes, opt_num): (Vec<usize>, Vec<usize>) = k.iter().partition(|i| v[**i].name == "Delay");
        if slow_nodes.is_empty() {
            return throw("a loop of nodes needs a Delay");
        }
        let e2: Vec<Vec<usize>> =
            opt_num.iter().map(|i| e[*i].iter().filter_map(|j| opt_num.iter().position(|x| x == j)).collect()).collect();
        let list_of: Vec<usize> = loop_order(&e2).into_iter().flatten().map(|i| opt_num[i]).collect();
        for i in &slow_nodes {
            s[*i].incoming = vec![vec![0.0; n]; s[*i].ch]
        }
        let mut a = 0;
        while a < n {
            let b = (a + 128).min(n);
            for i in &slow_nodes {
                step(&mut s, *i, a, b, true)?
            }
            for i in &list_of {
                step(&mut s, *i, a, b, true)?
            }
            for i in &slow_nodes {
                let z: Vec<(usize, usize)> = v[*i].inputs.borrow().iter().map(|x| (find_index(&v, &x.0).unwrap(), x.1)).collect();
                let c = s[*i].ch;
                for (d, w) in gather(&s, &z, c, a, b, false).into_iter().enumerate() {
                    s[*i].incoming[d][a..b].copy_from_slice(&w)
                }
            }
            a = b
        }
    }
    Ok(s.swap_remove(0).de.swap_remove(0))
}
/// Orders the nodes from the inputs on, with each loop as one group
fn loop_order(e: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct S<'a> {
        e: &'a [Vec<usize>],
        order: Vec<usize>,
        minus: Vec<usize>,
        stack_mode: Vec<usize>,
        passing: Vec<bool>,
        k: usize,
        o: Vec<Vec<usize>>,
    }
    fn go(s: &mut S, i: usize) {
        s.k += 1;
        s.order[i] = s.k;
        s.minus[i] = s.k;
        s.stack_mode.push(i);
        s.passing[i] = true;
        let e = s.e;
        for &j in &e[i] {
            if s.order[j] == 0 {
                go(s, j);
                s.minus[i] = s.minus[i].min(s.minus[j])
            } else if s.passing[j] {
                s.minus[i] = s.minus[i].min(s.order[j])
            }
        }
        if s.minus[i] == s.order[i] {
            let mut v = vec![];
            loop {
                let j = s.stack_mode.pop().unwrap();
                s.passing[j] = false;
                v.push(j);
                if j == i {
                    break;
                }
            }
            s.o.push(v)
        }
    }
    let n = e.len();
    let mut s = S { e, order: vec![0; n], minus: vec![0; n], stack_mode: vec![], passing: vec![false; n], k: 0, o: vec![] };
    for i in 0..n {
        if s.order[i] == 0 {
            go(&mut s, i)
        }
    }
    s.o
}
/// Filter coefficients. Q is in decibels for lowpass and highpass
fn biquad_coeffs(ty: &str, hz: f64, q: f64, db: f64, sr: f64) -> R<[f64; 5]> {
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
        _ => return throw(&format!("there is no filter type {ty}")),
    };
    Ok([b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0])
}
/// The effects that the score put on the output of the whole song. Holds the last node, or nothing if there are none
pub struct Master(Option<Rc<Node>>);
impl Master {
    pub fn get() -> Master {
        let Some((_, base_url, g)) = MASTER.with_borrow(|z| z.clone()) else { return Master(None) };
        let J::Obj(w) = &base_url.end else { return Master(None) };
        let Inner::AudioObj(AudioObj::Node(f)) = &w.n else { return Master(None) };
        let is_plain = f.inputs.borrow().len() == 1
            && Rc::ptr_eq(&f.inputs.borrow()[0].0, &g)
            && g.t[0].1.v.get() == 1.0
            && g.t[0].1.events.borrow().is_empty();
        Master((!is_plain).then(|| f.clone()))
    }
    pub fn none() -> Master {
        Master(None)
    }
    pub fn is_on(&self) -> bool {
        self.0.is_some()
    }
    /// Runs the finished song through them
    pub fn run(&self, o: Stereo) -> R<Stereo> {
        let Some(f) = &self.0 else { return Ok(o) };
        let mut v = render(f, o.len(), Some(&o))?;
        let r = v.pop().unwrap();
        Ok(Stereo { l: v.pop().unwrap(), r })
    }
    /// How many seconds the reverbs and delays can add after the song. The second value is true if a delay feeds back into itself, which takes longer
    pub fn ringing(&self) -> (f64, bool) {
        let Some(f) = &self.0 else { return (0.0, false) };
        let (v, e) = graph(f);
        let seconds = |f: &Rc<Node>| match f.name {
            "Convolver" => match f.z.borrow().get("buffer") {
                Some(J::Obj(o)) => match &o.n {
                    Inner::AudioObj(AudioObj::WaveBuf(b)) => b.n as f64 / b.sr,
                    _ => 0.0,
                },
                _ => 0.0,
            },
            "Delay" => f.z.borrow().get("max").and_then(|x| x.num().ok()).unwrap_or(1.0),
            _ => 0.0,
        };
        (v.iter().map(seconds).sum(), loop_order(&e).iter().any(|k| k.len() > 1 || e[k[0]].contains(&k[0])))
    }
}
