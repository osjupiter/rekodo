// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/pattern.mjs>
// Copyright (C) 2023 Rohan Drape and strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/core/euclid.mjs>
//! 時間の並び(パターン)。考え方はStrudelと同じ: 「この範囲で何が鳴る?」と聞くと音を返す関数
use crate::js::{Obj, V};
use std::{cell::RefCell, ops::*, rc::Rc};

/// 分数。時間はぜんぶこれで持つので、ずれがたまらない
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bu(pub i128, pub i128);
fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}
impl Bu {
    pub fn new(a: i128, b: i128) -> Self {
        let g = gcd(a, b).max(1) * b.signum();
        Bu(a / g, b / g)
    }
    pub fn yuka(self) -> Self {
        Bu(self.0.div_euclid(self.1), 1)
    }
    pub fn f(self) -> f64 {
        self.0 as f64 / self.1 as f64
    }
    /// 小数を、いちばん簡単な分数に直す。ぴったりのがなければ、Strudelと同じ探し方で分母1千万までの近いもの
    pub fn kara(x: f64) -> Self {
        let p = x.abs();
        let s = if x < 0.0 { -1 } else { 1 };
        if !p.is_finite() {
            return Bu(0, 1);
        }
        if p.fract() == 0.0 {
            return Bu(s * p as i128, 1);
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
                return Bu::new(s * c, d);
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
        Bu::new(s * n.0 as i128 * z as i128, n.1 as i128)
    }
    pub fn nokori(self) -> Self {
        self - self.yuka()
    } // 小節の頭からの位置
    pub fn lcm(self, o: Bu) -> Bu {
        if self.0 == 0 || o.0 == 0 {
            return ZERO;
        }
        Bu::new((self.0 * o.0).abs(), gcd(self.0, o.0) * gcd(self.1, o.1))
    }
    fn wa(self, o: Bu, k: i128) -> Bu {
        if self.1 == o.1 {
            return if self.1 == 1 { Bu(self.0 + k * o.0, 1) } else { Bu::new(self.0 + k * o.0, self.1) };
        }
        let f = || Some((self.0.checked_mul(o.1)?.checked_add(o.0.checked_mul(self.1)?.checked_mul(k)?)?, self.1.checked_mul(o.1)?));
        f().map_or_else(|| Bu::kara(self.f() + k as f64 * o.f()), |(a, b)| Bu::new(a, b))
    }
}
impl Add for Bu {
    type Output = Bu;
    fn add(self, o: Bu) -> Bu {
        self.wa(o, 1)
    }
}
impl Sub for Bu {
    type Output = Bu;
    fn sub(self, o: Bu) -> Bu {
        self.wa(o, -1)
    }
}
impl Mul for Bu {
    type Output = Bu;
    fn mul(self, o: Bu) -> Bu {
        match (self.0.checked_mul(o.0), self.1.checked_mul(o.1)) {
            (Some(a), Some(b)) => Bu::new(a, b),
            _ => Bu::kara(self.f() * o.f()),
        }
    }
}
impl Div for Bu {
    type Output = Bu;
    fn div(self, o: Bu) -> Bu {
        if o.0 == 0 {
            return ZERO;
        }
        self * Bu(o.1 * o.0.signum(), o.0.abs())
    }
}
impl PartialOrd for Bu {
    fn partial_cmp(&self, o: &Bu) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Bu {
    fn cmp(&self, o: &Bu) -> std::cmp::Ordering {
        match (self.0.checked_mul(o.1), o.0.checked_mul(self.1)) {
            (Some(a), Some(b)) => a.cmp(&b),
            _ => self.f().total_cmp(&o.f()),
        }
    }
}
pub const ICHI: Bu = Bu(1, 1);
pub const ZERO: Bu = Bu(0, 1);

pub type Haba = (Bu, Bu);
/// 音についてくる札 (scale でつけた音階の名前と、tag)
pub type Fuda = Option<Rc<Obj>>;
fn soeru(a: &Fuda, b: &Fuda) -> Fuda {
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
/// 音1つ。whole=本来の長さ、part=聞かれた範囲で鳴っている部分
#[derive(Clone, Debug)]
pub struct Hap {
    pub whole: Option<Haba>,
    pub part: Haba,
    pub v: V,
    pub fuda: Fuda,
}
impl Hap {
    fn hon(&self) -> Haba {
        self.whole.unwrap_or(self.part)
    }
    pub fn atama(&self) -> bool {
        self.whole.is_some_and(|w| w.0 == self.part.0)
    }
    fn ugoku(self, h: impl Fn(Bu) -> Bu) -> Hap {
        Hap { whole: self.whole.map(|w| (h(w.0), h(w.1))), part: (h(self.part.0), h(self.part.1)), ..self }
    }
}
pub fn kasanari(a: Haba, b: Haba) -> Option<Haba> {
    let (s, e) = (a.0.max(b.0), a.1.min(b.1));
    if s > e || (s == e && ((s == a.1 && a.0 < a.1) || (s == b.1 && b.0 < b.1))) { None } else { Some((s, e)) }
}
/// 小節の線で切って聞く
fn wakete(s: Haba, mut f: impl FnMut(Haba)) {
    if s.0 == s.1 {
        return f(s);
    }
    let mut a = s.0;
    while a < s.1 {
        let b = (a.yuka() + ICHI).min(s.1);
        f((a, b));
        a = b
    }
}
/// kazu=何歩でできているか(stepcat などが使う), sono=中身がただの値1つのときの値, hat=ミニ記法で ^ がついていた
#[derive(Clone)]
pub struct Pat {
    q: Rc<dyn Fn(Haba) -> Vec<Hap>>,
    pub kazu: Option<Bu>,
    pub sono: Option<Rc<V>>,
    pub hat: bool,
}
impl std::fmt::Debug for Pat {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("pattern")
    }
}
thread_local! { static SHIPPAI: RefCell<Option<String>> = const { RefCell::new(None) } }
/// 並びを聞いている途中で起きた間違いを取っておく。最初の1つを最後に知らせて止まる
pub fn shippai(e: String) {
    SHIPPAI.with_borrow_mut(|s| {
        s.get_or_insert(e);
    })
}
pub fn shippai_toru() -> Option<String> {
    SHIPPAI.take()
}
pub fn lcm(v: impl IntoIterator<Item = Option<Bu>>) -> Option<Bu> {
    v.into_iter().flatten().reduce(|a, b| b.lcm(a))
}
/// 2段になったパターンのつなぎ方: 重なり, 中の長さ, 外の長さ
#[derive(Clone, Copy, PartialEq)]
pub enum Tsunagi {
    Mix,
    Uchi,
    Soto,
}
impl Pat {
    pub fn new(f: impl Fn(Haba) -> Vec<Hap> + 'static) -> Self {
        Pat { q: Rc::new(f), kazu: None, sono: None, hat: false }
    }
    pub fn ho(mut self, k: Option<Bu>) -> Self {
        self.kazu = k;
        self
    }
    pub fn kiku(&self, a: Bu, b: Bu) -> Vec<Hap> {
        (self.q)((a, b))
    }
    pub fn mu() -> Self {
        Pat::aida(ICHI)
    }
    pub fn aida(k: Bu) -> Self {
        Pat::new(|_| vec![]).ho(Some(k))
    }
    pub fn pure(v: V) -> Self {
        let mut p = {
            let v = v.clone();
            Pat::new(move |s| {
                let mut o = vec![];
                wakete(s, |p| {
                    let c = p.0.yuka();
                    o.push(Hap { whole: Some((c, c + ICHI)), part: p, v: v.clone(), fuda: None })
                });
                o
            })
        };
        p.kazu = Some(ICHI);
        p.sono = Some(Rc::new(v));
        p
    }
    /// 切れ目のない波。聞かれた範囲の頭の時刻で値が決まる
    pub fn nami(f: impl Fn(Bu) -> V + 'static) -> Self {
        Pat::new(move |s| vec![Hap { whole: None, part: s, v: f(s.0), fuda: None }])
    }
    pub fn kasane(v: Vec<Pat>) -> Self {
        let k = lcm(v.iter().map(|p| p.kazu));
        Pat::new(move |s| v.iter().flat_map(|p| (p.q)(s)).collect()).ho(k)
    }
    pub fn wakeru(self) -> Self {
        let k = self.kazu;
        Pat::new(move |s| {
            let mut o = vec![];
            wakete(s, |q| o.extend((self.q)(q)));
            o
        })
        .ho(k)
    }
    pub fn jikan(&self, q: impl Fn(Bu) -> Bu + 'static, h: impl Fn(Bu) -> Bu + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| (p.q)((q(s.0), q(s.1))).into_iter().map(|x| x.ugoku(&h)).collect()).ho(self.kazu)
    }
    pub fn fast(&self, k: Bu) -> Self {
        if k == ZERO {
            return Pat::mu();
        }
        self.jikan(move |t| t * k, move |t| t / k)
    }
    pub fn slow(&self, k: Bu) -> Self {
        if k == ZERO {
            return Pat::mu();
        }
        self.fast(ICHI / k)
    }
    pub fn early(&self, k: Bu) -> Self {
        if k == ZERO {
            return self.clone().sora();
        }
        self.jikan(move |t| t + k, move |t| t - k)
    }
    pub fn late(&self, k: Bu) -> Self {
        self.early(ZERO - k)
    }
    fn sora(mut self) -> Self {
        self.sono = None;
        self.hat = false;
        self
    }
    /// 重みをつけて1小節に並べる
    pub fn narabe(v: Vec<(Bu, Pat)>) -> Self {
        let sum = v.iter().fold(ZERO, |a, x| a + x.0);
        if v.is_empty() {
            return Pat::aida(ZERO);
        }
        if v.len() == 1 {
            return v[0].1.clone().sora().ho(Some(sum));
        }
        let mut at = ZERO;
        let v: Vec<(Bu, Bu, Pat)> = v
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
            wakete(s, |q| {
                let c = q.0.yuka();
                let (x, y) = (q.0 - c, q.1 - c);
                for (a, b, p) in &v {
                    let k = ICHI / (*b - *a);
                    let (i, j) = (x.max(*a), y.min(*b));
                    if i > j || (i == j && !(x == y && i < *b)) {
                        continue;
                    }
                    let h = |t: Bu| c + *a + (t - c) / k;
                    for z in (p.q)((c + (i - *a) * k, c + (j - *a) * k)) {
                        o.push(z.ugoku(h))
                    }
                }
            });
            o
        })
        .ho(Some(sum))
    }
    pub fn retsu(v: Vec<Pat>) -> Self {
        if v.is_empty() {
            return Pat::mu();
        }
        if v.len() == 1 {
            return v[0].clone();
        }
        Pat::narabe(v.into_iter().map(|p| (ICHI, p)).collect())
    }
    /// 1小節に1つずつ順番に
    pub fn junban(v: Vec<Pat>) -> Self {
        if v.len() == 1 {
            return v[0].clone();
        }
        let n = v.len() as i128;
        if n == 0 {
            return Pat::mu();
        }
        let k = lcm(v.iter().map(|p| p.kazu));
        Pat::new(move |s| {
            let mut o = vec![];
            wakete(s, |q| {
                let c = q.0.yuka();
                let off = c - Bu(c.0.div_euclid(n), 1);
                for z in (v[c.0.rem_euclid(n) as usize].q)((q.0 - off, q.1 - off)) {
                    o.push(z.ugoku(|t| t + off))
                }
            });
            o
        })
        .ho(k)
    }
    /// 順番に。ただし中の時間はずらさない (every などの中身)
    pub fn junban_sono(v: Vec<Pat>) -> Self {
        let n = v.len() as i128;
        if n == 0 {
            return Pat::mu();
        }
        Pat::new(move |s| (v[s.0.yuka().0.rem_euclid(n) as usize].q)(s)).wakeru()
    }
    pub fn map(&self, f: impl Fn(V) -> V + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| (p.q)(s).into_iter().map(|h| Hap { v: f(h.v), ..h }).collect()).ho(self.kazu)
    }
    pub fn haps(&self, f: impl Fn(Vec<Hap>) -> Vec<Hap> + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| f((p.q)(s))).ho(self.kazu)
    }
    pub fn nokosu(&self, f: impl Fn(&Hap) -> bool + 'static) -> Self {
        self.haps(move |mut h| {
            h.retain(&f);
            h
        })
    }
    /// 値ごとに別のパターンを作ってつなぐ
    pub fn musubu(&self, t: Tsunagi, f: impl Fn(&V) -> Pat + 'static) -> Self {
        let p = self.clone();
        let r = Pat::new(move |s| {
            let mut o = vec![];
            for a in (p.q)(s) {
                for b in (f(&a.v).q)(a.part) {
                    let whole = match t {
                        Tsunagi::Uchi => b.whole,
                        Tsunagi::Soto => a.whole,
                        Tsunagi::Mix => match (a.whole, b.whole) {
                            (Some(x), Some(y)) => match kasanari(x, y) {
                                None => continue,
                                w => w,
                            },
                            _ => None,
                        },
                    };
                    o.push(Hap { whole, fuda: soeru(&a.fuda, &b.fuda), ..b })
                }
            }
            o
        });
        if t == Tsunagi::Soto { r.ho(self.kazu) } else { r }
    }
    pub fn hiraku(&self, f: impl Fn(&V) -> Pat + 'static) -> Self {
        self.musubu(Tsunagi::Uchi, f)
    }
    /// 外の音ごとに、中を頭から始め直す (zenbu=true なら1小節目から)
    pub fn modosu(&self, zenbu: bool, f: impl Fn(&V) -> Pat + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| {
            let mut o = vec![];
            for a in (p.q)(s) {
                let Some(w) = a.whole else { continue };
                for b in (f(&a.v).late(if zenbu { w.0 } else { w.0.nokori() }).q)(s) {
                    let Some(part) = kasanari(b.part, a.part) else { continue };
                    o.push(Hap { whole: b.whole.and_then(|x| kasanari(x, w)), part, fuda: soeru(&a.fuda, &b.fuda), v: b.v })
                }
            }
            o
        })
    }
    /// 外の音ごとに、中の1小節を押しこむ
    pub fn tsumeru(&self, f: impl Fn(&V) -> Pat + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| {
            let mut o = vec![];
            for a in (p.q)(s) {
                let Some(w) = a.whole else { continue };
                for b in (f(&a.v).shoten(w.0, w.1).q)(a.part) {
                    let whole = match b.whole {
                        None => None,
                        Some(x) => match kasanari(x, w) {
                            None => continue,
                            z => z,
                        },
                    };
                    let Some(part) = kasanari(b.part, a.part) else { continue };
                    o.push(Hap { whole, part, fuda: soeru(&b.fuda, &a.fuda), v: b.v })
                }
            }
            o
        })
    }
    pub fn shoten(&self, b: Bu, e: Bu) -> Self {
        self.early(b.yuka()).fast(ICHI / (e - b)).late(b)
    }
    /// 左(自分)の刻みのまま、右の値を合わせる。f が None を返した所は消える
    pub fn awase(&self, r: &Pat, migi: bool, f: impl Fn(&V, &V) -> Option<V> + 'static) -> Self {
        let (a, b) = (self.clone(), r.clone());
        Pat::new(move |s| {
            let mut o = vec![];
            let (shu, ju) = if migi { (&b, &a) } else { (&a, &b) };
            for x in (shu.q)(s) {
                let w = x.hon();
                for y in (ju.q)(w) {
                    if let Some(part) = kasanari(x.part, y.part)
                        && let Some(v) = if migi { f(&y.v, &x.v) } else { f(&x.v, &y.v) }
                    {
                        let (l, r) = if migi { (&y, &x) } else { (&x, &y) };
                        o.push(Hap { whole: x.whole, part, v, fuda: soeru(&r.fuda, &l.fuda) })
                    }
                }
            }
            o
        })
        .ho(if migi { r.kazu } else { self.kazu })
    }
    /// 両方の刻みの重なりで合わせる
    pub fn awase_mix(&self, r: &Pat, f: impl Fn(&V, &V) -> Option<V> + 'static) -> Self {
        let (a, b) = (self.clone(), r.clone());
        Pat::new(move |s| {
            let (x, y) = ((a.q)(s), (b.q)(s));
            let mut o = vec![];
            for x in &x {
                for y in &y {
                    let Some(part) = kasanari(x.part, y.part) else { continue };
                    let whole = match (x.whole, y.whole) {
                        (Some(p), Some(q)) => match kasanari(p, q) {
                            None => continue,
                            w => w,
                        },
                        _ => None,
                    };
                    if let Some(v) = f(&x.v, &y.v) {
                        o.push(Hap { whole, part, v, fuda: soeru(&y.fuda, &x.fuda) })
                    }
                }
            }
            o
        })
        .ho(lcm([r.kazu, self.kazu]))
    }
    /// 1小節を縮めて、残りを空ける
    pub fn fast_gap(&self, k: Bu) -> Self {
        let p = self.clone();
        Pat::new(move |s| {
            let c = s.0.yuka();
            let (b, e) = (((s.0 - c) * k).min(ICHI), ((s.1 - c) * k).min(ICHI));
            if b >= ICHI {
                return vec![];
            }
            (p.q)((c + b, c + e))
                .into_iter()
                .map(|h| {
                    let c = h.part.0.yuka();
                    let g = |t: Bu| c + ((t - c) / k).min(ICHI);
                    let part = (g(h.part.0), g(h.part.1));
                    Hap { whole: h.whole.map(|w| (part.0 - (h.part.0 - w.0) / k, part.1 + (w.1 - h.part.1) / k)), part, ..h }
                })
                .collect()
        })
        .wakeru()
    }
    pub fn compress(&self, b: Bu, e: Bu) -> Self {
        if b > e || b > ICHI || e > ICHI || b < ZERO || e < ZERO || b == e {
            return Pat::mu();
        }
        self.fast_gap(ICHI / (e - b)).late(b)
    }
    pub fn zoom(&self, s: Bu, e: Bu) -> Self {
        if s >= e {
            return Pat::aida(ZERO);
        }
        let d = e - s;
        let p = self.clone();
        let g = move |c: Bu, t: Bu| c + (t - c - s) / d;
        Pat::new(move |q| {
            let c = q.0.yuka();
            let f = |t: Bu| c + (t - c) * d + s;
            (p.q)((f(q.0), f(q.1)))
                .into_iter()
                .map(|h| {
                    let w = h.whole.map(|w| {
                        let c = w.0.yuka();
                        (g(c, w.0), g(c, w.1))
                    });
                    let c = h.part.0.yuka();
                    Hap { whole: w, part: (g(c, h.part.0), g(c, h.part.1)), ..h }
                })
                .collect()
        })
        .wakeru()
        .ho(self.kazu.map(|k| k * d))
    }
    pub fn rev(&self) -> Self {
        let p = self.clone();
        Pat::new(move |s| {
            let c = s.0.yuka();
            let r = |a: Haba| (c + c + ICHI - a.1, c + c + ICHI - a.0);
            (p.q)(r(s)).into_iter().map(|h| Hap { whole: h.whole.map(r), part: r(h.part), ..h }).collect()
        })
        .wakeru()
        .ho(self.kazu)
    }
    pub fn kurikaesu(&self, n: Bu) -> Self {
        if n == ZERO {
            return Pat::mu();
        }
        let p = self.clone();
        Pat::new(move |s| {
            let c = s.0.yuka();
            let d = c - (c / n).yuka();
            (p.q)((s.0 - d, s.1 - d)).into_iter().map(|h| h.ugoku(|t| t + d)).collect()
        })
        .wakeru()
        .ho(self.kazu)
    }
    pub fn iter(&self, n: Bu, modoru: bool) -> Self {
        let m = n.yuka().0.max(1);
        Pat::junban(
            (0..m)
                .map(|i| {
                    let k = Bu(i, 1) / n;
                    if modoru { self.late(k) } else { self.early(k) }
                })
                .collect(),
        )
        .ho(self.kazu)
    }
    pub fn struct_(&self, r: &Pat) -> Self {
        self.awase(r, true, |a, b| if b.shin() { Some(a.clone()) } else { None })
    }
    pub fn segment(&self, k: Bu) -> Self {
        self.struct_(&Pat::pure(V::Bool(true)).fast(k)).ho(Some(k))
    }
    pub fn compose(&self, f: impl Fn(Haba) -> Haba + 'static, g: impl Fn(Haba) -> Haba + 'static) -> Self {
        let p = self.clone();
        Pat::new(move |s| (p.q)(f(s)).into_iter().map(|h| Hap { whole: h.whole.map(&g), part: g(h.part), ..h }).collect())
    }
    /// 歩数を合わせて並べる。重みのないものは、ほかの平均
    pub fn hokou(mut v: Vec<(Option<Bu>, Pat)>) -> Self {
        if v.is_empty() {
            return Pat::aida(ZERO);
        }
        let t: Vec<Bu> = v.iter().filter_map(|x| x.0).collect();
        if t.is_empty() {
            return Pat::retsu(v.into_iter().map(|x| x.1).collect());
        }
        let n = Bu(t.len() as i128, 1);
        let h = t.into_iter().fold(ZERO, |a, b| a + b) / n;
        for x in &mut v {
            x.0.get_or_insert(h);
        }
        Pat::narabe(v.into_iter().map(|(a, b)| (a.unwrap(), b)).collect())
    }
    pub fn ho_join(&self, f: impl Fn(&V) -> Pat + 'static) -> Self {
        let p = self.clone();
        let f = Rc::new(f);
        let kumu = move |c: Bu| {
            let h: Vec<Hap> = p.early(c).kiku(ZERO, ICHI);
            let mut t: Vec<Bu> = [ZERO, ICHI].into_iter().chain(h.iter().flat_map(|h| [h.part.0, h.part.1])).collect();
            t.sort();
            t.dedup();
            let v: Vec<(Haba, V)> = h.iter().map(|h| (h.part, h.v.clone())).collect();
            Pat::hokou(
                t.windows(2)
                    .map(|w| {
                        let q = Pat::kasane(v.iter().filter(|x| kasanari((w[0], w[1]), x.0).is_some()).map(|x| f(&x.1)).collect());
                        (q.kazu, q)
                    })
                    .collect(),
            )
        };
        let k = kumu(ZERO).kazu;
        Pat::new(move |s| (kumu(s.0.yuka()).q)(s)).ho(k)
    }
    pub fn pace(&self, k: Bu) -> Self {
        match self.kazu {
            None => self.clone(),
            Some(ZERO) => Pat::aida(ZERO),
            Some(s) => self.fast(k / s).ho(Some(k)),
        }
    }
    pub fn polymeter(v: Vec<Pat>) -> Self {
        let v: Vec<Pat> = v.into_iter().filter(|p| p.kazu.is_some()).collect();
        let Some(k) = lcm(v.iter().map(|p| p.kazu)) else { return Pat::mu() };
        if k == ZERO {
            return Pat::aida(ZERO);
        }
        Pat::kasane(v.iter().map(|p| p.pace(k)).collect()).ho(Some(k))
    }
}
/// (5,16) みたいなリズム: 5個を16マスにできるだけ均等に。負の数は裏返し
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
/// c4 → 60。# と s は上げる、b と f は下げる。数字がなければ3
pub fn oto_no_takasa(s: &str) -> Option<f64> {
    crate::js::suuji(s).or_else(|| onmei(s))
}
pub fn onmei(s: &str) -> Option<f64> {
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
