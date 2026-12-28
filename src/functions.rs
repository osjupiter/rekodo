// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/pattern.mjs>
// Copyright (C) 2024 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/signal.mjs>
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/controls.mjs>
//! Functions that scores can use, with the same names and meanings as in Strudel. Anything that is not here stops the run as unknown
use crate::{
    assets::{self, Clip},
    controls::{self, Ks, search},
    interp::json,
    js::*,
    mini::mini,
    pattern::*,
    scales,
    signal::{self as sg, can_change},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
/// The sounds in the score's samples({…}): name, original pitch, sound (if several share name and pitch, n picks one in the order written)
#[derive(Default)]
pub struct Library {
    pub sound: Vec<(String, f64, Clip)>,
    pub file: Vec<String>,
}
thread_local! {
    pub static SAMPLE_LIB: RefCell<Library> = Default::default();
    pub static CPS: Cell<f64> = const { Cell::new(0.5) };   // bars per second
    pub static LENGTH: Cell<Option<f64>> = const { Cell::new(None) };   // number of bars of the last arrange
    pub static DEFAULTS: RefCell<Obj> = Default::default();   // set by setDefaultValue
    pub static GAIN_CURVE: RefCell<Option<V>> = Default::default();   // the function given to setGainCurve
    pub static ALIASES: RefCell<Vec<(String, String)>> = Default::default();   // soundAlias, aliasBank: alias, real name
    static USER_FNS: RefCell<HashMap<String, FnSpec>> = Default::default();   // functions the score added with register
    static PLAYING: RefCell<PlayList> = Default::default(); static JOIN_MODE: RefCell<String> = RefCell::new("in".into());
}
/// The patterns written with $:, and all / each
#[derive(Default)]
struct PlayList {
    v: Vec<(String, Pat)>,
    n: usize,
    all: Vec<V>,
    each: Option<V>,
}
// ---------- arithmetic ----------
pub fn to_num(v: &V) -> Option<f64> {
    match v {
        V::Str(s) => parse_num(s).or_else(|| note_num(s)),
        _ => v.num(),
    }
}
const ARITH: [&str; 25] = [
    "set", "keep", "keepif", "add", "sub", "mul", "div", "mod", "pow", "band", "bor", "bxor", "blshift", "brshift", "lt", "gt", "lte",
    "gte", "eq", "eqt", "ne", "net", "and", "or", "func",
];
const JOIN_MODES: [&str; 9] = ["in", "out", "mix", "squeeze", "squeezein", "squeezeout", "reset", "restart", "poly"];
fn arith(k: &str, a: &V, b: &V) -> V {
    match k {
        "set" => return b.clone(),
        "keep" => return a.clone(),
        "keepif" => return if b.truthy() { a.clone() } else { V::Undef },
        "and" => return if a.truthy() { b.clone() } else { a.clone() },
        "or" => return if a.truthy() { a.clone() } else { b.clone() },
        "func" => {
            return call(b, std::slice::from_ref(a)).unwrap_or_else(|e| {
                fail(e);
                V::Undef
            });
        }
        "eqt" => return V::Bool(a.same_as(b)),
        "net" => return V::Bool(!a.same_as(b)),
        "eq" | "ne" => {
            let e = a.same_as(b) || matches!((a.num(), b.num()), (Some(x), Some(y)) if x == y);
            return V::Bool(e == (k == "eq"));
        }
        "lt" | "gt" | "lte" | "gte" => {
            let o = if let (V::Str(x), V::Str(y)) = (a, b) {
                Some(x.cmp(y))
            } else {
                a.num().zip(b.num()).and_then(|(x, y)| x.partial_cmp(&y))
            };
            return V::Bool(o.is_some_and(|o| match k {
                "lt" => o.is_lt(),
                "gt" => o.is_gt(),
                "lte" => o.is_le(),
                _ => o.is_ge(),
            }));
        }
        _ => {}
    }
    let (Some(x), Some(y)) = (to_num(a), to_num(b)) else {
        fail(format!(".{k} cannot combine {} and {}", a.text(), b.text()));
        return V::Undef;
    };
    let i = |f: fn(i32, i32) -> i32| f(i32w(x), i32w(y)) as f64;
    V::Num(match k {
        "add" => x + y,
        "sub" => x - y,
        "mul" => x * y,
        "div" => x / y,
        "mod" => (x % y + y) % y,
        "pow" => x.powf(y),
        "band" => i(|a, b| a & b),
        "bor" => i(|a, b| a | b),
        "bxor" => i(|a, b| a ^ b),
        "blshift" => i(|a, b| a.wrapping_shl(b as u32)),
        _ => i(|a, b| a.wrapping_shr(b as u32)),
    })
}
/// Combines the contents of two notes. Only controls that both have are calculated, the others stay as they are
fn merge(k: &str, a: &V, b: &V) -> V {
    let object = |v: &V| if let V::Obj(o) = v { o.clone() } else { Rc::new([("value", v.clone())].into_iter().collect::<Obj>()) };
    if !matches!(a, V::Obj(_)) && !matches!(b, V::Obj(_)) {
        return arith(k, a, b);
    }
    if k == "keepif" {
        return arith(k, a, b);
    }
    let (x, y) = (object(a), object(b));
    if y.len() == 1 && y.contains_key("value") {
        return V::Obj(x);
    }
    let mut o = (*x).clone();
    for (n, v) in y.iter() {
        let q = match x.get(n) {
            Some(u) => arith(k, u, v),
            None => v.clone(),
        };
        o.insert(n.clone(), q)
    }
    V::Obj(Rc::new(o))
}
/// Combines p and q. `how` says whose timing is kept
fn combine(p: &Pat, k: &str, how: &str, q: &Pat) -> Pat {
    let ks = k.to_string();
    let f = Rc::new(move |a: &V, b: &V| match merge(&ks, a, b) {
        V::Undef if ks == "keepif" => None,
        v => Some(v),
    });
    let g = {
        let f = f.clone();
        move |a: &V, b: &V| f(a, b)
    };
    let (p2, q2) = (p.clone(), q.clone());
    let resolve = move |x: &Pat, fixed: &V, left_first: bool| {
        let (f, fixed) = (f.clone(), fixed.clone());
        x.haps(move |h| {
            h.into_iter().filter_map(|h| Some(Hap { v: if left_first { f(&fixed, &h.v) } else { f(&h.v, &fixed) }?, ..h })).collect()
        })
    };
    match how {
        "in" => p.join_with(q, false, g),
        "out" => p.join_with(q, true, g),
        "mix" => p.join_mix(q, g),
        "squeeze" | "squeezein" => p.squeeze_join(move |a| resolve(&q2, a, true)),
        "squeezeout" => q.squeeze_join(move |b| resolve(&p2, b, false)),
        "reset" | "restart" => q.write_back(how == "restart", move |b| resolve(&p2, b, false)),
        _ => {
            let k = p.to_num;
            p.bind_join(Join::Outer, move |b| {
                let x = resolve(&q2, b, false);
                match (k, x.to_num) {
                    (Some(k), Some(n)) if n != ZERO => x.fast(k / n),
                    _ => x,
                }
            })
        }
    }
}
fn set(p: &Pat, v: V) -> Pat {
    combine(p, "set", "in", &Pat::pure(v))
}
/// Gives a control value its name
fn control_map(ks: &Ks, v: V) -> V {
    let (mut o, v) = match &v {
        V::Obj(b) if b.contains_key("value") => {
            let mut b = (**b).clone();
            let x = b.remove("value").unwrap();
            (b, x)
        }
        _ => (Obj::new(), v),
    };
    match &v {
        V::List(l) if ks.len() > 1 => {
            for (k, x) in ks.iter().zip(l.iter()) {
                o.insert(k.as_str(), x.clone())
            }
        }
        _ => o.insert(ks[0].as_str(), v),
    }
    V::Obj(Rc::new(o))
}
fn each_control(ks: Ks, p: &Pat, v: Option<&V>) -> R<Pat> {
    Ok(match v {
        None | Some(V::Undef) => p.map(move |v| control_map(&ks, v)),
        Some(v) => combine(p, "set", &JOIN_MODE.with_borrow(|a| a.clone()), &v.pat()?.map(move |v| control_map(&ks, v))),
    })
}
fn set_control(p: &Pat, n: &str, v: V) -> Pat {
    let ks = search(n).unwrap();
    set(p, control_map(&ks, v))
}
// ---------- small helpers ----------
fn exists<'a>(a: &'a [V], i: usize, n: &str) -> R<&'a V> {
    a.get(i).ok_or(format!("{n} needs more arguments"))
}
/// Passes a pattern to a function. This can happen while a pattern is queried, so errors are kept and reported later
fn call_pat(f: &V, a: &[V]) -> Pat {
    if let V::Pat(p) = f {
        return p.clone();
    }
    call(f, a).and_then(|v| v.pat()).unwrap_or_else(|e| {
        fail(e);
        Pat::silence()
    })
}
fn put(f: &V, p: &Pat) -> Pat {
    call_pat(f, &[V::Pat(p.clone())])
}
fn pats(a: &[V]) -> R<Vec<Pat>> {
    a.iter().map(|x| if let V::List(l) = x { Ok(Pat::sequence(pats(l)?)) } else { x.pat() }).collect()
}
fn opt_num(o: &Obj, k: &str) -> Option<f64> {
    o.get(k).and_then(|x| x.num())
}
fn object(v: &V, n: &str) -> Option<Rc<Obj>> {
    if let V::Obj(o) = v {
        Some(o.clone())
    } else {
        fail(format!("{n} works on sounds with note or s (not on {})", v.text()));
        None
    }
}
fn write_out(v: &V, n: &str, f: impl FnOnce(&mut Obj)) -> V {
    let Some(o) = object(v, n) else { return V::Undef };
    let mut o = (*o).clone();
    f(&mut o);
    V::Obj(Rc::new(o))
}
fn list_of(l: &V) -> R<Vec<V>> {
    match l {
        V::List(l) => Ok((**l).clone()),
        V::Pat(p) => Ok(vec![V::Pat(p.clone())]),
        v => Ok(vec![v.clone()]),
    }
}
/// The form in which notes are passed to JS functions
fn hap_v(h: &Hap) -> V {
    let s = |s: Span| Obj::construct([("begin", V::Num(s.0.f())), ("end", V::Num(s.1.f())), ("duration", V::Num((s.1 - s.0).f()))]);
    let tag = h.tags.as_ref().and_then(|f| f.get("tags")).cloned();
    let mut o: Obj = [
        ("value", h.v.clone()),
        ("part", s(h.part)),
        ("context", h.tags.clone().map_or(Obj::construct([]), V::Obj)),
        (
            "hasTag",
            V::tuple_fn("hasTag", move |a| {
                Ok(V::Bool(matches!(&tag, Some(V::List(l)) if a.first().is_some_and(|x| l.iter().any(|y| y.same_as(x))))))
            }),
        ),
    ]
    .into_iter()
    .collect();
    if let Some(w) = h.whole {
        o.insert("whole", s(w));
        o.insert("duration", V::Num((w.1 - w.0).f()))
    }
    let start_index = h.start_index();
    o.insert("hasOnset", V::tuple_fn("hasOnset", move |_| Ok(V::Bool(start_index))));
    V::Obj(Rc::new(o))
}
pub fn euclid(k: i64, n: i64, rot: i64, p: &Pat) -> Pat {
    if n == 0 || k == 0 {
        return Pat::silence();
    }
    let c = (k.abs() + n.abs() - 1) / n.abs();
    let total = c * n;
    let cb = Frac(c as i128, 1);
    let pure_bool = |b: bool| Pat::pure(V::Bool(b));
    if total < 0 {
        let total = -total;
        let mut b = bjorklund(k, total);
        let a = b.iter().position(|x| *x).unwrap_or(0);
        b.rotate_left(a);
        let mut v: Vec<(Frac, Pat)> = vec![];
        for x in b {
            if x {
                v.push((ONE, pure_bool(true)))
            } else if let Some(l) = v.last_mut() {
                l.0 = l.0 + ONE
            }
        }
        return p.fast(cb).struct_(&Pat::arranged(v).late(Frac::new((rot + a as i64) as i128, total as i128))).slow(cb);
    }
    let mut b = bjorklund(k, total);
    b.rotate_right(rot.rem_euclid(total) as usize);
    p.fast(cb).struct_(&Pat::sequence(b.into_iter().map(pure_bool).collect())).slow(cb)
}
/// Changes a shape gradually (euclidish, morph)
fn morph(a: &[V], b: &[V], by: Frac) -> Pat {
    let pos =
        |l: &[V]| l.iter().enumerate().filter(|x| x.1.truthy()).map(|(i, _)| Frac::new(i as i128, l.len() as i128)).collect::<Vec<_>>();
    let dur = ONE / Frac(a.len().max(1) as i128, 1);
    let arc: Vec<Span> = pos(a)
        .into_iter()
        .zip(pos(b))
        .map(|(x, y)| {
            let s = by * (y - x) + x;
            (s, s + dur)
        })
        .collect();
    Pat::new(move |s| {
        let c = s.0.floor_time();
        let q = (s.0 - c, s.0 - c + (s.1 - s.0));
        arc.iter()
            .filter_map(|w| {
                overlap(*w, q).map(|p| Hap { whole: Some((w.0 + c, w.1 + c)), part: (p.0 + c, p.1 + c), v: V::Bool(true), tags: None })
            })
            .collect()
    })
    .split_cycles()
}
/// Picks other patterns by number or name
fn pick_from(shelf: &V, p: &Pat, wraps: bool) -> R<Pat> {
    let n = match shelf {
        V::List(l) => l.len(),
        V::Obj(o) => o.len(),
        v => return Err(format!("pick needs an array or an object (got {})", v.text())),
    };
    if n == 0 {
        return Ok(Pat::silence());
    }
    let shelf = shelf.clone();
    Ok(p.map(move |i| match &shelf {
        V::List(l) => {
            let k = (i.num().unwrap_or(0.0) + 0.5).floor();
            let k = if wraps { k % n as f64 } else { k.clamp(0.0, n as f64 - 1.0) };
            V::Pat(l.get(k.max(0.0) as usize).and_then(|x| x.pat().ok()).unwrap_or(Pat::silence()))
        }
        V::Obj(o) => o.get(&i.text()).and_then(|x| x.pat().ok()).map_or_else(
            || {
                fail(format!("pick has no entry named {}", i.text()));
                V::Undef
            },
            V::Pat,
        ),
        _ => V::Undef,
    }))
}
fn as_pat(v: &V) -> Pat {
    match v {
        V::Pat(p) => p.clone(),
        V::Undef => Pat::silence(),
        v => Pat::pure(v.clone()),
    }
}
/// Records which control is modulated, so that lfo and the like can find it by name later
fn add_mod(p: &Pat, sort_of: &str, a: &[V]) -> R<Pat> {
    let Some(V::Obj(o)) = a.first() else { return Err(format!("{sort_of} needs {{ control: …, … }}")) };
    let name = |k: &str| -> String {
        let l = k.to_lowercase();
        match (sort_of, l.as_str()) {
            (_, "c") => "control",
            (_, "sc" | "subcontrol") => "subControl",
            ("lfo", "r") => "rate",
            (_, "dep" | "dr") => "depth",
            (_, "da") => "depthabs",
            ("lfo", "dc") => "dcoffset",
            ("lfo", "sh") => "shape",
            ("lfo", "sk") => "skew",
            ("lfo", "cu") => "curve",
            ("lfo", "s") => "sync",
            ("lfo", "rt") => "retrig",
            ("env", "att" | "a") => "attack",
            ("env", "dec" | "d") => "decay",
            ("env", "sus" | "s") => "sustain",
            ("env", "rel" | "r") => "release",
            ("env", "ac") => "acurve",
            ("env", "dc") => "dcurve",
            ("env", "rc") => "rcurve",
            ("bmod", "b") => "bus",
            _ => k,
        }
        .into()
    };
    let s1 = sort_of.to_string();
    let mut p = p.join_with(&a.get(1).map_or(Ok(Pat::pure(V::Undef)), |x| x.pat())?, false, move |v, id| {
        let v = object(v, &s1)?;
        let mut o = (*v).clone();
        let before = o.iter().next_back().map_or(V::Undef, |(k, v)| {
            V::str(&if let (true, V::Obj(m)) = (["lfo", "env", "bmod"].contains(&&**k), v) {
                format!("{k}_{}", m.iter().next_back().map_or("0", |x| x.0))
            } else {
                controls::canonical(k)
            })
        });
        let mut m = if let Some(V::Obj(m)) = o.get(&s1) { (**m).clone() } else { Obj::new() };
        let id = if let V::Undef = id { m.len().to_string() } else { id.text() };
        if !m.contains_key(&id) {
            m.insert(id.as_str(), Obj::construct([("control", before)]))
        }
        o.insert(s1.as_str(), V::Obj(Rc::new(m)));
        o.insert("#current", V::str(&id));
        Some(V::Obj(Rc::new(o)))
    });
    for (k, v) in o.iter() {
        if let V::Undef = v {
            continue;
        }
        let (k, sort_of) = (name(k), sort_of.to_string());
        p = p.join_with(&v.pat()?, false, move |v, c| {
            let V::Obj(o) = v else { return None };
            let mut o = (**o).clone();
            let id = o.get("#current")?.text();
            let V::Obj(m) = o.get(&sort_of)? else { return None };
            let mut m = (**m).clone();
            let V::Obj(t) = m.get(&id)? else { return None };
            let mut t = (**t).clone();
            t.insert(k.as_str(), if k.ends_with("ontrol") { V::str(&controls::canonical(&c.text())) } else { c.clone() });
            m.insert(id, V::Obj(Rc::new(t)));
            o.insert(sort_of.as_str(), V::Obj(Rc::new(m)));
            Some(V::Obj(Rc::new(o)))
        })
    }
    Ok(p.map(|v| {
        if let V::Obj(o) = &v {
            let mut o = (**o).clone();
            o.remove("#current");
            V::Obj(Rc::new(o))
        } else {
            v
        }
    }))
}
fn arrange_seq(v: &[V]) -> R<Pat> {
    let mut p = Pat::pure(V::list(vec![])).map(|v| v);
    for x in v {
        p = p.join_mix(&x.pat()?, |a, b| {
            let V::List(l) = a else { return None };
            let mut l = (**l).clone();
            l.push(b.clone());
            Some(V::list(l))
        })
    }
    Ok(p)
}
fn sequence_pat(v: &V) -> R<Pat> {
    if let V::List(l) = v { arrange_seq(l) } else { v.pat() }
}
fn fx(p: &Pat, a: &[V]) -> R<Pat> {
    Ok(p.join_with(&arrange_seq(a)?, false, |a, b| {
        let o = object(a, "FX")?;
        let mut o = (*o).clone();
        let mut l = if let Some(V::List(l)) = o.get("FX") { (**l).clone() } else { vec![] };
        if let V::List(b) = b {
            l.extend(b.iter().cloned())
        }
        o.insert("FX", V::list(l));
        Some(V::Obj(Rc::new(o)))
    }))
}
/// Pattern with one more step removed each time
fn tapered(p: &Pat, a: &V) -> Vec<Pat> {
    let Some(k) = p.to_num else { return vec![p.clone()] };
    let (a, n) = match a {
        V::List(l) => (l.first().and_then(to_num).unwrap_or(0.0), l.get(1).and_then(to_num).unwrap_or(0.0)),
        v => (to_num(v).unwrap_or(0.0), k.f()),
    };
    if n == 0.0 || a == 0.0 || k == ZERO {
        return vec![p.clone()];
    }
    let seg = Frac::from_val(a.abs()) / k;
    let mut o = vec![];
    let mut i = 0;
    while (i as f64) < n {
        let s = seg * Frac(i, 1);
        if s > ONE {
            break;
        }
        o.push(if a > 0.0 { p.zoom(s, ONE) } else { p.zoom(ZERO, ONE - s) });
        i += 1
    }
    o
}
fn taper_list(v: Vec<Pat>) -> Pat {
    let k = v.iter().fold(ZERO, |a, p| a + p.to_num.unwrap_or(ZERO));
    Pat::poly_steps(v.into_iter().map(|p| (Some(p.to_num.unwrap_or(ONE)), p)).collect()).with_steps(Some(k))
}
/// Slices a recording into n parts
fn tokenize(n: i64) -> Vec<(f64, f64)> {
    (0..n.max(0)).map(|i| (i as f64 / n as f64, (i + 1) as f64 / n as f64)).collect()
}
fn slice(n: &Pat, i: &Pat, o: &Pat) -> Pat {
    let (i, o, k) = (i.clone(), o.clone(), i.to_num);
    n.unwrap_pat(move |n| {
        let (n, o) = (n.clone(), o.clone());
        i.bind_join(Join::Outer, move |i| {
            let (n, i) = (n.clone(), i.num().unwrap_or(0.0));
            o.map(move |v| {
                let g = |i: f64| match &n {
                    V::List(l) => l.get(i as usize).cloned().unwrap_or(V::Undef),
                    n => V::Num(i / n.num().unwrap_or(1.0)),
                };
                let mut q: Obj = [("begin", g(i)), ("end", g(i + 1.0)), ("_slices", n.clone())].into_iter().collect();
                match &v {
                    V::Obj(o) => {
                        for (k, v) in o.iter() {
                            q.insert(k.clone(), v.clone())
                        }
                    }
                    v => q.insert("s", v.clone()),
                }
                V::Obj(Rc::new(q))
            })
        })
    })
    .with_steps(k)
}
fn length(h: &Hap) -> f64 {
    h.whole.map_or(1.0, |w| (w.1 - w.0).f())
}
// ---------- table of functions ----------
/// params = number of arguments (including the pattern itself), split_cycles = arguments can be patterns too, ho = keeps the number of steps, step = joins by steps, f = a function made in the score
#[derive(Clone)]
struct FnSpec {
    params: usize,
    split_cycles: bool,
    with_steps: bool,
    step: bool,
    f: Option<V>,
}
/// "name,alias arguments marks". Marks: n = passes arguments as patterns  h = keeps the steps  s = joins by steps
const SPEC: &str = "arpWith 2;arp 2 n;round 1;floor 1;log2 1;ceil 1;toBipolar 1;fromBipolar 1;range 3;rangex 3;range2 3;ratio 1;compress 3;compressSpan,compressspan 2;fastGap,fastgap 2;focus 3;focusSpan,focusspan 2;ply 2;fast 2 h;slow,sparsity 2;inside 3;outside 3;lastOf 3;firstOf,every 3;apply 2;cpm 2;early 2 h;late 2 h;zoom 3;zoomArc,zoomarc 2;bite 3 n;isobite,cyclestruct,cycleStruct 2 n;linger 2 h;segment,seg 2;swingBy 3;swing 2;invert,inv 1 h;when 3;off 3;brak 1;rev 1 nh;revv 1;pressBy 2;press 1;palindrome 1 h;\
echoWith,echowith,stutWith,stutwith 4;applyN 3;plyWith,plywith 3;plyForEach,plyforeach 3;iter 2 h;iterBack,iterback 2 h;repeatCycles 2 h;chunk,slowchunk,slowChunk 3 h;chunkBack,chunkback 3 h;fastchunk,fastChunk 3 h;chunkinto,chunkInto 3;chunkbackinto,chunkBackInto 3;bypass 2 h;ribbon,rib 3;filter 2;filterWhen 2;within 4;pace,steps 2;take,s_add 2 s;drop,s_sub 2 s;extend,s_extend 2 s;replicate 2 s;expand,s_expand 2 s;contract,s_contract 2 s;shrink,s_taper 2 s;grow 2 s;beat 3;shuffle 2;scramble 2;seed 2;degradeByWith 3;degradeBy 2 h;degrade 1 h;undegradeBy 2 h;undegrade 1 h;\
sometimesBy 3;sometimes 2;someCyclesBy 3;someCycles 2;often 2;rarely 2;almostNever 2;almostAlways 2;never 2;always 2;smooth 1;pick 2;pickmod 2;pickF 3;pickmodF 3;pickOut 2;pickmodOut 2;pickRestart 2;pickmodRestart 2;pickReset 2;pickmodReset 2;inhabit,pickSqueeze 2;inhabitmod,pickmodSqueeze 2;euclid 3;bjork 2;euclidrot,euclidRot 4;euclidLegato 3;euclidLegatoRot 4;euclidish,eish 4;adsr 2;ad 2;ds 2;ar 2;control 2;sysex 2;as 2;scrub 2 n;hurry 2;juxBy,juxby 3;juxFlipBy,juxflipby,fluxBy,fluxby 3;jux 2;juxFlip,juxflip,flux 2;echo 4;stut 4;hsla 5;hsl 4;\
chop 2;striate 2;loopAt,loopat 2;slice 3 n;splice 3 n;fit 1;loopAtCps,loopatcps 3;timeline 2 n;transpose,trans 2;scaleTranspose,scaleTrans,strans 2;scale 2 h;voicings 2;rootNotes 2;voicing 1";
/// Functions that only draw or print. They do not change the sound, so the pattern passes through
const E: &str = "pianoroll punchcard wordfall spiral pitchwheel scope fscope tscope spectrum waveform draw animate drawLine onPaint markcss log logValues print onTrigger onTriggerTime onSchedule colour rescale moveXY zoomIn";
/// Functions that mean nothing when exporting, with the reason
const OUTPUT_ONLY: &[(&str, &str)] = &[
    ("midi", "sends to MIDI devices, so it cannot be rendered"),
    ("osc", "sends to other apps, so it cannot be rendered"),
    ("superdirt", "sends to other apps, so it cannot be rendered"),
    ("serial", "sends to external hardware, so it cannot be rendered"),
    ("mqtt", "sends data elsewhere, so it cannot be rendered"),
    ("speak", "uses the browser's speech, so it cannot be rendered"),
    ("csound", "is for Csound, so it cannot be rendered"),
    ("csoundm", "is for Csound, so it cannot be rendered"),
    ("whenKey", "reads the keyboard, so it cannot be rendered"),
    ("keyDown", "reads the keyboard, so it cannot be rendered"),
    ("mousex", "reads the mouse, so it cannot be rendered"),
    ("mouseX", "reads the mouse, so it cannot be rendered"),
    ("mousey", "reads the mouse, so it cannot be rendered"),
    ("mouseY", "reads the mouse, so it cannot be rendered"),
    ("gamepad", "reads a gamepad, so it cannot be rendered"),
    ("midin", "receives from MIDI devices, so it cannot be rendered"),
    ("midikeys", "receives from MIDI devices, so it cannot be rendered"),
    ("sdbus", "is for SuperDirt, so it cannot be rendered"),
    ("worklet", "writing DSP code in a score is not supported yet"),
    ("K", "writing DSP code in a score is not supported yet"),
    ("rawdsp", "writing DSP code in a score is not supported yet"),
    ("mondo", "mondo notation is not supported yet"),
    ("mondolang", "mondo notation is not supported yet"),
    ("tidal", "Tidal notation is not supported yet"),
    ("hydra", "is for visuals, so it cannot be rendered"),
    ("initHydra", "is for visuals, so it cannot be rendered"),
];
fn explain(n: &str) -> Option<String> {
    OUTPUT_ONLY.iter().find(|x| x.0 == n).map(|x| format!("{n}: {}", x.1))
}
fn visual_only(n: &str) -> bool {
    E.split(' ').any(|x| x == n || n.strip_prefix('_') == Some(x))
}
fn table(n: &str) -> Option<FnSpec> {
    thread_local! { static M: HashMap<&'static str, FnSpec> = SPEC.split(';').flat_map(|l| { let mut w = l.split(' '); let name = w.next().unwrap(); let params = w.next().unwrap().parse().unwrap(); let s = w.next().unwrap_or(""); let h = FnSpec { params, split_cycles: !s.contains('n'), with_steps: s.contains('h'), step: s.contains('s'), f: None }; name.split(',').map(move |x| (x, h.clone())) }).collect(); }
    USER_FNS.with_borrow(|j| j.get(n).cloned()).or_else(|| M.with(|m| m.get(n).cloned()))
}
/// If an argument is a pattern, runs the function for each of its values and joins the results
fn run_method(n: &str, h: &FnSpec, a: &[V], p: &Pat) -> R<Pat> {
    let inner = {
        let (n, f) = (n.to_string(), h.f.clone());
        move |a: &[V], p: &Pat| match &f {
            Some(f) => {
                let mut a = a.to_vec();
                a.push(V::Pat(p.clone()));
                call(f, &a)?.pat()
            }
            None => apply_method(&n, a, p),
        }
    };
    let r = if h.params == 1 {
        inner(&[], p)?
    } else if !h.split_cycles {
        inner(&a.iter().map(|x| x.pat().map(V::Pat)).collect::<R<Vec<_>>>()?, p)?
    } else {
        let q = a.iter().map(|x| x.pat()).collect::<R<Vec<_>>>()?;
        if q.iter().all(|x| x.pure_val.is_some()) {
            inner(&q.iter().map(|x| (**x.pure_val.as_ref().unwrap()).clone()).collect::<Vec<_>>(), p)?
        } else {
            let mut l = q[0].map(|v| V::list(vec![v]));
            for x in &q[1..] {
                l = l.join_with(x, false, |a, b| {
                    let V::List(l) = a else { return None };
                    let mut l = (**l).clone();
                    l.push(b.clone());
                    Some(V::list(l))
                })
            }
            let p = p.clone();
            let f = move |v: &V| {
                let V::List(l) = v else { return Pat::silence() };
                inner(l, &p).unwrap_or_else(|e| {
                    fail(e);
                    Pat::silence()
                })
            };
            if h.step { l.step_join(f) } else { l.unwrap_pat(f) }
        }
    };
    Ok(if h.with_steps { r.with_steps(p.to_num) } else { r })
}
fn call_method(n: &str, h: &FnSpec, a: &[V], p: &Pat) -> R<Pat> {
    if h.params == 2 && a.len() != 1 {
        return run_method(n, h, &[V::Pat(Pat::sequence(pats(a)?))], p);
    }
    if a.len() + 1 != h.params {
        return Err(format!(".{n}() takes {} arguments but got {}", h.params - 1, a.len()));
    }
    run_method(n, h, a, p)
}
/// The functions themselves. a holds plain values (numbers, text, functions, arrays)
fn apply_method(name: &str, a: &[V], p: &Pat) -> R<Pat> {
    let n = |i: usize| exists(a, i, name).and_then(|v| to_num(v).ok_or(format!("{name} needs a number (got {})", v.text())));
    let b = |i: usize| n(i).and_then(|x| if x.is_finite() { Ok(Frac::from_val(x)) } else { Err(format!("{name} got an invalid number")) });
    let f = |i: usize, p: &Pat| put(&a[i], p);
    let q = |i: usize| as_pat(&a[i]);
    let w = |n: &str, a: &[V]| apply_method(n, a, p);
    let pure_bool = |x: bool| Pat::pure(V::Bool(x));
    let width = |v: &V| -> R<Span> {
        let V::Obj(o) = v else { return Err(format!("{name} needs {{ begin, end }}")) };
        Ok((Frac::from_val(opt_num(o, "begin").unwrap_or(0.0)), Frac::from_val(opt_num(o, "end").unwrap_or(1.0))))
    };
    let number_of = |f: fn(f64) -> f64| {
        p.map(move |v| {
            to_num(&v).map_or_else(
                || {
                    fail(format!("{} is not a number", v.text()));
                    V::Undef
                },
                |x| V::Num(f(x)),
            )
        })
    };
    let sequence = |v: &V| if let V::List(l) = v { (**l).clone() } else { vec![v.clone()] };
    let chunk = |start_index: bool, quick: bool| -> R<Pat> {
        let k = n(0)? as usize;
        let mut v = vec![pure_bool(true)];
        v.extend((1..k).map(|_| pure_bool(false)));
        let bin = Pat::sequence(v).iter(b(0)?, start_index);
        let p = if quick { p.clone() } else { p.loop_stmt(b(0)?) };
        let g = f(1, &p);
        Ok(bin.unwrap_pat(move |v| if v.truthy() { g.clone() } else { p.clone() }))
    };
    let sometimes_by = |x: f64| -> R<Pat> {
        Ok(Pat::stack_all(vec![sg::thin_out(p, &sg::rand(), x), f(0, &sg::thin_out(p, &can_change(&sg::rand(), |r| 1.0 - r), 1.0 - x))]))
    };
    let into = |bin: Pat, g: V| -> Pat {
        let p = p.clone();
        bin.haps(move |h| {
            h.into_iter()
                .map(|h| {
                    let v = if h.v.truthy() {
                        let w = h.whole.unwrap_or(h.part);
                        put(&g, &ribbon(&p, w.0, w.1 - w.0))
                    } else {
                        p.clone()
                    };
                    Hap { v: V::Pat(v), ..h }
                })
                .collect()
        })
        .unwrap_pat(as_pat)
    };
    let jux = |by: f64, g: &V| -> Pat {
        let pan = move |p: &Pat, z: f64| {
            p.map(move |v| {
                write_out(&v, "jux", |o| {
                    let x = opt_num(o, "pan").unwrap_or(0.5);
                    o.insert("pan", V::Num(x + z))
                })
            })
        };
        Pat::stack_all(vec![pan(p, -by / 2.0), put(g, &pan(p, by / 2.0))])
    };
    let echo = |t: f64, dt: f64, fb: f64| {
        Pat::stack_all(
            (0..t.max(0.0) as i32)
                .map(|i| set_control(&p.late(Frac::from_val(dt) * Frac(i as i128, 1)), "gain", V::Num(fb.powi(i))))
                .collect(),
        )
    };
    let tag = |v: &[(&str, V)]| set(p, V::Obj(Rc::new(v.iter().cloned().collect())));
    let loop_at = |k: f64, cps: f64| -> R<Pat> {
        Ok(set_control(&set_control(p, "speed", V::Num(1.0 / k * cps)), "unit", V::str("c")).slow(Frac::from_val(k)))
    };
    Ok(match name {
        "arpWith" => {
            let g = a[0].clone();
            collect_params(p).map(move |v| V::Pat(call_pat(&g, &[v]))).haps(|h| h).unwrap_pat(as_pat).haps(|h| {
                h.into_iter()
                    .map(|h| {
                        let v = if let V::Obj(o) = &h.v { o.get("value").cloned().unwrap_or(V::Undef) } else { V::Undef };
                        Hap { v, ..h }
                    })
                    .collect()
            })
        }
        "arp" => {
            let i = q(0);
            collect_params(p).unwrap_pat(move |v| {
                let v = v.clone();
                i.map(move |i| {
                    if let V::List(l) = &v {
                        let k = to_num(&i).unwrap_or(0.0).rem_euclid(l.len() as f64) as usize;
                        if let Some(V::Obj(o)) = l.get(k) { o.get("value").cloned().unwrap_or(V::Undef) } else { V::Undef }
                    } else {
                        V::Undef
                    }
                })
            })
        }
        "round" => number_of(|x| (x + 0.5).floor()),
        "floor" => number_of(f64::floor),
        "ceil" => number_of(f64::ceil),
        "log2" => number_of(f64::log2),
        "toBipolar" => number_of(|x| x * 2.0 - 1.0),
        "fromBipolar" => number_of(|x| (x + 1.0) / 2.0),
        "range" => {
            let (x, y) = (n(0)?, n(1)?);
            combine(&combine(p, "mul", "in", &Pat::pure(V::Num(y - x))), "add", "in", &Pat::pure(V::Num(x)))
        }
        "rangex" => {
            let (x, y) = (n(0)?.ln(), n(1)?.ln());
            can_change(p, move |v| (v * (y - x) + x).exp())
        }
        "range2" => {
            let (x, y) = (n(0)?, n(1)?);
            can_change(p, move |v| (v + 1.0) / 2.0 * (y - x) + x)
        }
        "ratio" => p.map(|v| {
            if let V::List(l) = &v {
                V::Num(l.iter().skip(1).filter_map(to_num).fold(l.first().and_then(to_num).unwrap_or(f64::NAN), |a, b| a / b))
            } else {
                v
            }
        }),
        "compress" => p.compress(b(0)?, b(1)?),
        "compressSpan" | "compressspan" => {
            let h = width(&a[0])?;
            p.compress(h.0, h.1)
        }
        "fastGap" | "fastgap" => p.fast_gap(b(0)?),
        "focus" => p.focus_on(b(0)?, b(1)?),
        "focusSpan" | "focusspan" => {
            let h = width(&a[0])?;
            p.focus_on(h.0, h.1)
        }
        "ply" => {
            let k = b(0)?;
            p.squeeze_join(move |v| Pat::pure(v.clone()).fast(k)).with_steps(p.to_num.map(|h| h * k))
        }
        "fast" => p.fast(b(0)?),
        "slow" | "sparsity" => p.slow(b(0)?),
        "inside" => f(1, &p.slow(b(0)?)).fast(b(0)?),
        "outside" => f(1, &p.fast(b(0)?)).slow(b(0)?),
        "lastOf" => {
            let k = n(0)? as usize;
            let mut v = vec![p.clone(); k.max(1) - 1];
            v.push(f(1, p));
            Pat::slowcat_prime(v)
        }
        "firstOf" | "every" => {
            let k = n(0)? as usize;
            let mut v = vec![f(1, p)];
            v.extend(vec![p.clone(); k.max(1) - 1]);
            Pat::slowcat_prime(v)
        }
        "apply" => f(0, p),
        "cpm" => p.fast(Frac::from_val(n(0)? / 60.0 / CPS.get())),
        "early" => p.early(b(0)?),
        "late" => p.late(b(0)?),
        "zoom" => p.zoom(b(0)?, b(1)?),
        "zoomArc" | "zoomarc" => {
            let h = width(&a[0])?;
            p.zoom(h.0, h.1)
        }
        "bite" => bite(p, &q(0), &q(1)),
        "isobite" | "cyclestruct" | "cycleStruct" => {
            let s = q(0);
            let g = Rc::new(move |c: Frac| {
                let mut h: Vec<Hap> =
                    s.query(c, c + ONE).into_iter().filter(|h| h.v.num() != Some(0.0) && !matches!(h.v, V::Bool(false))).collect();
                h.sort_by_key(|h| h.whole.map(|w| w.0));
                h
            });
            let g2 = g.clone();
            let st = Pat::new(move |s| {
                g(s.0.floor_time())
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, h)| Some(Hap { part: overlap(s, h.part)?, v: V::Num(i as f64), ..h }))
                    .collect()
            })
            .split_cycles();
            let kz = Pat::new(move |s| {
                let c = s.0.floor_time();
                vec![Hap { whole: Some((c, c + ONE)), part: s, v: V::Num(g2(c).len() as f64), tags: None }]
            })
            .split_cycles();
            let p = p.clone();
            let hy = kz.unwrap_pat(move |k| p.fast(Frac::from_val(k.num().unwrap_or(0.0))));
            bite(&hy, &kz, &st)
        }
        "linger" => {
            let t = b(0)?;
            if t == ZERO {
                Pat::silence()
            } else if t < ZERO {
                p.zoom(t + ONE, ONE).slow(t)
            } else {
                p.zoom(ZERO, t).slow(t)
            }
        }
        "segment" | "seg" => p.segment(b(0)?),
        "swingBy" | "swing" => {
            let (s, k) = if name == "swing" { (Frac(1, 3), b(0)?) } else { (b(0)?, b(1)?) };
            let z = s / Frac(2, 1);
            let shifted = Pat::stack_all(vec![
                Pat::sequence(vec![Pat::pure(V::Num(0.0)), Pat::silence()]),
                Pat::sequence(vec![Pat::silence(), Pat::pure(V::Num(z.f()))]).late(z),
            ]);
            let u = p.slow(k);
            shifted.unwrap_pat(move |t| u.late(Frac::from_val(t.num().unwrap_or(0.0)))).fast(k)
        }
        "invert" | "inv" => p.map(|v| V::Bool(!v.truthy())),
        "when" => {
            if a[0].truthy() {
                f(1, p)
            } else {
                p.clone()
            }
        }
        "off" => Pat::stack_all(vec![p.clone(), f(1, &p.late(b(0)?))]),
        "brak" => {
            let k = Pat::sequence(vec![p.clone(), Pat::silence()]).late(Frac(1, 4));
            let p = p.clone();
            Pat::slowcat(vec![pure_bool(false), pure_bool(true)]).unwrap_pat(move |v| if v.truthy() { k.clone() } else { p.clone() })
        }
        "rev" => p.rev(),
        "revv" => {
            let g = |s: Span| (ZERO - s.1, ZERO - s.0);
            p.compose(g, g)
        }
        "pressBy" | "press" => {
            let r = if name == "press" { Frac(1, 2) } else { b(0)? };
            p.squeeze_join(move |v| Pat::pure(v.clone()).compress(r, ONE))
        }
        "palindrome" => Pat::slowcat_prime(vec![p.clone(), p.rev()]),
        "echoWith" | "echowith" | "stutWith" | "stutwith" => {
            let t = b(1)?;
            Pat::stack_all(
                (0..n(0)?.max(0.0) as i32).map(|i| call_pat(&a[2], &[V::Pat(p.late(t * Frac(i as i128, 1))), V::Num(i as f64)])).collect(),
            )
        }
        "applyN" => {
            let mut p = p.clone();
            for _ in 0..n(0)?.max(0.0) as i32 {
                p = f(1, &p)
            }
            p
        }
        "plyWith" | "plywith" => {
            let (k, g) = (b(0)?, a[1].clone());
            p.squeeze_join(move |v| {
                let mut x = Pat::pure(v.clone());
                let mut o = vec![];
                for _ in 0..k.floor_time().0 {
                    o.push(x.clone());
                    x = put(&g, &x)
                }
                Pat::slowcat(o).fast(k)
            })
            .with_steps(p.to_num.map(|h| h * k))
        }
        "plyForEach" | "plyforeach" => {
            let (k, g) = (b(0)?, a[1].clone());
            p.squeeze_join(move |v| {
                let x = Pat::pure(v.clone());
                let mut o = vec![x.clone()];
                o.extend((1..k.floor_time().0).map(|i| call_pat(&g, &[V::Pat(x.clone()), V::Num(i as f64)])));
                Pat::slowcat(o).fast(k)
            })
            .with_steps(p.to_num.map(|h| h * k))
        }
        "iter" => p.iter(b(0)?, false),
        "iterBack" | "iterback" => p.iter(b(0)?, true),
        "repeatCycles" => p.loop_stmt(b(0)?),
        "chunk" | "slowchunk" | "slowChunk" => chunk(true, false)?,
        "chunkBack" | "chunkback" => chunk(false, false)?,
        "fastchunk" | "fastChunk" => chunk(true, true)?,
        "chunkinto" | "chunkInto" | "chunkbackinto" | "chunkBackInto" => {
            let mut v = vec![pure_bool(true)];
            v.extend((1..n(0)? as usize).map(|_| pure_bool(false)));
            let r = Pat::sequence(v);
            into(if name.to_lowercase().contains("back") { r.iter(b(0)?, false).early(ONE) } else { r.iter(b(0)?, true) }, a[1].clone())
        }
        "bypass" => {
            if n(0)?.trunc() != 0.0 {
                Pat::silence()
            } else {
                p.clone()
            }
        }
        "ribbon" | "rib" => ribbon(p, b(0)?, b(1)?),
        "filter" => {
            let g = a[0].clone();
            p.keep(move |h| {
                call(&g, &[hap_v(h)])
                    .unwrap_or_else(|e| {
                        fail(e);
                        V::Undef
                    })
                    .truthy()
            })
        }
        "filterWhen" => {
            let g = a[0].clone();
            p.keep(move |h| {
                call(&g, &[V::Num(h.whole.unwrap_or(h.part).0.f())])
                    .unwrap_or_else(|e| {
                        fail(e);
                        V::Undef
                    })
                    .truthy()
            })
        }
        "within" => {
            let (x, y) = (n(0)?, n(1)?);
            let inner = move |h: &Hap| {
                let t = h.whole.unwrap_or(h.part).0.rest_of().f();
                t >= x && t <= y
            };
            Pat::stack_all(vec![f(2, &p.keep(inner)), p.keep(move |h| !inner(h))])
        }
        "pace" | "steps" => p.pace(b(0)?),
        "take" | "s_add" => fetch(p, b(0)?),
        "drop" | "s_sub" => match p.to_num {
            None => Pat::during(ZERO),
            Some(k) => {
                let i = b(0)?;
                if i < ZERO { fetch(p, k + i) } else { fetch(p, ZERO - (k - i)) }
            }
        },
        "extend" | "s_extend" => {
            let k = b(0)?;
            p.fast(k).with_steps(p.to_num.map(|h| h * k))
        }
        "replicate" => {
            let k = b(0)?;
            p.loop_stmt(k).fast(k).with_steps(p.to_num.map(|h| h * k))
        }
        "expand" | "s_expand" => {
            let k = b(0)?;
            p.clone().with_steps(p.to_num.map(|h| h * k))
        }
        "contract" | "s_contract" => {
            let k = b(0)?;
            p.clone().with_steps(p.to_num.map(|h| h / k))
        }
        "shrink" | "s_taper" => {
            if p.to_num.is_none() {
                Pat::during(ZERO)
            } else {
                taper_list(tapered(p, &a[0]))
            }
        }
        "grow" => {
            if p.to_num.is_none() {
                Pat::during(ZERO)
            } else {
                let mut v = tapered(p, &V::Num(-n(0)?));
                v.reverse();
                taper_list(v)
            }
        }
        "beat" => {
            let (t, d) = (n(0)?, n(1)?);
            let t = Frac::from_val(t.rem_euclid(d));
            let d = Frac::from_val(d);
            p.unwrap_pat(move |v| Pat::pure(v.clone()).compress(t / d, (t + ONE) / d))
        }
        "shuffle" | "scramble" => {
            let k = n(0)? as i128;
            let kb = Frac(k, 1);
            let i = if name == "shuffle" { sg::randrun(k) } else { sg::irand(k as f64).segment(kb) };
            let v: Vec<Pat> = (0..k).map(|i| p.zoom(Frac(i, 1) / kb, Frac(i + 1, 1) / kb).loop_stmt(kb).fast(kb)).collect();
            i.unwrap_pat(move |i| v.get(i.num().unwrap_or(0.0) as usize).cloned().unwrap_or(Pat::silence()))
        }
        "seed" => {
            let k = n(0)?;
            sg::seed_of(p, move |_| k)
        }
        "degradeByWith" => sg::thin_out(p, &q(0), n(1)?),
        "degradeBy" => sg::thin_out(p, &sg::rand(), n(0)?),
        "degrade" => sg::thin_out(p, &sg::rand(), 0.5),
        "undegradeBy" | "undegrade" => sg::thin_out(p, &can_change(&sg::rand(), |r| 1.0 - r), if a.is_empty() { 0.5 } else { n(0)? }),
        "sometimesBy" => {
            let x = n(0)?;
            Pat::stack_all(vec![sg::thin_out(p, &sg::rand(), x), f(1, &sg::thin_out(p, &can_change(&sg::rand(), |r| 1.0 - r), 1.0 - x))])
                .single()
        }
        "sometimes" => sometimes_by(0.5)?.single(),
        "often" => sometimes_by(0.75)?.single(),
        "rarely" => sometimes_by(0.25)?.single(),
        "almostNever" => sometimes_by(0.1)?.single(),
        "almostAlways" => sometimes_by(0.9)?.single(),
        "never" => p.clone(),
        "always" => f(0, p),
        "someCyclesBy" | "someCycles" => {
            let (x, i) = if name == "someCycles" { (0.5, 0) } else { (n(0)?, 1) };
            Pat::stack_all(vec![
                sg::thin_out(p, &sg::rand().segment(ONE), x),
                f(i, &sg::thin_out(p, &can_change(&sg::rand(), |r| 1.0 - r).segment(ONE), 1.0 - x)),
            ])
            .single()
        }
        "smooth" => sg::smooth(p),
        "pick" | "pickmod" => pick_from(&a[0], p, name != "pick")?.unwrap_pat(as_pat),
        "pickF" | "pickmodF" => {
            let (i, p2) = (pick_from(&a[1], &q(0), name != "pickF")?, p.clone());
            i.unwrap_pat(move |g| {
                if let V::Pat(g) = g {
                    let p = p2.clone();
                    g.unwrap_pat(move |g| put(g, &p))
                } else {
                    Pat::silence()
                }
            })
        }
        "pickOut" | "pickmodOut" => pick_from(&a[0], p, name != "pickOut")?.bind_join(Join::Outer, as_pat),
        "pickRestart" | "pickmodRestart" => pick_from(&a[0], p, name != "pickRestart")?.write_back(true, as_pat),
        "pickReset" | "pickmodReset" => pick_from(&a[0], p, name != "pickReset")?.write_back(false, as_pat),
        "inhabit" | "pickSqueeze" => pick_from(&a[0], p, false)?.squeeze_join(as_pat),
        "inhabitmod" | "pickmodSqueeze" => pick_from(&a[0], p, true)?.squeeze_join(as_pat),
        "euclid" => euclid(n(0)? as i64, n(1)? as i64, 0, p),
        "bjork" => {
            let l = sequence(&a[0]);
            let g = |i: usize| l.get(i).and_then(to_num);
            let k = g(0).ok_or("bjork needs [pulses, steps, rotation]")?;
            euclid(k as i64, g(1).unwrap_or(k) as i64, g(2).unwrap_or(0.0) as i64, p)
        }
        "euclidrot" | "euclidRot" => euclid(n(0)? as i64, n(1)? as i64, n(2)? as i64, p),
        "euclidLegato" => euclid(n(0)? as i64, -n(1)? as i64, 0, p),
        "euclidLegatoRot" => euclid(n(0)? as i64, -n(1)? as i64, n(2)? as i64, p),
        "euclidish" | "eish" => {
            let (k, m) = (n(0)? as i64, n(1)? as i64);
            let v: Vec<V> = bjorklund(k, m).into_iter().map(V::Bool).collect();
            p.struct_(&morph(&v, &vec![V::Bool(true); k.max(0) as usize], b(2)?)).with_steps(Some(Frac(m as i128, 1)))
        }
        "adsr" => {
            let l = sequence(&a[0]);
            let g = |i: usize| l.get(i).cloned().unwrap_or(V::Undef);
            tag(&[("attack", g(0)), ("decay", g(1)), ("sustain", g(2)), ("release", g(3))])
        }
        "ad" => {
            let l = sequence(&a[0]);
            set_control(&set_control(p, "attack", l[0].clone()), "decay", l.get(1).unwrap_or(&l[0]).clone())
        }
        "ds" => {
            let l = sequence(&a[0]);
            tag(&[("decay", l[0].clone()), ("sustain", l.get(1).cloned().unwrap_or(V::Num(0.0)))])
        }
        "ar" => {
            let l = sequence(&a[0]);
            tag(&[("attack", l[0].clone()), ("release", l.get(1).unwrap_or(&l[0]).clone())])
        }
        "control" | "sysex" => {
            let l = sequence(&a[0]);
            let (x, y) = if name == "control" { ("ccn", "ccv") } else { ("sysexid", "sysexdata") };
            set_control(&set_control(p, x, l[0].clone()), y, l.get(1).cloned().unwrap_or(V::Undef))
        }
        "as" => {
            let k: Vec<String> = sequence(&a[0]).iter().map(|x| controls::canonical(&x.text())).collect();
            p.map(move |v| {
                let v = if let V::List(l) = &v { (**l).clone() } else { vec![v] };
                V::Obj(Rc::new(k.iter().zip(v).map(|(k, v)| (k.as_str(), v)).collect()))
            })
        }
        "scrub" => {
            let p = p.clone();
            q(0).bind_join(Join::Outer, move |v| {
                let (x, y) =
                    if let V::List(l) = v { (l[0].clone(), l.get(1).cloned().unwrap_or(V::Num(1.0))) } else { (v.clone(), V::Num(1.0)) };
                set_control(
                    &combine(&set_control(&p, "begin", x), "mul", "in", &Pat::pure(Obj::construct([("speed", y)]))),
                    "clip",
                    V::Num(1.0),
                )
            })
        }
        "hurry" => combine(&p.fast(b(0)?), "mul", "in", &Pat::pure(Obj::construct([("speed", a[0].clone())]))),
        "juxBy" | "juxby" => jux(n(0)?, &a[1]),
        "jux" => jux(1.0, &a[0]),
        "juxFlipBy" | "juxflipby" | "fluxBy" | "fluxby" | "juxFlip" | "juxflip" | "flux" => {
            let (x, g) = if a.len() == 1 { (1.0, 0) } else { (n(0)?, 1) };
            let (m, h) = (jux(x, &a[g]), jux(-x, &a[g]));
            Pat::slowcat(vec![pure_bool(true), pure_bool(false)]).unwrap_pat(move |v| if v.truthy() { m.clone() } else { h.clone() })
        }
        "echo" => echo(n(0)?, n(1)?, n(2)?),
        "stut" => echo(n(0)?, n(2)?, n(1)?),
        "hsla" => tag(&[("color", V::str(&format!("hsla({}turn,{}%,{}%,{})", n(0)?, n(1)? * 100.0, n(2)? * 100.0, n(3)?)))]),
        "hsl" => tag(&[("color", V::str(&format!("hsl({}turn,{}%,{}%)", n(0)?, n(1)? * 100.0, n(2)? * 100.0)))]),
        "chop" => {
            let k = n(0)? as i64;
            p.squeeze_join(move |v| {
                Pat::sequence(
                    tokenize(k)
                        .into_iter()
                        .map(|(x, y)| {
                            Pat::pure(write_out(v, "chop", |o| {
                                let (b, e) = match (opt_num(o, "begin"), opt_num(o, "end")) {
                                    (Some(b), Some(e)) => (b + x * (e - b), b + y * (e - b)),
                                    _ => (x, y),
                                };
                                o.insert("begin", V::Num(b));
                                o.insert("end", V::Num(e))
                            }))
                        })
                        .collect(),
                )
            })
            .with_steps(p.to_num.map(|h| h * Frac(k as i128, 1)))
        }
        "striate" => {
            let k = n(0)? as i64;
            let s = Pat::slowcat(
                tokenize(k).into_iter().map(|(x, y)| Pat::pure(Obj::construct([("begin", V::Num(x)), ("end", V::Num(y))]))).collect(),
            );
            combine(p, "set", "in", &s).fast(b(0)?).with_steps(p.to_num.map(|h| h * Frac(k as i128, 1)))
        }
        "loopAt" | "loopat" => {
            let k = n(0)?;
            let (p2, k2) = (p.clone(), p.to_num.map(|h| h / Frac::from_val(k)));
            Pat::new(move |s| {
                let c = CPS.get();
                let q = set_control(&set_control(&p2, "speed", V::Num(1.0 / k * c)), "unit", V::str("c")).slow(Frac::from_val(k));
                q.query(s.0, s.1)
            })
            .with_steps(k2)
        }
        "loopAtCps" | "loopatcps" => loop_at(n(0)?, n(1)?)?,
        "slice" => slice(&q(0), &q(1), p),
        "splice" => slice(&q(0), &q(1), p)
            .haps(|h| {
                h.into_iter()
                    .map(|h| {
                        let l = length(&h);
                        Hap {
                            v: write_out(&h.v, "splice", |o| {
                                if !o.contains_key("speed") {
                                    let s = CPS.get() / opt_num(o, "_slices").unwrap_or(f64::NAN) / l;
                                    o.insert("speed", V::Num(s))
                                }
                                if !o.contains_key("unit") {
                                    o.insert("unit", V::str("c"))
                                }
                            }),
                            ..h
                        }
                    })
                    .collect()
            })
            .with_steps(q(1).to_num),
        "fit" => p.haps(|h| {
            h.into_iter()
                .map(|h| {
                    let l = length(&h);
                    Hap {
                        v: write_out(&h.v, "fit", |o| {
                            let d = opt_num(o, "end").unwrap_or(1.0) - opt_num(o, "begin").unwrap_or(0.0);
                            o.insert("speed", V::Num(CPS.get() / l * d));
                            o.insert("unit", V::str("c"))
                        }),
                        ..h
                    }
                })
                .collect()
        }),
        "timeline" => {
            let p2 = p.clone();
            q(0).haps(|h| {
                h.into_iter()
                    .map(|h| {
                        let t = h.whole.unwrap_or(h.part).0;
                        Hap { v: if h.v.num() == Some(0.0) { V::Num(0.0) } else { V::Num(t.f()) }, whole: None, ..h }
                    })
                    .collect()
            })
            .unwrap_pat(move |t| p2.late(Frac::from_val(t.num().unwrap_or(0.0))))
            .with_steps(p.to_num)
        }
        "transpose" | "trans" => scales::transpose(&a[0], p),
        "scaleTranspose" | "scaleTrans" | "strans" => scales::scale_transpose(&a[0], p),
        "scale" => scales::scale(&a[0], p),
        "voicings" => {
            let d = a[0].text();
            p.bind_join(Join::Outer, move |v| scales::voicings(&d, v))
        }
        "rootNotes" => {
            let o = a[0].clone();
            p.map(move |v| scales::root_notes(&o, &v))
        }
        "voicing" => p.bind_join(Join::Outer, scales::voicing),
        _ => {
            let _ = w;
            return Err(format!("{name} is empty"));
        }
    })
}
/// Wraps with a single value of unknown length (splits like Strudel's reify(x).fmap(…).innerJoin())
trait Event {
    fn single(self) -> Pat;
}
impl Event for Pat {
    fn single(self) -> Pat {
        self.split_cycles().with_steps(None)
    }
}
fn ribbon(p: &Pat, o: Frac, c: Frac) -> Pat {
    let p = p.early(o);
    Pat::pure(V::Num(1.0)).slow(c).write_back(true, move |_| p.clone())
}
fn fetch(p: &Pat, i: Frac) -> Pat {
    let Some(k) = p.to_num else { return Pat::during(ZERO) };
    if k <= ZERO || i == ZERO {
        return Pat::during(ZERO);
    }
    let is_back = i < ZERO;
    let r = (if is_back { ZERO - i } else { i }) / k;
    if r >= ONE {
        p.clone()
    } else if is_back {
        p.zoom(ONE - r, ONE)
    } else {
        p.zoom(ZERO, r)
    }
}
fn bite(p: &Pat, n: &Pat, i: &Pat) -> Pat {
    let p = p.clone();
    i.join_with(n, false, |i, n| Some(V::list(vec![i.clone(), n.clone()]))).squeeze_join(move |v| {
        let V::List(l) = v else { return Pat::silence() };
        let (i, n) = (Frac::from_val(l[0].num().unwrap_or(0.0)), Frac::from_val(l[1].num().unwrap_or(1.0)));
        if n == ZERO {
            return Pat::silence();
        }
        let a = (i / n).rest_of();
        p.zoom(a, a + ONE / n)
    })
}
/// Collects notes that sound together into one array
fn collect_params(p: &Pat) -> Pat {
    p.haps(|h| {
        let mut o: Vec<Vec<Hap>> = vec![];
        for h in h {
            match o.iter_mut().find(|g| g[0].whole == h.whole) {
                Some(g) => g.push(h),
                None => o.push(vec![h]),
            }
        }
        o.into_iter().map(|g| Hap { v: V::list(g.iter().map(hap_v).collect()), ..g[0].clone() }).collect()
    })
}
// ---------- finding functions by name ----------
/// With arguments missing, gives a function that waits for the rest, so that every(4, rev) and fast(2) can be passed on before they get a pattern
fn curry(n: &str, k: usize, f: Builder1, before: Vec<V>) -> V {
    let name = n.to_string();
    V::tuple_fn(&format!("=>{}", k - before.len()), move |a| {
        let mut v = before.clone();
        v.extend(a.iter().cloned());
        if v.len() >= k {
            v.truncate(k);
            f(&v)
        } else {
            Ok(curry(&name, k, f.clone(), v))
        }
    })
}
fn pf(v: Pat) -> R<V> {
    Ok(V::Pat(v))
}
fn weights(a: &[V]) -> R<Vec<(Option<Frac>, Pat)>> {
    a.iter()
        .map(|x| {
            Ok(if let V::List(l) = x {
                (l.first().filter(|v| !matches!(v, V::Undef)).map(frac).transpose()?, exists(l, 1, "stepcat")?.pat()?)
            } else {
                let p = x.pat()?;
                (Some(p.to_num.unwrap_or(ONE)), p)
            })
        })
        .collect()
}
fn poly_steps(a: &[V]) -> R<Pat> {
    let v = weights(a)?;
    let k = if v.len() == 1 { v[0].0 } else { None };
    let p = Pat::poly_steps(v);
    Ok(if k.is_some() { p.with_steps(k) } else { p })
}
/// Stacks patterns with different numbers of steps, aligned to the longest. align: 0 = left, 1 = right, 2 = centre
fn align_steps(v: Vec<Pat>, align: u8) -> Pat {
    if v.len() < 2 {
        return v.into_iter().next().unwrap_or(Pat::silence());
    }
    let k = v.iter().filter_map(|p| p.to_num).max().unwrap_or(ONE);
    Pat::stack_all(
        v.into_iter()
            .map(|p| {
                let z = k - p.to_num.unwrap_or(ONE);
                if z == ZERO {
                    return p;
                }
                let a = |z: Frac| (Some(z), Pat::during(z));
                let h = z / Frac(2, 1);
                let p = (Some(p.to_num.unwrap_or(ONE)), p);
                Pat::poly_steps(match align {
                    0 => vec![p, a(z)],
                    1 => vec![a(z), p],
                    _ => vec![a(h), p, a(h)],
                })
            })
            .collect(),
    )
}
fn legato_run(v: &V) -> R<(Pat, usize)> {
    match v {
        V::List(l) if l.is_empty() => Ok((Pat::silence(), 0)),
        V::List(l) if l.len() == 1 => legato_run(&l[0]),
        V::List(l) => Ok((Pat::sequence(l.iter().map(|x| legato_run(x).map(|x| x.0)).collect::<R<Vec<_>>>()?), l.len())),
        v => Ok((v.pat()?, 1)),
    }
}
fn polymeter(a: &[V]) -> R<Pat> {
    if !matches!(a.first(), Some(V::List(_))) {
        return Ok(Pat::polymeter(pats(a)?));
    }
    let v = a.iter().map(legato_run).collect::<R<Vec<_>>>()?;
    let k = v[0].1;
    Ok(Pat::stack_all(
        v.into_iter().filter(|x| x.1 > 0).map(|(p, n)| if n == k { p } else { p.fast(Frac::new(k as i128, n as i128)) }).collect(),
    ))
}
fn zip(v: Vec<Pat>) -> Pat {
    let v: Vec<Pat> = v.into_iter().filter(|p| p.to_num.is_some()).collect();
    let Some(k) = lcm(v.iter().map(|p| p.to_num)) else { return Pat::silence() };
    Pat::slowcat(v.iter().map(|p| p.slow(p.to_num.unwrap())).collect()).fast(k).with_steps(Some(k))
}
fn stepalt(a: &[V]) -> R<Pat> {
    let g = a.iter().map(|x| list_of(x)?.iter().map(|x| x.pat()).collect::<R<Vec<Pat>>>()).collect::<R<Vec<_>>>()?;
    let k = lcm(g.iter().map(|x| Some(Frac(x.len() as i128, 1)))).unwrap_or(ZERO).0 as usize;
    let mut v = vec![];
    for i in 0..k {
        for x in &g {
            let p = x[i % x.len()].clone();
            if p.to_num.is_some_and(|k| k > ZERO) {
                v.push((p.to_num, p))
            }
        }
    }
    let sum = v.iter().fold(ZERO, |a, x| a + x.0.unwrap());
    Ok(Pat::poly_steps(v).with_steps(Some(sum)))
}
fn tour(p: &Pat, m: &[Pat]) -> Pat {
    let mut v = vec![];
    for i in 0..m.len() {
        v.extend(m[..m.len() - i].iter().cloned());
        v.push(p.clone());
        v.extend(m[m.len() - i..].iter().cloned())
    }
    v.push(p.clone());
    v.extend(m.iter().cloned());
    Pat::poly_steps(v.into_iter().map(|p| (Some(p.to_num.unwrap_or(ONE)), p)).collect())
}
/// Picks from [value, weight] pairs by weight
fn weighted_pick(r: &Pat, a: &[V], t: Join) -> R<Pat> {
    let mut sum = Pat::pure(V::Num(0.0));
    let (mut v, mut w) = (vec![], vec![]);
    for x in a {
        let V::List(l) = x else { return Err("expected [value, weight]".into()) };
        v.push(exists(l, 0, "wchoose")?.pat()?);
        sum = combine(&sum, "add", "in", &exists(l, 1, "wchoose")?.pat()?);
        w.push(sum.clone())
    }
    let mut wp = Pat::pure(V::list(vec![]));
    for p in w {
        wp = wp.join_mix(&p, |a, b| {
            let V::List(l) = a else { return None };
            let mut l = (**l).clone();
            l.push(b.clone());
            Some(V::list(l))
        })
    }
    Ok(r.bind_join(Join::Mix, move |r| {
        let v = v.clone();
        wp.join_with(&combine(&sum, "mul", "in", &Pat::pure(r.clone())), false, move |w, f| {
            let (V::List(w), f) = (w, f.num()?) else { return None };
            w.iter().position(|x| x.num().is_some_and(|x| x > f)).map(|i| V::Pat(v[i].clone()))
        })
    })
    .bind_join(t, as_pat))
}
fn base(n: &Pat, b: &Pat, d: &Pat) -> Pat {
    let (n, b) = (n.clone(), b.clone());
    d.squeeze_join(move |d| {
        let (n, d) = (n.clone(), d.num().unwrap_or(0.0));
        b.squeeze_join(move |b| {
            let b = b.num().unwrap_or(10.0);
            n.squeeze_join(move |v| {
                let mut v = v.num().unwrap_or(0.0);
                let mut o = vec![];
                while v > 0.0 && b > 1.0 {
                    o.insert(0, V::Num(v % b));
                    v = (v / b).floor()
                }
                if d > 0.0 && o.len() as f64 > d {
                    o = o.split_off(o.len() - d as usize)
                }
                Pat::sequence(o.into_iter().map(Pat::pure).collect())
            })
        })
    })
}
fn xfade(a: &Pat, pos: &Pat, b: &Pat) -> Pat {
    let g = |is_back: bool| {
        can_change(pos, move |v| {
            let p = if is_back { 1.0 - v } else { v };
            if p < 0.5 { 1.0 } else { 1.0 - (p - 0.5) / 0.5 }
        })
        .map(|v| Obj::construct([("gain", v)]))
    };
    Pat::stack_all(vec![combine(a, "mul", "in", &g(false)), combine(b, "mul", "in", &g(true))])
}
const SHAPES: [&str; 8] = ["soft", "hard", "cubic", "diode", "asym", "fold", "sinefold", "chebyshev"];
fn distortion(n: &str, a: &V, p: Option<&Pat>) -> R<Pat> {
    let n = V::str(n);
    let q = a.pat()?.map(move |v| {
        let mut l = if let V::List(l) = &v { (**l).clone() } else { vec![v, V::Num(1.0)] };
        l.push(n.clone());
        V::list(l)
    });
    each_control(search("distort").unwrap(), &p.cloned().unwrap_or(Pat::pure(Obj::construct([]))), Some(&V::Pat(q)))
}
/// samples({…}), samples('github:…'), samples('https://….json')
fn samples(a: &[V], frame: usize) -> R<V> {
    let v = sample_map(a, frame)?;
    register_clips(v);
    Ok(V::Undef)
}
/// The recordings listed there
fn sample_map(a: &[V], frame: usize) -> R<Vec<(String, f64, Clip)>> {
    let gh = |b: &str, k: &str| {
        let b = b.strip_prefix("bubo:").map_or(b.to_string(), |r| format!("github:Bubobubobubobubo/dough-{r}"));
        b.strip_prefix("github:").map_or(b.clone(), |p| {
            let v: Vec<&str> = p.trim_end_matches('/').split('/').collect();
            let mut w = vec![v[0], v.get(1).unwrap_or(&"samples"), v.get(2).unwrap_or(&"main")];
            w.extend(v.iter().skip(3));
            format!("https://raw.githubusercontent.com/{}/{k}", w.join("/"))
        })
    };
    let (o, origin) = match exists(a, 0, "samples")? {
        V::Obj(o) => (o.clone(), String::new()),
        V::Str(s) => {
            let u = gh(s, "strudel.json");
            let t = if u.starts_with("http") {
                String::from_utf8_lossy(&assets::fetch_url(&u)?).into_owned()
            } else {
                std::fs::read_to_string(&u).map_err(|_| format!("samples: cannot read {u}"))?
            };
            let V::Obj(o) = json(&t).map_err(|e| format!("samples: cannot read {u}: {e}"))? else {
                return Err(format!("samples: {u} is not a valid sample map"));
            };
            let b = u.rsplit_once('/').map_or(String::new(), |x| format!("{}/", x.0));
            (o, b)
        }
        v => return Err(format!("samples does not accept {}", v.text())),
    };
    let mut base_url = match (a.get(1), o.get("_base")) {
        (Some(V::Str(b)), _) => b.to_string(),
        (_, Some(b)) => b.text(),
        _ => origin,
    };
    let mut v = vec![];
    for (n, x) in o.iter().filter(|x| &**x.0 != "_base") {
        if let V::Obj(z) = x
            && let Some(b) = z.get("_base")
        {
            base_url = b.text()
        }
        let b = gh(&base_url, "");
        let mut put = |k: f64, x: &V| -> R<()> {
            for f in list_of(x)? {
                let V::Str(f) = &f else { return Err(format!("samples: expected a file name but got {}", f.text())) };
                let r =
                    assets::unwrap_pat(&if f.starts_with("blob:") || f.starts_with("data:") { f.to_string() } else { format!("{b}{f}") })
                        .map_err(|e| format!("samples: \"{n}\": {e}"))?;
                let frame = if frame == 0 && n.starts_with("wt_") { 2048 } else { frame };
                v.push((n.to_lowercase(), k, if frame > 0 { r.table(frame) } else { r }))
            }
            Ok(())
        };
        if let V::Obj(z) = x {
            for (k, x) in z.iter().filter(|x| !x.0.starts_with('_')) {
                put(pitch_num(k).ok_or(format!("cannot read the pitch {k}"))?, x)?
            }
        } else {
            put(36.0, x)?
        }
    }
    Ok(v)
}
fn register_clips(v: Vec<(String, f64, Clip)>) {
    SAMPLE_LIB.with_borrow_mut(|r| {
        for x in &v {
            if !x.2.p.starts_with("http") && !x.2.p.starts_with("blob:") && !r.file.contains(&x.2.p) {
                r.file.push(x.2.p.clone())
            }
        }
        let name: std::collections::HashSet<&String> = v.iter().map(|x| &x.0).collect();
        r.sound.retain(|x| !name.contains(&x.0));
        r.sound.extend(v)
    })
}
/// The recordings strudel.cc loads by default. Names that are not in the score's samples are looked up here in order
const FIRST_MAPS: [&str; 8] = [
    "tidalcycles/uzu-drumkit/main/strudel",
    "felixroos/dough-samples/main/tidal-drum-machines",
    "felixroos/dough-samples/main/piano",
    "felixroos/dough-samples/main/vcsl",
    "tidalcycles/uzu-wavetables/main/strudel",
    "felixroos/dough-samples/main/mridangam",
    "felixroos/dough-samples/main/Dirt-Samples",
    "felixroos/dough-samples/main/EmuSP12",
];
/// The name that was looked up and its real name (as when RolandTR909 is written TR909)
pub fn find_sounds(expect: &std::collections::BTreeSet<String>) -> R<HashMap<String, String>> {
    let gh = "https://raw.githubusercontent.com/";
    let mut o = HashMap::new();
    if expect.is_empty() {
        return Ok(o);
    }
    if crate::host::WASM {
        let mut u: Vec<String> = FIRST_MAPS.iter().map(|x| format!("{gh}{x}.json")).collect();
        u.push(format!("{gh}todepond/samples/main/tidal-drum-machines-alias.json"));
        crate::host::want_all(&u);
    }
    let mut extra = vec![];
    if expect.iter().any(|x| x.contains('_'))
        && let Ok(t) = assets::fetch_url(&format!("{gh}todepond/samples/main/tidal-drum-machines-alias.json"))
        && let Ok(V::Obj(m)) = json(&String::from_utf8_lossy(&t))
    {
        for (k, b) in m.iter() {
            for b in list_of(b)? {
                extra.push((b.text().to_lowercase() + "_", k.to_lowercase() + "_"))
            }
        }
    }
    let whole_or_part: Vec<(String, String)> = expect
        .iter()
        .map(|x| (x.clone(), extra.iter().find_map(|(b, k)| x.strip_prefix(b.as_str()).map(|r| format!("{k}{r}"))).unwrap_or(x.clone())))
        .collect();
    for u in FIRST_MAPS {
        if o.len() == expect.len() {
            break;
        }
        let m = sample_map(&[V::str(&format!("{gh}{u}.json"))], 0)?;
        for (x, h) in &whole_or_part {
            if o.contains_key(x) {
                continue;
            }
            for h in [x, h] {
                let q: Vec<_> = m.iter().filter(|y| y.0 == *h).cloned().collect();
                if !q.is_empty() {
                    register_clips(q);
                    o.insert(x.clone(), h.clone());
                    break;
                }
            }
        }
    }
    Ok(o)
}
/// The three whose first argument is the settings and whose second is a number, such as lfo
const MOD_KINDS: [&str; 3] = ["lfo", "env", "bmod"];
/// Names that can be used anywhere in a score
pub fn name(n: &str) -> Option<V> {
    if let Some(ks) = search(n) {
        return Some(V::tuple_fn(n, move |a| {
            let v = a.first().cloned().unwrap_or(V::Undef);
            match a.get(1) {
                Some(p) => pf(each_control(ks.clone(), &p.pat()?, Some(&v))?),
                None => pf(v.pat()?.map({
                    let ks = ks.clone();
                    move |v| control_map(&ks, v)
                })),
            }
        }));
    }
    if let Some(h) = table(n) {
        let (k, name) = (h.params, n.to_string());
        return Some(curry(
            n,
            k,
            Rc::new(move |a| {
                if name == "pick"
                    && let V::List(_) = a[1]
                {
                    return pf(run_method(&name, &h, &[a[1].clone()], &a[0].pat()?)?);
                }
                pf(run_method(&name, &h, &a[..k - 1], &a[k - 1].pat()?)?)
            }),
            vec![],
        ));
    }
    if ARITH.contains(&n) || ["struct", "mask", "superimpose"].contains(&n) || (n.ends_with("Bind") || n == "bind" || n == "withValue") {
        let name = n.to_string();
        return Some(curry(
            n,
            2,
            Rc::new(move |a| {
                let x = if name == "superimpose" { list_of(&a[0])? } else { vec![a[0].clone()] };
                method(&V::Pat(a[1].pat()?), &name, &x)
            }),
            vec![],
        ));
    }
    if let Some(p) = sg::new_buffer(n) {
        return Some(V::Pat(p));
    }
    if SHAPES.contains(&n) {
        let name = n.to_string();
        return Some(V::tuple_fn(n, move |a| {
            pf(distortion(&name, exists(a, 0, &name)?, a.get(1).map(|p| p.pat()).transpose()?.as_ref())?)
        }));
    }
    if let Some(e) = explain(n) {
        return Some(V::tuple_fn(n, move |_| Err(e.clone())));
    }
    let f = |f: fn(&[V]) -> R<V>| Some(V::tuple_fn(n, f));
    let wrap_fn = |f: fn(&[V]) -> R<Pat>| Some(V::tuple_fn(n, move |a| pf(f(a)?)));
    match n {
        "silence" => Some(V::Pat(Pat::silence())),
        "nothing" => Some(V::Pat(Pat::during(ZERO))),
        "gap" => wrap_fn(|a| Ok(Pat::during(frac(exists(a, 0, "gap")?)?))),
        "pure" => wrap_fn(|a| Ok(Pat::pure(a.first().cloned().unwrap_or(V::Undef)))),
        "steady" => wrap_fn(|a| {
            let v = a.first().cloned().unwrap_or(V::Undef);
            Ok(Pat::new_buffer(move |_| v.clone()))
        }),
        "m" | "h" => wrap_fn(|a| if let V::Str(s) = exists(a, 0, "m")? { mini(s) } else { a[0].pat() }),
        "mini" => {
            wrap_fn(|a| Ok(Pat::sequence(a.iter().map(|x| if let V::Str(s) = x { mini(s) } else { x.pat() }).collect::<R<Vec<_>>>()?)))
        }
        "reify" => wrap_fn(|a| exists(a, 0, "reify")?.pat()),
        "slider" => wrap_fn(|a| exists(a, 0, "slider")?.pat()),
        "signal" => wrap_fn(|a| {
            let g = exists(a, 0, "signal")?.clone();
            Ok(Pat::new_buffer(move |t| {
                call(&g, &[V::Num(t.f())]).unwrap_or_else(|e| {
                    fail(e);
                    V::Undef
                })
            }))
        }),
        "stack" | "polyrhythm" | "pr" => wrap_fn(|a| Ok(Pat::stack_all(pats(a)?))),
        "cat" | "slowcat" => wrap_fn(|a| Ok(Pat::slowcat(pats(a)?))),
        "slowcatPrime" => wrap_fn(|a| Ok(Pat::slowcat_prime(pats(a)?))),
        "seq" | "sequence" | "fastcat" => wrap_fn(|a| Ok(Pat::sequence(pats(a)?))),
        "stackLeft" => wrap_fn(|a| Ok(align_steps(pats(a)?, 0))),
        "stackRight" => wrap_fn(|a| Ok(align_steps(pats(a)?, 1))),
        "stackCenter" | "stackCentre" => wrap_fn(|a| Ok(align_steps(pats(a)?, 2))),
        "stackRepeat" => wrap_fn(|a| stack_mode("repeat", pats(a)?)),
        "stackBy" => wrap_fn(|a| {
            let v = pats(&a[1.min(a.len())..])?;
            let k = v.iter().filter_map(|p| p.to_num).max();
            Ok(exists(a, 0, "stackBy")?
                .pat()?
                .squeeze_join(move |b| {
                    stack_mode(&b.text(), v.clone()).unwrap_or_else(|e| {
                        fail(e);
                        Pat::silence()
                    })
                })
                .with_steps(k))
        }),
        "polymeter" | "pm" | "s_polymeter" => wrap_fn(polymeter),
        "stepcat" | "timecat" | "timeCat" | "s_cat" => wrap_fn(poly_steps),
        "stepalt" | "s_alt" => wrap_fn(stepalt),
        "zip" | "s_zip" => wrap_fn(|a| Ok(zip(pats(a)?))),
        "tour" | "s_tour" => wrap_fn(|a| Ok(tour(&exists(a, 0, "tour")?.pat()?, &pats(&a[1..])?))),
        "shrinklist" | "growlist" | "s_taperlist" => {
            let name = n.to_string();
            Some(V::tuple_fn(n, move |a| method(&V::Pat(exists(a, 1, &name)?.pat()?), &name, &a[..1])))
        }
        "arrange" => wrap_fn(|a| {
            let mut v = vec![];
            let mut sum = ZERO;
            for x in a {
                let V::List(l) = x else { return Err("arrange needs [bars, pattern]".into()) };
                let n = frac(exists(l, 0, "arrange")?)?;
                sum = sum + n;
                v.push((n, exists(l, 1, "arrange")?.pat()?.fast(n)))
            }
            LENGTH.set(Some(sum.f()));
            if v.is_empty() {
                return Ok(Pat::silence());
            }
            Ok(Pat::arranged(v).slow(sum))
        }),
        "seqPLoop" => wrap_fn(|a| {
            let (mut sum, mut v) = (ZERO, vec![]);
            for x in a {
                let V::List(l) = x else { return Err("seqPLoop needs [start, stop, pattern]".into()) };
                let (s, e, p) = if l.len() == 2 {
                    (sum, frac(&l[0])?, l[1].pat()?)
                } else {
                    (frac(exists(l, 0, "seqPLoop")?)?, frac(exists(l, 1, "seqPLoop")?)?, exists(l, 2, "seqPLoop")?.pat()?)
                };
                sum = e;
                v.push((s, e, p))
            }
            Ok(Pat::stack_all(v.into_iter().map(|(s, e, p)| Pat::pure(V::Pat(p)).compress(s / sum, e / sum)).collect())
                .slow(sum)
                .unwrap_pat(as_pat))
        }),
        "ref" => wrap_fn(|a| {
            let g = exists(a, 0, "ref")?.clone();
            Ok(Pat::pure(V::Num(1.0)).unwrap_pat(move |_| call_pat(&g, &[])))
        }),
        "morph" => wrap_fn(|a| {
            let (x, y, b) = (exists(a, 0, "morph")?.pat()?, exists(a, 1, "morph")?.pat()?, exists(a, 2, "morph")?.pat()?);
            Ok(x.unwrap_pat(move |x| {
                let (x, b) = (x.clone(), b.clone());
                y.unwrap_pat(move |y| {
                    let (x, y) = (x.clone(), y.clone());
                    b.unwrap_pat(move |b| match (&x, &y) {
                        (V::List(x), V::List(y)) => morph(x, y, Frac::from_val(b.num().unwrap_or(0.0))),
                        _ => {
                            fail("morph needs two arrays".into());
                            Pat::silence()
                        }
                    })
                })
            }))
        }),
        // when it starts from partials([…]) alone, only the first one counts in Strudel too
        "parray" => wrap_fn(|a| arrange_seq(&list_of(exists(a, 0, "parray")?)?)),
        "partials" | "phases" => {
            let name = n.to_string();
            Some(V::tuple_fn(n, move |a| {
                let k = name.clone();
                pf(sequence_pat(exists(a, 0, &name)?)?.map(move |v| {
                    Obj::construct([(k.as_str(), if let V::List(l) = &v { l.first().cloned().unwrap_or(V::Undef) } else { v })])
                }))
            }))
        }
        "xfade" => wrap_fn(|a| Ok(xfade(&exists(a, 0, "xfade")?.pat()?, &exists(a, 1, "xfade")?.pat()?, &exists(a, 2, "xfade")?.pat()?))),
        "lfo" | "env" | "bmod" => {
            let name = n.to_string();
            Some(V::tuple_fn(n, move |a| pf(add_mod(&Pat::pure(Obj::construct([])), &name, a)?)))
        }
        // random choices
        "run" => wrap_fn(|a| Ok(sg::run(&exists(a, 0, "run")?.pat()?))),
        "randrun" => wrap_fn(|a| Ok(sg::randrun(frac(exists(a, 0, "randrun")?)?.0))),
        "irand" => wrap_fn(|a| Ok(exists(a, 0, "irand")?.pat()?.unwrap_pat(|v| sg::irand(v.num().unwrap_or(0.0))))),
        "brandBy" => wrap_fn(|a| {
            Ok(exists(a, 0, "brandBy")?.pat()?.unwrap_pat(|v| {
                let p = v.num().unwrap_or(0.0);
                sg::rand().map(move |x| V::Bool(x.num().unwrap() < p))
            }))
        }),
        "binary" | "binaryN" => {
            let absent = n == "binary";
            Some(V::tuple_fn(n, move |a| {
                let p = exists(a, 0, "binary")?.pat()?;
                let k = if absent { Some(can_change(&p, |x| x.log2().floor() + 1.0)) } else { a.get(1).map(|x| x.pat()).transpose()? };
                pf(sg::bits(&p, k))
            }))
        }
        "binaryL" | "binaryNL" => {
            let absent = n == "binaryL";
            Some(V::tuple_fn(n, move |a| {
                let p = exists(a, 0, "binaryL")?.pat()?;
                let k = if absent {
                    can_change(&p, |x| x.log2().floor() + 1.0)
                } else {
                    a.get(1).map_or(Ok(Pat::pure(V::Num(16.0))), |x| x.pat())?
                };
                pf(p.join_with(&k, false, |v, k| {
                    let (v, k) = (i32w(v.num()?), k.num()? as i32);
                    Some(V::list((0..k).rev().map(|i| V::Num((v.wrapping_shr(i as u32) & 1) as f64)).collect()))
                }))
            }))
        }
        "randL" => wrap_fn(|a| {
            Ok(Pat::new_buffer(|t| V::Num(t.f())).join_with(&exists(a, 0, "randL")?.pat()?, false, |t, n| {
                Some(V::list(sg::rands(t.num()?, n.num()? as usize).into_iter().map(|x| V::Num(x.abs())).collect()))
            }))
        }),
        "withSeed" => wrap_fn(|a| {
            let g = exists(a, 0, "withSeed")?.clone();
            Ok(sg::seed_of(&exists(a, 1, "withSeed")?.pat()?, move |x| call(&g, &[V::Num(x)]).ok().and_then(|v| v.num()).unwrap_or(0.0)))
        }),
        "choose" | "chooseOut" => wrap_fn(|a| Ok(sg::choose(&sg::rand(), a.iter().map(|x| x.pat()).collect::<R<_>>()?, Join::Outer))),
        "chooseIn" => wrap_fn(|a| Ok(sg::choose(&sg::rand(), a.iter().map(|x| x.pat()).collect::<R<_>>()?, Join::Inside))),
        "chooseCycles" | "randcat" => {
            wrap_fn(|a| Ok(sg::choose(&sg::rand().segment(ONE), a.iter().map(|x| x.pat()).collect::<R<_>>()?, Join::Inside)))
        }
        "chooseWith" => wrap_fn(|a| {
            Ok(sg::choose(
                &exists(a, 0, "chooseWith")?.pat()?,
                list_of(exists(a, 1, "chooseWith")?)?.iter().map(|x| x.pat()).collect::<R<_>>()?,
                Join::Outer,
            ))
        }),
        "chooseInWith" => wrap_fn(|a| {
            Ok(sg::choose(
                &exists(a, 0, "chooseInWith")?.pat()?,
                list_of(exists(a, 1, "chooseInWith")?)?.iter().map(|x| x.pat()).collect::<R<_>>()?,
                Join::Inside,
            ))
        }),
        "wchoose" => wrap_fn(|a| weighted_pick(&sg::rand(), a, Join::Outer)),
        "wchooseCycles" | "wrandcat" => wrap_fn(|a| weighted_pick(&sg::rand().segment(ONE), a, Join::Inside)),
        "squeeze" => wrap_fn(|a| {
            let v = list_of(exists(a, 1, "squeeze")?)?.iter().map(|x| x.pat()).collect::<R<Vec<_>>>()?;
            if v.is_empty() {
                return Ok(Pat::silence());
            }
            Ok(exists(a, 0, "squeeze")?
                .pat()?
                .squeeze_join(move |i| v[(i.num().unwrap_or(0.0) + 0.5).floor().rem_euclid(v.len() as f64) as usize].clone()))
        }),
        "base" => wrap_fn(|a| {
            let g = |i: usize, d: f64| a.get(i).map_or(Ok(Pat::pure(V::Num(d))), |x| x.pat());
            Ok(base(&pats(&a[..1.min(a.len())])?.into_iter().next().unwrap_or(Pat::silence()), &g(1, 10.0)?, &g(2, 0.0)?))
        }),
        // tempo and settings
        "setcps" | "setCps" => f(|a| {
            CPS.set(single_num(exists(a, 0, "setcps")?)?);
            pf(Pat::silence())
        }),
        "setcpm" | "setCpm" => f(|a| {
            CPS.set(single_num(exists(a, 0, "setcpm")?)? / 60.0);
            pf(Pat::silence())
        }),
        "samples" => f(|a| samples(a, 0)),
        "tables" => f(|a| {
            let frame = a.get(1).and_then(|x| x.num()).filter(|x| *x >= 2.0).unwrap_or(2048.0) as usize;
            match a.get(2) {
                Some(j @ V::Obj(_)) => samples(&[j.clone(), a[0].clone()], frame),
                _ => samples(&a[..1.min(a.len())], frame),
            }
        }),
        "soundAlias" => f(|a| {
            let (x, y) = (exists(a, 0, "soundAlias")?.text(), exists(a, 1, "soundAlias")?.text());
            ALIASES.with_borrow_mut(|b| b.push((y.to_lowercase(), x.to_lowercase())));
            Ok(V::Undef)
        }),
        "aliasBank" => f(|a| {
            let mut v = vec![];
            let o = match (exists(a, 0, "aliasBank")?, a.get(1)) {
                (V::Obj(o), _) => o.clone(),
                (V::Str(s), Some(b)) => Rc::new([(s.as_ref(), b.clone())].into_iter().collect()),
                (V::Str(u), None) => {
                    let t = String::from_utf8_lossy(&assets::fetch_url(u)?).into_owned();
                    let V::Obj(o) = json(&t)? else { return Err(format!("aliasBank: cannot read {u}")) };
                    o
                }
                _ => return Err("aliasBank needs a bank name and an alias".into()),
            };
            for (k, b) in o.iter() {
                for b in list_of(b)? {
                    v.push((b.text().to_lowercase() + "_", k.to_lowercase() + "_"))
                }
            }
            ALIASES.with_borrow_mut(|b| b.extend(v));
            Ok(V::Undef)
        }),
        "setGainCurve" => f(|a| {
            GAIN_CURVE.set(Some(exists(a, 0, "setGainCurve")?.clone()));
            Ok(V::Undef)
        }),
        "setDefaultValue" | "setDefault" => f(|a| {
            let k = controls::canonical(&exists(a, 0, "setDefaultValue")?.text());
            DEFAULTS.with_borrow_mut(|o| o.insert(k, a.get(1).cloned().unwrap_or(V::Undef)));
            Ok(V::Undef)
        }),
        "setDefaultValues" => f(|a| {
            if let V::Obj(o) = exists(a, 0, "setDefaultValues")? {
                DEFAULTS.with_borrow_mut(|k| {
                    for (n, v) in o.iter() {
                        k.insert(controls::canonical(n), v.clone())
                    }
                })
            }
            Ok(V::Undef)
        }),
        "resetDefaultValues" | "resetDefaults" => f(|_| {
            DEFAULTS.set(Obj::new());
            Ok(V::Undef)
        }),
        "setVersionDefaults" => f(|a| {
            DEFAULTS.set(Obj::new());
            if a.first().is_some_and(|v| v.text() == "1.0") {
                DEFAULTS.with_borrow_mut(|k| k.insert("fanchor", V::Num(0.5)))
            }
            Ok(V::Undef)
        }),
        "setDefaultJoin" => f(|a| {
            let k = exists(a, 0, "setDefaultJoin")?.text().to_lowercase();
            if JOIN_MODES.contains(&k.as_str()) {
                JOIN_MODE.set(k)
            }
            Ok(V::Undef)
        }),
        "useRNG" => f(|a| {
            sg::PRECISE.set(a.first().is_some_and(|v| v.text() == "precise"));
            Ok(V::Undef)
        }),
        "calculateSteps"
        | "setMaxPolyphony"
        | "setMultiChannelOrbits"
        | "initAudio"
        | "initAudioOnFirstClick"
        | "miniAllStrings"
        | "registerSoundfonts"
        | "resetGlobalEffects"
        | "setSoundfontUrl"
        | "setTheme"
        | "setFontSize" => f(|_| Ok(V::Undef)),
        "all" => f(|a| {
            let g = exists(a, 0, "all")?.clone();
            PLAYING.with_borrow_mut(|n| n.all.push(g));
            pf(Pat::silence())
        }),
        "each" => f(|a| {
            let g = exists(a, 0, "each")?.clone();
            PLAYING.with_borrow_mut(|n| n.each = Some(g));
            pf(Pat::silence())
        }),
        "hush" => f(|_| {
            PLAYING.set(PlayList::default());
            pf(Pat::silence())
        }),
        "register" => f(|a| {
            let g = exists(a, 1, "register")?.clone();
            let params = if let V::Builder1(n, _) = &g { n.strip_prefix("=>").and_then(|x| x.parse().ok()) } else { None }
                .filter(|x| *x > 0)
                .ok_or("register needs a function that takes the pattern as its last argument")?;
            let b = |i: usize, d: bool| a.get(i).map_or(d, |v| matches!(v, V::Undef) && d || v.truthy());
            let h = FnSpec { params, split_cycles: b(2, true), with_steps: b(3, false), step: a.get(4).is_some(), f: Some(g) };
            let v = list_of(&a[0])?;
            for n in &v {
                USER_FNS.with_borrow_mut(|j| j.insert(n.text(), h.clone()));
            }
            if let V::List(_) = a[0] {
                Ok(V::Obj(Rc::new(v.iter().map(|n| (n.text(), name(&n.text()).unwrap())).collect())))
            } else {
                Ok(name(&v[0].text()).unwrap())
            }
        }),
        "createParam" | "registerControl" => {
            let object = n == "registerControl";
            Some(V::tuple_fn(n, move |a| {
                let ks: Vec<String> = list_of(exists(a, 0, "createParam")?)?.iter().map(|x| x.text()).collect();
                let b: Vec<String> = a[1..].iter().map(|x| x.text()).collect();
                let k0 = ks[0].clone();
                controls::append_to(ks, b.clone());
                Ok(if object {
                    V::Obj(Rc::new([k0].into_iter().chain(b).map(|n| (n.clone(), name(&n).unwrap())).collect()))
                } else {
                    name(&k0).unwrap()
                })
            }))
        }
        "createParams" => f(|a| {
            Ok(V::Obj(Rc::new(
                a.iter()
                    .map(|n| {
                        controls::append_to(vec![n.text()], vec![]);
                        (n.text(), name(&n.text()).unwrap())
                    })
                    .collect(),
            )))
        }),
        "addVoicings" => f(|a| {
            scales::add_voicings(
                &exists(a, 0, "addVoicings")?.text(),
                exists(a, 1, "addVoicings")?,
                Some(a.get(2).unwrap_or(&V::list(vec![V::str("F3"), V::str("A4")]))),
            );
            Ok(V::Undef)
        }),
        "registerVoicings" => f(|a| {
            scales::add_voicings(
                &exists(a, 0, "registerVoicings")?.text(),
                exists(a, 1, "registerVoicings")?,
                if let Some(V::Obj(o)) = a.get(2) { o.get("range") } else { None },
            );
            Ok(V::Undef)
        }),
        "setDefaultVoicings" => f(|a| {
            scales::default_voicings(&exists(a, 0, "setDefaultVoicings")?.text());
            Ok(V::Undef)
        }),
        "setVoicingRange" => f(|a| {
            scales::voicing_range(&exists(a, 0, "setVoicingRange")?.text(), exists(a, 1, "setVoicingRange")?);
            Ok(V::Undef)
        }),
        "noteToMidi" => f(|a| {
            let s = exists(a, 0, "noteToMidi")?.text();
            Ok(V::Num(note_num(&s).ok_or(format!("{s} is not a note name"))?))
        }),
        "midiToFreq" => f(|a| Ok(V::Num(2f64.powf((single_num(exists(a, 0, "midiToFreq")?)? - 69.0) / 12.0) * 440.0))),
        "freqToMidi" => f(|a| Ok(V::Num(12.0 * (single_num(exists(a, 0, "freqToMidi")?)? / 440.0).log2() + 69.0))),
        "midi2note" => f(|a| Ok(V::str(&scales::midi2note(single_num(exists(a, 0, "midi2note")?)?, false)))),
        "Fraction" => f(|a| Ok(V::Num(frac(exists(a, 0, "Fraction")?)?.f()))),
        "id" => f(|a| Ok(a.first().cloned().unwrap_or(V::Undef))),
        "log" | "logger" => f(|a| Ok(a.first().cloned().unwrap_or(V::Undef))),
        "getSampleRate" => f(|_| Ok(V::Num(crate::dsp::SR as f64))),
        "Infinity" => Some(V::Num(f64::INFINITY)),
        "NaN" => Some(V::Num(f64::NAN)),
        "parseFloat" | "Number" | "parseInt" | "String" | "Boolean" | "Math" | "console" | "isNaN" | "isFinite" => jsno(n),
        _ => None,
    }
}
/// Takes one number and returns a number
pub fn call_num(f: &V, x: f64) -> R<f64> {
    call(f, &[V::Num(x)])?.num().ok_or("the setGainCurve function did not return a number".into())
}
fn single_num(v: &V) -> R<f64> {
    let v = if let V::Pat(p) = v { p.pure_val.as_deref().cloned().unwrap_or(V::Undef) } else { v.clone() };
    v.num().filter(|x| x.is_finite()).ok_or(format!("expected a number but got {}", v.text()))
}
fn stack_mode(n: &str, v: Vec<Pat>) -> R<Pat> {
    let k = v.iter().filter_map(|p| p.to_num).max();
    Ok(match n {
        "left" => align_steps(v, 0),
        "right" => align_steps(v, 1),
        "centre" => align_steps(v, 2),
        "expand" => Pat::stack_all(v),
        "repeat" => Pat::polymeter(v).pace(k.unwrap_or(ONE)).with_steps(k),
        _ => return Err(format!("stackBy has no mode named {n}")),
    })
}
/// JavaScript's built-ins
fn jsno(n: &str) -> Option<V> {
    let m = |n: &str, f: fn(f64) -> f64| {
        (n.to_string(), V::tuple_fn(n, move |a| Ok(V::Num(f(a.first().and_then(|x| x.num()).unwrap_or(f64::NAN))))))
    };
    let g = |n: &str, f: fn(&[V]) -> R<V>| (n.to_string(), V::tuple_fn(n, f));
    let object = |v: Vec<(String, V)>| Some(V::Obj(Rc::new(v.into_iter().collect())));
    fn first_num(s: &str, f: bool) -> f64 {
        let s = s.trim();
        let mut n = 0;
        let mut has_dot = false;
        for (i, c) in s.char_indices() {
            if c.is_ascii_digit() || (i == 0 && "+-".contains(c)) || (f && !has_dot && c == '.') {
                has_dot |= c == '.';
                n = i + 1
            } else {
                break;
            }
        }
        s[..n].parse().unwrap_or(f64::NAN)
    }
    match n {
        "Math" => object(vec![
            m("floor", f64::floor),
            m("ceil", f64::ceil),
            m("round", |x| (x + 0.5).floor()),
            m("trunc", f64::trunc),
            m("abs", f64::abs),
            m("sign", |x| if x == 0.0 { x } else { x.signum() }),
            m("sqrt", f64::sqrt),
            m("cbrt", f64::cbrt),
            m("sin", f64::sin),
            m("cos", f64::cos),
            m("tan", f64::tan),
            m("asin", f64::asin),
            m("acos", f64::acos),
            m("atan", f64::atan),
            m("exp", f64::exp),
            m("log", f64::ln),
            m("log2", f64::log2),
            m("log10", f64::log10),
            m("tanh", f64::tanh),
            m("sinh", f64::sinh),
            m("cosh", f64::cosh),
            ("PI".into(), V::Num(std::f64::consts::PI)),
            ("E".into(), V::Num(std::f64::consts::E)),
            ("SQRT2".into(), V::Num(2f64.sqrt())),
            ("LN2".into(), V::Num(2f64.ln())),
            g("max", |a| Ok(V::Num(a.iter().map(|x| x.num().unwrap_or(f64::NAN)).fold(f64::NEG_INFINITY, f64::max)))),
            g("min", |a| Ok(V::Num(a.iter().map(|x| x.num().unwrap_or(f64::NAN)).fold(f64::INFINITY, f64::min)))),
            g("pow", |a| Ok(V::Num(exists(a, 0, "pow")?.num().unwrap_or(f64::NAN).powf(exists(a, 1, "pow")?.num().unwrap_or(f64::NAN))))),
            g("atan2", |a| {
                Ok(V::Num(exists(a, 0, "atan2")?.num().unwrap_or(f64::NAN).atan2(exists(a, 1, "atan2")?.num().unwrap_or(f64::NAN))))
            }),
            g("hypot", |a| Ok(V::Num(a.iter().filter_map(|x| x.num()).map(|x| x * x).sum::<f64>().sqrt()))),
            g("random", |_| Ok(V::Num(crate::interp::rng_next()))),
        ]),
        "Number" => object(vec![
            g("()", |a| Ok(V::Num(a.first().map_or(0.0, |x| x.num().unwrap_or(f64::NAN))))),
            g("isInteger", |a| Ok(V::Bool(matches!(a.first(), Some(V::Num(x)) if x.fract() == 0.0)))),
            g("isFinite", |a| Ok(V::Bool(matches!(a.first(), Some(V::Num(x)) if x.is_finite())))),
            g("isNaN", |a| Ok(V::Bool(matches!(a.first(), Some(V::Num(x)) if x.is_nan())))),
            g("parseFloat", |a| Ok(V::Num(first_num(&exists(a, 0, "parseFloat")?.text(), true)))),
            g("parseInt", |a| Ok(V::Num(first_num(&exists(a, 0, "parseInt")?.text(), false)))),
            ("EPSILON".into(), V::Num(f64::EPSILON)),
            ("MAX_SAFE_INTEGER".into(), V::Num(9007199254740991.0)),
        ]),
        "String" => object(vec![
            g("()", |a| Ok(V::str(&a.first().map_or(String::new(), |x| x.text())))),
            g("fromCharCode", |a| Ok(V::str(&a.iter().filter_map(|x| char::from_u32(x.num()? as u32)).collect::<String>()))),
        ]),
        "Boolean" => Some(V::tuple_fn(n, |a| Ok(V::Bool(a.first().is_some_and(|x| x.truthy()))))),
        "console" => {
            object(vec![g("log", |_| Ok(V::Undef)), g("warn", |_| Ok(V::Undef)), g("error", |_| Ok(V::Undef)), g("info", |_| Ok(V::Undef))])
        }
        "parseFloat" => Some(V::tuple_fn(n, |a| Ok(V::Num(first_num(&exists(a, 0, "parseFloat")?.text(), true))))),
        "parseInt" => Some(V::tuple_fn(n, |a| {
            Ok(V::Num(match (exists(a, 0, "parseInt")?.text(), a.get(1).and_then(|x| x.num())) {
                (s, Some(k)) if k != 10.0 && (2.0..=36.0).contains(&k) => {
                    i64::from_str_radix(s.trim(), k as u32).map_or(f64::NAN, |x| x as f64)
                }
                (s, _) => first_num(&s, false),
            }))
        })),
        "isNaN" => Some(V::tuple_fn(n, |a| Ok(V::Bool(a.first().and_then(|x| x.num()).is_none_or(f64::is_nan))))),
        _ => Some(V::tuple_fn(n, |a| Ok(V::Bool(a.first().and_then(|x| x.num()).is_some_and(f64::is_finite))))),
    }
}
/// What can be taken without parentheses: .add.out(…) and .p1
pub fn inner(p: &Pat, n: &str) -> Option<V> {
    let start_index = n.strip_prefix(['p', 'd']).filter(|x| x.len() == 1 && ("1"..="9").contains(x));
    if start_index.is_some() {
        return play_name(n, &V::Pat(p.clone())).ok();
    }
    if n == "firstCycleValues" {
        return Some(V::list(p.query(ZERO, ONE).into_iter().map(|h| h.v).collect()));
    }
    if n == "_steps" {
        return Some(p.to_num.map_or(V::Undef, |k| V::Num(k.f())));
    }
    if n == "hasSteps" {
        return Some(V::Bool(p.to_num.is_some()));
    }
    if !ARITH.contains(&n) {
        let (p, n) = (V::Pat(p.clone()), n.to_string());
        return search(&n).map(|_| ()).or_else(|| table(&n).map(|_| ())).map(|_| V::tuple_fn(&n.clone(), move |a| method(&p, &n, a)));
    }
    let mut o = Obj::new();
    let g = |how: &'static str| {
        let (p, n) = (p.clone(), n.to_string());
        V::tuple_fn(how, move |a| pf(combine(&p, &n, how, &Pat::sequence(pats(a)?))))
    };
    for h in JOIN_MODES {
        o.insert(h, g(h))
    }
    let (p, k) = (V::Pat(p.clone()), n.to_string());
    o.insert("()", V::tuple_fn(n, move |a| method(&p, &k, a)));
    Some(V::Obj(Rc::new(o)))
}
/// Patterns written with $: or name:. An underscore before or after the name mutes it
pub fn play_name(n: &str, v: &V) -> R<V> {
    let p = v.pat()?;
    if n.starts_with('_') || n.ends_with('_') {
        return pf(Pat::silence());
    }
    PLAYING.with_borrow_mut(|k| {
        let mut n = n.to_string();
        if n.contains('$') {
            n = format!("{n}{}", k.n);
            k.n += 1
        }
        match k.v.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 = p.clone(),
            None => k.v.push((n, p.clone())),
        }
    });
    pf(p)
}
/// At the end, makes one song of them. If any name starts with S, only those play
pub fn close(finish_at: V) -> R<Option<Pat>> {
    let k = PLAYING.take();
    let p = if k.v.is_empty() {
        let p = if let V::Pat(p) = finish_at { Some(p) } else { None };
        match (&k.each, p) {
            (Some(f), Some(p)) => Some(call(f, &[V::Pat(p)])?.pat()?),
            (_, p) => p,
        }
    } else {
        let solo = k.v.iter().any(|x| x.0.len() > 1 && x.0.starts_with('S'));
        Some(Pat::stack_all(
            k.v.iter()
                .filter(|x| !solo || (x.0.len() > 1 && x.0.starts_with('S')))
                .map(|x| match &k.each {
                    Some(f) => call(f, &[V::Pat(x.1.clone())])?.pat(),
                    None => Ok(x.1.clone()),
                })
                .collect::<R<_>>()?,
        ))
    };
    let Some(mut p) = p else { return Ok(None) };
    for f in &k.all {
        p = call(f, &[V::Pat(p)])?.pat()?
    }
    Ok(Some(p))
}
/// Was this name added by the score with register?
pub fn is_user_fn(n: &str) -> bool {
    USER_FNS.with_borrow(|j| j.contains_key(n))
}
/// Merges fragments of a recording back into one, across n
fn connect(p: &Pat) -> Pat {
    p.haps(|h| {
        let mut h: Vec<Hap> = h.into_iter().filter(|h| h.whole.is_some()).collect();
        let mut o = vec![];
        let mut i = 0;
        while i < h.len() {
            let mut a = h[i].clone();
            while let Some(j) = (i + 1..h.len()).find(|j| {
                let b = &h[*j];
                a.whole == b.whole && (a.part.0 == b.part.1 || b.part.0 == a.part.1) && a.v.text() == b.v.text()
            }) {
                let b = h.remove(j);
                a.part = (a.part.0.min(b.part.0), a.part.1.max(b.part.1))
            }
            o.push(a);
            i += 1
        }
        o
    })
}
/// Stops by naming whatever is unknown
pub fn method(x: &V, n: &str, a: &[V]) -> R<V> {
    let missing = || Err(explain(n).unwrap_or_else(|| format!("{} has no .{n}() (not supported yet, or a typo)", x.text())));
    match x {
        V::Str(s)
            if [
                "replaceAll",
                "replace",
                "startsWith",
                "endsWith",
                "includes",
                "split",
                "repeat",
                "charAt",
                "charCodeAt",
                "at",
                "indexOf",
                "slice",
                "substring",
                "padStart",
                "padEnd",
                "trim",
                "toUpperCase",
                "toLowerCase",
                "concat",
                "toString",
            ]
            .contains(&n) =>
        {
            let g = |i: usize| a.get(i).map_or(String::new(), |x| x.text());
            let c: Vec<char> = s.chars().collect();
            let i = |i: usize, d: f64| {
                let q = a.get(i).and_then(|x| x.num()).unwrap_or(d);
                (if q < 0.0 { if n == "substring" { 0.0 } else { q + c.len() as f64 } } else { q }).clamp(0.0, c.len() as f64) as usize
            };
            return Ok(match n {
                "replaceAll" => V::str(&s.replace(&g(0), &g(1))),
                "replace" => V::str(&s.replacen(&g(0), &g(1), 1)),
                "startsWith" => V::Bool(s.starts_with(&g(0))),
                "endsWith" => V::Bool(s.ends_with(&g(0))),
                "includes" => V::Bool(s.contains(&g(0))),
                "repeat" => V::str(&s.repeat(a.first().and_then(|x| x.num()).unwrap_or(0.0) as usize)),
                "charAt" | "at" => c.get(i(0, 0.0)).map_or(if n == "at" { V::Undef } else { V::str("") }, |c| V::str(&c.to_string())),
                "charCodeAt" => c.get(i(0, 0.0)).map_or(V::Num(f64::NAN), |c| V::Num(*c as u32 as f64)),
                "indexOf" => V::Num(s.find(&g(0)).map_or(-1.0, |i| s[..i].chars().count() as f64)),
                "slice" | "substring" => {
                    let (p, q) = (i(0, 0.0), i(1, c.len() as f64));
                    V::str(&c[p..q.max(p)].iter().collect::<String>())
                }
                "padStart" | "padEnd" => {
                    let k = (a.first().and_then(|x| x.num()).unwrap_or(0.0) as usize).saturating_sub(c.len());
                    let f: String = (if a.len() > 1 { g(1) } else { " ".into() }).chars().cycle().take(k).collect();
                    V::str(&if n == "padStart" { f + s } else { s.to_string() + &f })
                }
                "trim" => V::str(s.trim()),
                "toUpperCase" => V::str(&s.to_uppercase()),
                "toLowerCase" => V::str(&s.to_lowercase()),
                "concat" => V::str(&(s.to_string() + &a.iter().map(|x| x.text()).collect::<String>())),
                "toString" => x.clone(),
                _ => {
                    let k = g(0);
                    if a.is_empty() {
                        V::list(vec![x.clone()])
                    } else if k.is_empty() {
                        V::list(c.iter().map(|c| V::str(&c.to_string())).collect())
                    } else {
                        V::list(s.split(&k).map(V::str).collect())
                    }
                }
            });
        }
        V::Num(v)
            if matches!(
                n,
                "add"
                    | "sub"
                    | "mul"
                    | "div"
                    | "mod"
                    | "pow"
                    | "min"
                    | "max"
                    | "eq"
                    | "ne"
                    | "lt"
                    | "gt"
                    | "lte"
                    | "gte"
                    | "floor"
                    | "ceil"
                    | "sam"
                    | "cyclePos"
                    | "abs"
                    | "valueOf"
            ) =>
        {
            let (a, y) = (Frac::from_val(*v), a.first().and_then(to_num).unwrap_or(0.0));
            let b = Frac::from_val(y);
            let f = |x: Frac| Ok(V::Num(x.f()));
            return match n {
                "add" => f(a + b),
                "sub" => f(a - b),
                "mul" => f(a * b),
                "div" => f(a / b),
                "floor" | "sam" => f(a.floor_time()),
                "cyclePos" => f(a.rest_of()),
                "min" => f(a.min(b)),
                "max" => f(a.max(b)),
                "eq" => Ok(V::Bool(a == b)),
                "ne" => Ok(V::Bool(a != b)),
                "lt" => Ok(V::Bool(a < b)),
                "gt" => Ok(V::Bool(a > b)),
                "lte" => Ok(V::Bool(a <= b)),
                "gte" => Ok(V::Bool(a >= b)),
                n => Ok(V::Num(match n {
                    "mod" => v % y,
                    "pow" => v.powf(y),
                    "ceil" => v.ceil(),
                    "abs" => v.abs(),
                    _ => *v,
                })),
            };
        } // calculations on times (fractions)
        V::Num(v) => {
            return Ok(match n {
                "toFixed" => V::str(&format!("{v:.*}", a.first().and_then(|x| x.num()).unwrap_or(0.0) as usize)),
                "toString" if a.is_empty() => V::str(&x.text()),
                "toString" => {
                    let k = a[0].num().unwrap_or(10.0) as u64;
                    let (mut z, mut s) = (v.abs() as u64, vec![]);
                    while z > 0 || s.is_empty() {
                        s.push(char::from_digit((z % k) as u32, 36).unwrap_or('?'));
                        z /= k
                    }
                    if *v < 0.0 {
                        s.push('-')
                    }
                    V::str(&s.iter().rev().collect::<String>())
                }
                _ => return missing(),
            });
        }
        V::Builder1(..) => match n {
            "call" => return call(x, &a[1.min(a.len())..]),
            "bind" => {
                let x = x.clone();
                let before = a[1.min(a.len())..].to_vec();
                return Ok(V::tuple_fn("bind", move |a| call(&x, &[&before[..], a].concat())));
            }
            _ => return missing(),
        },
        V::Obj(o) if o.contains_key("()") => return missing(),
        V::Pat(_) | V::Str(_) => {}
        V::Obj(o) => {
            return Ok(match n {
                "hasOwnProperty" => V::Bool(o.contains_key(&exists(a, 0, n)?.text())),
                _ => return missing(),
            });
        }
        _ => return missing(),
    }
    let p = x.pat()?;
    if let Some(ks) = search(n) {
        return pf(each_control(ks, &p, a.first())?);
    }
    if let Some(h) = table(n) {
        return pf(call_method(n, &h, a, &p)?);
    }
    if let Some(m) = n.strip_prefix('_') {
        if let Some(h) = table(m)
            && h.params == a.len() + 1
            && !a.is_empty()
        {
            let r = if let Some(f) = &h.f { call(f, &[a, &[V::Pat(p.clone())]].concat())?.pat()? } else { apply_method(m, a, &p)? };
            return pf(if h.with_steps { r.with_steps(p.to_num) } else { r });
        }
        if ARITH.contains(&m) {
            let (m, b) = (m.to_string(), exists(a, 0, n)?.clone());
            return pf(p.map(move |v| arith(&m, &v, &b)));
        }
    }
    if SHAPES.contains(&n) {
        return pf(distortion(n, exists(a, 0, n)?, Some(&p))?);
    }
    if MOD_KINDS.contains(&n) {
        return pf(add_mod(&p, n, a)?);
    }
    if visual_only(n) {
        return pf(p);
    }
    let join_with = |k: &str, how: &str| -> R<V> { pf(combine(&p, k, how, &Pat::sequence(pats(a)?))) };
    let f = || exists(a, 0, n).cloned();
    let (kf, js_obj) = (n.strip_suffix("Bind").or((n == "bind").then_some("")), n.strip_suffix("Join").or((n == "join").then_some("")));
    if let Some(t) = kf.or(js_obj) {
        let g: Box<dyn Fn(&V) -> Pat> = if kf.is_some() {
            let f = f()?;
            Box::new(move |v| call_pat(&f, std::slice::from_ref(v)))
        } else {
            Box::new(as_pat)
        };
        return pf(match t {
            "" => p.bind_join(Join::Mix, g),
            "inner" => p.unwrap_pat(g),
            "outer" => p.bind_join(Join::Outer, g),
            "squeeze" => p.squeeze_join(g),
            "reset" | "trig" => p.write_back(false, g),
            "restart" | "trigzero" => p.write_back(true, g),
            "step" => p.step_join(g),
            "poly" => {
                let k = p.to_num;
                p.bind_join(Join::Outer, move |v| {
                    let x = g(v);
                    match (k, x.to_num) {
                        (Some(k), Some(n)) if n != ZERO => x.fast(k / n),
                        _ => x,
                    }
                })
            }
            _ => return missing(),
        });
    }
    pf(match n {
        k if ARITH.contains(&k) => return join_with(k, &JOIN_MODE.with_borrow(|a| a.clone())),
        k if JOIN_MODES.contains(&k) && !["reset", "restart"].contains(&k) => return join_with("set", k),
        "struct" => return join_with("keepif", "out"),
        "structAll" => return join_with("keep", "out"),
        "mask" => return join_with("keepif", "in"),
        "maskAll" => return join_with("keep", "in"),
        "reset" => return join_with("keepif", "reset"),
        "resetAll" => return join_with("keep", "reset"),
        "restart" => return join_with("keepif", "restart"),
        "restartAll" => return join_with("keep", "restart"),
        "layer" => Pat::stack_all(a.iter().map(|f| call(f, &[V::Pat(p.clone())])?.pat()).collect::<R<_>>()?),
        "superimpose" => {
            let mut v = vec![p.clone()];
            for f in a {
                v.push(call(f, &[V::Pat(p.clone())])?.pat()?)
            }
            Pat::stack_all(v)
        }
        "stack" | "stackLeft" | "stackRight" | "stackCenter" | "stackCentre" | "stackRepeat" | "sequence" | "seq" | "cat" | "fastcat"
        | "slowcat" | "tour" | "s_tour" | "polymeter" | "s_polymeter" | "zip" | "s_zip" => {
            let mut v = vec![V::Pat(p)];
            v.extend(a.iter().cloned());
            return call(&name(n).unwrap(), &v);
        }
        "FX" => fx(&p, a)?,
        "partials" | "phases" => {
            let k = n.to_string();
            p.join_with(&sequence_pat(&f()?)?, false, move |v, l| {
                let o = object(v, &k)?;
                let mut o = (*o).clone();
                o.insert(k.as_str(), l.clone());
                Some(V::Obj(Rc::new(o)))
            })
        }
        "modulate" => add_mod(&p, &f()?.text(), &a[1..])?,
        "xfade" => xfade(&p, &f()?.pat()?, &exists(a, 1, n)?.pat()?),
        "choose" => sg::choose(&p, a.iter().map(|x| x.pat()).collect::<R<_>>()?, Join::Outer),
        "choose2" => sg::choose(&can_change(&p, |x| (x + 1.0) / 2.0), a.iter().map(|x| x.pat()).collect::<R<_>>()?, Join::Outer),
        "fmap" | "withValue" => {
            let f = f()?;
            p.map(move |v| {
                call(&f, &[v]).unwrap_or_else(|e| {
                    fail(e);
                    V::Undef
                })
            })
        }
        "appLeft" | "appRight" | "appBoth" => {
            let q = f()?.pat()?;
            let g = |f: &V, v: &V| {
                Some(call(f, std::slice::from_ref(v)).unwrap_or_else(|e| {
                    fail(e);
                    V::Undef
                }))
            };
            match n {
                "appLeft" => p.join_with(&q, false, g),
                "appRight" => p.join_with(&q, true, g),
                _ => p.join_mix(&q, g),
            }
        }
        "filterValues" | "filterHaps" => {
            let (f, value_of) = (f()?, n == "filterValues");
            let k = p.to_num;
            p.keep(move |h| {
                call(&f, &[if value_of { h.v.clone() } else { hap_v(h) }])
                    .unwrap_or_else(|e| {
                        fail(e);
                        V::Undef
                    })
                    .truthy()
            })
            .with_steps(if value_of { k } else { None })
        }
        "onsetsOnly" => p.keep(|h| h.start_index()).with_steps(None),
        "discreteOnly" => p.keep(|h| h.whole.is_some()).with_steps(None),
        "removeUndefineds" => p.keep(|h| !matches!(h.v, V::Undef)),
        "defragmentHaps" => connect(&p),
        "sortHapsByPart" => p.haps(|mut h| {
            h.sort_by_key(|h| (h.part, h.whole));
            h
        }),
        "splitQueries" => p.split_cycles().with_steps(None),
        "withContext" | "setContext" | "withLoc" | "stripContext" | "withState" => p,
        "asNumber" => p.map(|v| {
            to_num(&v).map_or_else(
                || {
                    fail(format!("{} is not a number", v.text()));
                    V::Undef
                },
                V::Num,
            )
        }),
        "withQueryTime" | "withHapTime" => {
            let (f, q) = (f()?, n == "withQueryTime");
            let g = move |t: Frac| {
                Frac::from_val(
                    call(&f, &[V::Num(t.f())]).and_then(|v| v.num().ok_or("the function did not return a time".into())).unwrap_or_else(
                        |e| {
                            fail(e);
                            0.0
                        },
                    ),
                )
            };
            if q { p.map_time(g, |t| t) } else { p.map_time(|t| t, g) }.with_steps(None)
        }
        "collect" => collect_params(&p),
        "unjoin" | "into" => {
            let (h, g) = (f()?.pat()?, a.get(1).cloned());
            let q = h.haps(move |h| {
                h.into_iter()
                    .map(|h| {
                        let w = h.whole.unwrap_or(h.part);
                        let v = if h.v.truthy() {
                            let r = ribbon(&p, w.0, w.1 - w.0);
                            g.as_ref().map_or(r.clone(), |g| put(g, &r))
                        } else {
                            p.clone()
                        };
                        Hap { v: V::Pat(v), ..h }
                    })
                    .collect()
            });
            if n == "into" { q.unwrap_pat(as_pat) } else { q }
        }
        "shrinklist" | "s_taperlist" | "growlist" => {
            let mut v = tapered(&p, &f()?);
            if n == "growlist" {
                v.reverse()
            }
            return Ok(V::list(v.into_iter().map(V::Pat).collect()));
        }
        "hush" | "q" | "q1" | "q2" | "q3" | "q4" | "q5" | "q6" | "q7" | "q8" | "q9" => Pat::silence(),
        "p" => return play_name(&f()?.text(), &V::Pat(p)),
        "tag" => {
            let t = f()?;
            p.haps(move |h| {
                h.into_iter()
                    .map(|h| {
                        let mut o = h.tags.as_deref().cloned().unwrap_or_default();
                        let mut l = if let Some(V::List(l)) = o.get("tags") { (**l).clone() } else { vec![] };
                        l.push(t.clone());
                        o.insert("tags", V::list(l));
                        Hap { tags: Some(Rc::new(o)), ..h }
                    })
                    .collect()
            })
        }
        "setSteps" | "withSteps" => {
            let k = if n == "setSteps" {
                a.first().map(frac).transpose()?
            } else {
                match p.to_num {
                    Some(k) => Some(frac(&call(&f()?, &[V::Num(k.f())])?)?),
                    None => None,
                }
            };
            p.with_steps(k)
        }
        "queryArc" | "firstCycle" => {
            let (s, e) = if n == "queryArc" { (frac(&f()?)?, frac(exists(a, 1, n)?)?) } else { (ZERO, ONE) };
            return Ok(V::list(p.query(s, e).iter().map(hap_v).collect()));
        }
        _ => return missing(),
    })
}
