// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/pattern.mjs>
// Copyright (C) 2024 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/signal.mjs>
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/controls.mjs>
//! 譜面から使える関数。名前も意味もStrudelと同じ。ここにないものは「知らない」と止まる
use crate::{
    buhin::{self, Rok},
    js::*,
    mini::mini,
    onkai,
    pat::*,
    shingou::{self as sg, kaeru},
    tsumami::{self, Ks, sagasu},
    ugoku::json,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
/// 譜面の samples({…}) に書いてある音: 名前, 元の高さ, 音 (同じ名前と高さがいくつもあれば、書いた順に n で選ぶ)
#[derive(Default)]
pub struct Rokuon {
    pub oto: Vec<(String, f64, Rok)>,
    pub file: Vec<String>,
}
thread_local! {
    pub static ROKUON: RefCell<Rokuon> = Default::default();
    pub static HAYASA: Cell<f64> = const { Cell::new(0.5) };   // 1秒に何小節か
    pub static NAGASA: Cell<Option<f64>> = const { Cell::new(None) };   // 最後に動いた arrange の小節数
    pub static KITEI: RefCell<Obj> = Default::default();   // setDefaultValue で決めた値
    pub static MAGARI: RefCell<Option<V>> = Default::default();   // setGainCurve の関数
    pub static BETSUMEI: RefCell<Vec<(String, String)>> = Default::default();   // soundAlias, aliasBank: 別名, 本名
    static JIBUN: RefCell<HashMap<String, Hyou>> = Default::default();   // 譜面が register で足した関数
    static NARASU: RefCell<Narasu> = Default::default(); static AWASE: RefCell<String> = RefCell::new("in".into());
}
/// $: で並べた曲と、all / each
#[derive(Default)]
struct Narasu {
    v: Vec<(String, Pat)>,
    n: usize,
    all: Vec<V>,
    each: Option<V>,
}
// ---------- 計算 ----------
pub fn kazu(v: &V) -> Option<f64> {
    match v {
        V::Str(s) => suuji(s).or_else(|| onmei(s)),
        _ => v.num(),
    }
}
const KEISAN: [&str; 25] = [
    "set", "keep", "keepif", "add", "sub", "mul", "div", "mod", "pow", "band", "bor", "bxor", "blshift", "brshift", "lt", "gt", "lte",
    "gte", "eq", "eqt", "ne", "net", "and", "or", "func",
];
const AWASEKATA: [&str; 9] = ["in", "out", "mix", "squeeze", "squeezein", "squeezeout", "reset", "restart", "poly"];
fn keisan(k: &str, a: &V, b: &V) -> V {
    match k {
        "set" => return b.clone(),
        "keep" => return a.clone(),
        "keepif" => return if b.shin() { a.clone() } else { V::Nai },
        "and" => return if a.shin() { b.clone() } else { a.clone() },
        "or" => return if a.shin() { a.clone() } else { b.clone() },
        "func" => {
            return yobu(b, std::slice::from_ref(a)).unwrap_or_else(|e| {
                shippai(e);
                V::Nai
            });
        }
        "eqt" => return V::Bool(a.onaji(b)),
        "net" => return V::Bool(!a.onaji(b)),
        "eq" | "ne" => {
            let e = a.onaji(b) || matches!((a.num(), b.num()), (Some(x), Some(y)) if x == y);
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
    let (Some(x), Some(y)) = (kazu(a), kazu(b)) else {
        shippai(format!(".{k} cannot combine {} and {}", a.moji(), b.moji()));
        return V::Nai;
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
/// 2つの音の中身を合わせる。両方にあるつまみだけ計算して、片方にしかないものはそのまま残る
fn gattai(k: &str, a: &V, b: &V) -> V {
    let hako = |v: &V| if let V::Obj(o) = v { o.clone() } else { Rc::new([("value", v.clone())].into_iter().collect::<Obj>()) };
    if !matches!(a, V::Obj(_)) && !matches!(b, V::Obj(_)) {
        return keisan(k, a, b);
    }
    if k == "keepif" {
        return keisan(k, a, b);
    }
    let (x, y) = (hako(a), hako(b));
    if y.len() == 1 && y.contains_key("value") {
        return V::Obj(x);
    }
    let mut o = (*x).clone();
    for (n, v) in y.iter() {
        let q = match x.get(n) {
            Some(u) => keisan(k, u, v),
            None => v.clone(),
        };
        o.insert(n.clone(), q)
    }
    V::Obj(Rc::new(o))
}
/// p と q を合わせる。how は、どっちの刻みで合わせるか
fn awaseru(p: &Pat, k: &str, how: &str, q: &Pat) -> Pat {
    let ks = k.to_string();
    let f = Rc::new(move |a: &V, b: &V| match gattai(&ks, a, b) {
        V::Nai if ks == "keepif" => None,
        v => Some(v),
    });
    let g = {
        let f = f.clone();
        move |a: &V, b: &V| f(a, b)
    };
    let (p2, q2) = (p.clone(), q.clone());
    let kimeru = move |x: &Pat, kotei: &V, hidari: bool| {
        let (f, kotei) = (f.clone(), kotei.clone());
        x.haps(move |h| {
            h.into_iter().filter_map(|h| Some(Hap { v: if hidari { f(&kotei, &h.v) } else { f(&h.v, &kotei) }?, ..h })).collect()
        })
    };
    match how {
        "in" => p.awase(q, false, g),
        "out" => p.awase(q, true, g),
        "mix" => p.awase_mix(q, g),
        "squeeze" | "squeezein" => p.tsumeru(move |a| kimeru(&q2, a, true)),
        "squeezeout" => q.tsumeru(move |b| kimeru(&p2, b, false)),
        "reset" | "restart" => q.modosu(how == "restart", move |b| kimeru(&p2, b, false)),
        _ => {
            let k = p.kazu;
            p.musubu(Tsunagi::Soto, move |b| {
                let x = kimeru(&q2, b, false);
                match (k, x.kazu) {
                    (Some(k), Some(n)) if n != ZERO => x.fast(k / n),
                    _ => x,
                }
            })
        }
    }
}
fn set(p: &Pat, v: V) -> Pat {
    awaseru(p, "set", "in", &Pat::pure(v))
}
/// つまみの値を、名前のついた形にする
fn tsumami(ks: &Ks, v: V) -> V {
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
fn mawasu(ks: Ks, p: &Pat, v: Option<&V>) -> R<Pat> {
    Ok(match v {
        None | Some(V::Nai) => p.map(move |v| tsumami(&ks, v)),
        Some(v) => awaseru(p, "set", &AWASE.with_borrow(|a| a.clone()), &v.pat()?.map(move |v| tsumami(&ks, v))),
    })
}
fn tsukeru(p: &Pat, n: &str, v: V) -> Pat {
    let ks = sagasu(n).unwrap();
    set(p, tsumami(&ks, v))
}
// ---------- 小さい道具 ----------
fn aru<'a>(a: &'a [V], i: usize, n: &str) -> R<&'a V> {
    a.get(i).ok_or(format!("{n} needs more arguments"))
}
/// 関数にパターンを渡す。並びを聞いている途中でも呼ばれるので、間違いは取っておいて後で知らせる
fn yobup(f: &V, a: &[V]) -> Pat {
    if let V::Pat(p) = f {
        return p.clone();
    }
    yobu(f, a).and_then(|v| v.pat()).unwrap_or_else(|e| {
        shippai(e);
        Pat::mu()
    })
}
fn ireru(f: &V, p: &Pat) -> Pat {
    yobup(f, &[V::Pat(p.clone())])
}
fn pats(a: &[V]) -> R<Vec<Pat>> {
    a.iter().map(|x| if let V::List(l) = x { Ok(Pat::retsu(pats(l)?)) } else { x.pat() }).collect()
}
fn hoka(o: &Obj, k: &str) -> Option<f64> {
    o.get(k).and_then(|x| x.num())
}
fn hako(v: &V, n: &str) -> Option<Rc<Obj>> {
    if let V::Obj(o) = v {
        Some(o.clone())
    } else {
        shippai(format!("{n} works on sounds with note or s (not on {})", v.moji()));
        None
    }
}
fn kaku(v: &V, n: &str, f: impl FnOnce(&mut Obj)) -> V {
    let Some(o) = hako(v, n) else { return V::Nai };
    let mut o = (*o).clone();
    f(&mut o);
    V::Obj(Rc::new(o))
}
fn jun(l: &V) -> R<Vec<V>> {
    match l {
        V::List(l) => Ok((**l).clone()),
        V::Pat(p) => Ok(vec![V::Pat(p.clone())]),
        v => Ok(vec![v.clone()]),
    }
}
/// JSの関数に渡す音の形
fn hap_v(h: &Hap) -> V {
    let s = |s: Haba| Obj::tsukuru([("begin", V::Num(s.0.f())), ("end", V::Num(s.1.f())), ("duration", V::Num((s.1 - s.0).f()))]);
    let tag = h.fuda.as_ref().and_then(|f| f.get("tags")).cloned();
    let mut o: Obj = [
        ("value", h.v.clone()),
        ("part", s(h.part)),
        ("context", h.fuda.clone().map_or(Obj::tsukuru([]), V::Obj)),
        (
            "hasTag",
            V::kumi("hasTag", move |a| {
                Ok(V::Bool(matches!(&tag, Some(V::List(l)) if a.first().is_some_and(|x| l.iter().any(|y| y.onaji(x))))))
            }),
        ),
    ]
    .into_iter()
    .collect();
    if let Some(w) = h.whole {
        o.insert("whole", s(w));
        o.insert("duration", V::Num((w.1 - w.0).f()))
    }
    let atama = h.atama();
    o.insert("hasOnset", V::kumi("hasOnset", move |_| Ok(V::Bool(atama))));
    V::Obj(Rc::new(o))
}
pub fn euclid(k: i64, n: i64, rot: i64, p: &Pat) -> Pat {
    if n == 0 || k == 0 {
        return Pat::mu();
    }
    let c = (k.abs() + n.abs() - 1) / n.abs();
    let zen = c * n;
    let cb = Bu(c as i128, 1);
    let bo = |b: bool| Pat::pure(V::Bool(b));
    if zen < 0 {
        let zen = -zen;
        let mut b = bjorklund(k, zen);
        let a = b.iter().position(|x| *x).unwrap_or(0);
        b.rotate_left(a);
        let mut v: Vec<(Bu, Pat)> = vec![];
        for x in b {
            if x {
                v.push((ICHI, bo(true)))
            } else if let Some(l) = v.last_mut() {
                l.0 = l.0 + ICHI
            }
        }
        return p.fast(cb).struct_(&Pat::narabe(v).late(Bu::new((rot + a as i64) as i128, zen as i128))).slow(cb);
    }
    let mut b = bjorklund(k, zen);
    b.rotate_right(rot.rem_euclid(zen) as usize);
    p.fast(cb).struct_(&Pat::retsu(b.into_iter().map(bo).collect())).slow(cb)
}
/// 形を少しずつ変える (euclidish, morph)
fn morph(a: &[V], b: &[V], by: Bu) -> Pat {
    let pos = |l: &[V]| l.iter().enumerate().filter(|x| x.1.shin()).map(|(i, _)| Bu::new(i as i128, l.len() as i128)).collect::<Vec<_>>();
    let dur = ICHI / Bu(a.len().max(1) as i128, 1);
    let arc: Vec<Haba> = pos(a)
        .into_iter()
        .zip(pos(b))
        .map(|(x, y)| {
            let s = by * (y - x) + x;
            (s, s + dur)
        })
        .collect();
    Pat::new(move |s| {
        let c = s.0.yuka();
        let q = (s.0 - c, s.0 - c + (s.1 - s.0));
        arc.iter()
            .filter_map(|w| {
                kasanari(*w, q).map(|p| Hap { whole: Some((w.0 + c, w.1 + c)), part: (p.0 + c, p.1 + c), v: V::Bool(true), fuda: None })
            })
            .collect()
    })
    .wakeru()
}
/// ほかの並びを番号や名前で選ぶ
fn erande(tana: &V, p: &Pat, mawaru: bool) -> R<Pat> {
    let n = match tana {
        V::List(l) => l.len(),
        V::Obj(o) => o.len(),
        v => return Err(format!("pick needs an array or an object (got {})", v.moji())),
    };
    if n == 0 {
        return Ok(Pat::mu());
    }
    let tana = tana.clone();
    Ok(p.map(move |i| match &tana {
        V::List(l) => {
            let k = (i.num().unwrap_or(0.0) + 0.5).floor();
            let k = if mawaru { k % n as f64 } else { k.clamp(0.0, n as f64 - 1.0) };
            V::Pat(l.get(k.max(0.0) as usize).and_then(|x| x.pat().ok()).unwrap_or(Pat::mu()))
        }
        V::Obj(o) => o.get(&i.moji()).and_then(|x| x.pat().ok()).map_or_else(
            || {
                shippai(format!("pick has no entry named {}", i.moji()));
                V::Nai
            },
            V::Pat,
        ),
        _ => V::Nai,
    }))
}
fn mi(v: &V) -> Pat {
    match v {
        V::Pat(p) => p.clone(),
        V::Nai => Pat::mu(),
        v => Pat::pure(v.clone()),
    }
}
/// あとで lfo などが名前で探せるように、どのつまみを揺らすか書いておく
fn yurasu(p: &Pat, shu: &str, a: &[V]) -> R<Pat> {
    let Some(V::Obj(o)) = a.first() else { return Err(format!("{shu} needs {{ control: …, … }}")) };
    let na = |k: &str| -> String {
        let l = k.to_lowercase();
        match (shu, l.as_str()) {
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
    let s1 = shu.to_string();
    let mut p = p.awase(&a.get(1).map_or(Ok(Pat::pure(V::Nai)), |x| x.pat())?, false, move |v, id| {
        let v = hako(v, &s1)?;
        let mut o = (*v).clone();
        let mae = o.iter().next_back().map_or(V::Nai, |(k, v)| {
            V::str(&if let (true, V::Obj(m)) = (["lfo", "env", "bmod"].contains(&&**k), v) {
                format!("{k}_{}", m.iter().next_back().map_or("0", |x| x.0))
            } else {
                tsumami::honmyou(k)
            })
        });
        let mut m = if let Some(V::Obj(m)) = o.get(&s1) { (**m).clone() } else { Obj::new() };
        let id = if let V::Nai = id { m.len().to_string() } else { id.moji() };
        if !m.contains_key(&id) {
            m.insert(id.as_str(), Obj::tsukuru([("control", mae)]))
        }
        o.insert(s1.as_str(), V::Obj(Rc::new(m)));
        o.insert("#current", V::str(&id));
        Some(V::Obj(Rc::new(o)))
    });
    for (k, v) in o.iter() {
        if let V::Nai = v {
            continue;
        }
        let (k, shu) = (na(k), shu.to_string());
        p = p.awase(&v.pat()?, false, move |v, c| {
            let V::Obj(o) = v else { return None };
            let mut o = (**o).clone();
            let id = o.get("#current")?.moji();
            let V::Obj(m) = o.get(&shu)? else { return None };
            let mut m = (**m).clone();
            let V::Obj(t) = m.get(&id)? else { return None };
            let mut t = (**t).clone();
            t.insert(k.as_str(), if k.ends_with("ontrol") { V::str(&tsumami::honmyou(&c.moji())) } else { c.clone() });
            m.insert(id, V::Obj(Rc::new(t)));
            o.insert(shu.as_str(), V::Obj(Rc::new(m)));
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
fn narabete(v: &[V]) -> R<Pat> {
    let mut p = Pat::pure(V::list(vec![])).map(|v| v);
    for x in v {
        p = p.awase_mix(&x.pat()?, |a, b| {
            let V::List(l) = a else { return None };
            let mut l = (**l).clone();
            l.push(b.clone());
            Some(V::list(l))
        })
    }
    Ok(p)
}
fn retsu_pat(v: &V) -> R<Pat> {
    if let V::List(l) = v { narabete(l) } else { v.pat() }
}
fn fx(p: &Pat, a: &[V]) -> R<Pat> {
    Ok(p.awase(&narabete(a)?, false, |a, b| {
        let o = hako(a, "FX")?;
        let mut o = (*o).clone();
        let mut l = if let Some(V::List(l)) = o.get("FX") { (**l).clone() } else { vec![] };
        if let V::List(b) = b {
            l.extend(b.iter().cloned())
        }
        o.insert("FX", V::list(l));
        Some(V::Obj(Rc::new(o)))
    }))
}
/// 1歩ずつ削っていった並び
fn kezuru(p: &Pat, a: &V) -> Vec<Pat> {
    let Some(k) = p.kazu else { return vec![p.clone()] };
    let (a, n) = match a {
        V::List(l) => (l.first().and_then(kazu).unwrap_or(0.0), l.get(1).and_then(kazu).unwrap_or(0.0)),
        v => (kazu(v).unwrap_or(0.0), k.f()),
    };
    if n == 0.0 || a == 0.0 || k == ZERO {
        return vec![p.clone()];
    }
    let seg = Bu::kara(a.abs()) / k;
    let mut o = vec![];
    let mut i = 0;
    while (i as f64) < n {
        let s = seg * Bu(i, 1);
        if s > ICHI {
            break;
        }
        o.push(if a > 0.0 { p.zoom(s, ICHI) } else { p.zoom(ZERO, ICHI - s) });
        i += 1
    }
    o
}
fn kezuri(v: Vec<Pat>) -> Pat {
    let k = v.iter().fold(ZERO, |a, p| a + p.kazu.unwrap_or(ZERO));
    Pat::hokou(v.into_iter().map(|p| (Some(p.kazu.unwrap_or(ICHI)), p)).collect()).ho(Some(k))
}
/// 録音を n 個に切る
fn kiru(n: i64) -> Vec<(f64, f64)> {
    (0..n.max(0)).map(|i| (i as f64 / n as f64, (i + 1) as f64 / n as f64)).collect()
}
fn slice(n: &Pat, i: &Pat, o: &Pat) -> Pat {
    let (i, o, k) = (i.clone(), o.clone(), i.kazu);
    n.hiraku(move |n| {
        let (n, o) = (n.clone(), o.clone());
        i.musubu(Tsunagi::Soto, move |i| {
            let (n, i) = (n.clone(), i.num().unwrap_or(0.0));
            o.map(move |v| {
                let g = |i: f64| match &n {
                    V::List(l) => l.get(i as usize).cloned().unwrap_or(V::Nai),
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
    .ho(k)
}
fn nagasa(h: &Hap) -> f64 {
    h.whole.map_or(1.0, |w| (w.1 - w.0).f())
}
// ---------- 関数の表 ----------
/// hiki=受け取る数(パターン自身もふくむ), wakeru=引数もパターンにできる, ho=歩数をそのまま残す, step=歩数でつなぐ, f=譜面で作った関数
#[derive(Clone)]
struct Hyou {
    hiki: usize,
    wakeru: bool,
    ho: bool,
    step: bool,
    f: Option<V>,
}
/// 「名前,別名 受け取る数 印」。印: n=引数をパターンのまま渡す h=歩数を残す s=歩数でつなぐ
const HYOU: &str = "arpWith 2;arp 2 n;round 1;floor 1;log2 1;ceil 1;toBipolar 1;fromBipolar 1;range 3;rangex 3;range2 3;ratio 1;compress 3;compressSpan,compressspan 2;fastGap,fastgap 2;focus 3;focusSpan,focusspan 2;ply 2;fast 2 h;slow,sparsity 2;inside 3;outside 3;lastOf 3;firstOf,every 3;apply 2;cpm 2;early 2 h;late 2 h;zoom 3;zoomArc,zoomarc 2;bite 3 n;isobite,cyclestruct,cycleStruct 2 n;linger 2 h;segment,seg 2;swingBy 3;swing 2;invert,inv 1 h;when 3;off 3;brak 1;rev 1 nh;revv 1;pressBy 2;press 1;palindrome 1 h;\
echoWith,echowith,stutWith,stutwith 4;applyN 3;plyWith,plywith 3;plyForEach,plyforeach 3;iter 2 h;iterBack,iterback 2 h;repeatCycles 2 h;chunk,slowchunk,slowChunk 3 h;chunkBack,chunkback 3 h;fastchunk,fastChunk 3 h;chunkinto,chunkInto 3;chunkbackinto,chunkBackInto 3;bypass 2 h;ribbon,rib 3;filter 2;filterWhen 2;within 4;pace,steps 2;take,s_add 2 s;drop,s_sub 2 s;extend,s_extend 2 s;replicate 2 s;expand,s_expand 2 s;contract,s_contract 2 s;shrink,s_taper 2 s;grow 2 s;beat 3;shuffle 2;scramble 2;seed 2;degradeByWith 3;degradeBy 2 h;degrade 1 h;undegradeBy 2 h;undegrade 1 h;\
sometimesBy 3;sometimes 2;someCyclesBy 3;someCycles 2;often 2;rarely 2;almostNever 2;almostAlways 2;never 2;always 2;smooth 1;pick 2;pickmod 2;pickF 3;pickmodF 3;pickOut 2;pickmodOut 2;pickRestart 2;pickmodRestart 2;pickReset 2;pickmodReset 2;inhabit,pickSqueeze 2;inhabitmod,pickmodSqueeze 2;euclid 3;bjork 2;euclidrot,euclidRot 4;euclidLegato 3;euclidLegatoRot 4;euclidish,eish 4;adsr 2;ad 2;ds 2;ar 2;control 2;sysex 2;as 2;scrub 2 n;hurry 2;juxBy,juxby 3;juxFlipBy,juxflipby,fluxBy,fluxby 3;jux 2;juxFlip,juxflip,flux 2;echo 4;stut 4;hsla 5;hsl 4;\
chop 2;striate 2;loopAt,loopat 2;slice 3 n;splice 3 n;fit 1;loopAtCps,loopatcps 3;timeline 2 n;transpose,trans 2;scaleTranspose,scaleTrans,strans 2;scale 2 h;voicings 2;rootNotes 2;voicing 1";
/// 絵をかくだけ、文字を出すだけのもの。音は変わらないので、そのまま通す
const E: &str = "pianoroll punchcard wordfall spiral pitchwheel scope fscope tscope spectrum waveform draw animate drawLine onPaint markcss log logValues print onTrigger onTriggerTime onSchedule colour rescale moveXY zoomIn";
/// 書き出しでは意味がないもの: 理由
const DERU: &[(&str, &str)] = &[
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
fn deru(n: &str) -> Option<String> {
    DERU.iter().find(|x| x.0 == n).map(|x| format!("{n}: {}", x.1))
}
fn e_dake(n: &str) -> bool {
    E.split(' ').any(|x| x == n || n.strip_prefix('_') == Some(x))
}
fn hyou(n: &str) -> Option<Hyou> {
    thread_local! { static M: HashMap<&'static str, Hyou> = HYOU.split(';').flat_map(|l| { let mut w = l.split(' '); let na = w.next().unwrap(); let hiki = w.next().unwrap().parse().unwrap(); let s = w.next().unwrap_or(""); let h = Hyou { hiki, wakeru: !s.contains('n'), ho: s.contains('h'), step: s.contains('s'), f: None }; na.split(',').map(move |x| (x, h.clone())) }).collect(); }
    JIBUN.with_borrow(|j| j.get(n).cloned()).or_else(|| M.with(|m| m.get(n).cloned()))
}
/// 引数がパターンなら、その値ごとに関数を動かしてつなぐ
fn ugokasu(n: &str, h: &Hyou, a: &[V], p: &Pat) -> R<Pat> {
    let naka = {
        let (n, f) = (n.to_string(), h.f.clone());
        move |a: &[V], p: &Pat| match &f {
            Some(f) => {
                let mut a = a.to_vec();
                a.push(V::Pat(p.clone()));
                yobu(f, &a)?.pat()
            }
            None => waza(&n, a, p),
        }
    };
    let r = if h.hiki == 1 {
        naka(&[], p)?
    } else if !h.wakeru {
        naka(&a.iter().map(|x| x.pat().map(V::Pat)).collect::<R<Vec<_>>>()?, p)?
    } else {
        let q = a.iter().map(|x| x.pat()).collect::<R<Vec<_>>>()?;
        if q.iter().all(|x| x.sono.is_some()) {
            naka(&q.iter().map(|x| (**x.sono.as_ref().unwrap()).clone()).collect::<Vec<_>>(), p)?
        } else {
            let mut l = q[0].map(|v| V::list(vec![v]));
            for x in &q[1..] {
                l = l.awase(x, false, |a, b| {
                    let V::List(l) = a else { return None };
                    let mut l = (**l).clone();
                    l.push(b.clone());
                    Some(V::list(l))
                })
            }
            let p = p.clone();
            let f = move |v: &V| {
                let V::List(l) = v else { return Pat::mu() };
                naka(l, &p).unwrap_or_else(|e| {
                    shippai(e);
                    Pat::mu()
                })
            };
            if h.step { l.ho_join(f) } else { l.hiraku(f) }
        }
    };
    Ok(if h.ho { r.ho(p.kazu) } else { r })
}
fn yobidasu(n: &str, h: &Hyou, a: &[V], p: &Pat) -> R<Pat> {
    if h.hiki == 2 && a.len() != 1 {
        return ugokasu(n, h, &[V::Pat(Pat::retsu(pats(a)?))], p);
    }
    if a.len() + 1 != h.hiki {
        return Err(format!(".{n}() takes {} arguments but got {}", h.hiki - 1, a.len()));
    }
    ugokasu(n, h, a, p)
}
/// 関数の中身。a は値(数・文字・関数・配列)になっている
fn waza(na: &str, a: &[V], p: &Pat) -> R<Pat> {
    let n = |i: usize| aru(a, i, na).and_then(|v| kazu(v).ok_or(format!("{na} needs a number (got {})", v.moji())));
    let b = |i: usize| n(i).and_then(|x| if x.is_finite() { Ok(Bu::kara(x)) } else { Err(format!("{na} got an invalid number")) });
    let f = |i: usize, p: &Pat| ireru(&a[i], p);
    let q = |i: usize| mi(&a[i]);
    let w = |n: &str, a: &[V]| waza(n, a, p);
    let bo = |x: bool| Pat::pure(V::Bool(x));
    let haba = |v: &V| -> R<Haba> {
        let V::Obj(o) = v else { return Err(format!("{na} needs {{ begin, end }}")) };
        Ok((Bu::kara(hoka(o, "begin").unwrap_or(0.0)), Bu::kara(hoka(o, "end").unwrap_or(1.0))))
    };
    let suu = |f: fn(f64) -> f64| {
        p.map(move |v| {
            kazu(&v).map_or_else(
                || {
                    shippai(format!("{} is not a number", v.moji()));
                    V::Nai
                },
                |x| V::Num(f(x)),
            )
        })
    };
    let retsu = |v: &V| if let V::List(l) = v { (**l).clone() } else { vec![v.clone()] };
    let chunk = |atama: bool, hayai: bool| -> R<Pat> {
        let k = n(0)? as usize;
        let mut v = vec![bo(true)];
        v.extend((1..k).map(|_| bo(false)));
        let bin = Pat::retsu(v).iter(b(0)?, atama);
        let p = if hayai { p.clone() } else { p.kurikaesu(b(0)?) };
        let g = f(1, &p);
        Ok(bin.hiraku(move |v| if v.shin() { g.clone() } else { p.clone() }))
    };
    let tokidoki = |x: f64| -> R<Pat> {
        Ok(Pat::kasane(vec![sg::herasu(p, &sg::rand(), x), f(0, &sg::herasu(p, &kaeru(&sg::rand(), |r| 1.0 - r), 1.0 - x))]))
    };
    let into = |bin: Pat, g: V| -> Pat {
        let p = p.clone();
        bin.haps(move |h| {
            h.into_iter()
                .map(|h| {
                    let v = if h.v.shin() {
                        let w = h.whole.unwrap_or(h.part);
                        ireru(&g, &ribbon(&p, w.0, w.1 - w.0))
                    } else {
                        p.clone()
                    };
                    Hap { v: V::Pat(v), ..h }
                })
                .collect()
        })
        .hiraku(mi)
    };
    let jux = |by: f64, g: &V| -> Pat {
        let pan = move |p: &Pat, z: f64| {
            p.map(move |v| {
                kaku(&v, "jux", |o| {
                    let x = hoka(o, "pan").unwrap_or(0.5);
                    o.insert("pan", V::Num(x + z))
                })
            })
        };
        Pat::kasane(vec![pan(p, -by / 2.0), ireru(g, &pan(p, by / 2.0))])
    };
    let echo = |t: f64, dt: f64, fb: f64| {
        Pat::kasane((0..t.max(0.0) as i32).map(|i| tsukeru(&p.late(Bu::kara(dt) * Bu(i as i128, 1)), "gain", V::Num(fb.powi(i)))).collect())
    };
    let tag = |v: &[(&str, V)]| set(p, V::Obj(Rc::new(v.iter().cloned().collect())));
    let loop_at =
        |k: f64, cps: f64| -> R<Pat> { Ok(tsukeru(&tsukeru(p, "speed", V::Num(1.0 / k * cps)), "unit", V::str("c")).slow(Bu::kara(k))) };
    Ok(match na {
        "arpWith" => {
            let g = a[0].clone();
            atsumeru(p).map(move |v| V::Pat(yobup(&g, &[v]))).haps(|h| h).hiraku(mi).haps(|h| {
                h.into_iter()
                    .map(|h| {
                        let v = if let V::Obj(o) = &h.v { o.get("value").cloned().unwrap_or(V::Nai) } else { V::Nai };
                        Hap { v, ..h }
                    })
                    .collect()
            })
        }
        "arp" => {
            let i = q(0);
            atsumeru(p).hiraku(move |v| {
                let v = v.clone();
                i.map(move |i| {
                    if let V::List(l) = &v {
                        let k = kazu(&i).unwrap_or(0.0).rem_euclid(l.len() as f64) as usize;
                        if let Some(V::Obj(o)) = l.get(k) { o.get("value").cloned().unwrap_or(V::Nai) } else { V::Nai }
                    } else {
                        V::Nai
                    }
                })
            })
        }
        "round" => suu(|x| (x + 0.5).floor()),
        "floor" => suu(f64::floor),
        "ceil" => suu(f64::ceil),
        "log2" => suu(f64::log2),
        "toBipolar" => suu(|x| x * 2.0 - 1.0),
        "fromBipolar" => suu(|x| (x + 1.0) / 2.0),
        "range" => {
            let (x, y) = (n(0)?, n(1)?);
            awaseru(&awaseru(p, "mul", "in", &Pat::pure(V::Num(y - x))), "add", "in", &Pat::pure(V::Num(x)))
        }
        "rangex" => {
            let (x, y) = (n(0)?.ln(), n(1)?.ln());
            kaeru(p, move |v| (v * (y - x) + x).exp())
        }
        "range2" => {
            let (x, y) = (n(0)?, n(1)?);
            kaeru(p, move |v| (v + 1.0) / 2.0 * (y - x) + x)
        }
        "ratio" => p.map(|v| {
            if let V::List(l) = &v {
                V::Num(l.iter().skip(1).filter_map(kazu).fold(l.first().and_then(kazu).unwrap_or(f64::NAN), |a, b| a / b))
            } else {
                v
            }
        }),
        "compress" => p.compress(b(0)?, b(1)?),
        "compressSpan" | "compressspan" => {
            let h = haba(&a[0])?;
            p.compress(h.0, h.1)
        }
        "fastGap" | "fastgap" => p.fast_gap(b(0)?),
        "focus" => p.shoten(b(0)?, b(1)?),
        "focusSpan" | "focusspan" => {
            let h = haba(&a[0])?;
            p.shoten(h.0, h.1)
        }
        "ply" => {
            let k = b(0)?;
            p.tsumeru(move |v| Pat::pure(v.clone()).fast(k)).ho(p.kazu.map(|h| h * k))
        }
        "fast" => p.fast(b(0)?),
        "slow" | "sparsity" => p.slow(b(0)?),
        "inside" => f(1, &p.slow(b(0)?)).fast(b(0)?),
        "outside" => f(1, &p.fast(b(0)?)).slow(b(0)?),
        "lastOf" => {
            let k = n(0)? as usize;
            let mut v = vec![p.clone(); k.max(1) - 1];
            v.push(f(1, p));
            Pat::junban_sono(v)
        }
        "firstOf" | "every" => {
            let k = n(0)? as usize;
            let mut v = vec![f(1, p)];
            v.extend(vec![p.clone(); k.max(1) - 1]);
            Pat::junban_sono(v)
        }
        "apply" => f(0, p),
        "cpm" => p.fast(Bu::kara(n(0)? / 60.0 / HAYASA.get())),
        "early" => p.early(b(0)?),
        "late" => p.late(b(0)?),
        "zoom" => p.zoom(b(0)?, b(1)?),
        "zoomArc" | "zoomarc" => {
            let h = haba(&a[0])?;
            p.zoom(h.0, h.1)
        }
        "bite" => bite(p, &q(0), &q(1)),
        "isobite" | "cyclestruct" | "cycleStruct" => {
            let s = q(0);
            let g = Rc::new(move |c: Bu| {
                let mut h: Vec<Hap> =
                    s.kiku(c, c + ICHI).into_iter().filter(|h| h.v.num() != Some(0.0) && !matches!(h.v, V::Bool(false))).collect();
                h.sort_by_key(|h| h.whole.map(|w| w.0));
                h
            });
            let g2 = g.clone();
            let st = Pat::new(move |s| {
                g(s.0.yuka())
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, h)| Some(Hap { part: kasanari(s, h.part)?, v: V::Num(i as f64), ..h }))
                    .collect()
            })
            .wakeru();
            let kz = Pat::new(move |s| {
                let c = s.0.yuka();
                vec![Hap { whole: Some((c, c + ICHI)), part: s, v: V::Num(g2(c).len() as f64), fuda: None }]
            })
            .wakeru();
            let p = p.clone();
            let hy = kz.hiraku(move |k| p.fast(Bu::kara(k.num().unwrap_or(0.0))));
            bite(&hy, &kz, &st)
        }
        "linger" => {
            let t = b(0)?;
            if t == ZERO {
                Pat::mu()
            } else if t < ZERO {
                p.zoom(t + ICHI, ICHI).slow(t)
            } else {
                p.zoom(ZERO, t).slow(t)
            }
        }
        "segment" | "seg" => p.segment(b(0)?),
        "swingBy" | "swing" => {
            let (s, k) = if na == "swing" { (Bu(1, 3), b(0)?) } else { (b(0)?, b(1)?) };
            let z = s / Bu(2, 1);
            let zure = Pat::kasane(vec![
                Pat::retsu(vec![Pat::pure(V::Num(0.0)), Pat::mu()]),
                Pat::retsu(vec![Pat::mu(), Pat::pure(V::Num(z.f()))]).late(z),
            ]);
            let u = p.slow(k);
            zure.hiraku(move |t| u.late(Bu::kara(t.num().unwrap_or(0.0)))).fast(k)
        }
        "invert" | "inv" => p.map(|v| V::Bool(!v.shin())),
        "when" => {
            if a[0].shin() {
                f(1, p)
            } else {
                p.clone()
            }
        }
        "off" => Pat::kasane(vec![p.clone(), f(1, &p.late(b(0)?))]),
        "brak" => {
            let k = Pat::retsu(vec![p.clone(), Pat::mu()]).late(Bu(1, 4));
            let p = p.clone();
            Pat::junban(vec![bo(false), bo(true)]).hiraku(move |v| if v.shin() { k.clone() } else { p.clone() })
        }
        "rev" => p.rev(),
        "revv" => {
            let g = |s: Haba| (ZERO - s.1, ZERO - s.0);
            p.compose(g, g)
        }
        "pressBy" | "press" => {
            let r = if na == "press" { Bu(1, 2) } else { b(0)? };
            p.tsumeru(move |v| Pat::pure(v.clone()).compress(r, ICHI))
        }
        "palindrome" => Pat::junban_sono(vec![p.clone(), p.rev()]),
        "echoWith" | "echowith" | "stutWith" | "stutwith" => {
            let t = b(1)?;
            Pat::kasane(
                (0..n(0)?.max(0.0) as i32).map(|i| yobup(&a[2], &[V::Pat(p.late(t * Bu(i as i128, 1))), V::Num(i as f64)])).collect(),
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
            p.tsumeru(move |v| {
                let mut x = Pat::pure(v.clone());
                let mut o = vec![];
                for _ in 0..k.yuka().0 {
                    o.push(x.clone());
                    x = ireru(&g, &x)
                }
                Pat::junban(o).fast(k)
            })
            .ho(p.kazu.map(|h| h * k))
        }
        "plyForEach" | "plyforeach" => {
            let (k, g) = (b(0)?, a[1].clone());
            p.tsumeru(move |v| {
                let x = Pat::pure(v.clone());
                let mut o = vec![x.clone()];
                o.extend((1..k.yuka().0).map(|i| yobup(&g, &[V::Pat(x.clone()), V::Num(i as f64)])));
                Pat::junban(o).fast(k)
            })
            .ho(p.kazu.map(|h| h * k))
        }
        "iter" => p.iter(b(0)?, false),
        "iterBack" | "iterback" => p.iter(b(0)?, true),
        "repeatCycles" => p.kurikaesu(b(0)?),
        "chunk" | "slowchunk" | "slowChunk" => chunk(true, false)?,
        "chunkBack" | "chunkback" => chunk(false, false)?,
        "fastchunk" | "fastChunk" => chunk(true, true)?,
        "chunkinto" | "chunkInto" | "chunkbackinto" | "chunkBackInto" => {
            let mut v = vec![bo(true)];
            v.extend((1..n(0)? as usize).map(|_| bo(false)));
            let r = Pat::retsu(v);
            into(if na.to_lowercase().contains("back") { r.iter(b(0)?, false).early(ICHI) } else { r.iter(b(0)?, true) }, a[1].clone())
        }
        "bypass" => {
            if n(0)?.trunc() != 0.0 {
                Pat::mu()
            } else {
                p.clone()
            }
        }
        "ribbon" | "rib" => ribbon(p, b(0)?, b(1)?),
        "filter" => {
            let g = a[0].clone();
            p.nokosu(move |h| {
                yobu(&g, &[hap_v(h)])
                    .unwrap_or_else(|e| {
                        shippai(e);
                        V::Nai
                    })
                    .shin()
            })
        }
        "filterWhen" => {
            let g = a[0].clone();
            p.nokosu(move |h| {
                yobu(&g, &[V::Num(h.whole.unwrap_or(h.part).0.f())])
                    .unwrap_or_else(|e| {
                        shippai(e);
                        V::Nai
                    })
                    .shin()
            })
        }
        "within" => {
            let (x, y) = (n(0)?, n(1)?);
            let naka = move |h: &Hap| {
                let t = h.whole.unwrap_or(h.part).0.nokori().f();
                t >= x && t <= y
            };
            Pat::kasane(vec![f(2, &p.nokosu(naka)), p.nokosu(move |h| !naka(h))])
        }
        "pace" | "steps" => p.pace(b(0)?),
        "take" | "s_add" => toru(p, b(0)?),
        "drop" | "s_sub" => match p.kazu {
            None => Pat::aida(ZERO),
            Some(k) => {
                let i = b(0)?;
                if i < ZERO { toru(p, k + i) } else { toru(p, ZERO - (k - i)) }
            }
        },
        "extend" | "s_extend" => {
            let k = b(0)?;
            p.fast(k).ho(p.kazu.map(|h| h * k))
        }
        "replicate" => {
            let k = b(0)?;
            p.kurikaesu(k).fast(k).ho(p.kazu.map(|h| h * k))
        }
        "expand" | "s_expand" => {
            let k = b(0)?;
            p.clone().ho(p.kazu.map(|h| h * k))
        }
        "contract" | "s_contract" => {
            let k = b(0)?;
            p.clone().ho(p.kazu.map(|h| h / k))
        }
        "shrink" | "s_taper" => {
            if p.kazu.is_none() {
                Pat::aida(ZERO)
            } else {
                kezuri(kezuru(p, &a[0]))
            }
        }
        "grow" => {
            if p.kazu.is_none() {
                Pat::aida(ZERO)
            } else {
                let mut v = kezuru(p, &V::Num(-n(0)?));
                v.reverse();
                kezuri(v)
            }
        }
        "beat" => {
            let (t, d) = (n(0)?, n(1)?);
            let t = Bu::kara(t.rem_euclid(d));
            let d = Bu::kara(d);
            p.hiraku(move |v| Pat::pure(v.clone()).compress(t / d, (t + ICHI) / d))
        }
        "shuffle" | "scramble" => {
            let k = n(0)? as i128;
            let kb = Bu(k, 1);
            let i = if na == "shuffle" { sg::randrun(k) } else { sg::irand(k as f64).segment(kb) };
            let v: Vec<Pat> = (0..k).map(|i| p.zoom(Bu(i, 1) / kb, Bu(i + 1, 1) / kb).kurikaesu(kb).fast(kb)).collect();
            i.hiraku(move |i| v.get(i.num().unwrap_or(0.0) as usize).cloned().unwrap_or(Pat::mu()))
        }
        "seed" => {
            let k = n(0)?;
            sg::tane(p, move |_| k)
        }
        "degradeByWith" => sg::herasu(p, &q(0), n(1)?),
        "degradeBy" => sg::herasu(p, &sg::rand(), n(0)?),
        "degrade" => sg::herasu(p, &sg::rand(), 0.5),
        "undegradeBy" | "undegrade" => sg::herasu(p, &kaeru(&sg::rand(), |r| 1.0 - r), if a.is_empty() { 0.5 } else { n(0)? }),
        "sometimesBy" => {
            let x = n(0)?;
            Pat::kasane(vec![sg::herasu(p, &sg::rand(), x), f(1, &sg::herasu(p, &kaeru(&sg::rand(), |r| 1.0 - r), 1.0 - x))]).hitotsu()
        }
        "sometimes" => tokidoki(0.5)?.hitotsu(),
        "often" => tokidoki(0.75)?.hitotsu(),
        "rarely" => tokidoki(0.25)?.hitotsu(),
        "almostNever" => tokidoki(0.1)?.hitotsu(),
        "almostAlways" => tokidoki(0.9)?.hitotsu(),
        "never" => p.clone(),
        "always" => f(0, p),
        "someCyclesBy" | "someCycles" => {
            let (x, i) = if na == "someCycles" { (0.5, 0) } else { (n(0)?, 1) };
            Pat::kasane(vec![
                sg::herasu(p, &sg::rand().segment(ICHI), x),
                f(i, &sg::herasu(p, &kaeru(&sg::rand(), |r| 1.0 - r).segment(ICHI), 1.0 - x)),
            ])
            .hitotsu()
        }
        "smooth" => sg::smooth(p),
        "pick" | "pickmod" => erande(&a[0], p, na != "pick")?.hiraku(mi),
        "pickF" | "pickmodF" => {
            let (i, p2) = (erande(&a[1], &q(0), na != "pickF")?, p.clone());
            i.hiraku(move |g| {
                if let V::Pat(g) = g {
                    let p = p2.clone();
                    g.hiraku(move |g| ireru(g, &p))
                } else {
                    Pat::mu()
                }
            })
        }
        "pickOut" | "pickmodOut" => erande(&a[0], p, na != "pickOut")?.musubu(Tsunagi::Soto, mi),
        "pickRestart" | "pickmodRestart" => erande(&a[0], p, na != "pickRestart")?.modosu(true, mi),
        "pickReset" | "pickmodReset" => erande(&a[0], p, na != "pickReset")?.modosu(false, mi),
        "inhabit" | "pickSqueeze" => erande(&a[0], p, false)?.tsumeru(mi),
        "inhabitmod" | "pickmodSqueeze" => erande(&a[0], p, true)?.tsumeru(mi),
        "euclid" => euclid(n(0)? as i64, n(1)? as i64, 0, p),
        "bjork" => {
            let l = retsu(&a[0]);
            let g = |i: usize| l.get(i).and_then(kazu);
            let k = g(0).ok_or("bjork needs [pulses, steps, rotation]")?;
            euclid(k as i64, g(1).unwrap_or(k) as i64, g(2).unwrap_or(0.0) as i64, p)
        }
        "euclidrot" | "euclidRot" => euclid(n(0)? as i64, n(1)? as i64, n(2)? as i64, p),
        "euclidLegato" => euclid(n(0)? as i64, -n(1)? as i64, 0, p),
        "euclidLegatoRot" => euclid(n(0)? as i64, -n(1)? as i64, n(2)? as i64, p),
        "euclidish" | "eish" => {
            let (k, m) = (n(0)? as i64, n(1)? as i64);
            let v: Vec<V> = bjorklund(k, m).into_iter().map(V::Bool).collect();
            p.struct_(&morph(&v, &vec![V::Bool(true); k.max(0) as usize], b(2)?)).ho(Some(Bu(m as i128, 1)))
        }
        "adsr" => {
            let l = retsu(&a[0]);
            let g = |i: usize| l.get(i).cloned().unwrap_or(V::Nai);
            tag(&[("attack", g(0)), ("decay", g(1)), ("sustain", g(2)), ("release", g(3))])
        }
        "ad" => {
            let l = retsu(&a[0]);
            tsukeru(&tsukeru(p, "attack", l[0].clone()), "decay", l.get(1).unwrap_or(&l[0]).clone())
        }
        "ds" => {
            let l = retsu(&a[0]);
            tag(&[("decay", l[0].clone()), ("sustain", l.get(1).cloned().unwrap_or(V::Num(0.0)))])
        }
        "ar" => {
            let l = retsu(&a[0]);
            tag(&[("attack", l[0].clone()), ("release", l.get(1).unwrap_or(&l[0]).clone())])
        }
        "control" | "sysex" => {
            let l = retsu(&a[0]);
            let (x, y) = if na == "control" { ("ccn", "ccv") } else { ("sysexid", "sysexdata") };
            tsukeru(&tsukeru(p, x, l[0].clone()), y, l.get(1).cloned().unwrap_or(V::Nai))
        }
        "as" => {
            let k: Vec<String> = retsu(&a[0]).iter().map(|x| tsumami::honmyou(&x.moji())).collect();
            p.map(move |v| {
                let v = if let V::List(l) = &v { (**l).clone() } else { vec![v] };
                V::Obj(Rc::new(k.iter().zip(v).map(|(k, v)| (k.as_str(), v)).collect()))
            })
        }
        "scrub" => {
            let p = p.clone();
            q(0).musubu(Tsunagi::Soto, move |v| {
                let (x, y) =
                    if let V::List(l) = v { (l[0].clone(), l.get(1).cloned().unwrap_or(V::Num(1.0))) } else { (v.clone(), V::Num(1.0)) };
                tsukeru(&awaseru(&tsukeru(&p, "begin", x), "mul", "in", &Pat::pure(Obj::tsukuru([("speed", y)]))), "clip", V::Num(1.0))
            })
        }
        "hurry" => awaseru(&p.fast(b(0)?), "mul", "in", &Pat::pure(Obj::tsukuru([("speed", a[0].clone())]))),
        "juxBy" | "juxby" => jux(n(0)?, &a[1]),
        "jux" => jux(1.0, &a[0]),
        "juxFlipBy" | "juxflipby" | "fluxBy" | "fluxby" | "juxFlip" | "juxflip" | "flux" => {
            let (x, g) = if a.len() == 1 { (1.0, 0) } else { (n(0)?, 1) };
            let (m, h) = (jux(x, &a[g]), jux(-x, &a[g]));
            Pat::junban(vec![bo(true), bo(false)]).hiraku(move |v| if v.shin() { m.clone() } else { h.clone() })
        }
        "echo" => echo(n(0)?, n(1)?, n(2)?),
        "stut" => echo(n(0)?, n(2)?, n(1)?),
        "hsla" => tag(&[("color", V::str(&format!("hsla({}turn,{}%,{}%,{})", n(0)?, n(1)? * 100.0, n(2)? * 100.0, n(3)?)))]),
        "hsl" => tag(&[("color", V::str(&format!("hsl({}turn,{}%,{}%)", n(0)?, n(1)? * 100.0, n(2)? * 100.0)))]),
        "chop" => {
            let k = n(0)? as i64;
            p.tsumeru(move |v| {
                Pat::retsu(
                    kiru(k)
                        .into_iter()
                        .map(|(x, y)| {
                            Pat::pure(kaku(v, "chop", |o| {
                                let (b, e) = match (hoka(o, "begin"), hoka(o, "end")) {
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
            .ho(p.kazu.map(|h| h * Bu(k as i128, 1)))
        }
        "striate" => {
            let k = n(0)? as i64;
            let s = Pat::junban(
                kiru(k).into_iter().map(|(x, y)| Pat::pure(Obj::tsukuru([("begin", V::Num(x)), ("end", V::Num(y))]))).collect(),
            );
            awaseru(p, "set", "in", &s).fast(b(0)?).ho(p.kazu.map(|h| h * Bu(k as i128, 1)))
        }
        "loopAt" | "loopat" => {
            let k = n(0)?;
            let (p2, k2) = (p.clone(), p.kazu.map(|h| h / Bu::kara(k)));
            Pat::new(move |s| {
                let c = HAYASA.get();
                let q = tsukeru(&tsukeru(&p2, "speed", V::Num(1.0 / k * c)), "unit", V::str("c")).slow(Bu::kara(k));
                q.kiku(s.0, s.1)
            })
            .ho(k2)
        }
        "loopAtCps" | "loopatcps" => loop_at(n(0)?, n(1)?)?,
        "slice" => slice(&q(0), &q(1), p),
        "splice" => slice(&q(0), &q(1), p)
            .haps(|h| {
                h.into_iter()
                    .map(|h| {
                        let l = nagasa(&h);
                        Hap {
                            v: kaku(&h.v, "splice", |o| {
                                if !o.contains_key("speed") {
                                    let s = HAYASA.get() / hoka(o, "_slices").unwrap_or(f64::NAN) / l;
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
            .ho(q(1).kazu),
        "fit" => p.haps(|h| {
            h.into_iter()
                .map(|h| {
                    let l = nagasa(&h);
                    Hap {
                        v: kaku(&h.v, "fit", |o| {
                            let d = hoka(o, "end").unwrap_or(1.0) - hoka(o, "begin").unwrap_or(0.0);
                            o.insert("speed", V::Num(HAYASA.get() / l * d));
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
            .hiraku(move |t| p2.late(Bu::kara(t.num().unwrap_or(0.0))))
            .ho(p.kazu)
        }
        "transpose" | "trans" => onkai::transpose(&a[0], p),
        "scaleTranspose" | "scaleTrans" | "strans" => onkai::scale_transpose(&a[0], p),
        "scale" => onkai::scale(&a[0], p),
        "voicings" => {
            let d = a[0].moji();
            p.musubu(Tsunagi::Soto, move |v| onkai::voicings(&d, v))
        }
        "rootNotes" => {
            let o = a[0].clone();
            p.map(move |v| onkai::root_notes(&o, &v))
        }
        "voicing" => p.musubu(Tsunagi::Soto, onkai::voicing),
        _ => {
            let _ = w;
            return Err(format!("{na} is empty"));
        }
    })
}
/// 長さのわからない値1つで包む (Strudelの reify(x).fmap(…).innerJoin() と同じ区切り方)
trait Hitotsu {
    fn hitotsu(self) -> Pat;
}
impl Hitotsu for Pat {
    fn hitotsu(self) -> Pat {
        self.wakeru().ho(None)
    }
}
fn ribbon(p: &Pat, o: Bu, c: Bu) -> Pat {
    let p = p.early(o);
    Pat::pure(V::Num(1.0)).slow(c).modosu(true, move |_| p.clone())
}
fn toru(p: &Pat, i: Bu) -> Pat {
    let Some(k) = p.kazu else { return Pat::aida(ZERO) };
    if k <= ZERO || i == ZERO {
        return Pat::aida(ZERO);
    }
    let ura = i < ZERO;
    let r = (if ura { ZERO - i } else { i }) / k;
    if r >= ICHI {
        p.clone()
    } else if ura {
        p.zoom(ICHI - r, ICHI)
    } else {
        p.zoom(ZERO, r)
    }
}
fn bite(p: &Pat, n: &Pat, i: &Pat) -> Pat {
    let p = p.clone();
    i.awase(n, false, |i, n| Some(V::list(vec![i.clone(), n.clone()]))).tsumeru(move |v| {
        let V::List(l) = v else { return Pat::mu() };
        let (i, n) = (Bu::kara(l[0].num().unwrap_or(0.0)), Bu::kara(l[1].num().unwrap_or(1.0)));
        if n == ZERO {
            return Pat::mu();
        }
        let a = (i / n).nokori();
        p.zoom(a, a + ICHI / n)
    })
}
/// 同時に鳴る音を1つの配列にまとめる
fn atsumeru(p: &Pat) -> Pat {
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
// ---------- 関数を名前で探す ----------
/// 足りないうちは残りを待つ関数にする: every(4, rev) や fast(2) のように、まだパターンをもらっていない形で渡せる
fn matsu(n: &str, k: usize, f: Kumi, mae: Vec<V>) -> V {
    let na = n.to_string();
    V::kumi(&format!("=>{}", k - mae.len()), move |a| {
        let mut v = mae.clone();
        v.extend(a.iter().cloned());
        if v.len() >= k {
            v.truncate(k);
            f(&v)
        } else {
            Ok(matsu(&na, k, f.clone(), v))
        }
    })
}
fn pf(v: Pat) -> R<V> {
    Ok(V::Pat(v))
}
fn omomi(a: &[V]) -> R<Vec<(Option<Bu>, Pat)>> {
    a.iter()
        .map(|x| {
            Ok(if let V::List(l) = x {
                (l.first().filter(|v| !matches!(v, V::Nai)).map(bu).transpose()?, aru(l, 1, "stepcat")?.pat()?)
            } else {
                let p = x.pat()?;
                (Some(p.kazu.unwrap_or(ICHI)), p)
            })
        })
        .collect()
}
fn hokou(a: &[V]) -> R<Pat> {
    let v = omomi(a)?;
    let k = if v.len() == 1 { v[0].0 } else { None };
    let p = Pat::hokou(v);
    Ok(if k.is_some() { p.ho(k) } else { p })
}
/// 歩数のちがう並びを、いちばん長いものに合わせて重ねる。yose: 0=左 1=右 2=まんなか
fn yoseru(v: Vec<Pat>, yose: u8) -> Pat {
    if v.len() < 2 {
        return v.into_iter().next().unwrap_or(Pat::mu());
    }
    let k = v.iter().filter_map(|p| p.kazu).max().unwrap_or(ICHI);
    Pat::kasane(
        v.into_iter()
            .map(|p| {
                let z = k - p.kazu.unwrap_or(ICHI);
                if z == ZERO {
                    return p;
                }
                let a = |z: Bu| (Some(z), Pat::aida(z));
                let h = z / Bu(2, 1);
                let p = (Some(p.kazu.unwrap_or(ICHI)), p);
                Pat::hokou(match yose {
                    0 => vec![p, a(z)],
                    1 => vec![a(z), p],
                    _ => vec![a(h), p, a(h)],
                })
            })
            .collect(),
    )
}
fn tsuzuku(v: &V) -> R<(Pat, usize)> {
    match v {
        V::List(l) if l.is_empty() => Ok((Pat::mu(), 0)),
        V::List(l) if l.len() == 1 => tsuzuku(&l[0]),
        V::List(l) => Ok((Pat::retsu(l.iter().map(|x| tsuzuku(x).map(|x| x.0)).collect::<R<Vec<_>>>()?), l.len())),
        v => Ok((v.pat()?, 1)),
    }
}
fn polymeter(a: &[V]) -> R<Pat> {
    if !matches!(a.first(), Some(V::List(_))) {
        return Ok(Pat::polymeter(pats(a)?));
    }
    let v = a.iter().map(tsuzuku).collect::<R<Vec<_>>>()?;
    let k = v[0].1;
    Ok(Pat::kasane(
        v.into_iter().filter(|x| x.1 > 0).map(|(p, n)| if n == k { p } else { p.fast(Bu::new(k as i128, n as i128)) }).collect(),
    ))
}
fn zip(v: Vec<Pat>) -> Pat {
    let v: Vec<Pat> = v.into_iter().filter(|p| p.kazu.is_some()).collect();
    let Some(k) = lcm(v.iter().map(|p| p.kazu)) else { return Pat::mu() };
    Pat::junban(v.iter().map(|p| p.slow(p.kazu.unwrap())).collect()).fast(k).ho(Some(k))
}
fn stepalt(a: &[V]) -> R<Pat> {
    let g = a.iter().map(|x| jun(x)?.iter().map(|x| x.pat()).collect::<R<Vec<Pat>>>()).collect::<R<Vec<_>>>()?;
    let k = lcm(g.iter().map(|x| Some(Bu(x.len() as i128, 1)))).unwrap_or(ZERO).0 as usize;
    let mut v = vec![];
    for i in 0..k {
        for x in &g {
            let p = x[i % x.len()].clone();
            if p.kazu.is_some_and(|k| k > ZERO) {
                v.push((p.kazu, p))
            }
        }
    }
    let sum = v.iter().fold(ZERO, |a, x| a + x.0.unwrap());
    Ok(Pat::hokou(v).ho(Some(sum)))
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
    Pat::hokou(v.into_iter().map(|p| (Some(p.kazu.unwrap_or(ICHI)), p)).collect())
}
/// [値, 重み] の中から、重みに合わせて選ぶ
fn omomi_erabu(r: &Pat, a: &[V], t: Tsunagi) -> R<Pat> {
    let mut sum = Pat::pure(V::Num(0.0));
    let (mut v, mut w) = (vec![], vec![]);
    for x in a {
        let V::List(l) = x else { return Err("expected [value, weight]".into()) };
        v.push(aru(l, 0, "wchoose")?.pat()?);
        sum = awaseru(&sum, "add", "in", &aru(l, 1, "wchoose")?.pat()?);
        w.push(sum.clone())
    }
    let mut wp = Pat::pure(V::list(vec![]));
    for p in w {
        wp = wp.awase_mix(&p, |a, b| {
            let V::List(l) = a else { return None };
            let mut l = (**l).clone();
            l.push(b.clone());
            Some(V::list(l))
        })
    }
    Ok(r.musubu(Tsunagi::Mix, move |r| {
        let v = v.clone();
        wp.awase(&awaseru(&sum, "mul", "in", &Pat::pure(r.clone())), false, move |w, f| {
            let (V::List(w), f) = (w, f.num()?) else { return None };
            w.iter().position(|x| x.num().is_some_and(|x| x > f)).map(|i| V::Pat(v[i].clone()))
        })
    })
    .musubu(t, mi))
}
fn base(n: &Pat, b: &Pat, d: &Pat) -> Pat {
    let (n, b) = (n.clone(), b.clone());
    d.tsumeru(move |d| {
        let (n, d) = (n.clone(), d.num().unwrap_or(0.0));
        b.tsumeru(move |b| {
            let b = b.num().unwrap_or(10.0);
            n.tsumeru(move |v| {
                let mut v = v.num().unwrap_or(0.0);
                let mut o = vec![];
                while v > 0.0 && b > 1.0 {
                    o.insert(0, V::Num(v % b));
                    v = (v / b).floor()
                }
                if d > 0.0 && o.len() as f64 > d {
                    o = o.split_off(o.len() - d as usize)
                }
                Pat::retsu(o.into_iter().map(Pat::pure).collect())
            })
        })
    })
}
fn xfade(a: &Pat, pos: &Pat, b: &Pat) -> Pat {
    let g = |ura: bool| {
        kaeru(pos, move |v| {
            let p = if ura { 1.0 - v } else { v };
            if p < 0.5 { 1.0 } else { 1.0 - (p - 0.5) / 0.5 }
        })
        .map(|v| Obj::tsukuru([("gain", v)]))
    };
    Pat::kasane(vec![awaseru(a, "mul", "in", &g(false)), awaseru(b, "mul", "in", &g(true))])
}
const YUGAMI: [&str; 8] = ["soft", "hard", "cubic", "diode", "asym", "fold", "sinefold", "chebyshev"];
fn yugami(n: &str, a: &V, p: Option<&Pat>) -> R<Pat> {
    let n = V::str(n);
    let q = a.pat()?.map(move |v| {
        let mut l = if let V::List(l) = &v { (**l).clone() } else { vec![v, V::Num(1.0)] };
        l.push(n.clone());
        V::list(l)
    });
    mawasu(sagasu("distort").unwrap(), &p.cloned().unwrap_or(Pat::pure(Obj::tsukuru([]))), Some(&V::Pat(q)))
}
/// samples({…}), samples('github:…'), samples('https://….json')
fn samples(a: &[V], koma: usize) -> R<V> {
    let v = mokuroku(a, koma)?;
    touroku(v);
    Ok(V::Nai)
}
/// 書いてある録音の一覧
fn mokuroku(a: &[V], koma: usize) -> R<Vec<(String, f64, Rok)>> {
    let gh = |b: &str, k: &str| {
        let b = b.strip_prefix("bubo:").map_or(b.to_string(), |r| format!("github:Bubobubobubobubo/dough-{r}"));
        b.strip_prefix("github:").map_or(b.clone(), |p| {
            let v: Vec<&str> = p.trim_end_matches('/').split('/').collect();
            let mut w = vec![v[0], v.get(1).unwrap_or(&"samples"), v.get(2).unwrap_or(&"main")];
            w.extend(v.iter().skip(3));
            format!("https://raw.githubusercontent.com/{}/{k}", w.join("/"))
        })
    };
    let (o, moto) = match aru(a, 0, "samples")? {
        V::Obj(o) => (o.clone(), String::new()),
        V::Str(s) => {
            let u = gh(s, "strudel.json");
            let t = if u.starts_with("http") {
                String::from_utf8_lossy(&buhin::ito(&u)?).into_owned()
            } else {
                std::fs::read_to_string(&u).map_err(|_| format!("samples: cannot read {u}"))?
            };
            let V::Obj(o) = json(&t).map_err(|e| format!("samples: cannot read {u}: {e}"))? else {
                return Err(format!("samples: {u} is not a valid sample map"));
            };
            let b = u.rsplit_once('/').map_or(String::new(), |x| format!("{}/", x.0));
            (o, b)
        }
        v => return Err(format!("samples does not accept {}", v.moji())),
    };
    let mut ba = match (a.get(1), o.get("_base")) {
        (Some(V::Str(b)), _) => b.to_string(),
        (_, Some(b)) => b.moji(),
        _ => moto,
    };
    let mut v = vec![];
    for (n, x) in o.iter().filter(|x| &**x.0 != "_base") {
        if let V::Obj(z) = x
            && let Some(b) = z.get("_base")
        {
            ba = b.moji()
        }
        let b = gh(&ba, "");
        let mut ireru = |k: f64, x: &V| -> R<()> {
            for f in jun(x)? {
                let V::Str(f) = &f else { return Err(format!("samples: expected a file name but got {}", f.moji())) };
                let r = buhin::hiraku(&if f.starts_with("blob:") || f.starts_with("data:") { f.to_string() } else { format!("{b}{f}") })?;
                let koma = if koma == 0 && n.starts_with("wt_") { 2048 } else { koma };
                v.push((n.to_lowercase(), k, if koma > 0 { r.hyou(koma) } else { r }))
            }
            Ok(())
        };
        if let V::Obj(z) = x {
            for (k, x) in z.iter().filter(|x| !x.0.starts_with('_')) {
                ireru(oto_no_takasa(k).ok_or(format!("cannot read the pitch {k}"))?, x)?
            }
        } else {
            ireru(36.0, x)?
        }
    }
    Ok(v)
}
fn touroku(v: Vec<(String, f64, Rok)>) {
    ROKUON.with_borrow_mut(|r| {
        for x in &v {
            if !x.2.p.starts_with("http") && !x.2.p.starts_with("blob:") && !r.file.contains(&x.2.p) {
                r.file.push(x.2.p.clone())
            }
        }
        let na: std::collections::HashSet<&String> = v.iter().map(|x| &x.0).collect();
        r.oto.retain(|x| !na.contains(&x.0));
        r.oto.extend(v)
    })
}
/// strudel.cc が最初から読みこんでいる録音。譜面の samples にない名前は、ここを順にさがす
const HAJIME: [&str; 8] = [
    "tidalcycles/uzu-drumkit/main/strudel",
    "felixroos/dough-samples/main/tidal-drum-machines",
    "felixroos/dough-samples/main/piano",
    "felixroos/dough-samples/main/vcsl",
    "tidalcycles/uzu-wavetables/main/strudel",
    "felixroos/dough-samples/main/mridangam",
    "felixroos/dough-samples/main/Dirt-Samples",
    "felixroos/dough-samples/main/EmuSP12",
];
/// さがした名前と、その本名 (RolandTR909 を TR909 と書いたときなど)
pub fn sagashite(iru: &std::collections::BTreeSet<String>) -> R<HashMap<String, String>> {
    let gh = "https://raw.githubusercontent.com/";
    let mut o = HashMap::new();
    if iru.is_empty() {
        return Ok(o);
    }
    if crate::soto::WASM {
        let mut u: Vec<String> = HAJIME.iter().map(|x| format!("{gh}{x}.json")).collect();
        u.push(format!("{gh}todepond/samples/main/tidal-drum-machines-alias.json"));
        crate::soto::matomete(&u);
    }
    let mut betsu = vec![];
    if iru.iter().any(|x| x.contains('_'))
        && let Ok(t) = buhin::ito(&format!("{gh}todepond/samples/main/tidal-drum-machines-alias.json"))
        && let Ok(V::Obj(m)) = json(&String::from_utf8_lossy(&t))
    {
        for (k, b) in m.iter() {
            for b in jun(b)? {
                betsu.push((b.moji().to_lowercase() + "_", k.to_lowercase() + "_"))
            }
        }
    }
    let hon: Vec<(String, String)> = iru
        .iter()
        .map(|x| (x.clone(), betsu.iter().find_map(|(b, k)| x.strip_prefix(b.as_str()).map(|r| format!("{k}{r}"))).unwrap_or(x.clone())))
        .collect();
    for u in HAJIME {
        if o.len() == iru.len() {
            break;
        }
        let m = mokuroku(&[V::str(&format!("{gh}{u}.json"))], 0)?;
        for (x, h) in &hon {
            if o.contains_key(x) {
                continue;
            }
            for h in [x, h] {
                let q: Vec<_> = m.iter().filter(|y| y.0 == *h).cloned().collect();
                if !q.is_empty() {
                    touroku(q);
                    o.insert(x.clone(), h.clone());
                    break;
                }
            }
        }
    }
    Ok(o)
}
/// lfo などの、1つ目が設定で2つ目が番号の3つ
const YURASHI: [&str; 3] = ["lfo", "env", "bmod"];
/// 譜面のどこからでも使える名前
pub fn na(n: &str) -> Option<V> {
    if let Some(ks) = sagasu(n) {
        return Some(V::kumi(n, move |a| {
            let v = a.first().cloned().unwrap_or(V::Nai);
            match a.get(1) {
                Some(p) => pf(mawasu(ks.clone(), &p.pat()?, Some(&v))?),
                None => pf(v.pat()?.map({
                    let ks = ks.clone();
                    move |v| tsumami(&ks, v)
                })),
            }
        }));
    }
    if let Some(h) = hyou(n) {
        let (k, na) = (h.hiki, n.to_string());
        return Some(matsu(
            n,
            k,
            Rc::new(move |a| {
                if na == "pick"
                    && let V::List(_) = a[1]
                {
                    return pf(ugokasu(&na, &h, &[a[1].clone()], &a[0].pat()?)?);
                }
                pf(ugokasu(&na, &h, &a[..k - 1], &a[k - 1].pat()?)?)
            }),
            vec![],
        ));
    }
    if KEISAN.contains(&n) || ["struct", "mask", "superimpose"].contains(&n) || (n.ends_with("Bind") || n == "bind" || n == "withValue") {
        let na = n.to_string();
        return Some(matsu(
            n,
            2,
            Rc::new(move |a| {
                let x = if na == "superimpose" { jun(&a[0])? } else { vec![a[0].clone()] };
                method(&V::Pat(a[1].pat()?), &na, &x)
            }),
            vec![],
        ));
    }
    if let Some(p) = sg::nami(n) {
        return Some(V::Pat(p));
    }
    if YUGAMI.contains(&n) {
        let na = n.to_string();
        return Some(V::kumi(n, move |a| pf(yugami(&na, aru(a, 0, &na)?, a.get(1).map(|p| p.pat()).transpose()?.as_ref())?)));
    }
    if let Some(e) = deru(n) {
        return Some(V::kumi(n, move |_| Err(e.clone())));
    }
    let f = |f: fn(&[V]) -> R<V>| Some(V::kumi(n, f));
    let nani = |f: fn(&[V]) -> R<Pat>| Some(V::kumi(n, move |a| pf(f(a)?)));
    match n {
        "silence" => Some(V::Pat(Pat::mu())),
        "nothing" => Some(V::Pat(Pat::aida(ZERO))),
        "gap" => nani(|a| Ok(Pat::aida(bu(aru(a, 0, "gap")?)?))),
        "pure" => nani(|a| Ok(Pat::pure(a.first().cloned().unwrap_or(V::Nai)))),
        "steady" => nani(|a| {
            let v = a.first().cloned().unwrap_or(V::Nai);
            Ok(Pat::nami(move |_| v.clone()))
        }),
        "m" | "h" => nani(|a| if let V::Str(s) = aru(a, 0, "m")? { mini(s) } else { a[0].pat() }),
        "mini" => nani(|a| Ok(Pat::retsu(a.iter().map(|x| if let V::Str(s) = x { mini(s) } else { x.pat() }).collect::<R<Vec<_>>>()?))),
        "reify" => nani(|a| aru(a, 0, "reify")?.pat()),
        "slider" => nani(|a| aru(a, 0, "slider")?.pat()),
        "signal" => nani(|a| {
            let g = aru(a, 0, "signal")?.clone();
            Ok(Pat::nami(move |t| {
                yobu(&g, &[V::Num(t.f())]).unwrap_or_else(|e| {
                    shippai(e);
                    V::Nai
                })
            }))
        }),
        "stack" | "polyrhythm" | "pr" => nani(|a| Ok(Pat::kasane(pats(a)?))),
        "cat" | "slowcat" => nani(|a| Ok(Pat::junban(pats(a)?))),
        "slowcatPrime" => nani(|a| Ok(Pat::junban_sono(pats(a)?))),
        "seq" | "sequence" | "fastcat" => nani(|a| Ok(Pat::retsu(pats(a)?))),
        "stackLeft" => nani(|a| Ok(yoseru(pats(a)?, 0))),
        "stackRight" => nani(|a| Ok(yoseru(pats(a)?, 1))),
        "stackCenter" | "stackCentre" => nani(|a| Ok(yoseru(pats(a)?, 2))),
        "stackRepeat" => nani(|a| tsumi("repeat", pats(a)?)),
        "stackBy" => nani(|a| {
            let v = pats(&a[1.min(a.len())..])?;
            let k = v.iter().filter_map(|p| p.kazu).max();
            Ok(aru(a, 0, "stackBy")?
                .pat()?
                .tsumeru(move |b| {
                    tsumi(&b.moji(), v.clone()).unwrap_or_else(|e| {
                        shippai(e);
                        Pat::mu()
                    })
                })
                .ho(k))
        }),
        "polymeter" | "pm" | "s_polymeter" => nani(polymeter),
        "stepcat" | "timecat" | "timeCat" | "s_cat" => nani(hokou),
        "stepalt" | "s_alt" => nani(stepalt),
        "zip" | "s_zip" => nani(|a| Ok(zip(pats(a)?))),
        "tour" | "s_tour" => nani(|a| Ok(tour(&aru(a, 0, "tour")?.pat()?, &pats(&a[1..])?))),
        "shrinklist" | "growlist" | "s_taperlist" => {
            let na = n.to_string();
            Some(V::kumi(n, move |a| method(&V::Pat(aru(a, 1, &na)?.pat()?), &na, &a[..1])))
        }
        "arrange" => nani(|a| {
            let mut v = vec![];
            let mut sum = ZERO;
            for x in a {
                let V::List(l) = x else { return Err("arrange needs [bars, pattern]".into()) };
                let n = bu(aru(l, 0, "arrange")?)?;
                sum = sum + n;
                v.push((n, aru(l, 1, "arrange")?.pat()?.fast(n)))
            }
            NAGASA.set(Some(sum.f()));
            if v.is_empty() {
                return Ok(Pat::mu());
            }
            Ok(Pat::narabe(v).slow(sum))
        }),
        "seqPLoop" => nani(|a| {
            let (mut sum, mut v) = (ZERO, vec![]);
            for x in a {
                let V::List(l) = x else { return Err("seqPLoop needs [start, stop, pattern]".into()) };
                let (s, e, p) = if l.len() == 2 {
                    (sum, bu(&l[0])?, l[1].pat()?)
                } else {
                    (bu(aru(l, 0, "seqPLoop")?)?, bu(aru(l, 1, "seqPLoop")?)?, aru(l, 2, "seqPLoop")?.pat()?)
                };
                sum = e;
                v.push((s, e, p))
            }
            Ok(Pat::kasane(v.into_iter().map(|(s, e, p)| Pat::pure(V::Pat(p)).compress(s / sum, e / sum)).collect()).slow(sum).hiraku(mi))
        }),
        "ref" => nani(|a| {
            let g = aru(a, 0, "ref")?.clone();
            Ok(Pat::pure(V::Num(1.0)).hiraku(move |_| yobup(&g, &[])))
        }),
        "morph" => nani(|a| {
            let (x, y, b) = (aru(a, 0, "morph")?.pat()?, aru(a, 1, "morph")?.pat()?, aru(a, 2, "morph")?.pat()?);
            Ok(x.hiraku(move |x| {
                let (x, b) = (x.clone(), b.clone());
                y.hiraku(move |y| {
                    let (x, y) = (x.clone(), y.clone());
                    b.hiraku(move |b| match (&x, &y) {
                        (V::List(x), V::List(y)) => morph(x, y, Bu::kara(b.num().unwrap_or(0.0))),
                        _ => {
                            shippai("morph needs two arrays".into());
                            Pat::mu()
                        }
                    })
                })
            }))
        }),
        // partials([…]) だけで始める書き方は、Strudelでも1つ目しか効かない
        "parray" => nani(|a| narabete(&jun(aru(a, 0, "parray")?)?)),
        "partials" | "phases" => {
            let na = n.to_string();
            Some(V::kumi(n, move |a| {
                let k = na.clone();
                pf(retsu_pat(aru(a, 0, &na)?)?
                    .map(move |v| Obj::tsukuru([(k.as_str(), if let V::List(l) = &v { l.first().cloned().unwrap_or(V::Nai) } else { v })])))
            }))
        }
        "xfade" => nani(|a| Ok(xfade(&aru(a, 0, "xfade")?.pat()?, &aru(a, 1, "xfade")?.pat()?, &aru(a, 2, "xfade")?.pat()?))),
        "lfo" | "env" | "bmod" => {
            let na = n.to_string();
            Some(V::kumi(n, move |a| pf(yurasu(&Pat::pure(Obj::tsukuru([])), &na, a)?)))
        }
        // 乱数で選ぶもの
        "run" => nani(|a| Ok(sg::run(&aru(a, 0, "run")?.pat()?))),
        "randrun" => nani(|a| Ok(sg::randrun(bu(aru(a, 0, "randrun")?)?.0))),
        "irand" => nani(|a| Ok(aru(a, 0, "irand")?.pat()?.hiraku(|v| sg::irand(v.num().unwrap_or(0.0))))),
        "brandBy" => nani(|a| {
            Ok(aru(a, 0, "brandBy")?.pat()?.hiraku(|v| {
                let p = v.num().unwrap_or(0.0);
                sg::rand().map(move |x| V::Bool(x.num().unwrap() < p))
            }))
        }),
        "binary" | "binaryN" => {
            let nashi = n == "binary";
            Some(V::kumi(n, move |a| {
                let p = aru(a, 0, "binary")?.pat()?;
                let k = if nashi { Some(kaeru(&p, |x| x.log2().floor() + 1.0)) } else { a.get(1).map(|x| x.pat()).transpose()? };
                pf(sg::bits(&p, k))
            }))
        }
        "binaryL" | "binaryNL" => {
            let nashi = n == "binaryL";
            Some(V::kumi(n, move |a| {
                let p = aru(a, 0, "binaryL")?.pat()?;
                let k = if nashi {
                    kaeru(&p, |x| x.log2().floor() + 1.0)
                } else {
                    a.get(1).map_or(Ok(Pat::pure(V::Num(16.0))), |x| x.pat())?
                };
                pf(p.awase(&k, false, |v, k| {
                    let (v, k) = (i32w(v.num()?), k.num()? as i32);
                    Some(V::list((0..k).rev().map(|i| V::Num((v.wrapping_shr(i as u32) & 1) as f64)).collect()))
                }))
            }))
        }
        "randL" => nani(|a| {
            Ok(Pat::nami(|t| V::Num(t.f())).awase(&aru(a, 0, "randL")?.pat()?, false, |t, n| {
                Some(V::list(sg::rands(t.num()?, n.num()? as usize).into_iter().map(|x| V::Num(x.abs())).collect()))
            }))
        }),
        "withSeed" => nani(|a| {
            let g = aru(a, 0, "withSeed")?.clone();
            Ok(sg::tane(&aru(a, 1, "withSeed")?.pat()?, move |x| yobu(&g, &[V::Num(x)]).ok().and_then(|v| v.num()).unwrap_or(0.0)))
        }),
        "choose" | "chooseOut" => nani(|a| Ok(sg::erabu(&sg::rand(), a.iter().map(|x| x.pat()).collect::<R<_>>()?, Tsunagi::Soto))),
        "chooseIn" => nani(|a| Ok(sg::erabu(&sg::rand(), a.iter().map(|x| x.pat()).collect::<R<_>>()?, Tsunagi::Uchi))),
        "chooseCycles" | "randcat" => {
            nani(|a| Ok(sg::erabu(&sg::rand().segment(ICHI), a.iter().map(|x| x.pat()).collect::<R<_>>()?, Tsunagi::Uchi)))
        }
        "chooseWith" => nani(|a| {
            Ok(sg::erabu(
                &aru(a, 0, "chooseWith")?.pat()?,
                jun(aru(a, 1, "chooseWith")?)?.iter().map(|x| x.pat()).collect::<R<_>>()?,
                Tsunagi::Soto,
            ))
        }),
        "chooseInWith" => nani(|a| {
            Ok(sg::erabu(
                &aru(a, 0, "chooseInWith")?.pat()?,
                jun(aru(a, 1, "chooseInWith")?)?.iter().map(|x| x.pat()).collect::<R<_>>()?,
                Tsunagi::Uchi,
            ))
        }),
        "wchoose" => nani(|a| omomi_erabu(&sg::rand(), a, Tsunagi::Soto)),
        "wchooseCycles" | "wrandcat" => nani(|a| omomi_erabu(&sg::rand().segment(ICHI), a, Tsunagi::Uchi)),
        "squeeze" => nani(|a| {
            let v = jun(aru(a, 1, "squeeze")?)?.iter().map(|x| x.pat()).collect::<R<Vec<_>>>()?;
            if v.is_empty() {
                return Ok(Pat::mu());
            }
            Ok(aru(a, 0, "squeeze")?
                .pat()?
                .tsumeru(move |i| v[(i.num().unwrap_or(0.0) + 0.5).floor().rem_euclid(v.len() as f64) as usize].clone()))
        }),
        "base" => nani(|a| {
            let g = |i: usize, d: f64| a.get(i).map_or(Ok(Pat::pure(V::Num(d))), |x| x.pat());
            Ok(base(&pats(&a[..1.min(a.len())])?.into_iter().next().unwrap_or(Pat::mu()), &g(1, 10.0)?, &g(2, 0.0)?))
        }),
        // 速さと、決まりごと
        "setcps" | "setCps" => f(|a| {
            HAYASA.set(hitotsu_num(aru(a, 0, "setcps")?)?);
            pf(Pat::mu())
        }),
        "setcpm" | "setCpm" => f(|a| {
            HAYASA.set(hitotsu_num(aru(a, 0, "setcpm")?)? / 60.0);
            pf(Pat::mu())
        }),
        "samples" => f(|a| samples(a, 0)),
        "tables" => f(|a| {
            let koma = a.get(1).and_then(|x| x.num()).filter(|x| *x >= 2.0).unwrap_or(2048.0) as usize;
            match a.get(2) {
                Some(j @ V::Obj(_)) => samples(&[j.clone(), a[0].clone()], koma),
                _ => samples(&a[..1.min(a.len())], koma),
            }
        }),
        "soundAlias" => f(|a| {
            let (x, y) = (aru(a, 0, "soundAlias")?.moji(), aru(a, 1, "soundAlias")?.moji());
            BETSUMEI.with_borrow_mut(|b| b.push((y.to_lowercase(), x.to_lowercase())));
            Ok(V::Nai)
        }),
        "aliasBank" => f(|a| {
            let mut v = vec![];
            let o = match (aru(a, 0, "aliasBank")?, a.get(1)) {
                (V::Obj(o), _) => o.clone(),
                (V::Str(s), Some(b)) => Rc::new([(s.as_ref(), b.clone())].into_iter().collect()),
                (V::Str(u), None) => {
                    let t = String::from_utf8_lossy(&buhin::ito(u)?).into_owned();
                    let V::Obj(o) = json(&t)? else { return Err(format!("aliasBank: cannot read {u}")) };
                    o
                }
                _ => return Err("aliasBank needs a bank name and an alias".into()),
            };
            for (k, b) in o.iter() {
                for b in jun(b)? {
                    v.push((b.moji().to_lowercase() + "_", k.to_lowercase() + "_"))
                }
            }
            BETSUMEI.with_borrow_mut(|b| b.extend(v));
            Ok(V::Nai)
        }),
        "setGainCurve" => f(|a| {
            MAGARI.set(Some(aru(a, 0, "setGainCurve")?.clone()));
            Ok(V::Nai)
        }),
        "setDefaultValue" | "setDefault" => f(|a| {
            let k = tsumami::honmyou(&aru(a, 0, "setDefaultValue")?.moji());
            KITEI.with_borrow_mut(|o| o.insert(k, a.get(1).cloned().unwrap_or(V::Nai)));
            Ok(V::Nai)
        }),
        "setDefaultValues" => f(|a| {
            if let V::Obj(o) = aru(a, 0, "setDefaultValues")? {
                KITEI.with_borrow_mut(|k| {
                    for (n, v) in o.iter() {
                        k.insert(tsumami::honmyou(n), v.clone())
                    }
                })
            }
            Ok(V::Nai)
        }),
        "resetDefaultValues" | "resetDefaults" => f(|_| {
            KITEI.set(Obj::new());
            Ok(V::Nai)
        }),
        "setVersionDefaults" => f(|a| {
            KITEI.set(Obj::new());
            if a.first().is_some_and(|v| v.moji() == "1.0") {
                KITEI.with_borrow_mut(|k| k.insert("fanchor", V::Num(0.5)))
            }
            Ok(V::Nai)
        }),
        "setDefaultJoin" => f(|a| {
            let k = aru(a, 0, "setDefaultJoin")?.moji().to_lowercase();
            if AWASEKATA.contains(&k.as_str()) {
                AWASE.set(k)
            }
            Ok(V::Nai)
        }),
        "useRNG" => f(|a| {
            sg::SEIMITSU.set(a.first().is_some_and(|v| v.moji() == "precise"));
            Ok(V::Nai)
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
        | "setFontSize" => f(|_| Ok(V::Nai)),
        "all" => f(|a| {
            let g = aru(a, 0, "all")?.clone();
            NARASU.with_borrow_mut(|n| n.all.push(g));
            pf(Pat::mu())
        }),
        "each" => f(|a| {
            let g = aru(a, 0, "each")?.clone();
            NARASU.with_borrow_mut(|n| n.each = Some(g));
            pf(Pat::mu())
        }),
        "hush" => f(|_| {
            NARASU.set(Narasu::default());
            pf(Pat::mu())
        }),
        "register" => f(|a| {
            let g = aru(a, 1, "register")?.clone();
            let hiki = if let V::Kumi(n, _) = &g { n.strip_prefix("=>").and_then(|x| x.parse().ok()) } else { None }
                .filter(|x| *x > 0)
                .ok_or("register needs a function that takes the pattern as its last argument")?;
            let b = |i: usize, d: bool| a.get(i).map_or(d, |v| matches!(v, V::Nai) && d || v.shin());
            let h = Hyou { hiki, wakeru: b(2, true), ho: b(3, false), step: a.get(4).is_some(), f: Some(g) };
            let v = jun(&a[0])?;
            for n in &v {
                JIBUN.with_borrow_mut(|j| j.insert(n.moji(), h.clone()));
            }
            if let V::List(_) = a[0] {
                Ok(V::Obj(Rc::new(v.iter().map(|n| (n.moji(), na(&n.moji()).unwrap())).collect())))
            } else {
                Ok(na(&v[0].moji()).unwrap())
            }
        }),
        "createParam" | "registerControl" => {
            let hako = n == "registerControl";
            Some(V::kumi(n, move |a| {
                let ks: Vec<String> = jun(aru(a, 0, "createParam")?)?.iter().map(|x| x.moji()).collect();
                let b: Vec<String> = a[1..].iter().map(|x| x.moji()).collect();
                let k0 = ks[0].clone();
                tsumami::tasu(ks, b.clone());
                Ok(if hako {
                    V::Obj(Rc::new([k0].into_iter().chain(b).map(|n| (n.clone(), na(&n).unwrap())).collect()))
                } else {
                    na(&k0).unwrap()
                })
            }))
        }
        "createParams" => f(|a| {
            Ok(V::Obj(Rc::new(
                a.iter()
                    .map(|n| {
                        tsumami::tasu(vec![n.moji()], vec![]);
                        (n.moji(), na(&n.moji()).unwrap())
                    })
                    .collect(),
            )))
        }),
        "addVoicings" => f(|a| {
            onkai::jiten(
                &aru(a, 0, "addVoicings")?.moji(),
                aru(a, 1, "addVoicings")?,
                Some(a.get(2).unwrap_or(&V::list(vec![V::str("F3"), V::str("A4")]))),
            );
            Ok(V::Nai)
        }),
        "registerVoicings" => f(|a| {
            onkai::jiten(
                &aru(a, 0, "registerVoicings")?.moji(),
                aru(a, 1, "registerVoicings")?,
                if let Some(V::Obj(o)) = a.get(2) { o.get("range") } else { None },
            );
            Ok(V::Nai)
        }),
        "setDefaultVoicings" => f(|a| {
            onkai::jiten_kihon(&aru(a, 0, "setDefaultVoicings")?.moji());
            Ok(V::Nai)
        }),
        "setVoicingRange" => f(|a| {
            onkai::jiten_range(&aru(a, 0, "setVoicingRange")?.moji(), aru(a, 1, "setVoicingRange")?);
            Ok(V::Nai)
        }),
        "noteToMidi" => f(|a| {
            let s = aru(a, 0, "noteToMidi")?.moji();
            Ok(V::Num(onmei(&s).ok_or(format!("{s} is not a note name"))?))
        }),
        "midiToFreq" => f(|a| Ok(V::Num(2f64.powf((hitotsu_num(aru(a, 0, "midiToFreq")?)? - 69.0) / 12.0) * 440.0))),
        "freqToMidi" => f(|a| Ok(V::Num(12.0 * (hitotsu_num(aru(a, 0, "freqToMidi")?)? / 440.0).log2() + 69.0))),
        "midi2note" => f(|a| Ok(V::str(&onkai::midi2note(hitotsu_num(aru(a, 0, "midi2note")?)?, false)))),
        "Fraction" => f(|a| Ok(V::Num(bu(aru(a, 0, "Fraction")?)?.f()))),
        "id" => f(|a| Ok(a.first().cloned().unwrap_or(V::Nai))),
        "log" | "logger" => f(|a| Ok(a.first().cloned().unwrap_or(V::Nai))),
        "getSampleRate" => f(|_| Ok(V::Num(crate::oto::SR as f64))),
        "Infinity" => Some(V::Num(f64::INFINITY)),
        "NaN" => Some(V::Num(f64::NAN)),
        "parseFloat" | "Number" | "parseInt" | "String" | "Boolean" | "Math" | "console" | "isNaN" | "isFinite" => jsno(n),
        _ => None,
    }
}
/// 数を1つ渡して数を受け取る
pub fn yobi(f: &V, x: f64) -> R<f64> {
    yobu(f, &[V::Num(x)])?.num().ok_or("the setGainCurve function did not return a number".into())
}
fn hitotsu_num(v: &V) -> R<f64> {
    let v = if let V::Pat(p) = v { p.sono.as_deref().cloned().unwrap_or(V::Nai) } else { v.clone() };
    v.num().filter(|x| x.is_finite()).ok_or(format!("expected a number but got {}", v.moji()))
}
fn tsumi(n: &str, v: Vec<Pat>) -> R<Pat> {
    let k = v.iter().filter_map(|p| p.kazu).max();
    Ok(match n {
        "left" => yoseru(v, 0),
        "right" => yoseru(v, 1),
        "centre" => yoseru(v, 2),
        "expand" => Pat::kasane(v),
        "repeat" => Pat::polymeter(v).pace(k.unwrap_or(ICHI)).ho(k),
        _ => return Err(format!("stackBy has no mode named {n}")),
    })
}
/// JavaScriptのもともとの道具
fn jsno(n: &str) -> Option<V> {
    let m = |n: &str, f: fn(f64) -> f64| {
        (n.to_string(), V::kumi(n, move |a| Ok(V::Num(f(a.first().and_then(|x| x.num()).unwrap_or(f64::NAN))))))
    };
    let g = |n: &str, f: fn(&[V]) -> R<V>| (n.to_string(), V::kumi(n, f));
    let hako = |v: Vec<(String, V)>| Some(V::Obj(Rc::new(v.into_iter().collect())));
    fn hajime_no(s: &str, f: bool) -> f64 {
        let s = s.trim();
        let mut n = 0;
        let mut ten = false;
        for (i, c) in s.char_indices() {
            if c.is_ascii_digit() || (i == 0 && "+-".contains(c)) || (f && !ten && c == '.') {
                ten |= c == '.';
                n = i + 1
            } else {
                break;
            }
        }
        s[..n].parse().unwrap_or(f64::NAN)
    }
    match n {
        "Math" => hako(vec![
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
            g("pow", |a| Ok(V::Num(aru(a, 0, "pow")?.num().unwrap_or(f64::NAN).powf(aru(a, 1, "pow")?.num().unwrap_or(f64::NAN))))),
            g("atan2", |a| Ok(V::Num(aru(a, 0, "atan2")?.num().unwrap_or(f64::NAN).atan2(aru(a, 1, "atan2")?.num().unwrap_or(f64::NAN))))),
            g("hypot", |a| Ok(V::Num(a.iter().filter_map(|x| x.num()).map(|x| x * x).sum::<f64>().sqrt()))),
            g("random", |_| Ok(V::Num(crate::ugoku::ran()))),
        ]),
        "Number" => hako(vec![
            g("()", |a| Ok(V::Num(a.first().map_or(0.0, |x| x.num().unwrap_or(f64::NAN))))),
            g("isInteger", |a| Ok(V::Bool(matches!(a.first(), Some(V::Num(x)) if x.fract() == 0.0)))),
            g("isFinite", |a| Ok(V::Bool(matches!(a.first(), Some(V::Num(x)) if x.is_finite())))),
            g("isNaN", |a| Ok(V::Bool(matches!(a.first(), Some(V::Num(x)) if x.is_nan())))),
            g("parseFloat", |a| Ok(V::Num(hajime_no(&aru(a, 0, "parseFloat")?.moji(), true)))),
            g("parseInt", |a| Ok(V::Num(hajime_no(&aru(a, 0, "parseInt")?.moji(), false)))),
            ("EPSILON".into(), V::Num(f64::EPSILON)),
            ("MAX_SAFE_INTEGER".into(), V::Num(9007199254740991.0)),
        ]),
        "String" => hako(vec![
            g("()", |a| Ok(V::str(&a.first().map_or(String::new(), |x| x.moji())))),
            g("fromCharCode", |a| Ok(V::str(&a.iter().filter_map(|x| char::from_u32(x.num()? as u32)).collect::<String>()))),
        ]),
        "Boolean" => Some(V::kumi(n, |a| Ok(V::Bool(a.first().is_some_and(|x| x.shin()))))),
        "console" => hako(vec![g("log", |_| Ok(V::Nai)), g("warn", |_| Ok(V::Nai)), g("error", |_| Ok(V::Nai)), g("info", |_| Ok(V::Nai))]),
        "parseFloat" => Some(V::kumi(n, |a| Ok(V::Num(hajime_no(&aru(a, 0, "parseFloat")?.moji(), true))))),
        "parseInt" => Some(V::kumi(n, |a| {
            Ok(V::Num(match (aru(a, 0, "parseInt")?.moji(), a.get(1).and_then(|x| x.num())) {
                (s, Some(k)) if k != 10.0 && (2.0..=36.0).contains(&k) => {
                    i64::from_str_radix(s.trim(), k as u32).map_or(f64::NAN, |x| x as f64)
                }
                (s, _) => hajime_no(&s, false),
            }))
        })),
        "isNaN" => Some(V::kumi(n, |a| Ok(V::Bool(a.first().and_then(|x| x.num()).is_none_or(f64::is_nan))))),
        _ => Some(V::kumi(n, |a| Ok(V::Bool(a.first().and_then(|x| x.num()).is_some_and(f64::is_finite))))),
    }
}
/// カッコなしで取れるもの: .add.out(…) や .p1
pub fn naka(p: &Pat, n: &str) -> Option<V> {
    let atama = n.strip_prefix(['p', 'd']).filter(|x| x.len() == 1 && ("1"..="9").contains(x));
    if atama.is_some() {
        return narasu(n, &V::Pat(p.clone())).ok();
    }
    if n == "firstCycleValues" {
        return Some(V::list(p.kiku(ZERO, ICHI).into_iter().map(|h| h.v).collect()));
    }
    if n == "_steps" {
        return Some(p.kazu.map_or(V::Nai, |k| V::Num(k.f())));
    }
    if n == "hasSteps" {
        return Some(V::Bool(p.kazu.is_some()));
    }
    if !KEISAN.contains(&n) {
        let (p, n) = (V::Pat(p.clone()), n.to_string());
        return sagasu(&n).map(|_| ()).or_else(|| hyou(&n).map(|_| ())).map(|_| V::kumi(&n.clone(), move |a| method(&p, &n, a)));
    }
    let mut o = Obj::new();
    let g = |how: &'static str| {
        let (p, n) = (p.clone(), n.to_string());
        V::kumi(how, move |a| pf(awaseru(&p, &n, how, &Pat::retsu(pats(a)?))))
    };
    for h in AWASEKATA {
        o.insert(h, g(h))
    }
    let (p, k) = (V::Pat(p.clone()), n.to_string());
    o.insert("()", V::kumi(n, move |a| method(&p, &k, a)));
    Some(V::Obj(Rc::new(o)))
}
/// $: や 名前: で並べる。前か後ろに _ がつくと鳴らない
pub fn narasu(n: &str, v: &V) -> R<V> {
    let p = v.pat()?;
    if n.starts_with('_') || n.ends_with('_') {
        return pf(Pat::mu());
    }
    NARASU.with_borrow_mut(|k| {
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
/// 最後に、並べたものを1つの曲にする。名前が S で始まるものがあれば、それだけ鳴らす
pub fn shimeru(owari: V) -> R<Option<Pat>> {
    let k = NARASU.take();
    let p = if k.v.is_empty() {
        let p = if let V::Pat(p) = owari { Some(p) } else { None };
        match (&k.each, p) {
            (Some(f), Some(p)) => Some(yobu(f, &[V::Pat(p)])?.pat()?),
            (_, p) => p,
        }
    } else {
        let hitori = k.v.iter().any(|x| x.0.len() > 1 && x.0.starts_with('S'));
        Some(Pat::kasane(
            k.v.iter()
                .filter(|x| !hitori || (x.0.len() > 1 && x.0.starts_with('S')))
                .map(|x| match &k.each {
                    Some(f) => yobu(f, &[V::Pat(x.1.clone())])?.pat(),
                    None => Ok(x.1.clone()),
                })
                .collect::<R<_>>()?,
        ))
    };
    let Some(mut p) = p else { return Ok(None) };
    for f in &k.all {
        p = yobu(f, &[V::Pat(p)])?.pat()?
    }
    Ok(Some(p))
}
/// 譜面が register で足した名前か
pub fn jibun(n: &str) -> bool {
    JIBUN.with_borrow(|j| j.contains_key(n))
}
/// 録音をまとめて n をまたいで、かけらを1つに戻す
fn tsunagu(p: &Pat) -> Pat {
    p.haps(|h| {
        let mut h: Vec<Hap> = h.into_iter().filter(|h| h.whole.is_some()).collect();
        let mut o = vec![];
        let mut i = 0;
        while i < h.len() {
            let mut a = h[i].clone();
            while let Some(j) = (i + 1..h.len()).find(|j| {
                let b = &h[*j];
                a.whole == b.whole && (a.part.0 == b.part.1 || b.part.0 == a.part.1) && a.v.moji() == b.v.moji()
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
/// どれだけ知らない書き方でも、名前を言って止まる
pub fn method(x: &V, n: &str, a: &[V]) -> R<V> {
    let nai = || Err(deru(n).unwrap_or_else(|| format!("{} has no .{n}() (not supported yet, or a typo)", x.moji())));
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
            let g = |i: usize| a.get(i).map_or(String::new(), |x| x.moji());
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
                "charAt" | "at" => c.get(i(0, 0.0)).map_or(if n == "at" { V::Nai } else { V::str("") }, |c| V::str(&c.to_string())),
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
                "concat" => V::str(&(s.to_string() + &a.iter().map(|x| x.moji()).collect::<String>())),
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
            let (a, y) = (Bu::kara(*v), a.first().and_then(kazu).unwrap_or(0.0));
            let b = Bu::kara(y);
            let f = |x: Bu| Ok(V::Num(x.f()));
            return match n {
                "add" => f(a + b),
                "sub" => f(a - b),
                "mul" => f(a * b),
                "div" => f(a / b),
                "floor" | "sam" => f(a.yuka()),
                "cyclePos" => f(a.nokori()),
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
        } // 時刻(分数)につく計算
        V::Num(v) => {
            return Ok(match n {
                "toFixed" => V::str(&format!("{v:.*}", a.first().and_then(|x| x.num()).unwrap_or(0.0) as usize)),
                "toString" if a.is_empty() => V::str(&x.moji()),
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
                _ => return nai(),
            });
        }
        V::Kumi(..) => match n {
            "call" => return yobu(x, &a[1.min(a.len())..]),
            "bind" => {
                let x = x.clone();
                let mae = a[1.min(a.len())..].to_vec();
                return Ok(V::kumi("bind", move |a| yobu(&x, &[&mae[..], a].concat())));
            }
            _ => return nai(),
        },
        V::Obj(o) if o.contains_key("()") => return nai(),
        V::Pat(_) | V::Str(_) => {}
        V::Obj(o) => {
            return Ok(match n {
                "hasOwnProperty" => V::Bool(o.contains_key(&aru(a, 0, n)?.moji())),
                _ => return nai(),
            });
        }
        _ => return nai(),
    }
    let p = x.pat()?;
    if let Some(ks) = sagasu(n) {
        return pf(mawasu(ks, &p, a.first())?);
    }
    if let Some(h) = hyou(n) {
        return pf(yobidasu(n, &h, a, &p)?);
    }
    if let Some(m) = n.strip_prefix('_') {
        if let Some(h) = hyou(m)
            && h.hiki == a.len() + 1
            && !a.is_empty()
        {
            let r = if let Some(f) = &h.f { yobu(f, &[a, &[V::Pat(p.clone())]].concat())?.pat()? } else { waza(m, a, &p)? };
            return pf(if h.ho { r.ho(p.kazu) } else { r });
        }
        if KEISAN.contains(&m) {
            let (m, b) = (m.to_string(), aru(a, 0, n)?.clone());
            return pf(p.map(move |v| keisan(&m, &v, &b)));
        }
    }
    if YUGAMI.contains(&n) {
        return pf(yugami(n, aru(a, 0, n)?, Some(&p))?);
    }
    if YURASHI.contains(&n) {
        return pf(yurasu(&p, n, a)?);
    }
    if e_dake(n) {
        return pf(p);
    }
    let awase = |k: &str, how: &str| -> R<V> { pf(awaseru(&p, k, how, &Pat::retsu(pats(a)?))) };
    let f = || aru(a, 0, n).cloned();
    let (kf, tj) = (n.strip_suffix("Bind").or((n == "bind").then_some("")), n.strip_suffix("Join").or((n == "join").then_some("")));
    if let Some(t) = kf.or(tj) {
        let g: Box<dyn Fn(&V) -> Pat> = if kf.is_some() {
            let f = f()?;
            Box::new(move |v| yobup(&f, std::slice::from_ref(v)))
        } else {
            Box::new(mi)
        };
        return pf(match t {
            "" => p.musubu(Tsunagi::Mix, g),
            "inner" => p.hiraku(g),
            "outer" => p.musubu(Tsunagi::Soto, g),
            "squeeze" => p.tsumeru(g),
            "reset" | "trig" => p.modosu(false, g),
            "restart" | "trigzero" => p.modosu(true, g),
            "step" => p.ho_join(g),
            "poly" => {
                let k = p.kazu;
                p.musubu(Tsunagi::Soto, move |v| {
                    let x = g(v);
                    match (k, x.kazu) {
                        (Some(k), Some(n)) if n != ZERO => x.fast(k / n),
                        _ => x,
                    }
                })
            }
            _ => return nai(),
        });
    }
    pf(match n {
        k if KEISAN.contains(&k) => return awase(k, &AWASE.with_borrow(|a| a.clone())),
        k if AWASEKATA.contains(&k) && !["reset", "restart"].contains(&k) => return awase("set", k),
        "struct" => return awase("keepif", "out"),
        "structAll" => return awase("keep", "out"),
        "mask" => return awase("keepif", "in"),
        "maskAll" => return awase("keep", "in"),
        "reset" => return awase("keepif", "reset"),
        "resetAll" => return awase("keep", "reset"),
        "restart" => return awase("keepif", "restart"),
        "restartAll" => return awase("keep", "restart"),
        "layer" => Pat::kasane(a.iter().map(|f| yobu(f, &[V::Pat(p.clone())])?.pat()).collect::<R<_>>()?),
        "superimpose" => {
            let mut v = vec![p.clone()];
            for f in a {
                v.push(yobu(f, &[V::Pat(p.clone())])?.pat()?)
            }
            Pat::kasane(v)
        }
        "stack" | "stackLeft" | "stackRight" | "stackCenter" | "stackCentre" | "stackRepeat" | "sequence" | "seq" | "cat" | "fastcat"
        | "slowcat" | "tour" | "s_tour" | "polymeter" | "s_polymeter" | "zip" | "s_zip" => {
            let mut v = vec![V::Pat(p)];
            v.extend(a.iter().cloned());
            return yobu(&na(n).unwrap(), &v);
        }
        "FX" => fx(&p, a)?,
        "partials" | "phases" => {
            let k = n.to_string();
            p.awase(&retsu_pat(&f()?)?, false, move |v, l| {
                let o = hako(v, &k)?;
                let mut o = (*o).clone();
                o.insert(k.as_str(), l.clone());
                Some(V::Obj(Rc::new(o)))
            })
        }
        "modulate" => yurasu(&p, &f()?.moji(), &a[1..])?,
        "xfade" => xfade(&p, &f()?.pat()?, &aru(a, 1, n)?.pat()?),
        "choose" => sg::erabu(&p, a.iter().map(|x| x.pat()).collect::<R<_>>()?, Tsunagi::Soto),
        "choose2" => sg::erabu(&kaeru(&p, |x| (x + 1.0) / 2.0), a.iter().map(|x| x.pat()).collect::<R<_>>()?, Tsunagi::Soto),
        "fmap" | "withValue" => {
            let f = f()?;
            p.map(move |v| {
                yobu(&f, &[v]).unwrap_or_else(|e| {
                    shippai(e);
                    V::Nai
                })
            })
        }
        "appLeft" | "appRight" | "appBoth" => {
            let q = f()?.pat()?;
            let g = |f: &V, v: &V| {
                Some(yobu(f, std::slice::from_ref(v)).unwrap_or_else(|e| {
                    shippai(e);
                    V::Nai
                }))
            };
            match n {
                "appLeft" => p.awase(&q, false, g),
                "appRight" => p.awase(&q, true, g),
                _ => p.awase_mix(&q, g),
            }
        }
        "filterValues" | "filterHaps" => {
            let (f, atai) = (f()?, n == "filterValues");
            let k = p.kazu;
            p.nokosu(move |h| {
                yobu(&f, &[if atai { h.v.clone() } else { hap_v(h) }])
                    .unwrap_or_else(|e| {
                        shippai(e);
                        V::Nai
                    })
                    .shin()
            })
            .ho(if atai { k } else { None })
        }
        "onsetsOnly" => p.nokosu(|h| h.atama()).ho(None),
        "discreteOnly" => p.nokosu(|h| h.whole.is_some()).ho(None),
        "removeUndefineds" => p.nokosu(|h| !matches!(h.v, V::Nai)),
        "defragmentHaps" => tsunagu(&p),
        "sortHapsByPart" => p.haps(|mut h| {
            h.sort_by_key(|h| (h.part, h.whole));
            h
        }),
        "splitQueries" => p.wakeru().ho(None),
        "withContext" | "setContext" | "withLoc" | "stripContext" | "withState" => p,
        "asNumber" => p.map(|v| {
            kazu(&v).map_or_else(
                || {
                    shippai(format!("{} is not a number", v.moji()));
                    V::Nai
                },
                V::Num,
            )
        }),
        "withQueryTime" | "withHapTime" => {
            let (f, q) = (f()?, n == "withQueryTime");
            let g = move |t: Bu| {
                Bu::kara(yobu(&f, &[V::Num(t.f())]).and_then(|v| v.num().ok_or("the function did not return a time".into())).unwrap_or_else(|e| {
                    shippai(e);
                    0.0
                }))
            };
            if q { p.jikan(g, |t| t) } else { p.jikan(|t| t, g) }.ho(None)
        }
        "collect" => atsumeru(&p),
        "unjoin" | "into" => {
            let (h, g) = (f()?.pat()?, a.get(1).cloned());
            let q = h.haps(move |h| {
                h.into_iter()
                    .map(|h| {
                        let w = h.whole.unwrap_or(h.part);
                        let v = if h.v.shin() {
                            let r = ribbon(&p, w.0, w.1 - w.0);
                            g.as_ref().map_or(r.clone(), |g| ireru(g, &r))
                        } else {
                            p.clone()
                        };
                        Hap { v: V::Pat(v), ..h }
                    })
                    .collect()
            });
            if n == "into" { q.hiraku(mi) } else { q }
        }
        "shrinklist" | "s_taperlist" | "growlist" => {
            let mut v = kezuru(&p, &f()?);
            if n == "growlist" {
                v.reverse()
            }
            return Ok(V::list(v.into_iter().map(V::Pat).collect()));
        }
        "hush" | "q" | "q1" | "q2" | "q3" | "q4" | "q5" | "q6" | "q7" | "q8" | "q9" => Pat::mu(),
        "p" => return narasu(&f()?.moji(), &V::Pat(p)),
        "tag" => {
            let t = f()?;
            p.haps(move |h| {
                h.into_iter()
                    .map(|h| {
                        let mut o = h.fuda.as_deref().cloned().unwrap_or_default();
                        let mut l = if let Some(V::List(l)) = o.get("tags") { (**l).clone() } else { vec![] };
                        l.push(t.clone());
                        o.insert("tags", V::list(l));
                        Hap { fuda: Some(Rc::new(o)), ..h }
                    })
                    .collect()
            })
        }
        "setSteps" | "withSteps" => {
            let k = if n == "setSteps" {
                a.first().map(bu).transpose()?
            } else {
                match p.kazu {
                    Some(k) => Some(bu(&yobu(&f()?, &[V::Num(k.f())])?)?),
                    None => None,
                }
            };
            p.ho(k)
        }
        "queryArc" | "firstCycle" => {
            let (s, e) = if n == "queryArc" { (bu(&f()?)?, bu(aru(a, 1, n)?)?) } else { (ZERO, ICHI) };
            return Ok(V::list(p.kiku(s, e).iter().map(hap_v).collect()));
        }
        _ => return nai(),
    })
}
