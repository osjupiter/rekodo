// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/mini/krill.pegjs>
//! Mini-notation "…". The syntax and the reading order follow Strudel's krill.pegjs
use crate::{
    js::{R, V, parse_num},
    pattern::*,
    signal,
};
use std::rc::Rc;
struct Reader {
    c: Vec<char>,
    i: usize,
    seed_of: i128,
}
/// One item: pattern, weight
type Grain = (Pat, Frac);
const OFFSET: Frac = Frac(3, 10000); // ? and | use random numbers shifted by this much time each, in the order they are written
pub fn mini(s: &str) -> R<Pat> {
    let mut y = Reader { c: s.chars().collect(), i: 0, seed_of: 0 };
    y.skip_ws();
    if y.i >= y.c.len() {
        return Ok(Pat::silence());
    }
    let p = y.tuple_fn()?.0;
    y.skip_ws();
    if y.i < y.c.len() {
        return Err(format!("mini notation: cannot read from {}", y.c[y.i..].iter().take(8).collect::<String>()));
    }
    Ok(p)
}
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || "~-#.^_'".contains(c)
}
fn to_num(v: &V) -> Option<Frac> {
    v.num().filter(|x| x.is_finite()).map(Frac::from_val)
}
fn apply_fx(p: Pat, n: Pat, f: fn(&Pat, Frac) -> Pat) -> Pat {
    let k = p.to_num;
    if let Some(x) = n.pure_val.as_deref().and_then(to_num) {
        return f(&p, x);
    }
    n.unwrap_pat(move |v| match to_num(v) {
        Some(x) => f(&p, x),
        None => {
            fail(format!("mini notation: {} is not a number", v.text()));
            Pat::silence()
        }
    })
    .with_steps(k)
}
impl Reader {
    fn before(&self, k: &str) -> bool {
        k.chars().enumerate().all(|(j, x)| self.c.get(self.i + j) == Some(&x))
    }
    fn eat(&mut self, k: &str) -> bool {
        let b = self.before(k);
        if b {
            self.i += k.len()
        }
        b
    }
    fn skip_ws(&mut self) {
        while self.c.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1
        }
    }
    fn e<X>(&self, s: &str) -> R<X> {
        Err(format!("mini notation: {s}"))
    }
    fn number_of(&mut self) -> Option<f64> {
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
    /// One word. A lone . or _ is a symbol, not a word
    fn read_word(&mut self) -> Option<String> {
        let mut j = self.i;
        while self.c.get(j).is_some_and(|c| is_word(*c)) {
            j += 1
        }
        let w: String = self.c[self.i..j].iter().collect();
        if w.is_empty() || w == "." || w == "_" {
            return None;
        }
        self.i = j;
        Some(w)
    }
    fn atom(&mut self) -> R<Grain> {
        self.skip_ws();
        if let Some(w) = self.read_word() {
            self.skip_ws();
            return Ok((
                if w == "~" || w == "-" {
                    Pat::silence()
                } else {
                    Pat::pure(parse_num(&w).map_or_else(|| V::Str(w.as_str().into()), V::Num))
                },
                ONE,
            ));
        }
        let r = if self.eat("[") {
            let p = self.tuple_fn()?;
            self.leave("]")?;
            p
        } else if self.eat("<") {
            let v = self.slow_seq()?;
            self.leave(">")?;
            let k = hat(&v);
            (overlay(v.into_iter().map(|(p, w)| p.slow(w)).collect(), k), ONE)
        } else if self.eat("{") {
            let v = self.slow_seq()?;
            self.leave("}")?;
            let k = hat(&v);
            let h = if self.eat("%") {
                self.atom()?.0
            } else {
                Pat::pure(V::Num(1.0)).map({
                    let w = v[0].1.f();
                    move |_| V::Num(w)
                })
            };
            let mut q = overlay(
                v.into_iter()
                    .map(|(p, w)| apply_fx(p, h.map(move |x| V::Num(x.num().unwrap_or(f64::NAN) / w.f())), |p, k| p.fast(k)))
                    .collect(),
                k,
            );
            if k.is_none() {
                q.to_num = None
            }
            (q, ONE)
        } else {
            return self.e(&match self.c.get(self.i) {
                Some(c) => format!("unexpected {c}"),
                None => "ends too early".into(),
            });
        };
        self.skip_ws();
        Ok(r)
    }
    fn leave(&mut self, k: &str) -> R<()> {
        self.skip_ws();
        if self.eat(k) { Ok(()) } else { self.e(&format!("missing {k}")) }
    }
    /// One item and what follows it: *2, (3,8), ? and so on
    fn suffixes(&mut self) -> R<Grain> {
        let mut p = self.atom()?.0;
        let (mut weight, mut cycle_pos) = (ONE, 1i128);
        let mut apply_method: Vec<(bool, Box<dyn Fn(Pat) -> Pat>)> = vec![];
        loop {
            let a = self.i;
            self.skip_ws();
            if self.eat("@")
                || (self.before("_")) && {
                    self.i += 1;
                    true
                }
            {
                weight = weight + self.number_of().map_or(Frac(2, 1), Frac::from_val) - ONE;
                continue;
            }
            if self.eat("!") {
                let n = self.number_of().map_or(Frac(2, 1), Frac::from_val);
                if n.1 != 1 {
                    return self.e("! needs a whole number");
                }
                cycle_pos += n.0 - 1;
                let k = Frac(cycle_pos, 1);
                apply_method.retain(|x| !x.0);
                apply_method.push((
                    true,
                    Box::new(move |p| {
                        let h = p.to_num;
                        p.loop_stmt(k).fast(k).with_steps(h)
                    }),
                ));
                weight = k;
                continue;
            }
            self.i = a;
            if self.eat("(") {
                let k = self.suffixes()?.0;
                self.skip_ws();
                if !self.eat(",") {
                    return self.e("( ) needs (pulses,steps)");
                }
                let n = self.suffixes()?.0;
                self.skip_ws();
                let r = if self.eat(",") || !self.before(")") {
                    self.skip_ws();
                    if self.before(")") { None } else { Some(self.suffixes()?.0) }
                } else {
                    None
                };
                self.leave(")")?;
                apply_method.push((
                    false,
                    Box::new(move |p| {
                        let r = r.clone().unwrap_or(Pat::pure(V::Num(0.0)));
                        let f = |p: &Pat, v: &[V]| {
                            crate::functions::euclid(
                                v[0].num().unwrap_or(0.0) as i64,
                                v[1].num().unwrap_or(0.0) as i64,
                                v[2].num().unwrap_or(0.0) as i64,
                                p,
                            )
                        };
                        k.map(|v| V::List(Rc::new(vec![v])))
                            .join_with(&n, false, append_to)
                            .join_with(&r, false, append_to)
                            .unwrap_pat(move |v| if let V::List(l) = v { f(&p, l) } else { Pat::silence() })
                    }),
                ));
                continue;
            }
            if self.eat("/") {
                let n = self.atom()?.0;
                apply_method.push((false, Box::new(move |p| apply_fx(p, n.clone(), |p, k| p.slow(k)))));
                continue;
            }
            if self.eat("*") {
                let n = self.atom()?.0;
                apply_method.push((false, Box::new(move |p| apply_fx(p, n.clone(), |p, k| p.fast(k)))));
                continue;
            }
            if self.eat("?") {
                let x = self.number_of().unwrap_or(0.5);
                let t = OFFSET * Frac(self.seed_of, 1);
                self.seed_of += 1;
                apply_method.push((false, Box::new(move |p| signal::thin_out(&p, &signal::rand().early(t), x))));
                continue;
            }
            if self.eat("..") {
                let q = self.atom()?.0;
                apply_method.push((
                    false,
                    Box::new(move |p| {
                        let q = q.clone();
                        p.squeeze_join(move |a| {
                            let a = a.num().unwrap_or(f64::NAN);
                            q.bind_join(Join::Mix, move |b| {
                                let b = b.num().unwrap_or(f64::NAN);
                                if !(b - a).is_finite() {
                                    fail("mini notation: .. needs a number on both sides".into());
                                    return Pat::silence();
                                }
                                Pat::sequence(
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
                let q = self.atom()?.0;
                apply_method.push((false, Box::new(move |p| p.join_with(&q, false, append2))));
                continue;
            }
            break;
        }
        for (_, w) in apply_method {
            let h = p.hat;
            p = w(p);
            p.hat |= h
        }
        Ok((p, weight))
    }
    fn args_list(&mut self) -> R<Grain> {
        self.skip_ws();
        let h = self.eat("^");
        let mut v = vec![self.suffixes()?];
        loop {
            self.skip_ws();
            match self.c.get(self.i) {
                None | Some(',' | '|' | ']' | '>' | '}' | ')') => break,
                Some('.') if !self.c.get(self.i + 1).is_some_and(|c| is_word(*c)) => break,
                _ => v.push(self.suffixes()?),
            }
        }
        let w = v.iter().fold(ZERO, |a, x| a + x.1);
        let k = hat(&v);
        let mut p = Pat::arranged(v.into_iter().map(|(p, w)| (w, p)).collect());
        p.to_num = Some(w * k.unwrap_or(ONE));
        p.hat = h || k.is_some();
        Ok((p, w))
    }
    fn slow_seq(&mut self) -> R<Vec<Grain>> {
        let mut v = vec![self.args_list()?];
        loop {
            self.skip_ws();
            if self.eat(",") { v.push(self.args_list()?) } else { return Ok(v) }
        }
    }
    /// , stacks   | picks one   . groups
    fn tuple_fn(&mut self) -> R<Grain> {
        let a = self.args_list()?;
        self.skip_ws();
        let k = match self.c.get(self.i) {
            Some(',') => ",",
            Some('|') => "|",
            Some('.') => ".",
            _ => return Ok(a),
        };
        let mut v = vec![a];
        while {
            self.skip_ws();
            self.eat(k)
        } {
            v.push(self.args_list()?)
        }
        let t = OFFSET * Frac(self.seed_of, 1);
        let h = hat(&v);
        let v: Vec<Pat> = v.into_iter().map(|x| x.0).collect();
        Ok((
            match k {
                "," => overlay(v, h),
                "|" => {
                    self.seed_of += 1;
                    let mut p = signal::choose(&signal::rand().early(t).segment(ONE), v, Join::Inside).with_steps(h);
                    p.hat = h.is_some();
                    p
                }
                _ => {
                    self.seed_of += 1;
                    let mut p = Pat::sequence(v);
                    p.hat = h.is_some();
                    p
                }
            },
            ONE,
        ))
    }
}
fn hat(v: &[Grain]) -> Option<Frac> {
    lcm(v.iter().filter(|x| x.0.hat).map(|x| x.0.to_num))
}
fn overlay(v: Vec<Pat>, k: Option<Frac>) -> Pat {
    let mut p = Pat::stack_all(v);
    if k.is_some() {
        p.to_num = k;
        p.hat = true
    }
    p
}
fn append_to(a: &V, b: &V) -> Option<V> {
    let V::List(l) = a else { return None };
    let mut l = (**l).clone();
    l.push(b.clone());
    Some(V::List(Rc::new(l)))
}
fn append2(a: &V, b: &V) -> Option<V> {
    let mut l = if let V::List(l) = a { (**l).clone() } else { vec![a.clone()] };
    l.push(b.clone());
    Some(V::List(Rc::new(l)))
}
