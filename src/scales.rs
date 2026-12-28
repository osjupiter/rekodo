// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/tonal/tonal.mjs>
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/tonal/voicings.mjs>
//! Scales and chords. Note names are counted as in tonal, and voicings work like Strudel's voicing. The table is in scales.txt
use crate::{
    js::{Obj, R, V, parse_num},
    pattern::*,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
const FIFTHS: [i32; 7] = [0, 2, 4, -1, 1, 3, 5];
const OCTAVE_SHIFT: [i32; 7] = [0, 1, 2, -1, 0, 1, 2];
const LETTERS: &str = "CDEFGAB";
const WHITE_KEYS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const FLAT: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
const SHARP: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// A note name: letter index, number of sharps or flats, octave
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteName {
    step: i32,
    alt: i32,
    oct: Option<i32>,
}
/// An interval: number of fifths, number of octaves
pub type Degree = (i32, i32);
impl NoteName {
    pub fn read_in(s: &str) -> Option<NoteName> {
        let c = s.chars().next()?.to_ascii_uppercase();
        let step = LETTERS.find(c)? as i32;
        let r = &s[1..];
        let k = r.chars().next().filter(|c| "#bx".contains(*c));
        let n = k.map_or(0, |k| r.chars().take_while(|c| *c == k).count());
        let o = r[n..].trim_end();
        let oct = if o.is_empty() { None } else { Some(o.parse().ok().filter(|_| !o.starts_with('+'))?) };
        Some(NoteName {
            step,
            alt: match k {
                Some('b') => -(n as i32),
                Some('x') => 2 * n as i32,
                _ => n as i32,
            },
            oct,
        })
    }
    fn from_val(f: i32, o: i32) -> NoteName {
        let step = [3, 0, 4, 1, 5, 2, 6][(f + 1).rem_euclid(7) as usize];
        let alt = (f + 1).div_euclid(7);
        NoteName { step: step as i32, alt, oct: Some(o + 4 * alt + OCTAVE_SHIFT[step]) }
    }
    pub fn pc(&self) -> String {
        let k = if self.alt < 0 { "b" } else { "#" };
        format!("{}{}", &LETTERS[self.step as usize..][..1], k.repeat(self.alt.unsigned_abs() as usize))
    }
    pub fn name(&self) -> String {
        self.pc() + &self.oct.map_or(String::new(), |o| o.to_string())
    }
    fn chroma(&self) -> i32 {
        (WHITE_KEYS[self.step as usize] + self.alt).rem_euclid(12)
    }
    fn midi(&self) -> i32 {
        WHITE_KEYS[self.step as usize] + self.alt + 12 * (self.oct.unwrap_or(3) + 1)
    }
    /// Transposes by an interval. A note without an octave only changes its name
    pub fn transposed(&self, d: Degree) -> NoteName {
        let f = FIFTHS[self.step as usize] + 7 * self.alt;
        let o = self.oct.unwrap_or(0) - OCTAVE_SHIFT[self.step as usize] - 4 * self.alt;
        let r = NoteName::from_val(f + d.0, o + d.1);
        if self.oct.is_none() { NoteName { oct: None, ..r } } else { r }
    }
}
/// "3M" "P5" "-2m" to an interval
pub fn parse_interval(s: &str) -> Option<Degree> {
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
    Some((dir * (FIFTHS[step] + 7 * alt), dir * (oct - OCTAVE_SHIFT[step] - 4 * alt)))
}
pub fn semitones(d: Degree) -> i32 {
    d.0 * 7 + d.1 * 12
}
pub fn from_semitones(n: i32) -> Degree {
    let c = (n.abs() % 12) as usize;
    let k = [1, 2, 2, 3, 3, 4, 5, 5, 6, 6, 7, 7][c] + 7 * (n.abs() / 12);
    parse_interval(&format!("{}{}", if n < 0 { -k } else { k }, ["P", "m", "M", "m", "M", "P", "d", "P", "m", "M", "m", "M"][c])).unwrap()
}
fn midi_name(m: i32) -> String {
    format!("{}{}", FLAT[m.rem_euclid(12) as usize], m.div_euclid(12) - 1)
}
pub fn midi2note(m: f64, sharp: bool) -> String {
    let m = m as i32;
    format!("{}{}", if sharp { SHARP } else { FLAT }[m.rem_euclid(12) as usize], m.div_euclid(12) - 1)
}
type VoicingDict = HashMap<String, Vec<Vec<String>>>;
struct FnSpec {
    scale_steps: HashMap<String, Rc<Vec<Degree>>>,
    cycles_in: HashMap<String, (VoicingDict, Option<(String, String)>)>,
    with_default: String,
    before: Option<Vec<NoteName>>,
}
thread_local! { static SPEC: RefCell<FnSpec> = RefCell::new({ let mut h = FnSpec { scale_steps: HashMap::new(), cycles_in: HashMap::new(), with_default: "ireal".into(), before: None }; let mut d = String::new();
for l in include_str!("scales.txt").lines() { let Some((k, l)) = l.split_once(' ') else { continue }; match k { "S" => { let (n, i) = l.split_once('=').unwrap(); let i = Rc::new(i.split(' ').map(|x| parse_interval(x).unwrap()).collect::<Vec<_>>()); for n in n.split('|') { h.scale_steps.insert(n.into(), i.clone()); } } "D" => { d = l.split(' ').next().unwrap().into(); h.cycles_in.insert(d.clone(), Default::default()); } "V" => { let (n, i) = l.rsplit_once('=').unwrap(); h.cycles_in.get_mut(&d).unwrap().0.insert(n.into(), i.split('|').map(|x| x.split(' ').map(String::from).collect()).collect()); } _ => {} } } h }) }
/// Scale name to tonic and intervals
fn scale_steps(s: &str) -> R<(Option<NoteName>, Rc<Vec<Degree>>)> {
    let s = s.replace(':', " ");
    let (t, k) = match s.split_once(' ').and_then(|(a, b)| NoteName::read_in(a).map(|o| (o, b))) {
        Some((o, b)) => (Some(o), b.to_lowercase()),
        None if NoteName::read_in(&s).is_some() => return Err(format!("scale {s} has no type (write it like C:major)")),
        None => (None, s.to_lowercase()),
    };
    SPEC.with_borrow(|h| h.scale_steps.get(&k).cloned()).map(|i| (t, i)).ok_or(format!("unknown scale {s}"))
}
fn to_degree(step: f64, s: &str) -> R<NoteName> {
    let (t, i) = scale_steps(s)?;
    let t = t.unwrap_or(NoteName { step: 0, alt: 0, oct: None });
    let k = step.ceil() as i32;
    let n = i.len() as i32;
    let d = i[k.rem_euclid(n) as usize];
    Ok(NoteName { oct: t.oct.or(Some(3)), ..t }.transposed((d.0, d.1 + k.div_euclid(n))))
}
fn nearest(t: f64, v: &[i32], upper: bool) -> usize {
    let mut b = (0, f64::INFINITY);
    for (i, x) in v.iter().enumerate() {
        let d = (*x as f64 - t).abs();
        if d < b.1 || (upper && d <= b.1) {
            b = (i, d)
        }
    }
    b.0
}
/// With an anchor: counts from the step closest to that note
fn degree_near(step: f64, s: &str, a: f64) -> R<f64> {
    let (t, i) = scale_steps(s)?;
    let root = t.map_or(48, |t| t.midi());
    let st: Vec<i32> = i.iter().map(|d| semitones(*d)).collect();
    let above = (a.rem_euclid(12.0) - (root % 12) as f64).rem_euclid(12.0);
    let k = step + nearest(above, &st, false) as f64;
    let n = st.len() as f64;
    Ok(st[k.rem_euclid(n) as usize] as f64 + a - above + (k / n).floor() * 12.0)
}
fn align_steps(m: f64, s: &str) -> R<NoteName> {
    let (t, i) = scale_steps(s)?;
    let r = NoteName { oct: Some(0), ..t.unwrap_or(NoteName { step: 0, alt: 0, oct: None }) };
    let v: Vec<NoteName> = i.iter().chain([&(0, 1)]).map(|d| r.transposed(*d)).collect();
    let k = ((m - v[0].midi() as f64) / 12.0).floor() as i32;
    let w: Vec<i32> = v.iter().map(|x| x.midi() + 12 * k).collect();
    Ok(v[nearest(m, &w, true)].transposed((0, k)))
}
fn pitch_of(v: &V) -> Option<f64> {
    match v {
        V::Str(s) => note_num(s),
        _ => None,
    }
}
pub fn scale(s: &V, p: &Pat) -> Pat {
    let name = s.text().replace(',', " ");
    p.haps(move |h| {
        h.into_iter()
            .filter_map(|h| {
                let (o, origin) = match &h.v {
                    V::Obj(o) => (Some(o.clone()), o.get("note").or(o.get("n")).or(o.get("value")).cloned()),
                    v => (None, Some(v.clone())),
                };
                let Some(origin) = origin else { return Some(h) };
                let r = (|| -> R<V> {
                    if let Some(m) = pitch_of(&origin) {
                        return Ok(V::str(&align_steps(m, &name)?.name()));
                    }
                    let w = origin.text();
                    let (n, shifted) = match parse_num(&w) {
                        Some(n) => (n, 0),
                        None => {
                            let k = w.trim_end_matches(['#', 'b', 's', 'f']);
                            (
                                k.parse::<i64>().map_err(|_| format!("scale: {w} is neither a number nor a note name"))? as f64,
                                w[k.len()..].chars().map(|c| if c == '#' || c == 's' { 1 } else { -1 }).sum(),
                            )
                        }
                    };
                    if let Some(a) = o.as_ref().and_then(|o| o.get("anchor")).filter(|a| a.truthy()) {
                        let a = a.num().or(pitch_of(a)).ok_or("anchor is not a note name")?;
                        return Ok(V::Num(degree_near(n, &name, a)? + shifted as f64));
                    }
                    let x = to_degree(n, &name)?;
                    Ok(V::str(&if shifted == 0 { x } else { x.transposed(from_semitones(shifted)) }.name()))
                })();
                let q = match r {
                    Ok(q) => q,
                    Err(e) => {
                        fail(e);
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
                let mut f = h.tags.as_deref().cloned().unwrap_or_default();
                f.insert("scale", V::str(&name));
                Some(Hap { v, tags: Some(Rc::new(f)), ..h })
            })
            .collect()
    })
}
fn change_note(h: Hap, f: impl Fn(&V) -> R<V>) -> Option<Hap> {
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
            fail(e);
            None
        }
    }
}
pub fn scale_transpose(k: &V, p: &Pat) -> Pat {
    let k = k.num().unwrap_or(f64::NAN);
    p.haps(move |h| {
        h.into_iter()
            .filter_map(|h| {
                let Some(s) = h.tags.as_ref().and_then(|f| f.get("scale")).map(|s| s.text()) else {
                    fail("scaleTranspose must come after scale".into());
                    return None;
                };
                change_note(h, |n| {
                    let (t, i) = scale_steps(&s)?;
                    let t = t.unwrap_or(NoteName { step: 0, alt: 0, oct: None });
                    let v: Vec<String> = i.iter().map(|d| t.transposed(*d).pc()).collect();
                    let o = NoteName::read_in(&n.text()).ok_or(format!("scaleTranspose: {} is not a note name", n.text()))?;
                    let a = v.iter().position(|x| *x == o.pc()).ok_or(format!("{} is not in the scale {s}", n.text()))? as i32;
                    let (mut j, mut oct, mut name, d) = (a, o.oct.unwrap_or(3), o.pc(), if k < 0.0 { -1 } else { 1 });
                    while ((j - a).abs() as f64) < k.abs() {
                        j += d;
                        if d < 0 && name.starts_with('C') {
                            oct -= 1
                        }
                        name = v[j.rem_euclid(v.len() as i32) as usize].clone();
                        if d > 0 && name.starts_with('C') {
                            oct += 1
                        }
                    }
                    Ok(V::str(&format!("{name}{oct}")))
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
                change_note(h, |n| {
                    let iv = || match k.num() {
                        Some(x) => Ok(from_semitones(x as i32)),
                        None => parse_interval(&k.text()).ok_or(format!("transpose: {} is not an interval", k.text())),
                    };
                    if let V::Num(x) = n {
                        return Ok(V::Num(
                            x + match k.num() {
                                Some(y) => y,
                                None => semitones(iv()?) as f64,
                            },
                        ));
                    }
                    let Some(o) = NoteName::read_in(&n.text()) else {
                        return if pitch_of(n).is_some() {
                            Ok(V::Num(pitch_of(n).unwrap() + semitones(iv()?) as f64))
                        } else {
                            Err(format!("transpose: {} is not a note name", n.text()))
                        };
                    };
                    let r = NoteName { oct: o.oct.or(Some(3)), ..o }.transposed(iv()?);
                    Ok(V::str(&if o.oct.is_none() && r.oct == Some(3) { r.pc() } else { r.name() }))
                })
            })
            .collect()
    })
}
/// "Bbm7/F" to root and symbol
fn parse_chord(s: &str) -> Option<(NoteName, String)> {
    if !s.starts_with(|c: char| ('A'..='G').contains(&c)) {
        return None;
    }
    let n = 1 + s[1..].chars().take_while(|c| "b#".contains(*c)).count();
    let r = &s[n..];
    let alt = s[1..n].chars().map(|c| if c == '#' { 1 } else { -1 }).sum();
    Some((NoteName { step: LETTERS.find(&s[..1])? as i32, alt, oct: None }, r.split('/').next()?.to_string()))
}
fn accidentals(s: &str) -> i32 {
    parse_num(s).map(|x| x as i32).or(parse_interval(s).map(semitones)).unwrap_or(0)
}
pub fn voicing(v: &V) -> Pat {
    let o = match v {
        V::Obj(o) => (**o).clone(),
        v => [("chord", v.clone())].into_iter().collect(),
    };
    let r = (|| -> R<Pat> {
        let c = o.get("chord").ok_or("voicing needs a chord")?.text();
        let (root, symbol) = parse_chord(&c).ok_or(format!("cannot read the chord {c}"))?;
        let jn = o.get("dictionary").map_or_else(|| SPEC.with_borrow(|h| h.with_default.clone()), |d| d.text());
        let pat_kind: Vec<Vec<i32>> = if let Some(V::Obj(d)) = o.get("dictionary") {
            d.get(&symbol).map(read_voicings)
        } else {
            SPEC.with_borrow(|h| h.cycles_in.get(&jn).ok_or(format!("unknown voicing dictionary {jn}")).map(|j| j.0.get(&symbol).cloned()))?
        }
        .ok_or(format!("chord {c} is not in the voicing dictionary {jn}"))?
        .iter()
        .map(|v| v.iter().map(|x| accidentals(x)).collect())
        .collect();
        if pat_kind.iter().all(|v: &Vec<i32>| v.is_empty()) {
            return Err(format!("chord {c} has no voicings"));
        }
        let anchor_note = match o.get("anchor") {
            Some(V::Obj(a)) => a.get("note").cloned(),
            a => a.cloned(),
        }
        .unwrap_or(V::str("c5"));
        let anchor_note = anchor_note
            .num()
            .or_else(|| {
                let s = anchor_note.text();
                note_num(&s).map(|m| if s.ends_with(|c: char| c.is_ascii_digit()) { m } else { m + 12.0 })
            })
            .ok_or("anchor is not a note name")? as i32;
        let mode = o.get("mode").map_or("below".into(), |m| m.text());
        let upper = ["below", "duck"].contains(&mode.as_str());
        let mult = if ["above", "root"].contains(&mode.as_str()) { -1 } else { 1 };
        if !upper && !["above", "root", "oldabove", "oldroot"].contains(&mode.as_str()) {
            return Err(format!("unknown mode {mode}"));
        }
        let bound = |v: &Vec<i32>| if upper { v[v.len() - 1] } else { v[0] };
        let above: Vec<i32> =
            pat_kind.iter().map(|v| ((anchor_note.rem_euclid(12) - bound(v) - root.chroma()) * mult).rem_euclid(12)).collect();
        let best = if mode.ends_with("root") { 0 } else { above.iter().enumerate().min_by_key(|x| x.1).unwrap().0 as i32 };
        let shifted = o.get("offset").and_then(|x| x.num()).unwrap_or(0.0);
        let n = pat_kind.len() as i32;
        let j = (best + shifted as i32).rem_euclid(n) as usize;
        let origin = anchor_note - above[j] * mult + (shifted / n as f64).ceil() as i32 * 12 - bound(&pat_kind[j]);
        let mut m: Vec<i32> = pat_kind[j].iter().map(|x| x + origin).collect();
        if mode == "duck" {
            m.retain(|x| *x != anchor_note)
        }
        let nn = o.get("n").and_then(|x| x.num());
        let name: Vec<V> = match nn {
            Some(k) => {
                let k = k.floor() as i32;
                let l = m.len() as i32;
                vec![V::Num(
                    (m[k.rem_euclid(l) as usize] + k.div_euclid(l) * o.get("octaves").and_then(|x| x.num()).unwrap_or(1.0) as i32 * 12)
                        as f64,
                )]
            }
            None => m.iter().map(|x| V::str(&midi_name(*x))).collect(),
        };
        let mut rest = o.clone();
        for k in ["dictionary", "chord", "anchor", "offset", "mode", "n", "octaves"] {
            rest.remove(k);
        }
        let rest = Rc::new(rest);
        Ok(Pat::stack_all(
            name.into_iter()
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
        fail(e);
        Pat::silence()
    })
}
fn read_voicings(v: &V) -> Vec<Vec<String>> {
    if let V::List(l) = v {
        l.iter()
            .map(|x| match x {
                V::List(y) => y.iter().map(|z| z.text()).collect(),
                x => x.text().split(' ').map(String::from).collect(),
            })
            .collect()
    } else {
        vec![]
    }
}
/// The older voicings('lefthand'). Picks the voicing closest to the previous chord
pub fn voicings(d: &str, v: &V) -> Pat {
    let r = (|| -> R<Pat> {
        let c = v.text();
        let (root, k) = parse_chord(&c).ok_or(format!("cannot read the chord {c}"))?;
        SPEC.with_borrow_mut(|h| {
            let j = h.cycles_in.get(d).ok_or(format!("unknown voicing dictionary {d}"))?;
            let (lo, hi) = j.1.clone().unwrap_or(("F3".into(), "A4".into()));
            let (lo, hi) = (
                NoteName::read_in(&lo).ok_or("cannot read the range")?.midi(),
                NoteName::read_in(&hi).ok_or("cannot read the range")?.midi(),
            );
            let mut options = vec![];
            for o in j.0.get(&k).into_iter().flatten() {
                let o: Vec<Degree> = o.iter().filter_map(|x| parse_interval(x)).collect();
                let floor_to = root.transposed(o[0]);
                let u = o[o.len() - 1];
                for m in lo..=hi {
                    if m.rem_euclid(12) != floor_to.chroma() || m + semitones((u.0 - o[0].0, u.1 - o[0].1)) > hi {
                        continue;
                    }
                    let b = NoteName { oct: Some((m - WHITE_KEYS[floor_to.step as usize] - floor_to.alt).div_euclid(12) - 1), ..floor_to };
                    options.push(o.iter().map(|x| b.transposed((x.0 - o[0].0, x.1 - o[0].1))).collect::<Vec<NoteName>>())
                }
            }
            if options.is_empty() {
                return Err(format!("chord {c} is not in the voicing dictionary {d}"));
            }
            let t = |v: &Vec<NoteName>| v[v.len() - 1].midi();
            let e = match &h.before {
                None => options[0].clone(),
                Some(m) => {
                    let m = t(m);
                    options.iter().min_by_key(|v| (t(v) - m).abs()).unwrap().clone()
                }
            };
            h.before = Some(e.clone());
            Ok(Pat::stack_all(e.iter().map(|x| Pat::pure(V::str(&x.name()))).collect()))
        })
    })();
    r.unwrap_or_else(|e| {
        fail(e);
        Pat::silence()
    })
}
pub fn root_notes(oct: &V, v: &V) -> V {
    let (o, c) = match v {
        V::Obj(o) => (true, o.get("chord").map_or(String::new(), |x| x.text())),
        v => (false, v.text()),
    };
    let n = 1 + c.chars().nth(1).is_some_and(|x| "b#".contains(x)) as usize;
    let s = V::str(&format!("{}{}", c.chars().take(n).collect::<String>(), oct.text()));
    if o { Obj::construct([("note", s)]) } else { s }
}
pub fn add_voicings(n: &str, d: &V, range: Option<&V>) {
    if let V::Obj(d) = d {
        let j: VoicingDict = d.iter().map(|(k, v)| (k.to_string(), read_voicings(v))).collect();
        let r = if let Some(V::List(l)) = range { l.first().zip(l.get(1)).map(|(a, b)| (a.text(), b.text())) } else { None };
        SPEC.with_borrow_mut(|h| h.cycles_in.insert(n.into(), (j, r)));
    }
}
pub fn voicing_range(n: &str, r: &V) {
    if let V::List(l) = r
        && l.len() > 1
    {
        SPEC.with_borrow_mut(|h| {
            if let Some(j) = h.cycles_in.get_mut(n) {
                j.1 = Some((l[0].text(), l[1].text()))
            }
        })
    }
}
pub fn default_voicings(n: &str) {
    SPEC.with_borrow_mut(|h| h.with_default = n.into())
}
