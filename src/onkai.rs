// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/tonal/tonal.mjs>
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/tonal/voicings.mjs>
//! 音階と和音。音の名前の数え方は tonal、押さえ方は Strudel の voicing と同じ。表は onkai.txt
use crate::{
    js::{Obj, R, V, suuji},
    pat::*,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
const GODO: [i32; 7] = [0, 2, 4, -1, 1, 3, 5];
const OKU: [i32; 7] = [0, 1, 2, -1, 0, 1, 2];
const MOJI: &str = "CDEFGAB";
const SIRO: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const FLAT: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
const SHARP: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// 音の名前: 何番目の文字, #とbの数, オクターブ
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct On {
    step: i32,
    alt: i32,
    oct: Option<i32>,
}
/// 音程: 5度いくつ分, オクターブいくつ分
pub type Do = (i32, i32);
impl On {
    pub fn yomu(s: &str) -> Option<On> {
        let c = s.chars().next()?.to_ascii_uppercase();
        let step = MOJI.find(c)? as i32;
        let r = &s[1..];
        let k = r.chars().next().filter(|c| "#bx".contains(*c));
        let n = k.map_or(0, |k| r.chars().take_while(|c| *c == k).count());
        let o = r[n..].trim_end();
        let oct = if o.is_empty() { None } else { Some(o.parse().ok().filter(|_| !o.starts_with('+'))?) };
        Some(On {
            step,
            alt: match k {
                Some('b') => -(n as i32),
                Some('x') => 2 * n as i32,
                _ => n as i32,
            },
            oct,
        })
    }
    fn kara(f: i32, o: i32) -> On {
        let step = [3, 0, 4, 1, 5, 2, 6][(f + 1).rem_euclid(7) as usize];
        let alt = (f + 1).div_euclid(7);
        On { step: step as i32, alt, oct: Some(o + 4 * alt + OKU[step]) }
    }
    pub fn pc(&self) -> String {
        let k = if self.alt < 0 { "b" } else { "#" };
        format!("{}{}", &MOJI[self.step as usize..][..1], k.repeat(self.alt.unsigned_abs() as usize))
    }
    pub fn na(&self) -> String {
        self.pc() + &self.oct.map_or(String::new(), |o| o.to_string())
    }
    fn iro(&self) -> i32 {
        (SIRO[self.step as usize] + self.alt).rem_euclid(12)
    }
    fn midi(&self) -> i32 {
        SIRO[self.step as usize] + self.alt + 12 * (self.oct.unwrap_or(3) + 1)
    }
    /// 音程ぶん動かす。オクターブのない音は、名前だけ動く
    pub fn utsusu(&self, d: Do) -> On {
        let f = GODO[self.step as usize] + 7 * self.alt;
        let o = self.oct.unwrap_or(0) - OKU[self.step as usize] - 4 * self.alt;
        let r = On::kara(f + d.0, o + d.1);
        if self.oct.is_none() { On { oct: None, ..r } } else { r }
    }
}
/// "3M" "P5" "-2m" → 音程
pub fn ontei(s: &str) -> Option<Do> {
    let q: String = s.chars().filter(|c| c.is_alphabetic()).collect();
    let n: i32 = s.chars().filter(|c| !c.is_alphabetic()).collect::<String>().parse().ok()?;
    if n == 0 {
        return None;
    }
    let (m, dir) = (n.abs() - 1, n.signum());
    let (step, oct) = ((m % 7) as usize, m / 7);
    let p = [0, 3, 4].contains(&step);
    let alt = match q.as_str() {
        "P" if p => 0,
        "M" if !p => 0,
        "m" if !p => -1,
        q if !q.is_empty() && q.chars().all(|c| c == 'A') => q.len() as i32,
        q if !q.is_empty() && q.chars().all(|c| c == 'd') => -(q.len() as i32) - !p as i32,
        _ => return None,
    };
    Some((dir * (GODO[step] + 7 * alt), dir * (oct - OKU[step] - 4 * alt)))
}
pub fn hanon(d: Do) -> i32 {
    d.0 * 7 + d.1 * 12
}
pub fn hanon_kara(n: i32) -> Do {
    let c = (n.abs() % 12) as usize;
    let k = [1, 2, 2, 3, 3, 4, 5, 5, 6, 6, 7, 7][c] + 7 * (n.abs() / 12);
    ontei(&format!("{}{}", if n < 0 { -k } else { k }, ["P", "m", "M", "m", "M", "P", "d", "P", "m", "M", "m", "M"][c])).unwrap()
}
fn na_midi(m: i32) -> String {
    format!("{}{}", FLAT[m.rem_euclid(12) as usize], m.div_euclid(12) - 1)
}
pub fn midi2note(m: f64, sharp: bool) -> String {
    let m = m as i32;
    format!("{}{}", if sharp { SHARP } else { FLAT }[m.rem_euclid(12) as usize], m.div_euclid(12) - 1)
}
type Jiten = HashMap<String, Vec<Vec<String>>>;
struct Hyou {
    onkai: HashMap<String, Rc<Vec<Do>>>,
    wa: HashMap<String, (Jiten, Option<(String, String)>)>,
    kihon: String,
    mae: Option<Vec<On>>,
}
thread_local! { static HYOU: RefCell<Hyou> = RefCell::new({ let mut h = Hyou { onkai: HashMap::new(), wa: HashMap::new(), kihon: "ireal".into(), mae: None }; let mut d = String::new();
for l in include_str!("onkai.txt").lines() { let Some((k, l)) = l.split_once(' ') else { continue }; match k { "S" => { let (n, i) = l.split_once('=').unwrap(); let i = Rc::new(i.split(' ').map(|x| ontei(x).unwrap()).collect::<Vec<_>>()); for n in n.split('|') { h.onkai.insert(n.into(), i.clone()); } } "D" => { d = l.split(' ').next().unwrap().into(); h.wa.insert(d.clone(), Default::default()); } "V" => { let (n, i) = l.rsplit_once('=').unwrap(); h.wa.get_mut(&d).unwrap().0.insert(n.into(), i.split('|').map(|x| x.split(' ').map(String::from).collect()).collect()); } _ => {} } } h }) }
/// 音階の名前 → 主音, 音程の並び
fn onkai(s: &str) -> R<(Option<On>, Rc<Vec<Do>>)> {
    let s = s.replace(':', " ");
    let (t, k) = match s.split_once(' ').and_then(|(a, b)| On::yomu(a).map(|o| (o, b))) {
        Some((o, b)) => (Some(o), b.to_lowercase()),
        None if On::yomu(&s).is_some() => return Err(format!("scale {s} has no type (write it like C:major)")),
        None => (None, s.to_lowercase()),
    };
    HYOU.with_borrow(|h| h.onkai.get(&k).cloned()).map(|i| (t, i)).ok_or(format!("unknown scale {s}"))
}
fn hodo(step: f64, s: &str) -> R<On> {
    let (t, i) = onkai(s)?;
    let t = t.unwrap_or(On { step: 0, alt: 0, oct: None });
    let k = step.ceil() as i32;
    let n = i.len() as i32;
    let d = i[k.rem_euclid(n) as usize];
    Ok(On { oct: t.oct.or(Some(3)), ..t }.utsusu((d.0, d.1 + k.div_euclid(n))))
}
fn chikai(t: f64, v: &[i32], ue: bool) -> usize {
    let mut b = (0, f64::INFINITY);
    for (i, x) in v.iter().enumerate() {
        let d = (*x as f64 - t).abs();
        if d < b.1 || (ue && d <= b.1) {
            b = (i, d)
        }
    }
    b.0
}
/// anchor つき: 基準の音にいちばん近い段から数える
fn hodo_anchor(step: f64, s: &str, a: f64) -> R<f64> {
    let (t, i) = onkai(s)?;
    let root = t.map_or(48, |t| t.midi());
    let st: Vec<i32> = i.iter().map(|d| hanon(*d)).collect();
    let sa = (a.rem_euclid(12.0) - (root % 12) as f64).rem_euclid(12.0);
    let k = step + chikai(sa, &st, false) as f64;
    let n = st.len() as f64;
    Ok(st[k.rem_euclid(n) as usize] as f64 + a - sa + (k / n).floor() * 12.0)
}
fn yoseru(m: f64, s: &str) -> R<On> {
    let (t, i) = onkai(s)?;
    let r = On { oct: Some(0), ..t.unwrap_or(On { step: 0, alt: 0, oct: None }) };
    let v: Vec<On> = i.iter().chain([&(0, 1)]).map(|d| r.utsusu(*d)).collect();
    let k = ((m - v[0].midi() as f64) / 12.0).floor() as i32;
    let w: Vec<i32> = v.iter().map(|x| x.midi() + 12 * k).collect();
    Ok(v[chikai(m, &w, true)].utsusu((0, k)))
}
fn takasa(v: &V) -> Option<f64> {
    match v {
        V::Str(s) => onmei(s),
        _ => None,
    }
}
pub fn scale(s: &V, p: &Pat) -> Pat {
    let na = s.moji().replace(',', " ");
    p.haps(move |h| {
        h.into_iter()
            .filter_map(|h| {
                let (o, moto) = match &h.v {
                    V::Obj(o) => (Some(o.clone()), o.get("note").or(o.get("n")).or(o.get("value")).cloned()),
                    v => (None, Some(v.clone())),
                };
                let Some(moto) = moto else { return Some(h) };
                let r = (|| -> R<V> {
                    if let Some(m) = takasa(&moto) {
                        return Ok(V::str(&yoseru(m, &na)?.na()));
                    }
                    let w = moto.moji();
                    let (n, zure) = match suuji(&w) {
                        Some(n) => (n, 0),
                        None => {
                            let k = w.trim_end_matches(['#', 'b', 's', 'f']);
                            (
                                k.parse::<i64>().map_err(|_| format!("scale: {w} is neither a number nor a note name"))? as f64,
                                w[k.len()..].chars().map(|c| if c == '#' || c == 's' { 1 } else { -1 }).sum(),
                            )
                        }
                    };
                    if let Some(a) = o.as_ref().and_then(|o| o.get("anchor")).filter(|a| a.shin()) {
                        let a = a.num().or(takasa(a)).ok_or("anchor is not a note name")?;
                        return Ok(V::Num(hodo_anchor(n, &na, a)? + zure as f64));
                    }
                    let x = hodo(n, &na)?;
                    Ok(V::str(&if zure == 0 { x } else { x.utsusu(hanon_kara(zure)) }.na()))
                })();
                let q = match r {
                    Ok(q) => q,
                    Err(e) => {
                        shippai(e);
                        return None;
                    }
                };
                let v = match o {
                    Some(o) => {
                        let mut o = (*o).clone();
                        for k in ["note", "n", "value"] {
                            o.remove(k);
                        }
                        o.insert("note", q);
                        V::Obj(Rc::new(o))
                    }
                    None => q,
                };
                let mut f = h.fuda.as_deref().cloned().unwrap_or_default();
                f.insert("scale", V::str(&na));
                Some(Hap { v, fuda: Some(Rc::new(f)), ..h })
            })
            .collect()
    })
}
fn note_kaeru(h: Hap, f: impl Fn(&V) -> R<V>) -> Option<Hap> {
    let v = match &h.v {
        V::Obj(o) if o.contains_key("note") => f(o.get("note").unwrap()).map(|n| {
            let mut o = (**o).clone();
            o.insert("note", n);
            V::Obj(Rc::new(o))
        }),
        v => f(v),
    };
    match v {
        Ok(v) => Some(Hap { v, ..h }),
        Err(e) => {
            shippai(e);
            None
        }
    }
}
pub fn scale_transpose(k: &V, p: &Pat) -> Pat {
    let k = k.num().unwrap_or(f64::NAN);
    p.haps(move |h| {
        h.into_iter()
            .filter_map(|h| {
                let Some(s) = h.fuda.as_ref().and_then(|f| f.get("scale")).map(|s| s.moji()) else {
                    shippai("scaleTranspose must come after scale".into());
                    return None;
                };
                note_kaeru(h, |n| {
                    let (t, i) = onkai(&s)?;
                    let t = t.unwrap_or(On { step: 0, alt: 0, oct: None });
                    let v: Vec<String> = i.iter().map(|d| t.utsusu(*d).pc()).collect();
                    let o = On::yomu(&n.moji()).ok_or(format!("scaleTranspose: {} is not a note name", n.moji()))?;
                    let a = v.iter().position(|x| *x == o.pc()).ok_or(format!("{} is not in the scale {s}", n.moji()))? as i32;
                    let (mut j, mut oct, mut na, d) = (a, o.oct.unwrap_or(3), o.pc(), if k < 0.0 { -1 } else { 1 });
                    while ((j - a).abs() as f64) < k.abs() {
                        j += d;
                        if d < 0 && na.starts_with('C') {
                            oct -= 1
                        }
                        na = v[j.rem_euclid(v.len() as i32) as usize].clone();
                        if d > 0 && na.starts_with('C') {
                            oct += 1
                        }
                    }
                    Ok(V::str(&format!("{na}{oct}")))
                })
            })
            .collect()
    })
}
pub fn transpose(k: &V, p: &Pat) -> Pat {
    let k = k.clone();
    p.haps(move |h| {
        h.into_iter()
            .filter_map(|h| {
                note_kaeru(h, |n| {
                    let iv = || match k.num() {
                        Some(x) => Ok(hanon_kara(x as i32)),
                        None => ontei(&k.moji()).ok_or(format!("transpose: {} is not an interval", k.moji())),
                    };
                    if let V::Num(x) = n {
                        return Ok(V::Num(
                            x + match k.num() {
                                Some(y) => y,
                                None => hanon(iv()?) as f64,
                            },
                        ));
                    }
                    let Some(o) = On::yomu(&n.moji()) else {
                        return if takasa(n).is_some() {
                            Ok(V::Num(takasa(n).unwrap() + hanon(iv()?) as f64))
                        } else {
                            Err(format!("transpose: {} is not a note name", n.moji()))
                        };
                    };
                    let r = On { oct: o.oct.or(Some(3)), ..o }.utsusu(iv()?);
                    Ok(V::str(&if o.oct.is_none() && r.oct == Some(3) { r.pc() } else { r.na() }))
                })
            })
            .collect()
    })
}
/// "Bbm7/F" → 根音, 記号
fn wa_yomu(s: &str) -> Option<(On, String)> {
    if !s.starts_with(|c: char| ('A'..='G').contains(&c)) {
        return None;
    }
    let n = 1 + s[1..].chars().take_while(|c| "b#".contains(*c)).count();
    let r = &s[n..];
    let alt = s[1..n].chars().map(|c| if c == '#' { 1 } else { -1 }).sum();
    Some((On { step: MOJI.find(&s[..1])? as i32, alt, oct: None }, r.split('/').next()?.to_string()))
}
fn hansuu(s: &str) -> i32 {
    suuji(s).map(|x| x as i32).or(ontei(s).map(hanon)).unwrap_or(0)
}
pub fn voicing(v: &V) -> Pat {
    let o = match v {
        V::Obj(o) => (**o).clone(),
        v => [("chord", v.clone())].into_iter().collect(),
    };
    let r = (|| -> R<Pat> {
        let c = o.get("chord").ok_or("voicing needs a chord")?.moji();
        let (root, kigou) = wa_yomu(&c).ok_or(format!("cannot read the chord {c}"))?;
        let jn = o.get("dictionary").map_or_else(|| HYOU.with_borrow(|h| h.kihon.clone()), |d| d.moji());
        let kata: Vec<Vec<i32>> = if let Some(V::Obj(d)) = o.get("dictionary") {
            d.get(&kigou).map(yomu_oshi)
        } else {
            HYOU.with_borrow(|h| h.wa.get(&jn).ok_or(format!("unknown voicing dictionary {jn}")).map(|j| j.0.get(&kigou).cloned()))?
        }
        .ok_or(format!("chord {c} is not in the voicing dictionary {jn}"))?
        .iter()
        .map(|v| v.iter().map(|x| hansuu(x)).collect())
        .collect();
        if kata.iter().all(|v: &Vec<i32>| v.is_empty()) {
            return Err(format!("chord {c} has no voicings"));
        }
        let anc = match o.get("anchor") {
            Some(V::Obj(a)) => a.get("note").cloned(),
            a => a.cloned(),
        }
        .unwrap_or(V::str("c5"));
        let anc = anc
            .num()
            .or_else(|| {
                let s = anc.moji();
                onmei(&s).map(|m| if s.ends_with(|c: char| c.is_ascii_digit()) { m } else { m + 12.0 })
            })
            .ok_or("anchor is not a note name")? as i32;
        let mode = o.get("mode").map_or("below".into(), |m| m.moji());
        let ue = ["below", "duck"].contains(&mode.as_str());
        let mult = if ["above", "root"].contains(&mode.as_str()) { -1 } else { 1 };
        if !ue && !["above", "root", "oldabove", "oldroot"].contains(&mode.as_str()) {
            return Err(format!("unknown mode {mode}"));
        }
        let mato = |v: &Vec<i32>| if ue { v[v.len() - 1] } else { v[0] };
        let sa: Vec<i32> = kata.iter().map(|v| ((anc.rem_euclid(12) - mato(v) - root.iro()) * mult).rem_euclid(12)).collect();
        let best = if mode.ends_with("root") { 0 } else { sa.iter().enumerate().min_by_key(|x| x.1).unwrap().0 as i32 };
        let zure = o.get("offset").and_then(|x| x.num()).unwrap_or(0.0);
        let n = kata.len() as i32;
        let j = (best + zure as i32).rem_euclid(n) as usize;
        let moto = anc - sa[j] * mult + (zure / n as f64).ceil() as i32 * 12 - mato(&kata[j]);
        let mut m: Vec<i32> = kata[j].iter().map(|x| x + moto).collect();
        if mode == "duck" {
            m.retain(|x| *x != anc)
        }
        let nn = o.get("n").and_then(|x| x.num());
        let na: Vec<V> = match nn {
            Some(k) => {
                let k = k.floor() as i32;
                let l = m.len() as i32;
                vec![V::Num(
                    (m[k.rem_euclid(l) as usize] + k.div_euclid(l) * o.get("octaves").and_then(|x| x.num()).unwrap_or(1.0) as i32 * 12)
                        as f64,
                )]
            }
            None => m.iter().map(|x| V::str(&na_midi(*x))).collect(),
        };
        let mut rest = o.clone();
        for k in ["dictionary", "chord", "anchor", "offset", "mode", "n", "octaves"] {
            rest.remove(k);
        }
        let rest = Rc::new(rest);
        Ok(Pat::kasane(
            na.into_iter()
                .map(|x| {
                    let mut q = [("note", x)].into_iter().collect::<Obj>();
                    for (k, v) in rest.iter() {
                        q.insert(k.clone(), v.clone())
                    }
                    Pat::pure(V::Obj(Rc::new(q)))
                })
                .collect(),
        ))
    })();
    r.unwrap_or_else(|e| {
        shippai(e);
        Pat::mu()
    })
}
fn yomu_oshi(v: &V) -> Vec<Vec<String>> {
    if let V::List(l) = v {
        l.iter()
            .map(|x| match x {
                V::List(y) => y.iter().map(|z| z.moji()).collect(),
                x => x.moji().split(' ').map(String::from).collect(),
            })
            .collect()
    } else {
        vec![]
    }
}
/// 前の版の voicings('lefthand')。直前の和音といちばん近い押さえ方を選ぶ
pub fn voicings(d: &str, v: &V) -> Pat {
    let r = (|| -> R<Pat> {
        let c = v.moji();
        let (root, k) = wa_yomu(&c).ok_or(format!("cannot read the chord {c}"))?;
        HYOU.with_borrow_mut(|h| {
            let j = h.wa.get(d).ok_or(format!("unknown voicing dictionary {d}"))?;
            let (lo, hi) = j.1.clone().unwrap_or(("F3".into(), "A4".into()));
            let (lo, hi) = (On::yomu(&lo).ok_or("cannot read the range")?.midi(), On::yomu(&hi).ok_or("cannot read the range")?.midi());
            let mut koho = vec![];
            for o in j.0.get(&k).into_iter().flatten() {
                let o: Vec<Do> = o.iter().filter_map(|x| ontei(x)).collect();
                let soko = root.utsusu(o[0]);
                let u = o[o.len() - 1];
                for m in lo..=hi {
                    if m.rem_euclid(12) != soko.iro() || m + hanon((u.0 - o[0].0, u.1 - o[0].1)) > hi {
                        continue;
                    }
                    let b = On { oct: Some((m - SIRO[soko.step as usize] - soko.alt).div_euclid(12) - 1), ..soko };
                    koho.push(o.iter().map(|x| b.utsusu((x.0 - o[0].0, x.1 - o[0].1))).collect::<Vec<On>>())
                }
            }
            if koho.is_empty() {
                return Err(format!("chord {c} is not in the voicing dictionary {d}"));
            }
            let t = |v: &Vec<On>| v[v.len() - 1].midi();
            let e = match &h.mae {
                None => koho[0].clone(),
                Some(m) => {
                    let m = t(m);
                    koho.iter().min_by_key(|v| (t(v) - m).abs()).unwrap().clone()
                }
            };
            h.mae = Some(e.clone());
            Ok(Pat::kasane(e.iter().map(|x| Pat::pure(V::str(&x.na()))).collect()))
        })
    })();
    r.unwrap_or_else(|e| {
        shippai(e);
        Pat::mu()
    })
}
pub fn root_notes(oct: &V, v: &V) -> V {
    let (o, c) = match v {
        V::Obj(o) => (true, o.get("chord").map_or(String::new(), |x| x.moji())),
        v => (false, v.moji()),
    };
    let n = 1 + c.chars().nth(1).is_some_and(|x| "b#".contains(x)) as usize;
    let s = V::str(&format!("{}{}", c.chars().take(n).collect::<String>(), oct.moji()));
    if o { Obj::tsukuru([("note", s)]) } else { s }
}
pub fn jiten(n: &str, d: &V, range: Option<&V>) {
    if let V::Obj(d) = d {
        let j: Jiten = d.iter().map(|(k, v)| (k.to_string(), yomu_oshi(v))).collect();
        let r = if let Some(V::List(l)) = range { l.first().zip(l.get(1)).map(|(a, b)| (a.moji(), b.moji())) } else { None };
        HYOU.with_borrow_mut(|h| h.wa.insert(n.into(), (j, r)));
    }
}
pub fn jiten_range(n: &str, r: &V) {
    if let V::List(l) = r
        && l.len() > 1
    {
        HYOU.with_borrow_mut(|h| {
            if let Some(j) = h.wa.get_mut(n) {
                j.1 = Some((l[0].moji(), l[1].moji()))
            }
        })
    }
}
pub fn jiten_kihon(n: &str) {
    HYOU.with_borrow_mut(|h| h.kihon = n.into())
}
