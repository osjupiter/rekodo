// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdough.mjs>
// Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdoughoutput.mjs>
//! Plays a list of notes (one per line) as it is
use crate::{
    dsp::*,
    modulate::{BLOCK_PHASE, CLOCK, reliance, reset_reliance},
    par_map,
    params::{ParamVal, Params, from_line, n, s, to_line as hash_key},
    voice::*,
};
use std::io::{Read, Write};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};
/// Start bar, length, controls
pub type Event = (f64, f64, Params);
fn out_key(v: &Params) -> String {
    s(v, "orbit").unwrap_or("1".into())
}
fn is_on(v: &Params, k: &str) -> bool {
    n(v, k).is_some_and(|x| x > 0.0)
}
fn has_echo(v: &Params) -> bool {
    is_on(v, "delay") && n(v, "delaytime").is_none_or(|x| x > 0.0) && n(v, "delayfeedback").is_none_or(|x| x > 0.0)
}
/// Numbers of the buses this note reads from (s("bus:n") and bmod)
fn bus_list(v: &Params) -> Vec<String> {
    let mut o = vec![];
    if s(v, "s").is_some_and(|s| s == "bus") {
        o.push(s(v, "n").unwrap_or("0".into()))
    }
    let mut scan = |x: Option<&ParamVal>| {
        if let Some(ParamVal::Obj(l)) = x {
            for (_, x) in l {
                o.push(x.get("bus").map_or("0".into(), |b| b.str()))
            }
        }
    };
    scan(v.get("bmod"));
    if let Some(ParamVal::List(f)) = v.get("FX") {
        for f in f {
            scan(f.get("bmod"))
        }
    }
    o
}
const REVERB_KEYS: [(&str, f64); 6] =
    [("roomsize", 2.0), ("roomfade", 0.1), ("roomlp", 15000.0), ("roomdim", 1000.0), ("irspeed", 1.0), ("irbegin", 0.0)];
/// How delay, reverb, djf and duck of one orbit change over time. Times are in seconds
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Flow {
    echoes: Vec<(f64, f64, f64)>,
    reverbs: Vec<(f64, Params)>,
    djf: Vec<(f64, f64)>,
    duck: Ducks,
    ch: Option<Vec<i64>>,
}
impl Flow {
    /// Walks through all notes from the start and decides the settings per orbit. A setting lasts until a note changes it
    fn scan(h: &[Event], cps: f64) -> BTreeMap<String, Flow> {
        let mut o: BTreeMap<String, Flow> = BTreeMap::new();
        for (t, _, v) in h {
            let t = t / cps;
            let q = o.entry(out_key(v)).or_insert_with(|| Flow {
                ch: v.get("channels").map(|x| {
                    if let ParamVal::List(l) = x {
                        l.iter().map(|x| x.num().unwrap_or(1.0) as i64 - 1).collect()
                    } else {
                        vec![x.num().unwrap_or(1.0) as i64 - 1]
                    }
                }),
                ..Default::default()
            });
            if has_echo(v) {
                let (d, f) = (
                    n(v, "delaytime").unwrap_or(n(v, "delaysync").unwrap_or(0.1875) / cps).min(1.0),
                    n(v, "delayfeedback").unwrap_or(0.5).clamp(0.0, 0.98),
                );
                if q.echoes.last().is_none_or(|x| (x.1, x.2) != (d, f)) {
                    q.echoes.push((t, d, f))
                }
            }
            if is_on(v, "room") {
                let now = q.reverbs.last().map(|x| &x.1);
                if now.is_none_or(|m| {
                    REVERB_KEYS.iter().any(|(k, _)| n(v, k).is_some_and(|x| n(m, k) != Some(x))) || v.get("ir") != m.get("ir")
                }) {
                    let mut m = Params::new();
                    for (k, d) in REVERB_KEYS {
                        m.insert(k.into(), ParamVal::Num(n(v, k).unwrap_or(d)));
                    }
                    if let Some(x) = v.get("ir") {
                        m.insert("ir".into(), x.clone());
                    }
                    q.reverbs.push((t, m))
                }
            }
            if let Some(d) = n(v, "djf")
                && q.djf.last().is_none_or(|x| x.1 != d)
            {
                q.djf.push((t, d))
            }
        }
        for (k, e) in duck_plan(h, cps) {
            if let Some(q) = o.get_mut(&k) {
                q.duck = e
            }
        }
        o
    }
    /// If nothing changes along the way, the settings can be written into the notes, and the orbit shares one incremental mix with the others
    fn is_uniform(&self) -> bool {
        self.echoes.len() < 2 && self.reverbs.len() < 2 && self.djf.is_empty() && self.duck.is_empty() && self.ch.is_none()
    }
    /// The end of an orbit: djf, duck, output channels
    fn finish(&self, q: &mut Stereo) {
        if !self.djf.is_empty() {
            q.resize(q.len() + SR / 2); // the filter rings on for a moment
            for c in [&mut q.l, &mut q.r] {
                let (mut a, mut b, mut j) = (0f64, 0f64, 0);
                for k in (0..c.len()).step_by(128) {
                    while j + 1 < self.djf.len() && self.djf[j + 1].0 * SR as f64 <= k as f64 {
                        j += 1
                    }
                    let v = self.djf[j].1.clamp(0.0, 1.0);
                    let (hi, w) = if v > 0.51 {
                        (true, (v - 0.5) * 2.0)
                    } else if v < 0.49 {
                        (false, v * 2.0)
                    } else {
                        continue;
                    };
                    let f = (2.0 * ((w * 11.0).powi(4).clamp(0.0, SR as f64 / 2.0 - 1.0) * std::f64::consts::PI / SR as f64).sin())
                        .clamp(0.0, 1.14);
                    let g = 1.0 - 0.5f64.powf(1.8) * f;
                    let e = (k + 128).min(c.len());
                    for x in &mut c[k..e] {
                        let y = *x as f64;
                        a = g * a - f * b + f * y;
                        b = g * b + f * a;
                        *x = if hi { y - b } else { b } as f32
                    }
                }
            }
        }
        if !self.duck.is_empty() {
            let g = duck_curve(&self.duck, q.l.len());
            for c in [&mut q.l, &mut q.r] {
                for (a, g) in c.iter_mut().zip(&g) {
                    *a *= g
                }
            }
        }
        if let Some(ch) = &self.ch {
            let mut o = Stereo::new(q.l.len());
            for (i, c) in ch.iter().enumerate() {
                let start0 = if i % 2 == 0 { &q.l } else { &q.r };
                let target = if c.rem_euclid(2) == 0 { &mut o.l } else { &mut o.r };
                for (a, b) in target.iter_mut().zip(start0) {
                    *a += b
                }
            }
            *q = o
        }
    }
}
type Rendered = Arc<(Stereo, [Option<Vec<f32>>; 2])>;
type Slot = (i64, usize, usize); // sample offset of the start, position within the block, where the block-based parts start
/// Notes with the same length and controls are rendered once and reused. Only notes that depend on the time itself are rendered every time
struct Dupes(HashMap<String, Peers>);
#[derive(Default)]
struct Peers {
    left: AtomicUsize,
    reliance: OnceLock<u8>,
    sound: Mutex<HashMap<Slot, Arc<OnceLock<Option<Rendered>>>>>,
}
impl Dupes {
    fn event_key(d: f64, v: &Params) -> String {
        hash_key(&(0.0, d, v.clone()))
    }
    fn new(h: &[Event]) -> Self {
        let mut o = HashMap::<String, Peers>::new();
        for (_, d, v) in h {
            *o.entry(Self::event_key(*d, v)).or_default().left.get_mut() += 1
        }
        o.retain(|_, x| *x.left.get_mut() > 1);
        Dupes(o)
    }
    fn render_note(&self, sz: &Samples, b: f64, d: f64, v: &Params, cps: f64) -> Option<(usize, Rendered)> {
        let i0 = start_sample(v, b / cps);
        let construct = || {
            reset_reliance();
            render(sz, v, b / cps, d / cps, b, cps).map(|(_, x, place)| Arc::new((x, place)))
        };
        let Some(q) = self.0.get(&Self::event_key(d, v)) else { return construct().map(|x| (i0, x)) };
        let mut first_err = None;
        let reliance = *q.reliance.get_or_init(|| {
            first_err = Some(construct());
            reliance()
        });
        let o = if reliance & CLOCK != 0 {
            first_err.unwrap_or_else(construct)
        } else {
            let (sub, inner, start_sec) = reuse_key(v, b / cps);
            let k = if reliance & BLOCK_PHASE != 0 { (sub, inner, start_sec) } else { (sub, 0, 0) };
            let x = q.sound.lock().unwrap().entry(k).or_default().clone();
            x.get_or_init(|| first_err.unwrap_or_else(construct)).clone()
        };
        if q.left.fetch_sub(1, Relaxed) == 1 {
            q.sound.lock().unwrap().clear()
        }
        o.map(|x| (i0, x))
    }
}
pub fn render_all(sz: &Samples, h: &[Event], cps: f64, start0: usize, m: usize, flow: Option<&Flow>) -> Stereo {
    let event_key = |v: &Params| {
        let mut k = out_key(v);
        if flow.is_none() {
            if has_echo(v) {
                k += &format!("|{:?} {:?}", n(v, "delaytime"), n(v, "delayfeedback"))
            }
            if is_on(v, "room") {
                k += &format!("|{:?} {:?}", REVERB_KEYS.map(|x| n(v, x.0)), s(v, "ir"))
            }
        }
        k
    };
    let mut ob: BTreeMap<String, BTreeMap<i64, Vec<&Event>>> = BTreeMap::new();
    for x in h {
        ob.entry(event_key(&x.2)).or_default().entry(x.0.floor() as i64).or_default().push(x)
    }
    let todo: Vec<(usize, i64, &Vec<&Event>)> = ob.values().enumerate().flat_map(|(i, b)| b.iter().map(move |(k, v)| (i, *k, v))).collect();
    let missing = Mutex::new(BTreeMap::<String, usize>::new());
    let ks: Vec<(&String, &Params)> = ob
        .iter()
        .map(|(k, b)| {
            (k, b.values().flatten().map(|x| &x.2).find(|v| is_on(v, "room") || has_echo(v)).unwrap_or(&b.values().next().unwrap()[0].2))
        })
        .collect();
    // orbits with the same reverb settings and noise seed are mixed first and get one reverb (convolution and addition can swap places)
    let mut rooms: BTreeMap<String, (Vec<(f64, Params)>, u32, Mutex<Stereo>)> = BTreeMap::new();
    let room_of: Vec<String> = ks
        .iter()
        .map(|(k, v)| {
            let orbit = k.split('|').next().unwrap();
            let seed = 7 + orbit.len() as u32 * 131 + orbit.as_bytes().first().copied().unwrap_or(49) as u32;
            let e: Vec<(f64, Params)> = match flow {
                Some(q) => q.reverbs.clone(),
                None => vec![(
                    0.0,
                    v.iter()
                        .filter(|x| x.0 == "ir" || REVERB_KEYS.iter().any(|h| h.0 == x.0))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                )],
            };
            let name = format!("{seed} {e:?}");
            rooms.entry(name.clone()).or_insert((e, seed, Mutex::new(Stereo::new(0))));
            name
        })
        .collect();
    // what is only added up shares one buffer instead of one per orbit (a buffer as long as the song is large)
    let outer = Mutex::new(Stereo::new(0));
    let echoes: Vec<Mutex<Stereo>> = ks.iter().map(|_| Mutex::new(Stereo::new(0))).collect();
    // The sound goes on for as long as it rings, up to m. This is about how long the notes themselves take, so that a buffer does not have to grow often
    let expected = h.iter().map(|(b, d, v)| (b + d) / cps + n(v, "release").unwrap_or(0.0) + 1.0).fold(0.0, f64::max);
    let expected = ((expected * SR as f64) as usize).saturating_sub(start0).min(m);
    let mix_in = |o: &mut Stereo, a: usize, x: &Stereo, k: f32| {
        let l = x.l.len().min(m.saturating_sub(a));
        if o.l.len() < a + l {
            o.l.resize(a + l, 0.0);
            o.r.resize(a + l, 0.0)
        }
        for i in 0..l {
            o.l[a + i] += x.l[i] * k;
            o.r[a + i] += x.r[i] * k
        }
    };
    let dupes = Dupes::new(h);
    let render_bar = |bar: &i64, xs: &[&Event]| {
        let bar_start = (((*bar as f64 / cps - 0.06) * SR as f64).max(0.0) as usize).max(start0);
        let mut o = [0; 3].map(Stereo::new);
        for (b, d, v) in xs.iter() {
            crate::host::add_progress(1);
            let Some((i0, sound)) = dupes.render_note(sz, *b, *d, v, cps) else {
                *missing.lock().unwrap().entry(s(v, "s").unwrap_or_default()).or_default() += 1;
                continue;
            };
            let (x, place) = &*sound;
            if i0 < bar_start {
                continue;
            }
            let a = i0 - bar_start;
            if a + bar_start - start0 >= m {
                continue;
            }
            let dry = n(v, "dry").unwrap_or(1.0) as f32;
            if dry != 0.0 {
                mix_in(&mut o[0], a, x, dry)
            }
            for (j, (k, on, y)) in [("delay", has_echo(v), &place[0]), ("room", is_on(v, "room"), &place[1])].into_iter().enumerate() {
                if !on {
                    continue;
                }
                let w = n(v, k).unwrap() as f32;
                if let Some(y) = y {
                    let mut x = Stereo { l: x.l.clone(), r: x.r.clone() };
                    for c in [&mut x.l, &mut x.r] {
                        for (x, y) in c.iter_mut().zip(y) {
                            *x *= w + y
                        }
                    }
                    mix_in(&mut o[j + 1], a, &x, 1.0)
                } else {
                    mix_in(&mut o[j + 1], a, x, w)
                }
            }
        }
        (bar_start - start0, o)
    };
    par_map(&todo, |_, (oi, bar, xs)| {
        let (a, o) = render_bar(bar, xs);
        for (g, o) in [&outer, &echoes[*oi], &rooms[&room_of[*oi]].2].into_iter().zip(&o) {
            if !o.l.is_empty() {
                let mut g = g.lock().unwrap();
                if g.l.capacity() == 0 {
                    // growing bit by bit needs twice the memory each time
                    g.l.reserve_exact(expected);
                    g.r.reserve_exact(expected)
                }
                mix_in(&mut g, a, o, 1.0)
            }
        }
    });
    // for each stretch with the same settings. Counted from the start of the song, so the switch lands on the same sample wherever this render starts
    let switch = |t: f64| ((t * SR as f64) as usize).saturating_sub(start0);
    let rooms: Vec<(Vec<(f64, Params)>, u32, Stereo)> =
        rooms.into_values().map(|(e, t, g)| (e, t, g.into_inner().unwrap())).filter(|x| !x.2.l.is_empty()).collect();
    let echoes: Vec<Stereo> = echoes.into_iter().map(|g| g.into_inner().unwrap()).collect();
    let mut todo: Vec<(&Stereo, usize, usize, usize, &Params, u32)> = vec![];
    for (e, seed, g) in &rooms {
        for (j, (t, v)) in e.iter().enumerate() {
            let a = if j == 0 { 0 } else { switch(*t) };
            let b = e.get(j + 1).map_or(m, |x| switch(x.0)).min(m);
            if a < b {
                todo.extend([0, 1].map(|c| (g, c, a, b, v, *seed)))
            }
        }
    }
    let ir_cache = Mutex::new(HashMap::<String, Arc<OnceLock<[Vec<f32>; 2]>>>::new());
    // add each result as soon as it is done. Keeping them would take that much more memory
    let add_outer = |c: usize, a: usize, y: &[f32]| {
        let mut o = outer.lock().unwrap();
        let o = if c == 0 { &mut o.l } else { &mut o.r };
        if o.len() < a + y.len() {
            o.reserve_exact(a + y.len() - o.len());
            o.resize(a + y.len(), 0.0)
        }
        for (x, y) in o[a..].iter_mut().zip(y) {
            *x += y
        }
    };
    par_map(&todo, |_, (g, c, a, b, v, seed)| {
        let x = if *c == 0 { &g.l } else { &g.r };
        let x = &x[(*a).min(x.len())..(*b).min(x.len())];
        if x.iter().all(|x| *x == 0.0) {
            return;
        }
        let ir = ir_cache.lock().unwrap().entry(format!("{v:?}{seed}")).or_default().clone();
        let ir = &ir.get_or_init(|| reverb_ir(sz, v, *seed))[*c];
        let mut o = zero((x.len() + ir.len()).min(b - a));
        convolve(x, ir, &mut o);
        add_outer(*c, *a, &o)
    });
    drop(todo);
    drop(rooms);
    let echo_buses: Vec<usize> = (0..ks.len()).filter(|i| !echoes[*i].l.is_empty()).collect();
    par_map(&echo_buses, |_, i| {
        let (v, g) = (ks[*i].1, &echoes[*i]);
        let e: Vec<(f64, f64, f64)> = match flow {
            Some(q) => q.echoes.clone(),
            None => vec![(0.0, n(v, "delaytime").unwrap_or(0.375), n(v, "delayfeedback").unwrap_or(0.5))],
        };
        let tail = e.iter().map(|x| x.1.max(0.003) * (1.0 + 1e-5f64.ln() / x.2.max(1e-3).ln())).fold(0.0, f64::max);
        let l = (g.l.len() + (tail * SR as f64) as usize + SR / 10).min(m);
        for (c, x) in [&g.l, &g.r].into_iter().enumerate() {
            let (mut u, mut o, mut j) = (vec![0f32; l + 1], vec![0f32; l], 0);
            for i in 0..l {
                while j + 1 < e.len() && e[j + 1].0 * SR as f64 <= (i + start0) as f64 {
                    j += 1
                }
                let p = i as f64 - (e[j].1 * SR as f64).max(128.0);
                if p >= 0.0 {
                    let q = p as usize;
                    let f = (p - q as f64) as f32;
                    o[i] = u[q] + (u[q + 1] - u[q]) * f
                }
                u[i] = x.get(i).unwrap_or(&0.0) + e[j].2 as f32 * o[i]
            }
            add_outer(c, 0, &o)
        }
    });
    let mut out = outer.into_inner().unwrap();
    out.resize(out.l.len().max(out.r.len())); // a reverb can be silent on one side
    let q = missing.into_inner().unwrap();
    if !q.is_empty() {
        eprintln!("sounds that could not be played: {q:?}")
    }
    out
}
fn needed_sounds(d: &[Event]) -> BTreeSet<String> {
    let mut o = BTreeSet::new();
    for (_, _, v) in d {
        o.insert(s(v, "_sound").or(s(v, "s")).unwrap_or_default());
        o.extend(s(v, "ir"));
        if let Some(ParamVal::List(f)) = v.get("FX") {
            o.extend(f.iter().filter_map(|f| f.get("ir").map(|x| x.str())))
        }
    }
    o
}
/// The bars to update first: just ahead of what is playing, before the rest. Wraps around at the end of the song
#[derive(Clone, Copy)]
pub struct Window {
    pub start: f64,
    pub length: f64,
    pub total: f64,
}
/// Changes smaller than this are rendered in one go
const FEW: usize = 24;
/// Subtracting a sound this loud leaves rounding errors that can be heard, so the mix is made again instead. At this peak they stay below about -100 dB
const LOUDEST: f32 = 64.0;
/// Is the recording of this note gone from the cache? Then its sound cannot be subtracted
fn is_gone(l: &str) -> bool {
    let key = |x: &String| u64::from_str_radix(x.strip_prefix('#')?.split_once('@')?.0, 16).ok();
    from_line(l).is_none_or(|x| needed_sounds(&[x]).iter().filter_map(key).any(crate::assets::is_clip_missing))
}
/// A rough cost of rendering one note, from the number of stacked waves and expensive effects
fn cost(d: f64, v: &Params) -> f64 {
    let stack_all = n(v, "unison").unwrap_or(if s(v, "s").as_deref() == Some("supersaw") { 5.0 } else { 1.0 });
    let has_fx = ["phaserrate", "stretch", "vowel", "distort", "cutoff", "hcutoff"].iter().filter(|k| v.contains_key(**k)).count();
    let fx = if let Some(ParamVal::List(f)) = v.get("FX") { f.len() * 2 } else { 0 };
    (d + n(v, "release").unwrap_or(0.0)) * (stack_all + (has_fx + fx) as f64)
}
/// Sounds that cost more than this keep a mix of their own, so an edit does not have to render the removed notes again just to subtract them
const HEAVY: f64 = 300.0;
/// Reading and writing a mix, bit by bit and without a full copy
fn load_mix(path: &str) -> Option<Stereo> {
    let mut f = std::fs::File::open(path).ok()?;
    let m = f.metadata().ok()?.len() as usize / 8;
    let (mut o, mut b) = (Stereo::new(m), vec![0u8; 1 << 18]);
    for c in [&mut o.l, &mut o.r] {
        for c in c.chunks_mut(b.len() / 4) {
            let b = &mut b[..c.len() * 4];
            f.read_exact(b).ok()?;
            for (y, x) in c.iter_mut().zip(b.as_chunks::<4>().0) {
                *y = f32::from_le_bytes(*x)
            }
        }
    }
    Some(o)
}
fn save_mix(path: &str, o: &Stereo) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    // set the length first. In the browser a file that grows is copied as a whole on every write
    f.set_len(o.l.len() as u64 * 8)?;
    let mut b = Vec::with_capacity(1 << 18);
    for c in [&o.l, &o.r] {
        for c in c.chunks(1 << 16) {
            b.clear();
            b.extend(c.iter().flat_map(|x| x.to_le_bytes()));
            f.write_all(&b)?
        }
    }
    Ok(())
}
/// The first line of a list of notes. The old mix is only good if this is still the same
fn mix_header(sound_dir: &str, m: usize, cps: f64, flow: Option<&Flow>) -> String {
    format!(
        "{:?} {m} {:?} {cps} {:?}",
        std::fs::metadata(format!("{sound_dir}/index.txt")).and_then(|x| x.modified()).ok(),
        crate::assets::build_time(),
        flow.map(|q| (&q.echoes, &q.reverbs))
    )
}
impl Window {
    fn contains(&self, line: &str) -> bool {
        self.has(line.split('\t').next().and_then(|t| t.parse().ok()).unwrap_or(0.0))
    }
    /// Is this time (in bars) in the window?
    pub fn has(&self, t: f64) -> bool {
        (t - self.start).rem_euclid(self.total) < self.length
    }
}
/// How the notes differ from the mix in one folder
struct Changes {
    dir: String,
    header: String,
    /// The notes of the old mix, or nothing if everything has to be rendered again
    before: Vec<String>,
    /// The highest peak since the old mix was started
    peak: f32,
    now: Vec<String>,
    /// Each note that is not the same, and how many times to add it (or subtract it, below 0)
    list: Vec<(String, i32)>,
}
impl Changes {
    fn find(sound_dir: &str, h: &[Event], cps: f64, m: usize, dir: String, flow: Option<&Flow>) -> Changes {
        let now: Vec<String> = h.iter().map(hash_key).collect();
        let header = mix_header(sound_dir, m, cps, flow);
        let text = std::fs::read_to_string(format!("{dir}/mix.haps")).unwrap_or_default();
        let mut before: Vec<&str> = text.lines().collect();
        // the second line is the highest peak so far, and the length of the mix in samples
        let (old_peak, length) = before.get(1).and_then(|x| x.split_once(' ')).unwrap_or_default();
        let length = length.parse::<u64>().ok();
        let is_good = before.first() == Some(&header.as_str())
            && std::fs::metadata(format!("{dir}/mix.f32")).is_ok_and(|x| Some(x.len()) == length.map(|n| n * 8));
        let old_peak = old_peak.parse::<f32>().ok().filter(|_| is_good);
        before = if old_peak.is_some() { before.split_off(2) } else { vec![] };
        let count = |before: &[&str]| {
            let mut counts = BTreeMap::<&str, i32>::new();
            for l in before {
                *counts.entry(l).or_default() -= 1
            }
            for l in &now {
                *counts.entry(l).or_default() += 1
            }
            counts.into_iter().filter(|x| x.1 != 0).map(|(l, c)| (l.to_string(), c)).collect::<Vec<_>>()
        };
        let mut list = count(&before);
        // if the notes to subtract and add outnumber the song, dropping the old mix and rendering the new notes is faster
        // the same goes for a mix that the old notes cannot be taken out of cleanly
        let is_stuck =
            || list.iter().any(|x| x.1 < 0) && (old_peak.is_none_or(|x| x > LOUDEST) || list.iter().any(|x| x.1 < 0 && is_gone(&x.0)));
        if !before.is_empty() && (list.len() >= now.len() || is_stuck()) {
            before.clear();
            list = count(&[])
        }
        let peak = if before.is_empty() { 0.0 } else { old_peak.unwrap_or(0.0) };
        Changes { dir, header, before: before.into_iter().map(String::from).collect(), peak, list, now }
    }
    /// Is this note left for later? Only if there are many changes
    fn waits(&self, l: &str, target: Option<Window>) -> bool {
        self.list.len() > FEW && target.is_some_and(|s| !s.contains(l))
    }
    /// The notes to render, with their level, and how many are left for later
    fn events(&self, target: Option<Window>) -> (Vec<Event>, usize) {
        let mut d = vec![];
        let mut left = 0;
        for (l, c) in &self.list {
            if self.waits(l, target) {
                left += 1
            } else if let Some(mut x) = from_line(l) {
                x.2.insert("_level".into(), ParamVal::Num(n(&x.2, "_level").unwrap_or(1.0) * *c as f64));
                d.push(x)
            }
        }
        d.sort_by(|a, b| a.0.total_cmp(&b.0));
        (d, left)
    }
    /// Renders only the difference. Keeps the previous mix (before the end of the orbit) and its list of notes, subtracts the notes that are gone and adds the new ones.
    /// Returns the mix and the number of notes rendered. The mix is empty if there is no sound yet
    fn render(&self, sound_dir: &str, cps: f64, m: usize, flow: Option<&Flow>, target: Option<Window>) -> (Stereo, usize) {
        let (fo, fh) = (format!("{}/mix.f32", self.dir), format!("{}/mix.haps", self.dir));
        let mut o = if self.before.is_empty() { Stereo::new(0) } else { load_mix(&fo).expect("the mix was here a moment ago") };
        let (d, _) = self.events(target);
        let a = d.first().map_or(m, |x| ((x.0 / cps - 0.1) * SR as f64).max(0.0) as usize);
        if a >= m {
            return (o, 0);
        }
        let sz = Samples::load(sound_dir, &needed_sounds(&d));
        let q = render_all(&sz, &d, cps, a, m - a, flow);
        drop(sz);
        let highest = self.peak.max(q.peak(0, usize::MAX));
        for (o, q) in [(&mut o.l, q.l), (&mut o.r, q.r)] {
            if o.is_empty() && a == 0 {
                *o = q
            } else {
                o.resize(o.len().max(a + q.len()), 0.0);
                for (o, q) in o[a..].iter_mut().zip(&q) {
                    *o += q
                }
            }
        }
        if self.dir.starts_with(NOT_KEPT) {
            return (o, d.len());
        }
        // The list of notes says that the mix is good. Without it, a run that is stopped halfway leaves a mix that nobody uses
        std::fs::create_dir_all(&self.dir).unwrap();
        if let Err(e) = std::fs::remove_file(&fh) {
            assert!(e.kind() == std::io::ErrorKind::NotFound, "cannot write to {}: {e}", self.dir)
        }
        save_mix(&fo, &o).unwrap();
        // the old notes of the bars that wait are still in the mix
        let mut t = format!("{}\n{} {}\n", self.header, highest.max(o.peak(0, usize::MAX)), o.len());
        let old = self.before.iter().filter(|l| self.waits(l, target));
        for l in old.chain(self.now.iter().filter(|l| !self.waits(l, target))) {
            t += l;
            t.push('\n')
        }
        let part = crate::assets::temp_path(&fh);
        std::fs::write(&part, t).and_then(|_| std::fs::rename(part, fh)).unwrap();
        (o, d.len())
    }
}
/// cut / scut: a recording stops when the next one with the same number starts. The time it stops (seconds) is written into the note
fn apply_cuts(h: &mut [Event], cps: f64) {
    let (mut cut, mut scut) = (BTreeMap::<String, usize>::new(), BTreeMap::<String, (f64, Vec<usize>)>::new());
    for i in 0..h.len() {
        let v = &h[i].2;
        if !(v.contains_key("cut") || v.contains_key("scut"))
            || crate::source::WAVEFORMS.contains(&s(v, "s").unwrap_or_default().as_str())
            || s(v, "s").is_some_and(|s| s.starts_with("gm_"))
            || v.contains_key("_wt")
            || n(v, "speed") == Some(0.0)
        {
            continue;
        }
        let t0 = h[i].0 / cps;
        let t = t0 + n(v, "nudge").unwrap_or(0.0);
        let mut stops = vec![];
        let (c, sc) = (s(v, "cut"), s(v, "scut"));
        if let Some(c) = c {
            stops.extend(cut.insert(c, i))
        }
        if let Some(c) = sc {
            let g = scut.entry(c).or_insert((t0, vec![]));
            if g.0 != t0 {
                stops.append(&mut g.1);
                g.0 = t0
            }
            g.1.push(i)
        }
        for j in stops {
            let k = t - h[j].0 / cps;
            let k = n(&h[j].2, "_cut_at").map_or(k, |x| x.min(k));
            h[j].2.insert("_cut_at".into(), ParamVal::Num(k));
        }
    }
}
/// Notes that share one incremental mix
struct Group {
    /// The settings of the orbit, if they change along the way
    flow: Option<Flow>,
    changes: Changes,
    /// Notes that read from a bus. They are rendered every time
    from_bus: Vec<Event>,
}
/// What there is to do for a whole song, in order. What is sent to bus(n) is mixed first, and s("bus:n") plays that mix like an instrument
pub struct Plan {
    cps: f64,
    /// Nothing is rendered from this sample on
    m: usize,
    /// The bus number, or "" for the main output, which comes last
    stages: Vec<(String, Vec<Group>)>,
}
impl Plan {
    pub fn new(sound_dir: &str, h: &[Event], cps: f64, m: usize, dir: &str) -> Result<Plan, String> {
        let mut h = h.to_vec();
        apply_cuts(&mut h, cps);
        let flow = Flow::scan(&h, cps);
        // group by destination. "" is the main output, others are bus numbers
        let mut target: BTreeMap<String, Vec<Event>> = BTreeMap::from([(String::new(), vec![])]);
        for (a, d, v) in &h {
            let mut v = v.clone();
            for k in ["duckorbit", "duckdepth", "duckonset", "duckattack", "djf", "channels", "cut", "scut", "delaysync"] {
                v.remove(k);
            }
            if n(&v, "gain").is_some_and(|g| g.abs() < 1e-4) {
                continue;
            }
            let (bus, bg) = (v.remove("bus"), n(&v, "busgain").unwrap_or(1.0));
            v.remove("busgain");
            let sends = [has_echo(&v), is_on(&v, "room")];
            let q = &flow[&out_key(&v)];
            if !sends[0] {
                for k in ["delay", "delaytime", "delayfeedback"] {
                    v.remove(k);
                }
            }
            if !sends[1] {
                for k in ["room", "ir"].into_iter().chain(REVERB_KEYS.map(|x| x.0)) {
                    v.remove(k);
                }
            }
            if let Some(b) = bus {
                let mut dup = v.clone();
                for k in ["room", "ir", "delay", "delaytime", "delayfeedback", "orbit", "dry"].into_iter().chain(REVERB_KEYS.map(|x| x.0)) {
                    dup.remove(k);
                }
                dup.insert("_level".into(), ParamVal::Num(bg));
                target.entry(b.str()).or_default().push((*a, *d, dup))
            }
            if n(&v, "dry") == Some(0.0) && sends == [false; 2] {
                continue;
            }
            if sends[0]
                && let Some(x) = q.echoes.first()
            {
                v.insert("delaytime".into(), ParamVal::Num(x.1));
                v.insert("delayfeedback".into(), ParamVal::Num(x.2));
            }
            if sends[1]
                && let Some(x) = q.reverbs.first()
            {
                v.remove("ir");
                v.extend(x.1.clone())
            }
            target.get_mut("").unwrap().push((*a, *d, v))
        }
        let mut stages = vec![];
        let mut left: Vec<String> = target.keys().rev().cloned().collect();
        while !left.is_empty() {
            let Some(i) = left.iter().position(|k| {
                (!k.is_empty() || left.len() == 1) && target[k].iter().flat_map(|x| bus_list(&x.2)).all(|b| !left.contains(&b))
            }) else {
                return Err("a bus feeds back into itself".into());
            };
            let k = left.remove(i);
            // orbits whose settings change, or that have djf or duck, keep a mix of their own and get their finish on every run
            let mut cost_by_name = BTreeMap::<String, f64>::new();
            for (_, d, v) in &target[&k] {
                *cost_by_name.entry(s(v, "s").unwrap_or_default()).or_default() += cost(d / cps, v)
            }
            let mut extra: BTreeMap<(Option<String>, Option<String>), [Vec<Event>; 2]> = BTreeMap::new();
            for x in &target[&k] {
                let d = out_key(&x.2);
                let d = if k.is_empty() && !flow[&d].is_uniform() { Some(d) } else { None };
                let is_heavy = s(&x.2, "s").filter(|s| cost_by_name[s] > HEAVY);
                extra.entry((d, is_heavy)).or_default()[!bus_list(&x.2).is_empty() as usize].push(x.clone())
            }
            let groups = extra.into_iter().map(|((d, is_heavy), [h, from_bus])| {
                let folder = match &d {
                    Some(d) => format!("{dir}/out{}", d.replace('/', "_")),
                    None if k.is_empty() => dir.to_string(),
                    _ => format!("{dir}/bus{}", k.replace('/', "_")),
                };
                let folder = is_heavy.map_or(folder.clone(), |s| format!("{folder}/heavy_{}", s.replace('/', "_")));
                let flow = d.map(|d| flow[&d].clone());
                Group { changes: Changes::find(sound_dir, &h, cps, m, folder, flow.as_ref()), flow, from_bus }
            });
            let groups = groups.collect();
            stages.push((k, groups))
        }
        Ok(Plan { cps, m, stages })
    }
    /// The bars to update in each stage. If the change is somewhere else in the song, a run for the bars being played would be a run for nothing.
    /// Unless most of the song is still to be rendered: then the bars that are ready should play first
    fn windows(&self, mut within: Option<Window>) -> Vec<Option<Window>> {
        let mut nothing_yet = true;
        let groups = || self.stages.iter().flat_map(|x| &x.1);
        let is_most = groups().map(|g| g.changes.list.len()).sum::<usize>() * 2 > groups().map(|g| g.changes.now.len()).sum();
        let mut o = vec![];
        for (k, groups) in &self.stages {
            if let Some(w) = within
                && k.is_empty()
                && nothing_yet
                && !is_most
                && groups.iter().all(|g| g.from_bus.is_empty() && g.changes.list.iter().all(|x| !w.contains(&x.0)))
            {
                within = None
            }
            nothing_yet &= groups.iter().all(|g| g.changes.list.is_empty());
            o.push(within)
        }
        o
    }
    /// The sounds that render() is going to use
    pub fn needed(&self, within: Option<Window>) -> BTreeSet<String> {
        let mut o = BTreeSet::new();
        for ((_, groups), w) in self.stages.iter().zip(self.windows(within)) {
            for g in groups {
                o.extend(needed_sounds(&g.changes.events(w).0));
                o.extend(needed_sounds(&g.from_bus))
            }
        }
        o
    }
    /// Returns the song until it stops ringing (see ending.rs), the number of notes rendered and the number left for later
    pub fn render(self, sound_dir: &str, within: Option<Window>) -> (Stereo, usize, usize) {
        let (cps, m) = (self.cps, self.m);
        let mut buses = HashMap::<String, Stereo>::new();
        let (mut count, mut left) = (0, 0);
        crate::host::start_progress();
        crate::host::add_work(self.stages.iter().flat_map(|x| &x.1).map(|g| g.changes.list.len() + g.from_bus.len()).sum());
        let windows = self.windows(within);
        for ((k, groups), within) in self.stages.into_iter().zip(windows) {
            let mut o = Stereo::new(0);
            for Group { flow, changes, from_bus } in groups {
                left += changes.list.iter().filter(|x| changes.waits(&x.0, within)).count();
                let (mut x, c) = changes.render(sound_dir, cps, m, flow.as_ref(), within);
                count += c;
                if !from_bus.is_empty() {
                    let mut y = Samples::load(sound_dir, &needed_sounds(&from_bus));
                    y.1 = std::mem::take(&mut buses);
                    let z = render_all(&y, &from_bus, cps, 0, m, flow.as_ref());
                    buses = y.1;
                    add_up(&mut x, z)
                }
                if let Some(q) = flow
                    && x.len() > 0
                {
                    q.finish(&mut x)
                }
                add_up(&mut o, x)
            }
            if k.is_empty() {
                return (o, count, left);
            }
            buses.insert(k, o);
        }
        unreachable!("the main output is the last stage")
    }
}
/// Adds one mix to another. An empty one is silence
fn add_up(o: &mut Stereo, mut x: Stereo) {
    if o.len() < x.len() {
        std::mem::swap(o, &mut x)
    }
    if x.len() > 0 {
        for (a, b) in o.l.iter_mut().zip(x.l).chain(o.r.iter_mut().zip(x.r)) {
            *a += b
        }
    }
}
/// As the folder of a mix: render it from nothing and keep nothing
pub const NOT_KEPT: &str = "cache/not_kept";
/// One sound alone. Notes that go to a bus come out as they are before the bus
pub fn stem(sound_dir: &str, h: &[Event], cps: f64, m: usize, dir: &str) -> Result<Stereo, String> {
    let h: Vec<Event> = h
        .iter()
        .map(|x| {
            let mut x = x.clone();
            for k in ["dry", "bus", "busgain"] {
                x.2.remove(k);
            }
            x
        })
        .collect();
    Ok(Plan::new(sound_dir, &h, cps, m, dir)?.render(sound_dir, None).0)
}
/// Scheduled ducking of other orbits (time, onset, attack, depth). As in Strudel, it does nothing while the target orbit has not played yet
type Ducks = Vec<(f64, f64, f64, f64)>;
fn duck_plan(h: &[Event], cps: f64) -> BTreeMap<String, Ducks> {
    let mut o: BTreeMap<String, Ducks> = BTreeMap::new();
    let mut is_on = BTreeSet::new();
    let numbers = |v: &Params, k: &str, d: f64| match v.get(k) {
        Some(ParamVal::List(l)) => l.iter().map(|x| x.num().unwrap_or(d)).collect(),
        Some(x) => vec![x.num().unwrap_or(d)],
        None => vec![d],
    };
    for (t, _, v) in h {
        is_on.insert(out_key(v));
        let Some(d) = v.get("duckorbit") else { continue };
        let target = if let ParamVal::List(l) = d { l.iter().map(|x| x.str()).collect() } else { vec![d.str()] };
        let (on, at, amount) = (numbers(v, "duckonset", 0.0), numbers(v, "duckattack", 0.1), numbers(v, "duckdepth", 1.0));
        for (i, s) in target.into_iter().enumerate() {
            if is_on.contains(&s) {
                let g = |l: &Vec<f64>| *l.get(i).unwrap_or(&l[0]);
                o.entry(s).or_default().push((t / cps, g(&on), g(&at).max(0.002), g(&amount)))
            }
        }
    }
    o
}
/// The volume curve of the scheduled ducking. If the next one comes on the way back up, it goes down again from there
fn duck_curve(e: &Ducks, m: usize) -> Vec<f32> {
    let mut o = vec![1f32; m];
    let mut now = 1f64;
    let ramp = |o: &mut Vec<f32>, t0: f64, t1: f64, a: f64, b: f64, until: f64| {
        let (p, q) = ((t0 * SR as f64).ceil().max(0.0) as usize, (t1.min(until) * SR as f64).ceil().max(0.0) as usize);
        let k = (b / a).ln() / (t1 - t0).max(1e-9);
        for i in p..q.min(m) {
            o[i] = (a * (k * (i as f64 / SR as f64 - t0)).exp()) as f32
        }
        let t = until.min(t1);
        a * (k * (t - t0).max(0.0)).exp()
    };
    for (i, (t, on, at, amount)) in e.iter().enumerate() {
        let t0 = (t - 0.01).max(0.0);
        let until = e.get(i + 1).map_or(f64::INFINITY, |x| (x.0 - 0.01).max(0.0));
        let floor_to = (1.0 - amount.sqrt()).max(0.01).min(now);
        let v = ramp(&mut o, t0, t + on, now, floor_to, until);
        now = if until <= t + on {
            v
        } else {
            let v = ramp(&mut o, t + on, t + on + at, floor_to, 1.0, until);
            if until < t + on + at { v } else { 1.0 }
        }
    }
    o
}
