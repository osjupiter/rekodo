//! 譜面のスクリプトを動かす。変数の書きかえ、くり返し、書きかえられる配列とオブジェクト、波形の配列まで、JavaScriptと同じ答えを出す
//! 待つもの(await)はその場で終わらせる。Math.random は毎回同じ順番の乱数、時計はいつも0。計算の重い関数の答えは cache/kei に取っておく
use crate::{
    atai::moji as jmoji,
    buhin, hayai,
    js::*,
    kansuu, mado,
    pat::{Bu, Haba, Hap, ICHI, Pat},
    seiki,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::{Hash, Hasher},
    rc::Rc,
};
pub type Dogu = Rc<dyn Fn(&[J]) -> R<J>>;
/// JavaScriptの値。Hako は中の関数と分けあう変数の箱、Soto はまだ探していない外の名前
#[derive(Clone, Default)]
pub enum J {
    #[default]
    Nai,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Arr(Rc<RefCell<Vec<J>>>),
    Obj(Rc<O>),
    Ta(Rc<Ta>),
    Fun(Rc<Fun>),
    Dogu(Dogu),
    V(Rc<V>),
    Hako(Rc<RefCell<J>>),
    Soto(Rc<str>),
}
/// オブジェクト。p = 名前と中身, n = 特別なものなら、その正体
#[derive(Default)]
pub struct O {
    pub p: RefCell<Hyou>,
    pub n: Naka,
}
#[derive(Default)]
pub enum Naka {
    #[default]
    Tada,
    Sekai,
    Chizu(RefCell<Chizu>, bool),
    Ayamari,
    Tsukuru(Rc<str>),
    Buf(Rc<Buf>),
    View(Rc<Buf>, usize, usize),
    Blob(Rc<Vec<u8>>),
    Henji(u16, Rc<Vec<u8>>),
    Hap(Hap),
    Haba(Haba),
    Re(seiki::Re, String),
    Mado(mado::Mado),
}
/// 入れた順番を覚えている名前の表。大きくなったら索引を作る
#[derive(Default, Clone)]
pub struct Hyou {
    v: Vec<(Rc<str>, J)>,
    m: HashMap<Rc<str>, usize>,
}
impl Hyou {
    fn doko(&self, k: &str) -> Option<usize> {
        if self.v.len() > 12 { self.m.get(k).copied() } else { self.v.iter().position(|x| &*x.0 == k) }
    }
    pub fn get(&self, k: &str) -> Option<&J> {
        self.doko(k).map(|i| &self.v[i].1)
    }
    pub fn insert(&mut self, k: impl Into<Rc<str>> + AsRef<str>, v: J) {
        if let Some(i) = self.doko(k.as_ref()) {
            self.v[i].1 = v;
            return;
        }
        let k = k.into();
        self.v.push((k.clone(), v));
        let n = self.v.len();
        if n == 13 {
            self.sakuin()
        } else if n > 13 {
            self.m.insert(k, n - 1);
        }
    }
    fn sakuin(&mut self) {
        self.m = self.v.iter().enumerate().map(|(i, x)| (x.0.clone(), i)).collect()
    }
    pub fn remove(&mut self, k: &str) -> bool {
        let Some(i) = self.doko(k) else { return false };
        self.v.remove(i);
        if self.v.len() > 12 {
            self.sakuin()
        }
        true
    }
    /// 数の名前は小さい順で先、残りは入れた順
    pub fn iter(&self) -> Vec<(Rc<str>, J)> {
        let su = |k: &str| {
            if k.len() < 11 && !k.is_empty() && (k == "0" || !k.starts_with('0')) && k.bytes().all(|c| c.is_ascii_digit()) {
                k.parse::<u64>().ok()
            } else {
                None
            }
        };
        let mut v = self.v.clone();
        if v.iter().any(|x| su(&x.0).is_some()) {
            v.sort_by_key(|x| su(&x.0).unwrap_or(u64::MAX))
        }
        v
    }
}
/// Map と Set の中身
#[derive(Default)]
pub struct Chizu {
    v: Vec<Option<(J, J)>>,
    m: HashMap<Kagi, usize>,
}
#[derive(PartialEq, Eq, Hash)]
enum Kagi {
    Str(Rc<str>),
    Num(u64),
    Ptr(usize),
    Hoka(u8),
}
fn kagi(k: &J) -> Kagi {
    match k {
        J::Str(s) => Kagi::Str(s.clone()),
        J::Num(x) => Kagi::Num(if *x == 0.0 { 0 } else { x.to_bits() }),
        J::Nai => Kagi::Hoka(0),
        J::Null => Kagi::Hoka(1),
        J::Bool(b) => Kagi::Hoka(2 + *b as u8),
        k => Kagi::Ptr(ptr(k)),
    }
}
fn ptr(k: &J) -> usize {
    match k {
        J::Arr(x) => Rc::as_ptr(x) as usize,
        J::Obj(x) => Rc::as_ptr(x) as usize,
        J::Ta(x) => Rc::as_ptr(x) as usize,
        J::Fun(x) => Rc::as_ptr(x) as usize,
        J::V(x) => Rc::as_ptr(x) as usize,
        J::Dogu(x) => Rc::as_ptr(x) as *const () as usize,
        _ => 0,
    }
}
impl Chizu {
    fn get(&self, k: &J) -> Option<J> {
        self.m.get(&kagi(k)).and_then(|i| self.v[*i].as_ref()).map(|x| x.1.clone())
    }
    fn set(&mut self, k: J, v: J) {
        match self.m.get(&kagi(&k)) {
            Some(i) => self.v[*i] = Some((k, v)),
            None => {
                self.m.insert(kagi(&k), self.v.len());
                self.v.push(Some((k, v)))
            }
        }
    }
    fn kesu(&mut self, k: &J) -> bool {
        self.m.remove(&kagi(k)).is_some_and(|i| {
            self.v[i] = None;
            true
        })
    }
    fn zenbu(&self) -> Vec<(J, J)> {
        self.v.iter().flatten().cloned().collect()
    }
}
// ---------- 波形の配列 ----------
/// 生のバイト列。何通りもの見方で分けあう
pub struct Buf {
    p: *mut u8,
    pub n: usize,
}
impl Buf {
    fn kata(n: usize) -> std::alloc::Layout {
        std::alloc::Layout::from_size_align(n.max(8), 16).unwrap()
    }
    pub fn new(n: usize) -> Buf {
        Buf { p: unsafe { std::alloc::alloc_zeroed(Self::kata(n)) }, n }
    }
    pub fn kara(b: &[u8]) -> Rc<Buf> {
        let x = Buf::new(b.len());
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), x.p, b.len()) }
        Rc::new(x)
    }
    pub fn b(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.p, self.n) }
    }
    fn oku(&self, i: usize, b: &[u8]) {
        assert!(i + b.len() <= self.n);
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), self.p.add(i), b.len()) }
    }
}
impl Drop for Buf {
    fn drop(&mut self) {
        unsafe { std::alloc::dealloc(self.p, Self::kata(self.n)) }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shu {
    F32,
    F64,
    I8,
    U8,
    U8c,
    I16,
    U16,
    I32,
    U32,
}
const SHU: [(&str, Shu, usize); 9] = [
    ("Float32Array", Shu::F32, 4),
    ("Float64Array", Shu::F64, 8),
    ("Int8Array", Shu::I8, 1),
    ("Uint8Array", Shu::U8, 1),
    ("Uint8ClampedArray", Shu::U8c, 1),
    ("Int16Array", Shu::I16, 2),
    ("Uint16Array", Shu::U16, 2),
    ("Int32Array", Shu::I32, 4),
    ("Uint32Array", Shu::U32, 4),
];
pub struct Ta {
    pub s: Shu,
    pub b: Rc<Buf>,
    pub a: usize,
    pub n: usize,
}
impl Ta {
    pub fn haba(s: Shu) -> usize {
        SHU.iter().find(|x| x.1 == s).unwrap().2
    }
    pub fn new(s: Shu, n: usize) -> Ta {
        Ta { s, b: Rc::new(Buf::new(n * Self::haba(s))), a: 0, n }
    }
    pub fn f32s(v: &[f32]) -> J {
        let t = Ta::new(Shu::F32, v.len());
        unsafe { std::ptr::copy_nonoverlapping(v.as_ptr(), t.p() as *mut f32, v.len()) }
        J::Ta(Rc::new(t))
    }
    pub fn p(&self) -> *mut u8 {
        unsafe { self.b.p.add(self.a) }
    }
    pub fn b(&self) -> &[u8] {
        &self.b.b()[self.a..self.a + self.n * Self::haba(self.s)]
    }
    pub fn get(&self, i: usize) -> f64 {
        debug_assert!(i < self.n);
        unsafe { yomu_ta(self.s, self.p(), i) }
    }
    pub fn set(&self, i: usize, x: f64) {
        if i < self.n {
            unsafe { kaku_ta(self.s, self.p(), i, x) }
        }
    }
    pub fn vec(&self) -> Vec<f64> {
        (0..self.n).map(|i| self.get(i)).collect()
    }
    pub fn vec32(&self) -> Vec<f32> {
        (0..self.n).map(|i| self.get(i) as f32).collect()
    }
}
/// i が中に入っていることは、呼ぶ側が確かめる
#[inline(always)]
pub unsafe fn yomu_ta(s: Shu, p: *mut u8, i: usize) -> f64 {
    unsafe {
        match s {
            Shu::F32 => *(p as *const f32).add(i) as f64,
            Shu::F64 => *(p as *const f64).add(i),
            Shu::I8 => *(p as *const i8).add(i) as f64,
            Shu::U8 | Shu::U8c => *p.add(i) as f64,
            Shu::I16 => *(p as *const i16).add(i) as f64,
            Shu::U16 => *(p as *const u16).add(i) as f64,
            Shu::I32 => *(p as *const i32).add(i) as f64,
            Shu::U32 => *(p as *const u32).add(i) as f64,
        }
    }
}
#[inline(always)]
pub unsafe fn kaku_ta(s: Shu, p: *mut u8, i: usize, x: f64) {
    unsafe {
        match s {
            Shu::F32 => *(p as *mut f32).add(i) = x as f32,
            Shu::F64 => *(p as *mut f64).add(i) = x,
            Shu::U8c => *p.add(i) = x.clamp(0.0, 255.0).round_ties_even() as u8,
            Shu::I8 | Shu::U8 => *p.add(i) = i32w(x) as u8,
            Shu::I16 | Shu::U16 => *(p as *mut u16).add(i) = i32w(x) as u16,
            Shu::I32 | Shu::U32 => *(p as *mut i32).add(i) = i32w(x),
        }
    }
}
// ---------- 関数 ----------
pub struct Fun {
    pub d: Rc<Def>,
    pub tori: Vec<J>,
}
thread_local! {
    static SEKAI: Rc<O> = Rc::new(O { p: RefCell::default(), n: Naka::Sekai }); static SAGASHITA: RefCell<HashMap<Rc<str>, J>> = RefCell::default();
    static NAGETA: RefCell<Option<(String, J)>> = const { RefCell::new(None) }; pub static RAN: Cell<u64> = const { Cell::new(TANE) }; static MATSU: Cell<bool> = const { Cell::new(false) }; static FUKASA: Cell<usize> = const { Cell::new(0) };
}
const TANE: u64 = 0x2545F4914F6CDD1D;
/// Math.random。いつも同じ順番で出る
pub fn ran() -> f64 {
    let mut x = RAN.get();
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    RAN.set(x);
    (x.wrapping_mul(0x9E3779B97F4A7C15) >> 11) as f64 / (1u64 << 53) as f64
}
const NAZO: &str = "?."; // ?. の左が空だったので、つながりごと undefined にする合図
pub fn arr(v: Vec<J>) -> J {
    J::Arr(Rc::new(RefCell::new(v)))
}
pub fn obj<const N: usize>(v: [(&str, J); N]) -> J {
    hako(Naka::Tada, v)
}
pub fn hako<const N: usize>(n: Naka, v: [(&str, J); N]) -> J {
    let mut h = Hyou::default();
    for (k, x) in v {
        h.insert(k, x)
    }
    J::Obj(Rc::new(O { p: RefCell::new(h), n }))
}
pub fn dogu(f: impl Fn(&[J]) -> R<J> + 'static) -> J {
    J::Dogu(Rc::new(f))
}
/// JavaScriptの中で受け止められる失敗 (throw と同じ)
pub fn nageru<X>(s: &str) -> R<X> {
    nageru_mono(ayamari(s))
}
fn nageru_mono<X>(j: J) -> R<X> {
    let s = match &j {
        J::Obj(o) if let Some(m) = o.p.borrow().get("message") => m.moji(),
        _ => j.moji(),
    };
    NAGETA.set(Some((s.clone(), j)));
    Err(s)
}
fn ayamari(s: &str) -> J {
    hako(Naka::Ayamari, [("message", J::str(s)), ("name", J::str("Error"))])
}
fn uketoru(e: String) -> R<J> {
    match NAGETA.take() {
        Some((s, j)) if e.ends_with(&s) => Ok(j),
        _ => Err(e),
    }
}
/// 数の書き方。JavaScriptと同じ
pub fn kazu_moji(x: f64) -> String {
    if x.is_nan() {
        "NaN".into()
    } else if x.is_infinite() {
        if x > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if x == 0.0 {
        "0".into()
    } else if x.abs() >= 1e21 || x.abs() < 1e-6 {
        let s = format!("{x:e}");
        if s.contains("e-") { s } else { s.replace('e', "e+") }
    } else {
        x.to_string()
    }
}
impl J {
    pub fn str(s: &str) -> J {
        J::Str(s.into())
    }
    pub fn shin(&self) -> bool {
        match self {
            J::Nai | J::Null => false,
            J::Bool(b) => *b,
            J::Num(x) => *x != 0.0 && !x.is_nan(),
            J::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    pub fn nashi(&self) -> bool {
        matches!(self, J::Nai | J::Null)
    }
    pub fn moji(&self) -> String {
        match self {
            J::Nai => "undefined".into(),
            J::Null => "null".into(),
            J::Bool(b) => b.to_string(),
            J::Num(x) => kazu_moji(*x),
            J::Str(s) => s.to_string(),
            J::Arr(a) => a.borrow().iter().map(|x| if x.nashi() { String::new() } else { x.moji() }).collect::<Vec<_>>().join(","),
            J::Ta(t) => t.vec().into_iter().map(kazu_moji).collect::<Vec<_>>().join(","),
            J::Obj(o) => match &o.n {
                Naka::Ayamari => format!(
                    "{}: {}",
                    o.p.borrow().get("name").map_or("Error".into(), |x| x.moji()),
                    o.p.borrow().get("message").map_or(String::new(), |x| x.moji())
                ),
                Naka::Re(_, s) => s.clone(),
                Naka::Tada if o.p.borrow().v.iter().any(|x| &*x.0 == "()") => "function".into(),
                Naka::Tada => format!(
                    "{{{}}}",
                    o.p.borrow()
                        .iter()
                        .iter()
                        .take(8)
                        .map(|(k, v)| format!("{k}:{}", if let J::Obj(_) = v { "{…}".into() } else { v.moji() }))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
                _ => "[object Object]".into(),
            },
            J::V(v) => v.moji(),
            _ => "function".into(),
        }
    }
    /// 数にする。JavaScriptと同じで、数にならないものは NaN。パターンとオブジェクトは計算できないので止まる
    pub fn suu(&self) -> R<f64> {
        Ok(match self {
            J::Num(x) => *x,
            J::Nai => f64::NAN,
            J::Null => 0.0,
            J::Bool(b) => *b as u8 as f64,
            J::Str(s) => {
                if s.trim().is_empty() {
                    0.0
                } else {
                    suuji(s).unwrap_or(match s.trim() {
                        "Infinity" => f64::INFINITY,
                        "-Infinity" => f64::NEG_INFINITY,
                        _ => f64::NAN,
                    })
                }
            }
            J::Arr(_) | J::Ta(_) => J::Str(self.moji().into()).suu()?,
            J::Obj(o) if !matches!(o.n, Naka::Tada) || o.p.borrow().get("()").is_some() => f64::NAN,
            J::V(v) if matches!(**v, V::Pat(_)) => return Err("a pattern cannot be used as a number (use .add or .mul)".into()),
            J::Obj(_) => return Err(format!("{} cannot be used as a number", self.moji())),
            _ => f64::NAN,
        })
    }
    pub fn onaji(&self, o: &J) -> bool {
        match (self, o) {
            (J::Nai, J::Nai) | (J::Null, J::Null) => true,
            (J::Num(a), J::Num(b)) => a == b,
            (J::Str(a), J::Str(b)) => a == b,
            (J::Bool(a), J::Bool(b)) => a == b,
            (a, b) => ptr(a) != 0 && ptr(a) == ptr(b),
        }
    }
    fn yuruku(&self, o: &J) -> bool {
        if self.onaji(o) || self.nashi() && o.nashi() {
            return true;
        }
        let k = |x: &J| matches!(x, J::Num(_) | J::Str(_) | J::Bool(_));
        k(self) && k(o) && !matches!((self, o), (J::Str(_), J::Str(_))) && self.suu() == o.suu()
    }
    pub fn kara(v: &V) -> J {
        match v {
            V::Nai => J::Nai,
            V::Bool(b) => J::Bool(*b),
            V::Num(x) => J::Num(*x),
            V::Str(s) => J::Str(s.clone()),
            V::List(l) => arr(l.iter().map(J::kara).collect()),
            V::Obj(o) => {
                let mut h = Hyou::default();
                for (k, v) in o.iter() {
                    h.insert(k.clone(), J::kara(v))
                }
                J::Obj(Rc::new(O { p: RefCell::new(h), n: Naka::Tada }))
            }
            v => J::V(Rc::new(v.clone())),
        }
    }
    /// Strudelの関数に渡せる形にする
    pub fn v(&self) -> V {
        match self {
            J::Nai | J::Null => V::Nai,
            J::Bool(b) => V::Bool(*b),
            J::Num(x) => V::Num(*x),
            J::Str(s) => V::Str(s.clone()),
            J::Arr(a) => V::list(a.borrow().iter().map(|x| x.v()).collect()),
            J::Ta(t) => V::list(t.vec().into_iter().map(V::Num).collect()),
            J::Obj(o) if matches!(o.n, Naka::Tada | Naka::Ayamari) => {
                V::Obj(Rc::new(o.p.borrow().iter().into_iter().map(|(k, x)| (k, x.v())).collect()))
            }
            J::V(v) => (**v).clone(),
            J::Fun(f) => {
                let n = f.d.hiki.len();
                let f = self.clone();
                V::kumi(&format!("=>{n}"), move |a| Ok(yobu(&f, &a.iter().map(J::kara).collect::<Vec<_>>())?.v()))
            }
            J::Dogu(f) => {
                let f = f.clone();
                V::kumi("function", move |a| Ok(f(&a.iter().map(J::kara).collect::<Vec<_>>())?.v()))
            }
            _ => V::Nai,
        }
    }
    pub fn yoberu(&self) -> bool {
        match self {
            J::Fun(_) | J::Dogu(_) => true,
            J::V(v) => matches!(**v, V::Kumi(..)),
            J::Obj(o) => matches!(o.n, Naka::Tsukuru(_)) || o.p.borrow().get("()").is_some(),
            _ => false,
        }
    }
}
fn vs(a: &[J]) -> Vec<V> {
    a.iter().map(|x| x.v()).collect()
}
pub fn aru(a: &[J], i: usize) -> J {
    a.get(i).cloned().unwrap_or(J::Nai)
}
pub fn kaz(a: &[J], i: usize, d: f64) -> R<f64> {
    match a.get(i) {
        None | Some(J::Nai) => Ok(d),
        Some(x) => x.suu(),
    }
}
/// 負なら後ろから数える、切り出しの場所
fn kiri(a: &[J], i: usize, d: usize, n: usize) -> R<usize> {
    let x = kaz(a, i, d as f64)?;
    let x = if x.is_nan() { 0.0 } else { x.trunc() };
    Ok((if x < 0.0 { x + n as f64 } else { x }).clamp(0.0, n as f64) as usize)
}
pub fn yobu(f: &J, a: &[J]) -> R<J> {
    match f {
        J::Fun(f) => yobu_fun(f, a),
        J::Dogu(f) => f(a),
        J::V(v) if matches!(**v, V::Kumi(..)) => Ok(J::kara(&crate::js::yobu(v, &vs(a))?)),
        J::Obj(o) => {
            let g = o.p.borrow().get("()").cloned();
            match (g, &o.n) {
                (Some(g), _) => yobu(&g, a),
                (_, Naka::Tsukuru(n)) => tsukuru(n, a),
                _ => nageru(&format!("{} is not a function", f.moji())),
            }
        }
        J::Soto(n) => yobu(&soto(n)?, a),
        f => nageru(&format!("{} is not a function", f.moji())),
    }
}
fn yobu_fun(f: &Rc<Fun>, a: &[J]) -> R<J> {
    let k = FUKASA.get();
    if k > 4000 {
        return nageru("a function keeps calling itself forever");
    }
    FUKASA.set(k + 1);
    let r = yobu_fun2(f, a);
    FUKASA.set(k);
    r
}
fn yobu_fun2(f: &Rc<Fun>, a: &[J]) -> R<J> {
    if f.d.omoi {
        return kei::toru(f, a, || ugokasu_fun(f, a));
    }
    ugokasu_fun(f, a)
}
fn ugokasu_fun(f: &Fun, a: &[J]) -> R<J> {
    let d = &f.d;
    let mut e = vec![J::Nai; d.okiba];
    for b in d.hako.iter().filter(|b| b.hako.get()) {
        e[b.i] = mada()
    }
    for ((_, i), x) in d.tori.iter().zip(&f.tori) {
        e[*i] = x.clone()
    }
    for (i, (k, kihon)) in d.hiki.iter().enumerate() {
        let v = if let Kata::Nokori(_) = k {
            arr(a.get(i..).unwrap_or(&[]).to_vec())
        } else {
            match (a.get(i), kihon) {
                (None | Some(J::Nai), Some(d)) => atai(d, &mut e)?,
                (Some(v), _) => v.clone(),
                _ => J::Nai,
            }
        };
        ukeru(k, v, &mut e)?
    }
    match &d.mi {
        Mi::Shiki(s) => atai(s, &mut e),
        Mi::Bun(b) => {
            for x in b {
                if let Nagare::Kaesu(v) = bun(x, &mut e)? {
                    return Ok(v);
                }
            }
            Ok(J::Nai)
        }
    }
}
// ---------- 変数 ----------
/// 外の名前: globalThis に置いたもの, JavaScriptの道具, Strudelの関数 の順に探す
pub fn soto(n: &str) -> R<J> {
    if let Some(v) = SEKAI.with(|s| s.p.borrow().get(n).cloned()) {
        return Ok(v);
    }
    let jibun = kansuu::jibun(n);
    if !jibun && let Some(v) = SAGASHITA.with_borrow(|s| s.get(n).cloned()) {
        return Ok(v);
    }
    let v = dougu(n)
        .or_else(|| kansuu::na(n).map(|v| J::kara(&v)))
        .ok_or_else(|| format!("unknown name {n} (not supported yet, or a typo)"))?;
    if !jibun {
        SAGASHITA.with_borrow_mut(|s| s.insert(n.into(), v.clone()));
    }
    Ok(v)
}
pub fn yomu(b: &Basho, e: &[J]) -> R<J> {
    let v = &e[b.i];
    if b.hako.get() {
        match v {
            J::Hako(h) => {
                let v = h.borrow().clone();
                return if let J::Soto(_) = v {
                    nageru("a variable is used before its const or let")
                } else {
                    Ok(v)
                };
            }
            J::Soto(n) => return soto(n),
            _ => {}
        }
    }
    Ok(v.clone())
}
pub fn oku(b: &Basho, v: J, e: &mut [J]) {
    if b.hako.get() {
        match &e[b.i] {
            J::Hako(h) => {
                h.replace(v);
            }
            J::Soto(n) => SEKAI.with(|s| s.p.borrow_mut().insert(n.clone(), v)),
            _ => e[b.i] = J::Hako(Rc::new(RefCell::new(v))),
        }
    } else {
        e[b.i] = v
    }
}
fn ukeru(k: &Kata, v: J, e: &mut Vec<J>) -> R<()> {
    match k {
        Kata::Na(b) | Kata::Nokori(b) => oku(b, v, e),
        Kata::Kihon(k, d) => {
            let v = if let J::Nai = v { atai(d, e)? } else { v };
            ukeru(k, v, e)?
        }
        Kata::List(ks, nokori) => {
            let l = narabe(&v).map_err(|_| format!("[ ] on the left needs an array but got {}", v.moji()))?;
            for (i, k) in ks.iter().enumerate() {
                if let Some(k) = k {
                    ukeru(k, l.get(i).cloned().unwrap_or(J::Nai), e)?
                }
            }
            if let Some(n) = nokori {
                oku(n, arr(l.into_iter().skip(ks.len()).collect()), e)
            }
        }
        Kata::Obj(ks, nokori) => {
            if v.nashi() {
                return nageru(&format!("{{ }} on the left needs an object but got {}", v.moji()));
            }
            for (n, k) in ks {
                ukeru(k, toru(&v, n)?, e)?
            }
            if let Some(n) = nokori {
                let mut h = Hyou::default();
                if let J::Obj(o) = &v {
                    for (k, x) in o.p.borrow().iter() {
                        if !ks.iter().any(|y| y.0 == k) {
                            h.insert(k, x)
                        }
                    }
                }
                oku(n, J::Obj(Rc::new(O { p: RefCell::new(h), n: Naka::Tada })), e)
            }
        }
    }
    Ok(())
}
fn basho<X>(ln: usize, r: R<X>) -> R<X> {
    r.map_err(|e| if e.starts_with("line ") || e == NAZO { e } else { format!("line {ln}: {e}") })
}
// ---------- 文 ----------
pub enum Nagare {
    Tsugi,
    Yameru,
    Tsuzuku,
    Kaesu(J),
}
fn mada() -> J {
    J::Hako(Rc::new(RefCell::new(J::Soto("".into()))))
} // const や let に来るまでは、まだない
fn atarashii(s: &Sen, e: &mut [J]) {
    for b in s {
        if b.hako.get() {
            e[b.i] = mada()
        }
    }
}
pub fn bun(b: &Bun, e: &mut Vec<J>) -> R<Nagare> {
    use Nagare::*;
    match b {
        Bun::Nashi => {}
        Bun::Shiki(s) => {
            atai(s, e)?;
        }
        Bun::Fuda(n, s) => {
            let v = atai(s, e)?;
            basho(s.ln, kansuu::narasu(n, &v.v()))?;
        }
        Bun::Sengen(v) => {
            for (k, s) in v {
                let x = match s {
                    Some(s) => atai(s, e)?,
                    None => J::Nai,
                };
                basho(s.as_ref().map_or(0, |s| s.ln), ukeru(k, x, e))?
            }
        }
        Bun::Return(s) => {
            return Ok(Kaesu(match s {
                Some(s) => atai(s, e)?,
                None => J::Nai,
            }));
        }
        Bun::Yameru => return Ok(Yameru),
        Bun::Tsugi => return Ok(Tsuzuku),
        Bun::Nageru(s) => {
            let v = atai(s, e)?;
            return basho(s.ln, nageru_mono(v));
        }
        Bun::Moshi(c, a, z) => {
            let c = atai(c, e)?.shin();
            return bun(if c { a } else { z }, e);
        }
        Bun::Hako(v, s) => {
            atarashii(s, e);
            for x in v {
                match bun(x, e)? {
                    Tsugi => {}
                    n => return Ok(n),
                }
            }
        }
        Bun::For(f) => {
            atarashii(&f.sen, e);
            if let Some(h) = &f.hajime {
                bun(h, e)?;
            }
            let mut kai = 0;
            loop {
                kai += 1;
                if hayai::kurikaesu(f, e, kai)? {
                    break;
                }
                if let Some(c) = &f.jouken
                    && !atai(c, e)?.shin()
                {
                    break;
                }
                match bun(&f.mi, e)? {
                    Yameru => break,
                    Kaesu(v) => return Ok(Kaesu(v)),
                    _ => {}
                }
                for b in f.sen.iter().filter(|b| b.hako.get()) {
                    let v = yomu(b, e)?;
                    e[b.i] = J::Hako(Rc::new(RefCell::new(v)))
                }
                if let Some(t) = &f.tsugi {
                    atai(t, e)?;
                }
            }
        }
        Bun::Do(b, c) => loop {
            match bun(b, e)? {
                Yameru => break,
                Kaesu(v) => return Ok(Kaesu(v)),
                _ => {}
            }
            if !atai(c, e)?.shin() {
                break;
            }
        },
        Bun::Of(f, naka) => {
            let (k, s, b, sen) = &**f;
            let v = atai(s, e)?;
            let l = if *naka { basho(s.ln, namae(&v))?.into_iter().map(J::Str).collect() } else { basho(s.ln, narabe(&v))? };
            for x in l {
                atarashii(sen, e);
                basho(s.ln, ukeru(k, x, e))?;
                match bun(b, e)? {
                    Yameru => break,
                    Kaesu(v) => return Ok(Kaesu(v)),
                    _ => {}
                }
            }
        }
        Bun::Tamesu(b, c, f) => {
            let r = match (bun(b, e), c) {
                (Err(x), Some(c)) => {
                    let v = uketoru(x)?;
                    atarashii(&c.2, e);
                    if let Some(k) = &c.0 {
                        ukeru(k, v, e)?
                    }
                    bun(&c.1, e)
                }
                (r, _) => r,
            };
            if let Some(f) = f {
                match bun(f, e)? {
                    Tsugi => {}
                    n => return Ok(n),
                }
            }
            return r;
        }
    }
    Ok(Tsugi)
}
/// 順番に取り出せるもの
pub fn narabe(v: &J) -> R<Vec<J>> {
    Ok(match v {
        J::Arr(a) => a.borrow().clone(),
        J::Ta(t) => t.vec().into_iter().map(J::Num).collect(),
        J::Str(s) => s.chars().map(|c| J::Str(c.encode_utf8(&mut [0; 4]).into())).collect(),
        J::Obj(o) if let Naka::Chizu(m, set) = &o.n => {
            m.borrow().zenbu().into_iter().map(|(k, v)| if *set { k } else { arr(vec![k, v]) }).collect()
        }
        v => return nageru(&format!("{} is not iterable (use an array)", v.moji())),
    })
}
fn namae(v: &J) -> R<Vec<Rc<str>>> {
    Ok(match v {
        J::Obj(o) => o.p.borrow().iter().into_iter().map(|x| x.0).collect(),
        J::Arr(a) => (0..a.borrow().len()).map(|i| i.to_string().into()).collect(),
        J::Ta(t) => (0..t.n).map(|i| i.to_string().into()).collect(),
        J::Str(s) => (0..s.chars().count()).map(|i| i.to_string().into()).collect(),
        _ => vec![],
    })
}
// ---------- 式 ----------
fn retsu(v: &Narabi, e: &mut Vec<J>) -> R<Vec<J>> {
    let mut o = Vec::with_capacity(v.len());
    for (s, x) in v {
        let q = atai(x, e)?;
        if *s { o.extend(basho(x.ln, narabe(&q))?) } else { o.push(q) }
    }
    Ok(o)
}
/// 2つの値の計算
pub fn keisan(k: &str, a: &J, b: &J) -> R<J> {
    if let (J::Num(x), J::Num(y)) = (a, b) {
        return Ok(suushiki(k, *x, *y));
    }
    Ok(match k {
        "===" => J::Bool(a.onaji(b)),
        "!==" => J::Bool(!a.onaji(b)),
        "==" => J::Bool(a.yuruku(b)),
        "!=" => J::Bool(!a.yuruku(b)),
        "+" if [a, b].iter().any(|x| matches!(x, J::Str(_))) || [a, b].iter().any(|x| matches!(x, J::Arr(_) | J::Ta(_))) => {
            J::Str((a.moji() + &b.moji()).into())
        }
        "<" | ">" | "<=" | ">=" if let (J::Str(a), J::Str(b)) = (a, b) => J::Bool(match k {
            "<" => a < b,
            ">" => a > b,
            "<=" => a <= b,
            _ => a >= b,
        }),
        "in" => J::Bool(match b {
            J::Obj(o) => o.p.borrow().get(&a.moji()).is_some(),
            J::Arr(v) => a.suu()? < v.borrow().len() as f64,
            _ => return nageru("in needs an object on the right"),
        }),
        "instanceof" => {
            let J::Obj(o) = b else { return Err(format!("instanceof does not work with {}", b.moji())) };
            let Naka::Tsukuru(n) = &o.n else { return Err("instanceof needs a constructor on the right".into()) };
            J::Bool(
                kata(a) == &**n || &**n == "Object" && matches!(a, J::Obj(_) | J::Arr(_) | J::Ta(_)) || &**n == "Function" && a.yoberu(),
            )
        }
        k => {
            let g = |r: R<f64>| r.map_err(|_| format!("cannot compute {} {k} {} (for patterns, use .add or .mul)", a.moji(), b.moji()));
            suushiki(k, g(a.suu())?, g(b.suu())?)
        }
    })
}
/// 作ったときの名前 (instanceof で比べる)
fn kata(a: &J) -> &'static str {
    match a {
        J::Arr(_) => "Array",
        J::Ta(t) => SHU.iter().find(|x| x.1 == t.s).unwrap().0,
        J::V(v) => match **v {
            V::Pat(_) => "Pattern",
            _ => "Function",
        },
        J::Fun(_) | J::Dogu(_) => "Function",
        J::Obj(o) => match &o.n {
            Naka::Chizu(_, true) => "Set",
            Naka::Chizu(..) => "Map",
            Naka::Ayamari => "Error",
            Naka::Buf(_) => "ArrayBuffer",
            Naka::View(..) => "DataView",
            Naka::Blob(_) => "Blob",
            Naka::Hap(_) => "Hap",
            Naka::Haba(_) => "TimeSpan",
            Naka::Re(..) => "RegExp",
            Naka::Mado(m) => m.kata(),
            _ => "Object",
        },
        _ => "",
    }
}
/// わり算のあまり。小さい整数どうしは整数で計算する(答えは同じで速い)
#[inline]
pub fn amari(x: f64, y: f64) -> f64 {
    const M: f64 = 9007199254740992.0;
    if (0.0..M).contains(&x) && y > 0.0 && y < M {
        let (a, b) = (x as u64, y as u64);
        if a as f64 == x && b as f64 == y {
            return (a % b) as f64;
        }
    }
    x % y
}
fn suushiki(k: &str, x: f64, y: f64) -> J {
    J::Num(match k {
        "+" => x + y,
        "-" => x - y,
        "*" => x * y,
        "/" => x / y,
        "%" => amari(x, y),
        "**" => beki(x, y),
        "&" => (i32w(x) & i32w(y)) as f64,
        "|" => (i32w(x) | i32w(y)) as f64,
        "^" => (i32w(x) ^ i32w(y)) as f64,
        "<<" => i32w(x).wrapping_shl(i32w(y) as u32) as f64,
        ">>" => i32w(x).wrapping_shr(i32w(y) as u32) as f64,
        ">>>" => (i32w(x) as u32).wrapping_shr(i32w(y) as u32) as f64,
        "<" => return J::Bool(x < y),
        ">" => return J::Bool(x > y),
        "<=" => return J::Bool(x <= y),
        ">=" => return J::Bool(x >= y),
        "==" | "===" => return J::Bool(x == y),
        _ => return J::Bool(x != y),
    })
}
pub fn math(f: Suu, a: &[f64]) -> f64 {
    let g = |i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    match f {
        Suu::Hito(f) => f(g(0)),
        Suu::Futa(f) => f(g(0), g(1)),
        Suu::Ran => ran(),
        Suu::Hypot => a.iter().map(|x| x * x).sum::<f64>().sqrt(),
        Suu::Max => a.iter().fold(f64::NEG_INFINITY, |a, b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else if *b > a {
                *b
            } else {
                a
            }
        }),
        Suu::Min => a.iter().fold(f64::INFINITY, |a, b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else if *b < a {
                *b
            } else {
                a
            }
        }),
    }
}
pub fn atai(s: &Shiki, e: &mut Vec<J>) -> R<J> {
    let ln = s.ln;
    Ok(match &s.k {
        K::Num(x) => J::Num(*x),
        K::Str(x) => J::Str(x.clone()),
        K::Mini(p) => J::V(p.clone()),
        K::Tei(v) => v.clone(),
        K::Re(a, b) => hako(Naka::Re(basho(ln, seiki::Re::new(a, b))?, format!("/{a}/{b}")), []),
        K::Na(r) => basho(
            ln,
            match r.b.get() {
                Some(b) => yomu(b, e),
                None => soto(&r.na),
            },
        )?,
        K::List(v) => arr(retsu(v, e)?),
        K::Obj(v) => {
            let mut h = Hyou::default();
            for (k, x) in v {
                match k {
                    Some(k) => {
                        let k: Rc<str> = match &k.k {
                            K::Str(s) => s.clone(),
                            _ => atai(k, e)?.moji().into(),
                        };
                        let q = atai(x, e)?;
                        h.insert(k, q)
                    }
                    None => match atai(x, e)? {
                        J::Obj(o) => {
                            for (k, v) in o.p.borrow().iter() {
                                h.insert(k, v)
                            }
                        }
                        J::Arr(a) => {
                            for (i, v) in a.borrow().iter().enumerate() {
                                h.insert(i.to_string(), v.clone())
                            }
                        }
                        _ => {}
                    },
                }
            }
            J::Obj(Rc::new(O { p: RefCell::new(h), n: Naka::Tada }))
        }
        K::Fun(d) => J::Fun(Rc::new(Fun {
            d: d.clone(),
            tori: d
                .tori
                .iter()
                .map(|(r, _)| match r.b.get() {
                    Some(b) => e[b.i].clone(),
                    None => J::Soto(r.na.clone()),
                })
                .collect(),
        })),
        K::Math(f, a) => {
            let v = retsu(a, e)?;
            if let (Suu::Hito(f), [J::Num(x)]) = (f, &v[..]) {
                return Ok(J::Num(f(*x)));
            }
            J::Num(math(*f, &v.iter().map(|x| x.suu()).collect::<R<Vec<_>>>().or_else(|e| basho(ln, Err(e)))?))
        }
        K::Yobu(f, a, nazo) => {
            let (x, n, q) = match &f.k {
                K::Ten(x, n, q) => (x, n.clone(), q),
                K::Kagi(x, k, q) => {
                    let o = atai(x, e)?;
                    if *q && o.nashi() {
                        return Err(NAZO.into());
                    }
                    let k = atai(k, e)?;
                    let a = retsu(a, e)?;
                    if let J::Str(n) = &k {
                        return basho(ln, method(&o, n, &a));
                    }
                    let g = basho(ln, toru_kagi(&o, &k))?;
                    return basho(ln, yobu(&g, &a));
                }
                _ => {
                    let g = atai(f, e)?;
                    if *nazo && g.nashi() {
                        return Err(NAZO.into());
                    }
                    let a = retsu(a, e)?;
                    return basho(ln, yobu(&g, &a));
                }
            };
            let x = match atai(x, e) {
                Err(m) if &*n == "catch" => {
                    let v = uketoru(m)?;
                    let a = retsu(a, e)?;
                    return basho(ln, yobu(&aru(&a, 0), &[v]));
                }
                x => x?,
            };
            if *q && x.nashi() {
                return Err(NAZO.into());
            }
            if *nazo && toru(&x, &n)?.nashi() {
                return Err(NAZO.into());
            }
            let a = retsu(a, e)?;
            basho(f.ln, method(&x, &n, &a))?
        }
        K::New(f, a) => {
            let g = atai(f, e)?;
            let a = retsu(a, e)?;
            match &g {
                J::Obj(o) if let Naka::Tsukuru(n) = &o.n => basho(ln, tsukuru(n, &a))?,
                _ => return Err(format!("line {ln}: {} cannot be created with new", g.moji())),
            }
        }
        K::Ten(x, n, q) => {
            let x = atai(x, e)?;
            if *q && x.nashi() {
                return Err(NAZO.into());
            }
            basho(ln, toru(&x, n))?
        }
        K::Kagi(x, k, q) => {
            let x = atai(x, e)?;
            if *q && x.nashi() {
                return Err(NAZO.into());
            }
            let k = atai(k, e)?;
            basho(ln, toru_kagi(&x, &k))?
        }
        K::Kusari(x) => match atai(x, e) {
            Err(m) if m == NAZO => J::Nai,
            r => r?,
        },
        K::Jun(a, b) => {
            atai(a, e)?;
            atai(b, e)?
        }
        K::Sanko(c, a, b) => {
            let c = atai(c, e)?.shin();
            atai(if c { a } else { b }, e)?
        }
        K::Hiku(k, x) => match *k {
            "!" => J::Bool(!atai(x, e)?.shin()),
            "void" => {
                atai(x, e)?;
                J::Nai
            }
            "typeof" => {
                let v = if let K::Na(r) = &x.k
                    && r.b.get().is_none()
                {
                    soto(&r.na).unwrap_or(J::Nai)
                } else {
                    atai(x, e)?
                };
                J::str(match &v {
                    J::Nai => "undefined",
                    J::Bool(_) => "boolean",
                    J::Num(_) => "number",
                    J::Str(_) => "string",
                    v if v.yoberu() => "function",
                    _ => "object",
                })
            }
            "delete" => {
                let (o, k) = match &x.k {
                    K::Ten(x, n, _) => (atai(x, e)?, J::Str(n.clone())),
                    K::Kagi(x, k, _) => (atai(x, e)?, atai(k, e)?),
                    _ => return Err(format!("line {ln}: delete only works on object properties")),
                };
                if let J::Obj(o) = o {
                    o.p.borrow_mut().remove(&k.moji());
                }
                J::Bool(true)
            }
            k => {
                let n = basho(ln, atai(x, e)?.suu())?;
                J::Num(match k {
                    "-" => -n,
                    "~" => !i32w(n) as f64,
                    _ => n,
                })
            }
        },
        K::Niko(k, a, b) => {
            let a = atai(a, e)?;
            match *k {
                "&&" => return if a.shin() { atai(b, e) } else { Ok(a) },
                "||" => return if a.shin() { Ok(a) } else { atai(b, e) },
                "??" => return if a.nashi() { atai(b, e) } else { Ok(a) },
                _ => {}
            }
            let b = atai(b, e)?;
            basho(ln, keisan(k, &a, &b))?
        }
        K::Kaku(k, a, b) => kaku(k, a, e, &|_, e| atai(b, e), ln)?.1,
        K::Zou(d, mae, a) => {
            let r = kaku("+", a, e, &|_, _| Ok(J::Num(*d)), ln)?;
            if *mae { r.1 } else { J::Num(r.0.suu()?) }
        }
    })
}
/// 書きかえる。(前の値, 新しい値) を返す
fn kaku(k: &str, a: &Shiki, e: &mut Vec<J>, b: &dyn Fn(&J, &mut Vec<J>) -> R<J>, ln: usize) -> R<(J, J)> {
    let zou = |mae: J, e: &mut Vec<J>| -> R<Option<(J, J)>> {
        Ok(Some(match k {
            "" => {
                let v = b(&mae, e)?;
                (mae, v)
            }
            "&&" if !mae.shin() => return Ok(None),
            "||" if mae.shin() => return Ok(None),
            "??" if !mae.nashi() => return Ok(None),
            "&&" | "||" | "??" => {
                let v = b(&mae, e)?;
                (mae, v)
            }
            k => {
                let v = b(&mae, e)?;
                let mae = if let J::Bool(b) = mae { J::Num(b as u8 as f64) } else { mae };
                let v = basho(ln, keisan(k, &mae, &v))?;
                (mae, v)
            }
        }))
    };
    match &a.k {
        K::Na(r) => {
            let mae = if k.is_empty() {
                J::Nai
            } else {
                match r.b.get() {
                    Some(b) => yomu(b, e)?,
                    None => basho(ln, soto(&r.na))?,
                }
            };
            let Some(v) = zou(mae.clone(), e)? else { return Ok((mae.clone(), mae)) };
            match r.b.get() {
                Some(b) => oku(b, v.1.clone(), e),
                None => SEKAI.with(|s| s.p.borrow_mut().insert(r.na.clone(), v.1.clone())),
            }
            Ok(v)
        }
        K::List(l) => {
            let v = b(&J::Nai, e)?;
            for (i, x) in basho(ln, narabe(&v))?.into_iter().chain(std::iter::repeat(J::Nai)).take(l.len()).enumerate() {
                kaku("", &l[i].1, e, &|_, _| Ok(x.clone()), ln)?;
            }
            Ok((J::Nai, v))
        }
        K::Ten(x, _, _) | K::Kagi(x, _, _) => {
            let x = atai(x, e)?;
            let n = match &a.k {
                K::Ten(_, n, _) => J::Str(n.clone()),
                K::Kagi(_, n, _) => atai(n, e)?,
                _ => J::Nai,
            };
            let mae = if k.is_empty() { J::Nai } else { basho(ln, toru_kagi(&x, &n))? };
            let Some(v) = zou(mae.clone(), e)? else { return Ok((mae.clone(), mae)) };
            basho(ln, ireru(&x, &n, v.1.clone()))?;
            Ok(v)
        }
        _ => Err(format!("line {ln}: this cannot be assigned to")),
    }
}
pub fn ireru(x: &J, k: &J, v: J) -> R<()> {
    match (x, k) {
        (J::Arr(a), J::Num(i)) if *i >= 0.0 && i.fract() == 0.0 => {
            let i = *i as usize;
            let mut a = a.borrow_mut();
            if i >= a.len() {
                if i > 1 << 28 {
                    return Err("the array is too large".into());
                }
                a.resize(i + 1, J::Nai)
            }
            a[i] = v
        }
        (J::Arr(a), J::Str(s)) if &**s == "length" => a.borrow_mut().resize(v.suu()? as usize, J::Nai),
        (J::Ta(t), J::Num(i)) => {
            let x = v.suu()?;
            if *i >= 0.0 && i.fract() == 0.0 {
                t.set(*i as usize, x)
            }
        }
        (J::Obj(o), k) => {
            if let Naka::Mado(m) = &o.n {
                m.ireru(&k.moji(), &v)?
            }
            o.p.borrow_mut().insert(if let J::Str(s) = k { s.clone() } else { k.moji().into() }, v)
        }
        (J::Arr(_) | J::Ta(_), J::Str(k)) if let Some(i) = suuji(k) => return ireru(x, &J::Num(i), v),
        (J::Ta(_), _) => {}
        (J::Arr(_), J::Num(i)) => return Err(format!("cannot write to array index {}", kazu_moji(*i))),
        (J::Fun(_) | J::Arr(_), _) => {
            return Err(format!("cannot add .{1} to {0}", x.moji().chars().take(20).collect::<String>(), k.moji()));
        }
        _ => return nageru(&format!("cannot change .{1} on {0}", x.moji(), k.moji())),
    }
    Ok(())
}
pub fn toru_kagi(x: &J, k: &J) -> R<J> {
    match (x, k) {
        (J::Arr(a), J::Num(i)) => {
            let a = a.borrow();
            return Ok(if *i >= 0.0 && i.fract() == 0.0 { a.get(*i as usize).cloned().unwrap_or(J::Nai) } else { J::Nai });
        }
        (J::Ta(t), J::Num(i)) => {
            return Ok(if *i >= 0.0 && *i < t.n as f64 && i.fract() == 0.0 { J::Num(t.get(*i as usize)) } else { J::Nai });
        }
        (J::Str(s), J::Num(i)) => {
            let c = if s.is_ascii() { s.as_bytes().get(*i as usize).map(|c| *c as char) } else { s.chars().nth(*i as usize) };
            return Ok(if *i >= 0.0 && i.fract() == 0.0 {
                c.map_or(J::Nai, |c| J::Str(c.encode_utf8(&mut [0; 4]).into()))
            } else {
                J::Nai
            });
        }
        _ => {}
    }
    let n = k.moji();
    if matches!(x, J::Arr(_) | J::Ta(_) | J::Str(_))
        && let Some(i) = suuji(&n)
    {
        return toru_kagi(x, &J::Num(i));
    }
    toru(x, &n)
}
fn bu_j(b: Bu) -> J {
    J::Num(b.f())
}
pub fn haba_j(h: Haba) -> J {
    hako(Naka::Haba(h), [])
}
/// 名前で中身を取る。ないものは undefined
pub fn toru(x: &J, n: &str) -> R<J> {
    Ok(match x {
        J::Nai | J::Null => return nageru(&format!("{} has no .{n}", x.moji())),
        J::Arr(a) if n == "length" => J::Num(a.borrow().len() as f64),
        J::Str(s) if n == "length" => J::Num(s.chars().map(|c| c.len_utf16()).sum::<usize>() as f64),
        J::Ta(t) => match n {
            "length" => J::Num(t.n as f64),
            "byteLength" => J::Num(t.b().len() as f64),
            "byteOffset" => J::Num(t.a as f64),
            "BYTES_PER_ELEMENT" => J::Num(Ta::haba(t.s) as f64),
            "buffer" => hako(Naka::Buf(t.b.clone()), []),
            _ => J::Nai,
        },
        J::V(v) => match &**v {
            V::Pat(p) => J::kara(&kansuu::naka(p, n).ok_or_else(|| format!("a pattern has no .{n}"))?),
            _ if n == "length" => J::Num(0.0),
            v => return Err(format!("{} has no .{n}", v.moji())),
        },
        J::Obj(o) => {
            if let Some(v) = o.p.borrow().get(n) {
                return Ok(v.clone());
            }
            match (&o.n, n) {
                (Naka::Sekai, "globalThis" | "window" | "self") => x.clone(),
                (Naka::Sekai, n) => soto(n).unwrap_or(J::Nai),
                (Naka::Chizu(m, _), "size") => J::Num(m.borrow().m.len() as f64),
                (Naka::Buf(b), "byteLength") => J::Num(b.n as f64),
                (Naka::View(_, _, n), "byteLength") => J::Num(*n as f64),
                (Naka::View(b, ..), "buffer") => hako(Naka::Buf(b.clone()), []),
                (Naka::Blob(b), "size") => J::Num(b.len() as f64),
                (Naka::Henji(s, _), "status") => J::Num(*s as f64),
                (Naka::Henji(s, _), "ok") => J::Bool((200..300).contains(s)),
                (Naka::Haba(h), "begin") => bu_j(h.0),
                (Naka::Haba(h), "end") => bu_j(h.1),
                (Naka::Haba(h), "duration") => bu_j(h.1 - h.0),
                (Naka::Haba(h), "midpoint") => bu_j(h.0 + (h.1 - h.0) / Bu(2, 1)),
                (Naka::Haba(h), "spanCycles") => {
                    let mut v = vec![];
                    let (mut a, b) = *h;
                    if a == b {
                        v.push(haba_j((a, b)))
                    }
                    while a < b {
                        let t = (a.yuka() + ICHI).min(b);
                        v.push(haba_j((a, t)));
                        a = t
                    }
                    arr(v)
                }
                (Naka::Hap(h), "whole") => h.whole.map_or(J::Nai, haba_j),
                (Naka::Hap(h), "part") => haba_j(h.part),
                (Naka::Hap(h), "value") => J::kara(&h.v),
                (Naka::Hap(h), "context") => h.fuda.clone().map_or(obj([]), |f| J::kara(&V::Obj(f))),
                (Naka::Hap(h), "duration") => h.whole.map_or(J::Nai, |w| bu_j(w.1 - w.0)),
                (Naka::Mado(m), n) => m.toru(n)?,
                _ => J::Nai,
            }
        }
        J::Fun(f) if n == "length" => J::Num(f.d.hiki.len() as f64),
        J::Soto(m) => return toru(&soto(m)?, n),
        _ => J::Nai,
    })
}
// ---------- 作る ----------
fn bytes(x: &J) -> R<Vec<u8>> {
    Ok(match x {
        J::Ta(t) => t.b().to_vec(),
        J::Str(s) => s.as_bytes().to_vec(),
        J::Obj(o) => match &o.n {
            Naka::Buf(b) => b.b().to_vec(),
            Naka::View(b, a, n) => b.b()[*a..a + n].to_vec(),
            Naka::Blob(b) | Naka::Henji(_, b) => b.to_vec(),
            _ => return Err("cannot convert this to bytes".into()),
        },
        _ => return Err("cannot convert this to bytes".into()),
    })
}
fn tane(x: &J) -> R<Haba> {
    if let J::Obj(o) = x
        && let Naka::Haba(h) = &o.n
    {
        return Ok(*h);
    }
    let g = |n: &str| -> R<Bu> { bu(&toru(x, n)?.v()) };
    Ok((g("begin")?, g("end")?))
}
fn haps(v: &J) -> R<Vec<Hap>> {
    narabe(v)?
        .iter()
        .map(|h| {
            if let J::Obj(o) = h
                && let Naka::Hap(h) = &o.n
            {
                Ok(h.clone())
            } else {
                let w = toru(h, "whole")?;
                Ok(Hap {
                    whole: if w.nashi() { None } else { Some(tane(&w)?) },
                    part: tane(&toru(h, "part")?)?,
                    v: toru(h, "value")?.v(),
                    fuda: None,
                })
            }
        })
        .collect()
}
fn hap_j(h: Hap) -> J {
    hako(Naka::Hap(h), [])
}
pub fn tsukuru(n: &str, a: &[J]) -> R<J> {
    if let Some((_, s, w)) = SHU.iter().find(|x| x.0 == n) {
        return Ok(J::Ta(Rc::new(match a.first() {
            None => Ta::new(*s, 0),
            Some(J::Num(k)) => {
                if !(0.0..=4e8).contains(k) {
                    return nageru(&format!("{n}: invalid length {k}"));
                }
                Ta::new(*s, *k as usize)
            }
            Some(J::Obj(o)) if let Naka::Buf(b) = &o.n => {
                let at = kaz(a, 1, 0.0)? as usize;
                if !at.is_multiple_of(*w) || at > b.n {
                    return nageru(&format!("{n}: misaligned start offset"));
                }
                let k = kaz(a, 2, ((b.n - at) / w) as f64)? as usize;
                if at + k * w > b.n || a.get(2).is_none() && !(b.n - at).is_multiple_of(*w) {
                    return nageru(&format!("{n}: the length does not match the buffer"));
                }
                Ta { s: *s, b: b.clone(), a: at, n: k }
            }
            Some(x) => return ta_kara(*s, &hiroi(x)?),
        })));
    }
    Ok(match n {
        "ArrayBuffer" => hako(Naka::Buf(Rc::new(Buf::new(kaz(a, 0, 0.0)? as usize))), []),
        "DataView" => {
            let J::Obj(o) = aru(a, 0) else { return nageru("DataView needs an ArrayBuffer") };
            let Naka::Buf(b) = &o.n else { return nageru("DataView needs an ArrayBuffer") };
            let at = kaz(a, 1, 0.0)? as usize;
            hako(Naka::View(b.clone(), at, kaz(a, 2, (b.n - at.min(b.n)) as f64)? as usize), [])
        }
        "Blob" => {
            let mut v = vec![];
            for x in narabe(&aru(a, 0))? {
                v.extend(bytes(&x)?)
            }
            let t = if let Some(o) = a.get(1) { toru(o, "type")? } else { J::str("") };
            hako(Naka::Blob(Rc::new(v)), [("type", t)])
        }
        "Map" | "WeakMap" | "Set" | "WeakSet" => {
            let set = n.ends_with("Set");
            let mut m = Chizu::default();
            if !aru(a, 0).nashi() {
                for x in narabe(&a[0])? {
                    if set { m.set(x, J::Nai) } else { m.set(toru_kagi(&x, &J::Num(0.0))?, toru_kagi(&x, &J::Num(1.0))?) }
                }
            }
            hako(Naka::Chizu(RefCell::new(m), set), [])
        }
        "Error" | "TypeError" | "RangeError" => {
            let o = ayamari(&a.first().map_or(String::new(), |x| x.moji()));
            ireru(&o, &J::str("name"), J::str(n))?;
            o
        }
        "Object" => a.first().cloned().unwrap_or(obj([])),
        "Array" => {
            if let [J::Num(k)] = a {
                arr(vec![J::Nai; k.max(0.0) as usize])
            } else {
                arr(a.to_vec())
            }
        }
        "RegExp" => {
            let (p, f) = (
                match &aru(a, 0) {
                    J::Obj(o) if let Naka::Re(_, s) = &o.n => s[1..s.rfind('/').unwrap()].to_string(),
                    x => x.moji(),
                },
                a.get(1).map_or(String::new(), |x| x.moji()),
            );
            hako(Naka::Re(seiki::Re::new(&p, &f)?, format!("/{p}/{f}")), [])
        }
        "Promise" => {
            let kotae = Rc::new(RefCell::new(J::Nai));
            let k = kotae.clone();
            yobu(
                &aru(a, 0),
                &[
                    dogu(move |a| {
                        k.replace(aru(a, 0));
                        Ok(J::Nai)
                    }),
                    dogu(|a| nageru_mono(aru(a, 0))),
                ],
            )?;

            kotae.borrow().clone()
        }
        "Date" => hako(Naka::Tada, [("getTime", dogu(|_| Ok(J::Num(0.0))))]),
        "TimeSpan" => haba_j((bu(&aru(a, 0).v())?, bu(&aru(a, 1).v())?)),
        "Hap" => {
            let w = aru(a, 0);
            hap_j(Hap {
                whole: if w.nashi() { None } else { Some(tane(&w)?) },
                part: tane(&aru(a, 1))?,
                v: aru(a, 2).v(),
                fuda: match aru(a, 3).v() {
                    V::Obj(o) if o.len() > 0 => Some(o),
                    _ => None,
                },
            })
        }
        "Pattern" => {
            let f = aru(a, 0);
            J::V(Rc::new(V::Pat(
                Pat::new(move |s| {
                    yobu(&f, &[obj([("span", haba_j(s)), ("controls", obj([]))])]).and_then(|v| haps(&v)).unwrap_or_else(|e| {
                        crate::pat::shippai(e);
                        vec![]
                    })
                })
                .ho(a.get(1).and_then(|x| if let J::Num(x) = x { Some(Bu::kara(*x)) } else { None })),
            )))
        }
        "OfflineAudioContext" | "AudioContext" => mado::tsukuru(n, a)?,
        n => return Err(format!("unknown constructor new {n}")),
    })
}
/// 配列や Array.from に渡せるものの中身。{ length: 数 } なら空が並ぶ
fn hiroi(x: &J) -> R<Vec<J>> {
    if let J::Obj(o) = x
        && matches!(o.n, Naka::Tada)
    {
        let n = toru(x, "length")?.suu()?;
        return (0..if n > 0.0 { n as usize } else { 0 }).map(|i| toru(x, &i.to_string())).collect::<R<_>>();
    }
    narabe(x)
}
fn ta_kara(s: Shu, v: &[J]) -> R<J> {
    let t = Ta::new(s, v.len());
    for (i, x) in v.iter().enumerate() {
        t.set(i, x.suu()?)
    }
    Ok(J::Ta(Rc::new(t)))
}
/// JavaScriptのもともとの道具
fn dougu(n: &str) -> Option<J> {
    let t = |n: &str, v: Vec<(&str, J)>| {
        let o = hako(Naka::Tsukuru(n.into()), []);
        if let J::Obj(o) = &o {
            let mut p = o.p.borrow_mut();
            for (k, x) in v {
                p.insert(k, x)
            }
        }
        Some(o)
    };
    if let Some((_, s, w)) = SHU.iter().find(|x| x.0 == n).copied() {
        return t(
            n,
            vec![
                ("BYTES_PER_ELEMENT", J::Num(w as f64)),
                ("of", dogu(move |a| ta_kara(s, a))),
                (
                    "from",
                    dogu(move |a| {
                        let x = aru(a, 0);
                        let f = aru(a, 1);
                        if f.nashi() {
                            return ta_kara(s, &hiroi(&x)?);
                        }
                        if let J::Obj(o) = &x
                            && matches!(o.n, Naka::Tada)
                        {
                            let k = toru(&x, "length")?.suu()?.max(0.0) as usize;
                            let t = Ta::new(s, k);
                            let mut f = hayai::Yobi::new(&f, 2);
                            for i in 0..k {
                                t.set(i, f.suu(&[J::Nai, J::Num(i as f64)])?)
                            }
                            return Ok(J::Ta(Rc::new(t)));
                        }
                        let v = hiroi(&x)?;
                        let t = Ta::new(s, v.len());
                        let mut f = hayai::Yobi::new(&f, 2);
                        for (i, x) in v.into_iter().enumerate() {
                            t.set(i, f.suu(&[x, J::Num(i as f64)])?)
                        }
                        Ok(J::Ta(Rc::new(t)))
                    }),
                ),
            ],
        );
    }
    fn kv(x: &J) -> R<Vec<(Rc<str>, J)>> {
        Ok(match x {
            J::Obj(o) => o.p.borrow().iter(),
            J::Arr(_) | J::Ta(_) | J::Str(_) => narabe(x)?.into_iter().enumerate().map(|(i, v)| (i.to_string().into(), v)).collect(),
            J::Nai | J::Null => return nageru("Object.… needs an object"),
            _ => vec![],
        })
    }
    match n {
        "globalThis" | "window" | "self" => Some(SEKAI.with(|s| J::Obj(s.clone()))),
        "Object" => t(
            n,
            vec![
                ("keys", dogu(|a| Ok(arr(kv(&aru(a, 0))?.into_iter().map(|x| J::Str(x.0)).collect())))),
                ("values", dogu(|a| Ok(arr(kv(&aru(a, 0))?.into_iter().map(|x| x.1).collect())))),
                ("entries", dogu(|a| Ok(arr(kv(&aru(a, 0))?.into_iter().map(|x| arr(vec![J::Str(x.0), x.1])).collect())))),
                (
                    "fromEntries",
                    dogu(|a| {
                        let o = obj([]);
                        for x in narabe(&aru(a, 0))? {
                            ireru(&o, &J::Str(toru_kagi(&x, &J::Num(0.0))?.moji().into()), toru_kagi(&x, &J::Num(1.0))?)?
                        }
                        Ok(o)
                    }),
                ),
                (
                    "assign",
                    dogu(|a| {
                        let o = aru(a, 0);
                        for x in a.iter().skip(1).filter(|x| !x.nashi()) {
                            for (k, v) in kv(x)? {
                                ireru(&o, &J::Str(k), v)?
                            }
                        }
                        Ok(o)
                    }),
                ),
                ("freeze", dogu(|a| Ok(aru(a, 0)))),
                ("create", dogu(|_| Ok(obj([])))),
                ("hasOwn", dogu(|a| keisan("in", &aru(a, 1), &aru(a, 0)))),
                ("is", dogu(|a| Ok(J::Bool(kagi(&aru(a, 0)) == kagi(&aru(a, 1)))))),
            ],
        ),
        "Array" => t(
            n,
            vec![
                ("isArray", dogu(|a| Ok(J::Bool(matches!(aru(a, 0), J::Arr(_)))))),
                ("of", dogu(|a| Ok(arr(a.to_vec())))),
                (
                    "from",
                    dogu(|a| {
                        let v = hiroi(&aru(a, 0))?;
                        let f = aru(a, 1);
                        if f.nashi() {
                            return Ok(arr(v));
                        }
                        let mut f = hayai::Yobi::new(&f, 2);
                        Ok(arr(v.into_iter().enumerate().map(|(i, v)| f.yobu(&[v, J::Num(i as f64)])).collect::<R<_>>()?))
                    }),
                ),
            ],
        ),
        "Promise" => t(
            n,
            vec![
                ("all", dogu(|a| Ok(arr(narabe(&aru(a, 0))?)))),
                (
                    "allSettled",
                    dogu(|a| {
                        Ok(arr(narabe(&aru(a, 0))?.into_iter().map(|v| obj([("status", J::str("fulfilled")), ("value", v)])).collect()))
                    }),
                ),
                ("race", dogu(|a| toru_kagi(&aru(a, 0), &J::Num(0.0)))),
                ("resolve", dogu(|a| Ok(aru(a, 0)))),
                ("reject", dogu(|a| nageru_mono(aru(a, 0)))),
            ],
        ),
        "ArrayBuffer"
        | "DataView"
        | "Blob"
        | "Map"
        | "Set"
        | "WeakMap"
        | "WeakSet"
        | "Error"
        | "TypeError"
        | "RangeError"
        | "RegExp"
        | "TimeSpan"
        | "Hap"
        | "Pattern"
        | "Function"
        | "OfflineAudioContext"
        | "AudioContext" => t(n, vec![]),
        "Date" => t(n, vec![("now", dogu(|_| Ok(J::Num(0.0))))]),
        "performance" => Some(obj([("now", dogu(|_| Ok(J::Num(0.0))))])),
        "String" => t(
            n,
            vec![
                ("()", dogu(|a| Ok(J::Str(a.first().map_or(String::new(), |x| x.moji()).into())))),
                (
                    "fromCharCode",
                    dogu(|a| {
                        Ok(J::Str(a.iter().map(|x| Ok(char::from_u32(x.suu()? as u32).unwrap_or('?'))).collect::<R<String>>()?.into()))
                    }),
                ),
            ],
        ),
        "Number" => {
            let o = J::kara(&kansuu::na(n)?);
            ireru(
                &o,
                &J::str("()"),
                dogu(|a| {
                    Ok(J::Num(match a.first() {
                        Some(x) => x.suu()?,
                        None => 0.0,
                    }))
                }),
            )
            .ok()?;
            Some(o)
        }
        "JSON" => Some(obj([
            (
                "parse",
                dogu(|a| {
                    let s = aru(a, 0).moji();
                    match json_yomu(&s) {
                        Some(v) => Ok(v),
                        None => nageru("JSON.parse: invalid JSON"),
                    }
                }),
            ),
            ("stringify", dogu(|a| Ok(json_kaku(&aru(a, 0)).map_or(J::Nai, |s| J::Str(s.into()))))),
        ])),
        "atob" => Some(dogu(|a| match buhin::b64(aru(a, 0).moji().as_bytes()) {
            Some(b) => Ok(J::Str(b.into_iter().map(|c| c as char).collect::<String>().into())),
            None => nageru("atob: invalid base64"),
        })),
        "btoa" => Some(dogu(|a| Ok(J::Str(buhin::b64_kaku(&aru(a, 0).moji().chars().map(|c| c as u32 as u8).collect::<Vec<_>>()).into())))),
        "URL" => Some(obj([
            ("createObjectURL", dogu(|a| Ok(J::Str(buhin::oku(&bytes(&aru(a, 0))?)?.into())))),
            ("revokeObjectURL", dogu(|_| Ok(J::Nai))),
        ])),
        "fetch" => Some(dogu(|a| {
            let u = aru(a, 0).moji();
            let h = if let Some(o) = a.get(1) {
                let h = toru(o, "headers")?;
                if h.nashi() {
                    h
                } else {
                    let r = toru(&h, "Range")?;
                    if r.nashi() { toru(&h, "range")? } else { r }
                }
            } else {
                J::Nai
            };
            let h = if h.nashi() { None } else { Some(h.moji()) };
            match buhin::ito_han(&u, h.as_deref()) {
                Ok(b) => Ok(hako(Naka::Henji(if h.is_some() { 206 } else { 200 }, Rc::new(b)), [])),
                Err(e) => nageru(&format!("fetch: {e}")),
            }
        })),
        "setTimeout" | "queueMicrotask" | "requestAnimationFrame" => Some(dogu(|a| {
            if !MATSU.replace(true) {
                let r = yobu(&aru(a, 0), &[]);
                MATSU.set(false);
                r?;
            }
            Ok(J::Num(0.0))
        })),
        "setInterval" | "clearInterval" | "clearTimeout" | "cancelAnimationFrame" => Some(dogu(|_| Ok(J::Num(0.0)))),
        "structuredClone" => Some(dogu(|a| Ok(J::kara(&aru(a, 0).v())))),
        "getAudioContext" => Some(dogu(|_| mado::tsukuru("AudioContext", &[]))),
        "getSuperdoughAudioController" => Some(dogu(|_| Ok(mado::seigyo()))),
        _ => None,
    }
}
fn json_kaku(x: &J) -> Option<String> {
    Some(match x {
        J::Nai => return None,
        J::Num(x) if !x.is_finite() => "null".into(),
        J::Null | J::Bool(_) | J::Num(_) => x.moji(),
        J::Str(s) => jmoji(s),
        J::Arr(_) => format!("[{}]", narabe(x).ok()?.iter().map(|x| json_kaku(x).unwrap_or("null".into())).collect::<Vec<_>>().join(",")),
        J::Ta(t) => {
            format!("{{{}}}", t.vec().iter().enumerate().map(|(i, x)| format!("\"{i}\":{}", kazu_moji(*x))).collect::<Vec<_>>().join(","))
        }
        J::Obj(o) => format!(
            "{{{}}}",
            o.p.borrow().iter().iter().filter_map(|(k, v)| Some(format!("{}:{}", jmoji(k), json_kaku(v)?))).collect::<Vec<_>>().join(",")
        ),
        J::V(v) if matches!(**v, V::Pat(_)) => "{}".into(),
        _ => return None,
    })
}
/// samples の一覧などの JSON を読む
pub fn json(t: &str) -> R<V> {
    json_yomu(t.trim_start_matches('\u{feff}')).map(|v| v.v()).ok_or("invalid JSON".into())
}
fn json_yomu(s: &str) -> Option<J> {
    fn yomu(c: &[u8], i: &mut usize) -> Option<J> {
        let kuu = |i: &mut usize| {
            while c.get(*i).is_some_and(|x| x.is_ascii_whitespace()) {
                *i += 1
            }
        };
        kuu(i);
        let r = match *c.get(*i)? {
            b'"' => {
                let mut o = vec![];
                *i += 1;
                loop {
                    match *c.get(*i)? {
                        b'"' => break,
                        b'\\' => {
                            *i += 1;
                            match *c.get(*i)? {
                                b'n' => o.push(b'\n'),
                                b't' => o.push(b'\t'),
                                b'r' => o.push(b'\r'),
                                b'b' => o.push(8),
                                b'f' => o.push(12),
                                b'u' => {
                                    let h = |a: usize| u32::from_str_radix(std::str::from_utf8(c.get(a..a + 4)?).ok()?, 16).ok();
                                    let mut x = h(*i + 1)?;
                                    *i += 4;
                                    if (0xd800..0xdc00).contains(&x) {
                                        x = 0x10000 + ((x - 0xd800) << 10) + (h(*i + 3)? - 0xdc00);
                                        *i += 6
                                    }
                                    o.extend(char::from_u32(x)?.to_string().bytes())
                                }
                                x => o.push(x),
                            }
                        }
                        x => o.push(x),
                    }
                    *i += 1
                }
                *i += 1;
                J::Str(String::from_utf8(o).ok()?.into())
            }
            b'[' => {
                *i += 1;
                let mut v = vec![];
                loop {
                    kuu(i);
                    if c.get(*i) == Some(&b']') {
                        *i += 1;
                        break;
                    }
                    if !v.is_empty() {
                        if c.get(*i) != Some(&b',') {
                            return None;
                        }
                        *i += 1
                    }
                    v.push(yomu(c, i)?)
                }
                arr(v)
            }
            b'{' => {
                *i += 1;
                let mut h = Hyou::default();
                let mut n = 0;
                loop {
                    kuu(i);
                    if c.get(*i) == Some(&b'}') {
                        *i += 1;
                        break;
                    }
                    if n > 0 {
                        if c.get(*i) != Some(&b',') {
                            return None;
                        }
                        *i += 1
                    }
                    n += 1;
                    let J::Str(k) = yomu(c, i)? else { return None };
                    kuu(i);
                    if c.get(*i) != Some(&b':') {
                        return None;
                    }
                    *i += 1;
                    h.insert(k, yomu(c, i)?)
                }
                J::Obj(Rc::new(O { p: RefCell::new(h), n: Naka::Tada }))
            }
            _ => {
                let a = *i;
                while c.get(*i).is_some_and(|x| !b",]}: \n\t\r".contains(x)) {
                    *i += 1
                }
                match &c[a..*i] {
                    b"true" => J::Bool(true),
                    b"false" => J::Bool(false),
                    b"null" => J::Null,
                    w => J::Num(std::str::from_utf8(w).ok()?.parse().ok()?),
                }
            }
        };
        Some(r)
    }
    let c = s.as_bytes();
    let mut i = 0;
    let v = yomu(c, &mut i)?;
    if c[i..].iter().all(|x| x.is_ascii_whitespace()) { Some(v) } else { None }
}
// ---------- メソッド ----------
pub fn method(x: &J, n: &str, a: &[J]) -> R<J> {
    match x {
        J::Obj(o) => {
            let g = o.p.borrow().get(n).cloned();
            if let Some(g) = g {
                return yobu(&g, a);
            }
            if let Some(v) = obj_method(x, o, n, a)? {
                return Ok(v);
            }
        }
        J::Arr(_) | J::Ta(_) => {
            if let Some(v) = arr_method(x, n, a)? {
                return Ok(v);
            }
        }
        J::Str(s) => {
            if let Some(v) = str_method(s, n, a)? {
                return Ok(v);
            }
        }
        J::Nai | J::Null => return nageru(&format!("{} has no .{n}()", x.moji())),
        J::V(v) => {
            if let V::Pat(p) = &**v {
                match n {
                    "query" => {
                        let s = tane(&toru(&aru(a, 0), "span")?)?;
                        return Ok(arr(p.kiku(s.0, s.1).into_iter().map(hap_j).collect()));
                    }
                    "queryArc" => return Ok(arr(p.kiku(bu(&aru(a, 0).v())?, bu(&aru(a, 1).v())?).into_iter().map(hap_j).collect())),
                    _ => {}
                }
            }
        }
        J::Fun(_) | J::Dogu(_) => match n {
            "call" => return yobu(x, a.get(1..).unwrap_or(&[])),
            "apply" => return yobu(x, &if aru(a, 1).nashi() { vec![] } else { narabe(&a[1])? }),
            "bind" => {
                let (f, m) = (x.clone(), a.get(1..).unwrap_or(&[]).to_vec());
                return Ok(dogu(move |a| yobu(&f, &[&m[..], a].concat())));
            }
            _ => {}
        },
        J::Soto(m) => return method(&soto(m)?, n, a),
        _ => {}
    }
    match n {
        "then" => {
            let f = aru(a, 0);
            return if f.nashi() { Ok(x.clone()) } else { yobu(&f, std::slice::from_ref(x)) };
        }
        "catch" if !matches!(x, J::V(_)) => return Ok(x.clone()),
        "finally" => {
            yobu(&aru(a, 0), &[])?;
            return Ok(x.clone());
        }
        "toString" if !matches!(x, J::V(_)) && a.is_empty() => return Ok(J::Str(x.moji().into())),
        _ => {}
    }
    if let J::Arr(_) | J::Ta(_) | J::Obj(_) = x {
        return Err(format!("{} has no .{n}() (not supported yet, or a typo)", x.moji().chars().take(60).collect::<String>()));
    }
    Ok(J::kara(&kansuu::method(&x.v(), n, &vs(a))?))
}
fn obj_method(x: &J, o: &Rc<O>, n: &str, a: &[J]) -> R<Option<J>> {
    let bb = |b: &Buf, at: usize, k: usize, i: f64| -> R<usize> {
        if i >= 0.0 && i as usize + k <= b.n - at { Ok(at + i as usize) } else { nageru("access outside the DataView") }
    };
    Ok(Some(match (&o.n, n) {
        (Naka::Chizu(m, _), "get") => m.borrow().get(&aru(a, 0)).unwrap_or(J::Nai),
        (Naka::Chizu(m, _), "has") => J::Bool(m.borrow().m.contains_key(&kagi(&aru(a, 0)))),
        (Naka::Chizu(m, false), "set") => {
            m.borrow_mut().set(aru(a, 0), aru(a, 1));
            x.clone()
        }
        (Naka::Chizu(m, true), "add") => {
            m.borrow_mut().set(aru(a, 0), J::Nai);
            x.clone()
        }
        (Naka::Chizu(m, _), "delete") => J::Bool(m.borrow_mut().kesu(&aru(a, 0))),
        (Naka::Chizu(m, _), "clear") => {
            *m.borrow_mut() = Chizu::default();
            J::Nai
        }
        (Naka::Chizu(m, s), "keys" | "values" | "entries") => {
            let z = m.borrow().zenbu();
            arr(z
                .into_iter()
                .map(|(k, v)| match n {
                    "keys" => k,
                    "values" => {
                        if *s {
                            k
                        } else {
                            v
                        }
                    }
                    _ => arr(vec![k.clone(), if *s { k } else { v }]),
                })
                .collect())
        }
        (Naka::Chizu(m, s), "forEach") => {
            let z = m.borrow().zenbu();
            for (k, v) in z {
                yobu(&aru(a, 0), &[if *s { k.clone() } else { v }, k, x.clone()])?;
            }
            J::Nai
        }
        (Naka::Buf(b), "slice") => {
            let (p, q) = (kiri(a, 0, 0, b.n)?, kiri(a, 1, b.n, b.n)?);
            hako(Naka::Buf(Buf::kara(&b.b()[p..q.max(p)])), [])
        }
        (Naka::View(b, at, _), n) if n.starts_with("set") || n.starts_with("get") => {
            let kaku = n.starts_with("set");
            let le = aru(a, if kaku { 2 } else { 1 }).shin();
            let i = kaz(a, 0, 0.0)?;
            let w = match &n[3..] {
                "Int8" | "Uint8" => 1,
                "Int16" | "Uint16" => 2,
                "Int32" | "Uint32" | "Float32" => 4,
                "Float64" => 8,
                _ => return Ok(None),
            };
            let p = bb(b, *at, w, i)?;
            if kaku {
                let v = aru(a, 1).suu()?;
                let mut q = match &n[3..] {
                    "Int8" | "Uint8" => vec![i32w(v) as u8],
                    "Int16" | "Uint16" => (i32w(v) as u16).to_le_bytes().to_vec(),
                    "Int32" | "Uint32" => i32w(v).to_le_bytes().to_vec(),
                    "Float32" => (v as f32).to_le_bytes().to_vec(),
                    _ => v.to_le_bytes().to_vec(),
                };
                if !le {
                    q.reverse()
                }
                b.oku(p, &q);
                J::Nai
            } else {
                let mut q = [0u8; 8];
                q[..w].copy_from_slice(&b.b()[p..p + w]);
                if !le {
                    q[..w].reverse()
                }
                J::Num(match &n[3..] {
                    "Int8" => q[0] as i8 as f64,
                    "Uint8" => q[0] as f64,
                    "Int16" => i16::from_le_bytes([q[0], q[1]]) as f64,
                    "Uint16" => u16::from_le_bytes([q[0], q[1]]) as f64,
                    "Int32" => i32::from_le_bytes(q[..4].try_into().unwrap()) as f64,
                    "Uint32" => u32::from_le_bytes(q[..4].try_into().unwrap()) as f64,
                    "Float32" => f32::from_le_bytes(q[..4].try_into().unwrap()) as f64,
                    _ => f64::from_le_bytes(q),
                })
            }
        }
        (Naka::Henji(_, b) | Naka::Blob(b), "arrayBuffer") => hako(Naka::Buf(Buf::kara(b)), []),
        (Naka::Henji(_, b) | Naka::Blob(b), "text") => J::Str(String::from_utf8_lossy(b).into()),
        (Naka::Henji(_, b), "json") => match json_yomu(&String::from_utf8_lossy(b)) {
            Some(v) => v,
            None => return nageru("json: invalid JSON"),
        },
        (Naka::Henji(_, b), "blob") => hako(Naka::Blob(b.clone()), []),
        (Naka::Haba(h), "intersection") => {
            let q = tane(&aru(a, 0))?;
            let (s, e) = (h.0.max(q.0), h.1.min(q.1));
            if s > e || s == e && (s == h.1 && h.0 < h.1 || s == q.1 && q.0 < q.1) { J::Nai } else { haba_j((s, e)) }
        }
        (Naka::Haba(h), "withTime") => haba_j((bu(&yobu(&aru(a, 0), &[bu_j(h.0)])?.v())?, bu(&yobu(&aru(a, 0), &[bu_j(h.1)])?.v())?)),
        (Naka::Haba(h), "equals") => J::Bool(tane(&aru(a, 0))? == *h),
        (Naka::Hap(h), "hasOnset") => J::Bool(h.whole.is_some_and(|w| w.0 == h.part.0)),
        (Naka::Hap(h), "wholeOrPart") => haba_j(h.whole.unwrap_or(h.part)),
        (Naka::Hap(h), "withValue") => {
            let v = yobu(&aru(a, 0), &[J::kara(&h.v)])?.v();
            hap_j(Hap { v, ..h.clone() })
        }
        (Naka::Re(r, _), "test") => J::Bool(r.sagasu(&aru(a, 0).moji().chars().collect::<Vec<_>>(), 0).is_some()),
        (Naka::Re(..), "exec") => str_method(&aru(a, 0).moji().into(), "match", std::slice::from_ref(x))?.unwrap(),
        (Naka::Mado(m), n) => return m.yobu(x, n, a),
        (_, "hasOwnProperty") => J::Bool(o.p.borrow().get(&aru(a, 0).moji()).is_some()),
        _ => return Ok(None),
    }))
}
fn str_method(s: &Rc<str>, n: &str, a: &[J]) -> R<Option<J>> {
    let re = if let Some(J::Obj(o)) = a.first()
        && let Naka::Re(..) = &o.n
    {
        Some(o.clone())
    } else {
        None
    };
    let c = || s.chars().collect::<Vec<char>>();
    let m = |c: &[char]| J::Str(c.iter().collect::<String>().into());
    Ok(Some(match n {
        "charCodeAt" | "codePointAt" => {
            let i = kaz(a, 0, 0.0)?;
            let q = if i < 0.0 {
                None
            } else if s.is_ascii() {
                s.as_bytes().get(i as usize).map(|c| *c as u32)
            } else {
                s.chars().nth(i as usize).map(|c| c as u32)
            };
            q.map_or(if n == "charCodeAt" { J::Num(f64::NAN) } else { J::Nai }, |c| J::Num(c as f64))
        }
        "replace" | "replaceAll" if re.is_some() || a.get(1).is_some_and(|x| x.yoberu()) => {
            let c = c();
            let r = re.as_ref().map(|o| if let Naka::Re(r, _) = &o.n { r } else { unreachable!() });
            let moto = seiki::Re::moji(&aru(a, 0).moji());
            let r = r.unwrap_or(&moto);
            let zen = r.g || re.is_none() && n == "replaceAll";
            let (mut o, mut i, mut mae) = (String::new(), 0, 0);
            while i <= c.len()
                && let Some(t) = r.sagasu(&c, i)
            {
                let (p, q) = t[0].unwrap();
                o.extend(&c[mae..p]);
                let g = |k: usize| t.get(k).copied().flatten().map(|(p, q)| c[p..q].iter().collect::<String>());
                if a[1].yoberu() {
                    let mut h: Vec<J> = (0..t.len()).map(|k| g(k).map_or(J::Nai, |s| J::Str(s.into()))).collect();
                    h.push(J::Num(p as f64));
                    h.push(J::Str(s.clone()));
                    o += &yobu(&a[1], &h)?.moji()
                } else {
                    let w: Vec<char> = aru(a, 1).moji().chars().collect();
                    let mut j = 0;
                    while j < w.len() {
                        if w[j] == '$'
                            && let Some(d) = w.get(j + 1)
                        {
                            if *d == '$' {
                                o.push('$');
                                j += 2;
                                continue;
                            }
                            if *d == '&' {
                                o += &g(0).unwrap();
                                j += 2;
                                continue;
                            }
                            if let Some(k) = d.to_digit(10)
                                && (1..t.len()).contains(&(k as usize))
                            {
                                o += &g(k as usize).unwrap_or_default();
                                j += 2;
                                continue;
                            }
                        }
                        o.push(w[j]);
                        j += 1
                    }
                }
                mae = q;
                i = if q == p { q + 1 } else { q };
                if !zen {
                    break;
                }
            }
            o.extend(&c[mae.min(c.len())..]);
            J::Str(o.into())
        }
        "split"
            if let Some(o) = &re
                && let Naka::Re(r, _) = &o.n =>
        {
            let c = c();
            let (mut v, mut i, mut mae) = (vec![], 0, 0);
            while i < c.len()
                && let Some(t) = r.sagasu(&c, i)
            {
                let (p, q) = t[0].unwrap();
                if p >= c.len() {
                    break;
                }
                if q == p && p == mae {
                    i = p + 1;
                    if i >= c.len() {
                        break;
                    }
                    let Some(t) = r.sagasu(&c, i) else { break };
                    let (p, _) = t[0].unwrap();
                    if p >= c.len() {
                        break;
                    }
                    v.push(m(&c[mae..p]));
                    mae = p;
                    i = p;
                    continue;
                }
                v.push(m(&c[mae..p]));
                v.extend((1..t.len()).map(|k| t[k].map_or(J::Nai, |(p, q)| m(&c[p..q]))));
                mae = q;
                i = q.max(p + 1)
            }
            v.push(m(&c[mae..]));
            arr(v)
        }
        "match" | "matchAll" | "search" => {
            let c = c();
            let moto = seiki::Re::new(&aru(a, 0).moji(), if n == "matchAll" { "g" } else { "" });
            let r = match &re {
                Some(o) => {
                    if let Naka::Re(r, _) = &o.n {
                        r
                    } else {
                        unreachable!()
                    }
                }
                None => match &moto {
                    Ok(r) => r,
                    Err(e) => return Err(e.clone()),
                },
            };
            let kumi = |t: &seiki::Atari| t.iter().map(|x| x.map_or(J::Nai, |(p, q)| m(&c[p..q]))).collect::<Vec<_>>();
            if n == "search" {
                return Ok(Some(J::Num(r.sagasu(&c, 0).map_or(-1.0, |t| t[0].unwrap().0 as f64))));
            }
            if !r.g {
                return Ok(Some(r.sagasu(&c, 0).map_or(J::Null, |t| arr(kumi(&t)))));
            }
            let (mut v, mut i) = (vec![], 0);
            while i <= c.len()
                && let Some(t) = r.sagasu(&c, i)
            {
                let (p, q) = t[0].unwrap();
                v.push(if n == "match" { m(&c[p..q]) } else { arr(kumi(&t)) });
                i = if q == p { q + 1 } else { q }
            }
            if v.is_empty() && n == "match" { J::Null } else { arr(v) }
        }
        "indexOf" | "lastIndexOf" if n == "lastIndexOf" || a.len() > 1 => {
            let (c, k) = (c(), aru(a, 0).moji().chars().collect::<Vec<_>>());
            let f = |i: &usize| c[*i..].starts_with(&k);
            let ue = (c.len() + 1).saturating_sub(k.len());
            J::Num(if n == "indexOf" { (kiri(a, 1, 0, c.len())?..ue).find(f) } else { (0..ue).rev().find(f) }.map_or(-1.0, |i| i as f64))
        }
        "slice" | "substring" | "substr" if s.is_ascii() => {
            let l = s.len();
            let (p, q) = match n {
                "slice" => (kiri(a, 0, 0, l)?, kiri(a, 1, l, l)?),
                "substr" => {
                    let p = kiri(a, 0, 0, l)?;
                    (p, (p + kaz(a, 1, l as f64)?.max(0.0) as usize).min(l))
                }
                _ => {
                    let g = |i: usize, d: usize| kaz(a, i, d as f64).map(|x| x.max(0.0).min(l as f64) as usize);
                    let (p, q) = (g(0, 0)?, g(1, l)?);
                    (p.min(q), p.max(q))
                }
            };
            J::Str(s[p..q.max(p)].into())
        }
        "localeCompare" => {
            let o = aru(a, 0).moji();
            J::Num(match (**s).cmp(&*o) {
                std::cmp::Ordering::Less => -1.0,
                std::cmp::Ordering::Equal => 0.0,
                _ => 1.0,
            })
        }
        "trimStart" => J::str(s.trim_start()),
        "trimEnd" => J::str(s.trim_end()),
        _ => return Ok(None),
    }))
}
/// 配列と波形の配列で同じもの
fn arr_method(x: &J, n: &str, a: &[J]) -> R<Option<J>> {
    let nagasa = || match x {
        J::Arr(v) => v.borrow().len(),
        J::Ta(t) => t.n,
        _ => 0,
    };
    let g = |i: usize| match x {
        J::Arr(v) => v.borrow().get(i).cloned().unwrap_or(J::Nai),
        J::Ta(t) if i < t.n => J::Num(t.get(i)),
        _ => J::Nai,
    };
    let l = nagasa();
    let onaji = |v: Vec<J>| -> R<J> { if let J::Ta(t) = x { ta_kara(t.s, &v) } else { Ok(arr(v)) } };
    let f = |i: usize| -> R<hayai::Yobi> {
        let f = aru(a, 0);
        if !f.yoberu() {
            return nageru(&format!(".{n}() needs a function"));
        }
        Ok(hayai::Yobi::new(&f, i))
    };
    Ok(Some(match n {
        "map" if let J::Ta(t) = x => {
            let mut f = f(3)?;
            let o = Ta::new(t.s, l);
            for i in 0..l {
                o.set(i, f.suu(&[g(i), J::Num(i as f64), x.clone()])?)
            }
            J::Ta(Rc::new(o))
        }
        "map" | "flatMap" | "filter" | "forEach" | "find" | "findIndex" | "some" | "every" | "findLast" | "findLastIndex" => {
            let mut f = f(3)?;
            let mut o = vec![];
            let ushiro = n.starts_with("findLast");
            for i in 0..l {
                let i = if ushiro { l - 1 - i } else { i };
                let v = g(i);
                let q = f.yobu(&[v.clone(), J::Num(i as f64), x.clone()])?;
                match n {
                    "map" => o.push(q),
                    "flatMap" => {
                        if let J::Arr(q) = &q {
                            o.extend(q.borrow().iter().cloned())
                        } else {
                            o.push(q)
                        }
                    }
                    "filter" => {
                        if q.shin() {
                            o.push(v)
                        }
                    }
                    "find" | "findLast" => {
                        if q.shin() {
                            return Ok(Some(v));
                        }
                    }
                    "findIndex" | "findLastIndex" => {
                        if q.shin() {
                            return Ok(Some(J::Num(i as f64)));
                        }
                    }
                    "some" => {
                        if q.shin() {
                            return Ok(Some(J::Bool(true)));
                        }
                    }
                    "every" if !q.shin() => {
                        return Ok(Some(J::Bool(false)));
                    }
                    _ => {}
                }
            }
            match n {
                "find" | "findLast" | "forEach" => J::Nai,
                "findIndex" | "findLastIndex" => J::Num(-1.0),
                "some" => J::Bool(false),
                "every" => J::Bool(true),
                _ => onaji(o)?,
            }
        }
        "reduce" | "reduceRight" => {
            let mut f = f(4)?;
            let migi = n == "reduceRight";
            let at = |i: usize| if migi { l - 1 - i } else { i };
            let (mut s, h) = match a.get(1) {
                Some(v) => (v.clone(), 0),
                None if l == 0 => return nageru("cannot reduce an empty array"),
                None => (g(at(0)), 1),
            };
            for i in h..l {
                s = f.yobu(&[s, g(at(i)), J::Num(at(i) as f64), x.clone()])?
            }
            s
        }
        "includes" => {
            let q = aru(a, 0);
            J::Bool((0..l).any(|i| kagi(&g(i)) == kagi(&q)))
        }
        "indexOf" => {
            let q = aru(a, 0);
            J::Num((kiri(a, 1, 0, l)?..l).find(|i| g(*i).onaji(&q)).map_or(-1.0, |i| i as f64))
        }
        "lastIndexOf" => {
            let q = aru(a, 0);
            J::Num((0..l).rev().find(|i| g(*i).onaji(&q)).map_or(-1.0, |i| i as f64))
        }
        "join" => {
            let k = if aru(a, 0).nashi() { ",".into() } else { a[0].moji() };
            J::Str(
                (0..l)
                    .map(|i| {
                        let v = g(i);
                        if v.nashi() { String::new() } else { v.moji() }
                    })
                    .collect::<Vec<_>>()
                    .join(&k)
                    .into(),
            )
        }
        "slice" => {
            let (p, q) = (kiri(a, 0, 0, l)?, kiri(a, 1, l, l)?);
            let q = q.max(p);
            match x {
                J::Ta(t) => {
                    let w = Ta::haba(t.s);
                    J::Ta(Rc::new(Ta { s: t.s, b: Buf::kara(&t.b()[p * w..q * w]), a: 0, n: q - p }))
                }
                J::Arr(v) => arr(v.borrow()[p..q].to_vec()),
                _ => J::Nai,
            }
        }
        "at" => {
            let i = kaz(a, 0, 0.0)?;
            let i = if i < 0.0 { i + l as f64 } else { i };
            if i < 0.0 { J::Nai } else { g(i as usize) }
        }
        "keys" => arr((0..l).map(|i| J::Num(i as f64)).collect()),
        "values" => arr(narabe(x)?),
        "entries" => arr((0..l).map(|i| arr(vec![J::Num(i as f64), g(i)])).collect()),
        "toReversed" => onaji((0..l).rev().map(g).collect())?,
        "with" => {
            let mut v = narabe(x)?;
            let i = kaz(a, 0, 0.0)?;
            let i = if i < 0.0 { i + l as f64 } else { i } as usize;
            if i >= l {
                return nageru("with: index out of range");
            }
            v[i] = aru(a, 1);
            onaji(v)?
        }
        "sort" | "toSorted" => {
            let mut v = narabe(x)?;
            let f = aru(a, 0);
            if f.nashi() {
                if let J::Ta(_) = x {
                    v.sort_by(|p, q| p.suu().unwrap().total_cmp(&q.suu().unwrap()))
                } else {
                    let mut w: Vec<(String, J)> = v.into_iter().map(|x| (x.moji(), x)).collect();
                    w.sort_by(|p, q| p.0.encode_utf16().cmp(q.0.encode_utf16()));
                    v = w.into_iter().map(|x| x.1).collect()
                }
            } else {
                let mut f = hayai::Yobi::new(&f, 2);
                let mut e = None;
                naraberu(&mut v, &mut |p, q| match f.suu(&[p.clone(), q.clone()]) {
                    Ok(x) => x <= 0.0 || x.is_nan(),
                    Err(x) => {
                        e.get_or_insert(x);
                        true
                    }
                });
                if let Some(e) = e {
                    return Err(e);
                }
            }
            if n == "toSorted" {
                onaji(v)?
            } else {
                modosu(x, v)?;
                x.clone()
            }
        }
        "reverse" => {
            modosu(x, (0..l).rev().map(g).collect())?;
            x.clone()
        }
        "fill" => {
            let (v, p, q) = (aru(a, 0), kiri(a, 1, 0, l)?, kiri(a, 2, l, l)?);
            match x {
                J::Ta(t) => {
                    let v = v.suu()?;
                    for i in p..q {
                        t.set(i, v)
                    }
                }
                J::Arr(w) => {
                    for i in p..q {
                        w.borrow_mut()[i] = v.clone()
                    }
                }
                _ => {}
            }
            x.clone()
        }
        "set" if let J::Ta(t) = x => {
            let at = kaz(a, 1, 0.0)? as usize;
            let v = match aru(a, 0) {
                J::Ta(s) => s.vec(),
                v => hiroi(&v)?.iter().map(|x| x.suu()).collect::<R<_>>()?,
            };
            if at + v.len() > l {
                return nageru("set: the source does not fit");
            }
            for (i, x) in v.into_iter().enumerate() {
                t.set(at + i, x)
            }
            J::Nai
        }
        "subarray" if let J::Ta(t) = x => {
            let (p, q) = (kiri(a, 0, 0, l)?, kiri(a, 1, l, l)?);
            J::Ta(Rc::new(Ta { s: t.s, b: t.b.clone(), a: t.a + p * Ta::haba(t.s), n: q.max(p) - p }))
        }
        _ => {
            let J::Arr(v) = x else { return Ok(None) };
            match n {
                "push" => {
                    v.borrow_mut().extend(a.iter().cloned());
                    J::Num(v.borrow().len() as f64)
                }
                "pop" => v.borrow_mut().pop().unwrap_or(J::Nai),
                "shift" => {
                    if l == 0 {
                        J::Nai
                    } else {
                        v.borrow_mut().remove(0)
                    }
                }
                "unshift" => {
                    v.borrow_mut().splice(0..0, a.iter().cloned());
                    J::Num(v.borrow().len() as f64)
                }
                "splice" | "toSpliced" => {
                    let p = kiri(a, 0, 0, l)?;
                    let k = if a.len() < 2 { l - p } else { kaz(a, 1, 0.0)?.clamp(0.0, (l - p) as f64) as usize };
                    if n == "toSpliced" {
                        let mut w = v.borrow().clone();
                        w.splice(p..p + k, a.iter().skip(2).cloned());
                        arr(w)
                    } else {
                        let o = v.borrow_mut().splice(p..p + k, a.iter().skip(2).cloned()).collect();
                        arr(o)
                    }
                }
                "concat" => {
                    let mut o = v.borrow().clone();
                    for x in a {
                        if let J::Arr(q) = x { o.extend(q.borrow().iter().cloned()) } else { o.push(x.clone()) }
                    }
                    arr(o)
                }
                "flat" => {
                    fn hira(v: &[J], d: f64, o: &mut Vec<J>) {
                        for x in v {
                            if let J::Arr(q) = x
                                && d >= 1.0
                            {
                                hira(&q.borrow(), d - 1.0, o)
                            } else {
                                o.push(x.clone())
                            }
                        }
                    }
                    let mut o = vec![];
                    hira(&v.borrow(), kaz(a, 0, 1.0)?, &mut o);
                    arr(o)
                }
                _ => return Ok(None),
            }
        }
    }))
}
fn modosu(x: &J, v: Vec<J>) -> R<()> {
    match x {
        J::Arr(a) => {
            a.replace(v);
        }
        J::Ta(t) => {
            for (i, x) in v.iter().enumerate() {
                t.set(i, x.suu()?)
            }
        }
        _ => {}
    }
    Ok(())
}
/// 並べかえ(同じものは順番を守る)。比べ方がおかしくても止まらない
fn naraberu(v: &mut Vec<J>, saki: &mut dyn FnMut(&J, &J) -> bool) {
    if v.len() < 2 {
        return;
    }
    let mut b = v.split_off(v.len() / 2);
    naraberu(v, saki);
    naraberu(&mut b, saki);
    let mut o = Vec::with_capacity(v.len() + b.len());
    let (mut p, mut q) = (std::mem::take(v).into_iter().peekable(), b.into_iter().peekable());
    loop {
        match (p.peek(), q.peek()) {
            (Some(x), Some(y)) => {
                if saki(x, y) {
                    o.extend(p.next())
                } else {
                    o.extend(q.next())
                }
            }
            (Some(_), _) => o.extend(p.next()),
            (_, Some(_)) => o.extend(q.next()),
            _ => break,
        }
    }
    *v = o
}
// ---------- 計算した答えを取っておく ----------
#[path = "kei.rs"]
mod kei;
// ---------- 入口 ----------
/// 譜面の中で作った名前
pub struct Env {
    na: HashMap<String, Rc<Basho>>,
    e: Vec<J>,
}
impl Env {
    pub fn mieru(&self, n: &str) -> Option<V> {
        self.na.get(n).and_then(|b| yomu(b, &self.e).ok()).map(|j| j.v())
    }
}
/// ファイルを読んで動かす。最後の式の値と、できた名前の表を返す
pub fn hashiru(src: &str) -> R<(V, Env)> {
    let (v, e) = hashiru_j(src)?;
    Ok((v.v(), e))
}
fn hashiru_j(src: &str) -> R<(J, Env)> {
    let mut p = P::new(src)?;
    let v = p.zenbu()?;
    let (na, n) = p.shimeru();
    let mut e = vec![J::Nai; n];
    atarashii(&na.values().cloned().collect(), &mut e);
    let mut last = J::Nai;
    for b in &v {
        if let Bun::Shiki(s) = b {
            last = atai(s, &mut e)?
        } else {
            bun(b, &mut e)?;
        }
    }
    Ok((last, Env { na, e }))
}
/// 新しい譜面を読む前に、globalThis に置いたものと乱数を最初に戻す
pub fn hajime() {
    SEKAI.with(|s| *s.p.borrow_mut() = Hyou::default());
    SAGASHITA.with_borrow_mut(|s| s.clear());
    RAN.set(TANE);
    mado::hajime()
}
/// bytebeat の式を、t を渡すと答えが返る関数にする
pub fn shiki(src: &str) -> R<impl FnMut(f64) -> f64> {
    let f = hashiru_j(&format!("const sinf = (x) => Math.sin(x * Math.PI / 128), cosf = (x) => Math.cos(x * Math.PI / 128), tanf = (x) => Math.tan(x * Math.PI / 128);\n(t) => ({})", P::bytebeat(src)?))?.0;
    yobu(&f, &[J::Num(1.0)])?;
    let mut f = hayai::Yobi::new(&f, 1);
    Ok(move |t: f64| f.suu(&[J::Num(t)]).unwrap_or(0.0))
}
