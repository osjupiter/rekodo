// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/pattern.mjs>
// Copyright (C) 2023 Rohan Drape and strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/euclid.mjs>
//! Patterns in time. The idea is Strudel's: a function that answers "what plays in this range?" with notes
use crate::js::{Obj, V};
use std::{cell::RefCell, ops::*, rc::Rc};

/// A fraction. All times are fractions, so errors never add up
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Frac(pub i128, pub i128);
fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}
impl Frac {
    pub fn new(a: i128, b: i128) -> Self {
        let g = gcd(a, b).max(1) * b.signum();
        Frac(a / g, b / g)
    }
    pub fn floor_time(self) -> Self {
        Frac(self.0.div_euclid(self.1), 1)
    }
    pub fn f(self) -> f64 {
        self.0 as f64 / self.1 as f64
    }
    /// Turns a decimal into the simplest fraction. If none fits exactly, takes the closest with a denominator up to ten million, found the way Strudel does
    pub fn from_val(x: f64) -> Self {
        let p = x.abs();
        let s = if x < 0.0 { -1 } else { 1 };
        if !p.is_finite() {
            return Frac(0, 1);
        }
        if p.fract() == 0.0 {
            return Frac(s * p as i128, 1);
        }
        const N: f64 = 1e7;
        let (mut a, mut b, mut c, mut d, mut y) = (0i128, 1i128, 1i128, 0i128, p);
        for _ in 0..40 {
            let k = y.floor();
            (a, b, c, d) = (c, d, k as i128 * c + a, k as i128 * d + b);
            if d as f64 > N {
                break;
            }
            if c as f64 / d as f64 == p {
                return Frac::new(s * c, d);
            }
            y = 1.0 / (y - k)
        }
        let z = if p >= 1.0 { 10f64.powf((1.0 + p.log10()).floor()) } else { 1.0 };
        let q = p / z;
        let (mut a, mut b, mut c, mut d, mut n) = (0.0, 1.0, 1.0, 1.0, (0.0, 1.0));
        while b <= N && d <= N {
            let m: f64 = (a + c) / (b + d);
            if q == m {
                n = if b + d <= N {
                    (a + c, b + d)
                } else if d > b {
                    (c, d)
                } else {
                    (a, b)
                };
                break;
            }
            if q > m {
                a += c;
                b += d
            } else {
                c += a;
                d += b
            }
            n = if b > N { (c, d) } else { (a, b) }
        }
        Frac::new(s * n.0 as i128 * z as i128, n.1 as i128)
    }
    pub fn rest_of(self) -> Self {
        self - self.floor_time()
    } // position within the bar
    pub fn lcm(self, o: Frac) -> Frac {
        if self.0 == 0 || o.0 == 0 {
            return ZERO;
        }
        Frac::new((self.0 * o.0).abs(), gcd(self.0, o.0) * gcd(self.1, o.1))
    }
    fn cycles_in(self, o: Frac, k: i128) -> Frac {
        if self.1 == o.1 {
            return if self.1 == 1 { Frac(self.0 + k * o.0, 1) } else { Frac::new(self.0 + k * o.0, self.1) };
        }
        let f = || Some((self.0.checked_mul(o.1)?.checked_add(o.0.checked_mul(self.1)?.checked_mul(k)?)?, self.1.checked_mul(o.1)?));
        f().map_or_else(|| Frac::from_val(self.f() + k as f64 * o.f()), |(a, b)| Frac::new(a, b))
    }
}
impl Add for Frac {
    type Output = Frac;
    fn add(self, o: Frac) -> Frac {
        self.cycles_in(o, 1)
    }
}
impl Sub for Frac {
    type Output = Frac;
    fn sub(self, o: Frac) -> Frac {
        self.cycles_in(o, -1)
    }
}
impl Mul for Frac {
    type Output = Frac;
    fn mul(self, o: Frac) -> Frac {
        match (self.0.checked_mul(o.0), self.1.checked_mul(o.1)) {
            (Some(a), Some(b)) => Frac::new(a, b),
            _ => Frac::from_val(self.f() * o.f()),
        }
    }
}
impl Div for Frac {
    type Output = Frac;
    fn div(self, o: Frac) -> Frac {
        if o.0 == 0 {
            return ZERO;
        }
        self * Frac(o.1 * o.0.signum(), o.0.abs())
    }
}
impl PartialOrd for Frac {
    fn partial_cmp(&self, o: &Frac) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Frac {
    fn cmp(&self, o: &Frac) -> std::cmp::Ordering {
        match (self.0.checked_mul(o.1), o.0.checked_mul(self.1)) {
            (Some(a), Some(b)) => a.cmp(&b),
            _ => self.f().total_cmp(&o.f()),
        }
    }
}
pub const ONE: Frac = Frac(1, 1);
pub const ZERO: Frac = Frac(0, 1);

pub type Span = (Frac, Frac);
/// What travels with a note (the scale name set by scale, and tags)
pub type Tags = Option<Rc<Obj>>;
fn attach(a: &Tags, b: &Tags) -> Tags {
    match (a, b) {
        (None, x) | (x, None) => x.clone(),
        (Some(x), Some(y)) => {
            if Rc::ptr_eq(x, y) {
                b.clone()
            } else {
                let mut o = (**x).clone();
                for (k, v) in y.iter() {
                    o.insert(k.clone(), v.clone());
                }
                Some(Rc::new(o))
            }
        }
    }
}
/// One note. whole = its full length, part = the part that sounds in the range asked for
#[derive(Clone, Debug)]
pub struct Hap {
    pub whole: Option<Span>,
    pub part: Span,
    pub v: V,
    pub tags: Tags,
}
impl Hap {
    fn whole_or_part(&self) -> Span {
        self.whole.unwrap_or(self.part)
    }
    pub fn start_index(&self) -> bool {
        self.whole.is_some_and(|w| w.0 == self.part.0)
    }
    fn run_loop(self, h: impl Fn(Frac) -> Frac) -> Hap {
        Hap { whole: self.whole.map(|w| (h(w.0), h(w.1))), part: (h(self.part.0), h(self.part.1)), ..self }
    }
}
pub fn overlap(a: Span, b: Span) -> Option<Span> {
    let (s, e) = (a.0.max(b.0), a.1.min(b.1));
    if s > e || (s == e && ((s == a.1 && a.0 < a.1) || (s == b.1 && b.0 < b.1))) { None } else { Some((s, e)) }
}
/// Asks bar by bar
fn for_cycles(s: Span, mut f: impl FnMut(Span)) {
    if s.0 == s.1 {
        return f(s);
    }
    let mut a = s.0;
    while a < s.1 {
        let b = (a.floor_time() + ONE).min(s.1);
        f((a, b));
        a = b
    }
}
/// The number of steps (used by stepcat and others), the value if the content is a single plain value, and whether ^ was used in mini-notation
#[derive(Clone)]
pub struct Pat {
    q: Rc<dyn Fn(Span) -> Vec<Hap>>,
    pub to_num: Option<Frac>,
    pub pure_val: Option<Rc<V>>,
    pub hat: bool,
}
impl std::fmt::Debug for Pat {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("pattern")
    }
}
thread_local! { static FAILURE: RefCell<Option<String>> = const { RefCell::new(None) } }
/// Keeps errors that happen while a pattern is queried. The first one is reported at the end
pub fn fail(e: String) {
    FAILURE.with_borrow_mut(|s| {
        s.get_or_insert(e);
    })
}
pub fn take_failure() -> Option<String> {
    FAILURE.take()
}
pub fn lcm(v: impl IntoIterator<Item = Option<Frac>>) -> Option<Frac> {
    v.into_iter().flatten().reduce(|a, b| b.lcm(a))
}
/// How to join a pattern of patterns: overlap, inner length, outer length
#[derive(Clone, Copy, PartialEq)]
pub enum Join {
    Mix,
    Inside,
    Outer,
}
impl Pat {
    pub fn new(f: impl Fn(Span) -> Vec<Hap> + 'static) -> Self {
        Pat { q: Rc::new(f), to_num: None, pure_val: None, hat: false }
    }
    pub fn with_steps(mut self, k: Option<Frac>) -> Self {
        self.to_num = k;
        self
    }
    pub fn query(&self, a: Frac, b: Frac) -> Vec<Hap> {
        (self.q)((a, b))
    }
    pub fn silence() -> Self {
        Pat::during(ONE)
    }
    pub fn during(k: Frac) -> Self {
        Pat::new(|_| vec![]).with_steps(Some(k))
    }
    pub fn pure(v: V) -> Self {
        let mut p = {
            let v = v.clone();
            Pat::new(move |s| {
                let mut o = vec![];
                for_cycles(s, |p| {
                    let c = p.0.floor_time();
                    o.push(Hap { whole: Some((c, c + ONE)), part: p, v: v.clone(), tags: None })
                });
                o
            })
        };
        p.to_num = Some(ONE);
        p.pure_val = Some(Rc::new(v));
        p
    }
    /// A continuous wave. The value comes from the start of the range asked for
    pub fn new_buffer(f: impl Fn(Frac) -> V + 'static) -> Self {
        Pat::new(move |s| vec![Hap { whole: None, part: s, v: f(s.0), tags: None }])
    }
    pub fn stack_all(v: Vec<Pat>) -> Self {
        let k = lcm(v.iter().map(|p| p.to_num));
        Pat::new(move |s| v.iter().flat_map(|p| (p.q)(s)).collect()).with_steps(k)
    }
    pub fn split_cycles(self) -> Self {
        let k = self.to_num;
        Pat::new(move |s| {
            let mut o = vec![];
            for_cycles(s, |q| o.extend((self.q)(q)));
            o
        })
        .with_steps(k)
    }
    pub fn map_time(&self, q: impl Fn(Frac) -> Frac + 'static, h: impl Fn(Frac) -> Frac + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| (p.q)((q(s.0), q(s.1))).into_iter().map(|x| x.run_loop(&h)).collect()).with_steps(self.to_num)
    }
    pub fn fast(&self, k: Frac) -> Self {
        if k == ZERO {
            return Pat::silence();
        }
        self.map_time(move |t| t * k, move |t| t / k)
    }
    pub fn slow(&self, k: Frac) -> Self {
        if k == ZERO {
            return Pat::silence();
        }
        self.fast(ONE / k)
    }
    pub fn early(&self, k: Frac) -> Self {
        if k == ZERO {
            return self.clone().blank();
        }
        self.map_time(move |t| t + k, move |t| t - k)
    }
    pub fn late(&self, k: Frac) -> Self {
        self.early(ZERO - k)
    }
    fn blank(mut self) -> Self {
        self.pure_val = None;
        self.hat = false;
        self
    }
    /// Fits weighted patterns into one bar
    pub fn arranged(v: Vec<(Frac, Pat)>) -> Self {
        let sum = v.iter().fold(ZERO, |a, x| a + x.0);
        if v.is_empty() {
            return Pat::during(ZERO);
        }
        if v.len() == 1 {
            return v[0].1.clone().blank().with_steps(Some(sum));
        }
        let mut at = ZERO;
        let v: Vec<(Frac, Frac, Pat)> = v
            .into_iter()
            .filter(|x| x.0 != ZERO)
            .map(|(w, p)| {
                let a = at;
                at = at + w / sum;
                (a, at, p)
            })
            .collect();
        Pat::new(move |s| {
            let mut o = vec![];
            for_cycles(s, |q| {
                let c = q.0.floor_time();
                let (x, y) = (q.0 - c, q.1 - c);
                for (a, b, p) in &v {
                    let k = ONE / (*b - *a);
                    let (i, j) = (x.max(*a), y.min(*b));
                    if i > j || (i == j && !(x == y && i < *b)) {
                        continue;
                    }
                    let h = |t: Frac| c + *a + (t - c) / k;
                    for z in (p.q)((c + (i - *a) * k, c + (j - *a) * k)) {
                        o.push(z.run_loop(h))
                    }
                }
            });
            o
        })
        .with_steps(Some(sum))
    }
    pub fn sequence(v: Vec<Pat>) -> Self {
        if v.is_empty() {
            return Pat::silence();
        }
        if v.len() == 1 {
            return v[0].clone();
        }
        Pat::arranged(v.into_iter().map(|p| (ONE, p)).collect())
    }
    /// One pattern per bar, in turn
    pub fn slowcat(v: Vec<Pat>) -> Self {
        if v.len() == 1 {
            return v[0].clone();
        }
        let n = v.len() as i128;
        if n == 0 {
            return Pat::silence();
        }
        let k = lcm(v.iter().map(|p| p.to_num));
        Pat::new(move |s| {
            let mut o = vec![];
            for_cycles(s, |q| {
                let c = q.0.floor_time();
                let off = c - Frac(c.0.div_euclid(n), 1);
                for z in (v[c.0.rem_euclid(n) as usize].q)((q.0 - off, q.1 - off)) {
                    o.push(z.run_loop(|t| t + off))
                }
            });
            o
        })
        .with_steps(k)
    }
    /// One pattern per bar, without shifting the time inside (for every and the like)
    pub fn slowcat_prime(v: Vec<Pat>) -> Self {
        let n = v.len() as i128;
        if n == 0 {
            return Pat::silence();
        }
        Pat::new(move |s| (v[s.0.floor_time().0.rem_euclid(n) as usize].q)(s)).split_cycles()
    }
    pub fn map(&self, f: impl Fn(V) -> V + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| (p.q)(s).into_iter().map(|h| Hap { v: f(h.v), ..h }).collect()).with_steps(self.to_num)
    }
    pub fn haps(&self, f: impl Fn(Vec<Hap>) -> Vec<Hap> + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| f((p.q)(s))).with_steps(self.to_num)
    }
    pub fn keep(&self, f: impl Fn(&Hap) -> bool + 'static) -> Self {
        self.haps(move |mut h| {
            h.retain(&f);
            h
        })
    }
    /// Makes a pattern for each value and joins them
    pub fn bind_join(&self, t: Join, f: impl Fn(&V) -> Pat + 'static) -> Self {
        let p = self.clone();
        let r = Pat::new(move |s| {
            let mut o = vec![];
            for a in (p.q)(s) {
                for b in (f(&a.v).q)(a.part) {
                    let whole = match t {
                        Join::Inside => b.whole,
                        Join::Outer => a.whole,
                        Join::Mix => match (a.whole, b.whole) {
                            (Some(x), Some(y)) => match overlap(x, y) {
                                None => continue,
                                w => w,
                            },
                            _ => None,
                        },
                    };
                    o.push(Hap { whole, tags: attach(&a.tags, &b.tags), ..b })
                }
            }
            o
        });
        if t == Join::Outer { r.with_steps(self.to_num) } else { r }
    }
    pub fn unwrap_pat(&self, f: impl Fn(&V) -> Pat + 'static) -> Self {
        self.bind_join(Join::Inside, f)
    }
    /// Restarts the inner pattern at every outer note (from bar 1 if the flag is true)
    pub fn write_back(&self, program: bool, f: impl Fn(&V) -> Pat + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| {
            let mut o = vec![];
            for a in (p.q)(s) {
                let Some(w) = a.whole else { continue };
                for b in (f(&a.v).late(if program { w.0 } else { w.0.rest_of() }).q)(s) {
                    let Some(part) = overlap(b.part, a.part) else { continue };
                    o.push(Hap { whole: b.whole.and_then(|x| overlap(x, w)), part, tags: attach(&a.tags, &b.tags), v: b.v })
                }
            }
            o
        })
    }
    /// Squeezes one bar of the inner pattern into every outer note
    pub fn squeeze_join(&self, f: impl Fn(&V) -> Pat + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| {
            let mut o = vec![];
            for a in (p.q)(s) {
                let Some(w) = a.whole else { continue };
                for b in (f(&a.v).focus_on(w.0, w.1).q)(a.part) {
                    let whole = match b.whole {
                        None => None,
                        Some(x) => match overlap(x, w) {
                            None => continue,
                            z => z,
                        },
                    };
                    let Some(part) = overlap(b.part, a.part) else { continue };
                    o.push(Hap { whole, part, tags: attach(&b.tags, &a.tags), v: b.v })
                }
            }
            o
        })
    }
    pub fn focus_on(&self, b: Frac, e: Frac) -> Self {
        self.early(b.floor_time()).fast(ONE / (e - b)).late(b)
    }
    /// Combines with the value on the right, keeping the timing of the left. Where f returns None, the note is dropped
    pub fn join_with(&self, r: &Pat, right: bool, f: impl Fn(&V, &V) -> Option<V> + 'static) -> Self {
        let (a, b) = (self.clone(), r.clone());
        Pat::new(move |s| {
            let mut o = vec![];
            let (sort_of, part_side) = if right { (&b, &a) } else { (&a, &b) };
            for x in (sort_of.q)(s) {
                let w = x.whole_or_part();
                for y in (part_side.q)(w) {
                    if let Some(part) = overlap(x.part, y.part)
                        && let Some(v) = if right { f(&y.v, &x.v) } else { f(&x.v, &y.v) }
                    {
                        let (l, r) = if right { (&y, &x) } else { (&x, &y) };
                        o.push(Hap { whole: x.whole, part, v, tags: attach(&r.tags, &l.tags) })
                    }
                }
            }
            o
        })
        .with_steps(if right { r.to_num } else { self.to_num })
    }
    /// Combines where the timings of both overlap
    pub fn join_mix(&self, r: &Pat, f: impl Fn(&V, &V) -> Option<V> + 'static) -> Self {
        let (a, b) = (self.clone(), r.clone());
        Pat::new(move |s| {
            let (x, y) = ((a.q)(s), (b.q)(s));
            let mut o = vec![];
            for x in &x {
                for y in &y {
                    let Some(part) = overlap(x.part, y.part) else { continue };
                    let whole = match (x.whole, y.whole) {
                        (Some(p), Some(q)) => match overlap(p, q) {
                            None => continue,
                            w => w,
                        },
                        _ => None,
                    };
                    if let Some(v) = f(&x.v, &y.v) {
                        o.push(Hap { whole, part, v, tags: attach(&y.tags, &x.tags) })
                    }
                }
            }
            o
        })
        .with_steps(lcm([r.to_num, self.to_num]))
    }
    /// Compresses one bar and leaves the rest empty
    pub fn fast_gap(&self, k: Frac) -> Self {
        let p = self.clone();
        Pat::new(move |s| {
            let c = s.0.floor_time();
            let (b, e) = (((s.0 - c) * k).min(ONE), ((s.1 - c) * k).min(ONE));
            if b >= ONE {
                return vec![];
            }
            (p.q)((c + b, c + e))
                .into_iter()
                .map(|h| {
                    let c = h.part.0.floor_time();
                    let g = |t: Frac| c + ((t - c) / k).min(ONE);
                    let part = (g(h.part.0), g(h.part.1));
                    Hap { whole: h.whole.map(|w| (part.0 - (h.part.0 - w.0) / k, part.1 + (w.1 - h.part.1) / k)), part, ..h }
                })
                .collect()
        })
        .split_cycles()
    }
    pub fn compress(&self, b: Frac, e: Frac) -> Self {
        if b > e || b > ONE || e > ONE || b < ZERO || e < ZERO || b == e {
            return Pat::silence();
        }
        self.fast_gap(ONE / (e - b)).late(b)
    }
    pub fn zoom(&self, s: Frac, e: Frac) -> Self {
        if s >= e {
            return Pat::during(ZERO);
        }
        let d = e - s;
        let p = self.clone();
        let g = move |c: Frac, t: Frac| c + (t - c - s) / d;
        Pat::new(move |q| {
            let c = q.0.floor_time();
            let f = |t: Frac| c + (t - c) * d + s;
            (p.q)((f(q.0), f(q.1)))
                .into_iter()
                .map(|h| {
                    let w = h.whole.map(|w| {
                        let c = w.0.floor_time();
                        (g(c, w.0), g(c, w.1))
                    });
                    let c = h.part.0.floor_time();
                    Hap { whole: w, part: (g(c, h.part.0), g(c, h.part.1)), ..h }
                })
                .collect()
        })
        .split_cycles()
        .with_steps(self.to_num.map(|k| k * d))
    }
    pub fn rev(&self) -> Self {
        let p = self.clone();
        Pat::new(move |s| {
            let c = s.0.floor_time();
            let r = |a: Span| (c + c + ONE - a.1, c + c + ONE - a.0);
            (p.q)(r(s)).into_iter().map(|h| Hap { whole: h.whole.map(r), part: r(h.part), ..h }).collect()
        })
        .split_cycles()
        .with_steps(self.to_num)
    }
    pub fn loop_stmt(&self, n: Frac) -> Self {
        if n == ZERO {
            return Pat::silence();
        }
        let p = self.clone();
        Pat::new(move |s| {
            let c = s.0.floor_time();
            let d = c - (c / n).floor_time();
            (p.q)((s.0 - d, s.1 - d)).into_iter().map(|h| h.run_loop(|t| t + d)).collect()
        })
        .split_cycles()
        .with_steps(self.to_num)
    }
    pub fn iter(&self, n: Frac, resume: bool) -> Self {
        let m = n.floor_time().0.max(1);
        Pat::slowcat(
            (0..m)
                .map(|i| {
                    let k = Frac(i, 1) / n;
                    if resume { self.late(k) } else { self.early(k) }
                })
                .collect(),
        )
        .with_steps(self.to_num)
    }
    pub fn struct_(&self, r: &Pat) -> Self {
        self.join_with(r, true, |a, b| if b.truthy() { Some(a.clone()) } else { None })
    }
    pub fn segment(&self, k: Frac) -> Self {
        self.struct_(&Pat::pure(V::Bool(true)).fast(k)).with_steps(Some(k))
    }
    pub fn compose(&self, f: impl Fn(Span) -> Span + 'static, g: impl Fn(Span) -> Span + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| (p.q)(f(s)).into_iter().map(|h| Hap { whole: h.whole.map(&g), part: g(h.part), ..h }).collect())
    }
    /// Puts patterns side by side with matching steps. Those without a weight get the average of the others
    pub fn poly_steps(mut v: Vec<(Option<Frac>, Pat)>) -> Self {
        if v.is_empty() {
            return Pat::during(ZERO);
        }
        let t: Vec<Frac> = v.iter().filter_map(|x| x.0).collect();
        if t.is_empty() {
            return Pat::sequence(v.into_iter().map(|x| x.1).collect());
        }
        let n = Frac(t.len() as i128, 1);
        let h = t.into_iter().fold(ZERO, |a, b| a + b) / n;
        for x in &mut v {
            x.0.get_or_insert(h);
        }
        Pat::arranged(v.into_iter().map(|(a, b)| (a.unwrap(), b)).collect())
    }
    pub fn step_join(&self, f: impl Fn(&V) -> Pat + 'static) -> Self {
        let p = self.clone();
        let f = Rc::new(f);
        let combine_at = move |c: Frac| {
            let h: Vec<Hap> = p.early(c).query(ZERO, ONE);
            let mut t: Vec<Frac> = [ZERO, ONE].into_iter().chain(h.iter().flat_map(|h| [h.part.0, h.part.1])).collect();
            t.sort();
            t.dedup();
            let v: Vec<(Span, V)> = h.iter().map(|h| (h.part, h.v.clone())).collect();
            Pat::poly_steps(
                t.windows(2)
                    .map(|w| {
                        let q = Pat::stack_all(v.iter().filter(|x| overlap((w[0], w[1]), x.0).is_some()).map(|x| f(&x.1)).collect());
                        (q.to_num, q)
                    })
                    .collect(),
            )
        };
        let k = combine_at(ZERO).to_num;
        Pat::new(move |s| (combine_at(s.0.floor_time()).q)(s)).with_steps(k)
    }
    pub fn pace(&self, k: Frac) -> Self {
        match self.to_num {
            None => self.clone(),
            Some(ZERO) => Pat::during(ZERO),
            Some(s) => self.fast(k / s).with_steps(Some(k)),
        }
    }
    pub fn polymeter(v: Vec<Pat>) -> Self {
        let v: Vec<Pat> = v.into_iter().filter(|p| p.to_num.is_some()).collect();
        let Some(k) = lcm(v.iter().map(|p| p.to_num)) else { return Pat::silence() };
        if k == ZERO {
            return Pat::during(ZERO);
        }
        Pat::stack_all(v.iter().map(|p| p.pace(k)).collect()).with_steps(Some(k))
    }
}
/// Rhythms like (5,16): 5 hits spread over 16 steps as evenly as possible. A negative number inverts them
pub fn bjorklund(k: i64, n: i64) -> Vec<bool> {
    let (mut on, mut of) = (k.abs(), n - k.abs());
    let (mut a, mut b) = (vec![vec![true]; on.max(0) as usize], vec![vec![false]; of.max(0) as usize]);
    while on.min(of) > 1 {
        let z = if on > of {
            let z = a.split_off(of as usize);
            (on, of) = (of, on - of);
            z
        } else {
            let z = b.split_off(on as usize);
            of -= on;
            z
        };
        for (p, q) in a.iter_mut().zip(b) {
            p.extend(q)
        }
        b = z
    }
    a.into_iter().chain(b).flatten().map(|x| x != (k < 0)).collect()
}
/// c4 to 60. # and s raise, b and f lower. The octave defaults to 3
pub fn pitch_num(s: &str) -> Option<f64> {
    crate::js::parse_num(s).or_else(|| note_num(s))
}
pub fn note_num(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.first().is_none_or(|c| !(b'a'..=b'g').contains(&c.to_ascii_lowercase())) {
        return None;
    }
    let base = [9, 11, 0, 2, 4, 5, 7][(b[0].to_ascii_lowercase() - b'a') as usize];
    let (mut i, mut a) = (1, 0);
    while i < b.len() && b"b#sf".contains(&b[i]) {
        a += if b"#s".contains(&b[i]) { 1 } else { -1 };
        i += 1
    }
    let o: i32 = if i == b.len() || &s[i..] == "-" { 3 } else { s[i..].parse().ok().filter(|_| !s[i..].starts_with('+'))? };
    Some((12 * (o + 1) + base + a) as f64)
}
