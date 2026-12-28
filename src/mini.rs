// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/mini/krill.pegjs>
//! ミニ記法 "…"。書き方と読む順番はStrudelの krill.pegjs と同じ
use crate::{
    js::{R, V, suuji},
    pat::*,
    shingou,
};
use std::rc::Rc;
struct Yomi {
    c: Vec<char>,
    i: usize,
    tane: i128,
}
/// 1つぶん: 並び, 重み
type Tsubu = (Pat, Bu);
const ZURE: Bu = Bu(3, 10000); // ? と | は、書いた順にこの時間ずつずらした乱数を使う
pub fn mini(s: &str) -> R<Pat> {
    let mut y = Yomi { c: s.chars().collect(), i: 0, tane: 0 };
    y.aki();
    if y.i >= y.c.len() {
        return Ok(Pat::mu());
    }
    let p = y.kumi()?.0;
    y.aki();
    if y.i < y.c.len() {
        return Err(format!("mini notation: cannot read from {}", y.c[y.i..].iter().take(8).collect::<String>()));
    }
    Ok(p)
}
fn ji(c: char) -> bool {
    c.is_alphanumeric() || "~-#.^_'".contains(c)
}
fn kazu(v: &V) -> Option<Bu> {
    v.num().filter(|x| x.is_finite()).map(Bu::kara)
}
fn kakeru(p: Pat, n: Pat, f: fn(&Pat, Bu) -> Pat) -> Pat {
    let k = p.kazu;
    if let Some(x) = n.sono.as_deref().and_then(kazu) {
        return f(&p, x);
    }
    n.hiraku(move |v| match kazu(v) {
        Some(x) => f(&p, x),
        None => {
            shippai(format!("mini notation: {} is not a number", v.moji()));
            Pat::mu()
        }
    })
    .ho(k)
}
impl Yomi {
    fn mae(&self, k: &str) -> bool {
        k.chars().enumerate().all(|(j, x)| self.c.get(self.i + j) == Some(&x))
    }
    fn eat(&mut self, k: &str) -> bool {
        let b = self.mae(k);
        if b {
            self.i += k.len()
        }
        b
    }
    fn aki(&mut self) {
        while self.c.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1
        }
    }
    fn e<X>(&self, s: &str) -> R<X> {
        Err(format!("mini notation: {s}"))
    }
    fn suu(&mut self) -> Option<f64> {
        let a = self.i;
        let mut j = a;
        let c = &self.c;
        let d = |j: usize| c.get(j).is_some_and(|x| x.is_ascii_digit());
        if c.get(j) == Some(&'-') {
            j += 1
        }
        if !d(j) {
            return None;
        }
        while d(j) {
            j += 1
        }
        if c.get(j) == Some(&'.') && d(j + 1) {
            j += 1;
            while d(j) {
                j += 1
            }
        }
        if matches!(c.get(j), Some('e' | 'E')) {
            let k = j + 1 + matches!(c.get(j + 1), Some('-' | '+')) as usize;
            if d(k) {
                j = k;
                while d(j) {
                    j += 1
                }
            }
        }
        self.i = j;
        self.c[a..j].iter().collect::<String>().parse().ok()
    }
    /// 言葉1つ。. と _ だけのものは言葉ではなく記号
    fn kotoba(&mut self) -> Option<String> {
        let mut j = self.i;
        while self.c.get(j).is_some_and(|c| ji(*c)) {
            j += 1
        }
        let w: String = self.c[self.i..j].iter().collect();
        if w.is_empty() || w == "." || w == "_" {
            return None;
        }
        self.i = j;
        Some(w)
    }
    fn atomu(&mut self) -> R<Tsubu> {
        self.aki();
        if let Some(w) = self.kotoba() {
            self.aki();
            return Ok((
                if w == "~" || w == "-" { Pat::mu() } else { Pat::pure(suuji(&w).map_or_else(|| V::Str(w.as_str().into()), V::Num)) },
                ICHI,
            ));
        }
        let r = if self.eat("[") {
            let p = self.kumi()?;
            self.tojiru("]")?;
            p
        } else if self.eat("<") {
            let v = self.sou()?;
            self.tojiru(">")?;
            let k = hat(&v);
            (kaburu(v.into_iter().map(|(p, w)| p.slow(w)).collect(), k), ICHI)
        } else if self.eat("{") {
            let v = self.sou()?;
            self.tojiru("}")?;
            let k = hat(&v);
            let h = if self.eat("%") {
                self.atomu()?.0
            } else {
                Pat::pure(V::Num(1.0)).map({
                    let w = v[0].1.f();
                    move |_| V::Num(w)
                })
            };
            let mut q = kaburu(
                v.into_iter()
                    .map(|(p, w)| kakeru(p, h.map(move |x| V::Num(x.num().unwrap_or(f64::NAN) / w.f())), |p, k| p.fast(k)))
                    .collect(),
                k,
            );
            if k.is_none() {
                q.kazu = None
            }
            (q, ICHI)
        } else {
            return self.e(&match self.c.get(self.i) {
                Some(c) => format!("unexpected {c}"),
                None => "ends too early".into(),
            });
        };
        self.aki();
        Ok(r)
    }
    fn tojiru(&mut self, k: &str) -> R<()> {
        self.aki();
        if self.eat(k) { Ok(()) } else { self.e(&format!("missing {k}")) }
    }
    /// 1つと、その後ろの *2 や (3,8) や ? など
    fn kazari(&mut self) -> R<Tsubu> {
        let mut p = self.atomu()?.0;
        let (mut omo, mut kai) = (ICHI, 1i128);
        let mut waza: Vec<(bool, Box<dyn Fn(Pat) -> Pat>)> = vec![];
        loop {
            let a = self.i;
            self.aki();
            if self.eat("@")
                || (self.mae("_")) && {
                    self.i += 1;
                    true
                }
            {
                omo = omo + self.suu().map_or(Bu(2, 1), Bu::kara) - ICHI;
                continue;
            }
            if self.eat("!") {
                let n = self.suu().map_or(Bu(2, 1), Bu::kara);
                if n.1 != 1 {
                    return self.e("! needs a whole number");
                }
                kai += n.0 - 1;
                let k = Bu(kai, 1);
                waza.retain(|x| !x.0);
                waza.push((
                    true,
                    Box::new(move |p| {
                        let h = p.kazu;
                        p.kurikaesu(k).fast(k).ho(h)
                    }),
                ));
                omo = k;
                continue;
            }
            self.i = a;
            if self.eat("(") {
                let k = self.kazari()?.0;
                self.aki();
                if !self.eat(",") {
                    return self.e("( ) needs (pulses,steps)");
                }
                let n = self.kazari()?.0;
                self.aki();
                let r = if self.eat(",") || !self.mae(")") {
                    self.aki();
                    if self.mae(")") { None } else { Some(self.kazari()?.0) }
                } else {
                    None
                };
                self.tojiru(")")?;
                waza.push((
                    false,
                    Box::new(move |p| {
                        let r = r.clone().unwrap_or(Pat::pure(V::Num(0.0)));
                        let f = |p: &Pat, v: &[V]| {
                            crate::kansuu::euclid(
                                v[0].num().unwrap_or(0.0) as i64,
                                v[1].num().unwrap_or(0.0) as i64,
                                v[2].num().unwrap_or(0.0) as i64,
                                p,
                            )
                        };
                        k.map(|v| V::List(Rc::new(vec![v])))
                            .awase(&n, false, tasu)
                            .awase(&r, false, tasu)
                            .hiraku(move |v| if let V::List(l) = v { f(&p, l) } else { Pat::mu() })
                    }),
                ));
                continue;
            }
            if self.eat("/") {
                let n = self.atomu()?.0;
                waza.push((false, Box::new(move |p| kakeru(p, n.clone(), |p, k| p.slow(k)))));
                continue;
            }
            if self.eat("*") {
                let n = self.atomu()?.0;
                waza.push((false, Box::new(move |p| kakeru(p, n.clone(), |p, k| p.fast(k)))));
                continue;
            }
            if self.eat("?") {
                let x = self.suu().unwrap_or(0.5);
                let t = ZURE * Bu(self.tane, 1);
                self.tane += 1;
                waza.push((false, Box::new(move |p| shingou::herasu(&p, &shingou::rand().early(t), x))));
                continue;
            }
            if self.eat("..") {
                let q = self.atomu()?.0;
                waza.push((
                    false,
                    Box::new(move |p| {
                        let q = q.clone();
                        p.tsumeru(move |a| {
                            let a = a.num().unwrap_or(f64::NAN);
                            q.musubu(Tsunagi::Mix, move |b| {
                                let b = b.num().unwrap_or(f64::NAN);
                                if !(b - a).is_finite() {
                                    shippai("mini notation: .. needs a number on both sides".into());
                                    return Pat::mu();
                                }
                                Pat::retsu(
                                    (0..=(b - a).abs() as i64)
                                        .map(|i| Pat::pure(V::Num(if a < b { a + i as f64 } else { a - i as f64 })))
                                        .collect(),
                                )
                            })
                        })
                    }),
                ));
                continue;
            }
            if self.eat(":") {
                let q = self.atomu()?.0;
                waza.push((false, Box::new(move |p| p.awase(&q, false, tasu2))));
                continue;
            }
            break;
        }
        for (_, w) in waza {
            let h = p.hat;
            p = w(p);
            p.hat |= h
        }
        Ok((p, omo))
    }
    fn narabi(&mut self) -> R<Tsubu> {
        self.aki();
        let h = self.eat("^");
        let mut v = vec![self.kazari()?];
        loop {
            self.aki();
            match self.c.get(self.i) {
                None | Some(',' | '|' | ']' | '>' | '}' | ')') => break,
                Some('.') if !self.c.get(self.i + 1).is_some_and(|c| ji(*c)) => break,
                _ => v.push(self.kazari()?),
            }
        }
        let w = v.iter().fold(ZERO, |a, x| a + x.1);
        let k = hat(&v);
        let mut p = Pat::narabe(v.into_iter().map(|(p, w)| (w, p)).collect());
        p.kazu = Some(w * k.unwrap_or(ICHI));
        p.hat = h || k.is_some();
        Ok((p, w))
    }
    fn sou(&mut self) -> R<Vec<Tsubu>> {
        let mut v = vec![self.narabi()?];
        loop {
            self.aki();
            if self.eat(",") { v.push(self.narabi()?) } else { return Ok(v) }
        }
    }
    /// , で重ねる  | でどれか1つ  . で区切る
    fn kumi(&mut self) -> R<Tsubu> {
        let a = self.narabi()?;
        self.aki();
        let k = match self.c.get(self.i) {
            Some(',') => ",",
            Some('|') => "|",
            Some('.') => ".",
            _ => return Ok(a),
        };
        let mut v = vec![a];
        while {
            self.aki();
            self.eat(k)
        } {
            v.push(self.narabi()?)
        }
        let t = ZURE * Bu(self.tane, 1);
        let h = hat(&v);
        let v: Vec<Pat> = v.into_iter().map(|x| x.0).collect();
        Ok((
            match k {
                "," => kaburu(v, h),
                "|" => {
                    self.tane += 1;
                    let mut p = shingou::erabu(&shingou::rand().early(t).segment(ICHI), v, Tsunagi::Uchi).ho(h);
                    p.hat = h.is_some();
                    p
                }
                _ => {
                    self.tane += 1;
                    let mut p = Pat::retsu(v);
                    p.hat = h.is_some();
                    p
                }
            },
            ICHI,
        ))
    }
}
fn hat(v: &[Tsubu]) -> Option<Bu> {
    lcm(v.iter().filter(|x| x.0.hat).map(|x| x.0.kazu))
}
fn kaburu(v: Vec<Pat>, k: Option<Bu>) -> Pat {
    let mut p = Pat::kasane(v);
    if k.is_some() {
        p.kazu = k;
        p.hat = true
    }
    p
}
fn tasu(a: &V, b: &V) -> Option<V> {
    let V::List(l) = a else { return None };
    let mut l = (**l).clone();
    l.push(b.clone());
    Some(V::List(Rc::new(l)))
}
fn tasu2(a: &V, b: &V) -> Option<V> {
    let mut l = if let V::List(l) = a { (**l).clone() } else { vec![a.clone()] };
    l.push(b.clone());
    Some(V::List(Rc::new(l)))
}
