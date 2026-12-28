//! Runs the score's script: assignment, loops, mutable arrays and objects, and typed arrays, with the same answers as JavaScript
//! await finishes on the spot. Math.random gives the same sequence every time and the clock is always 0. Results of heavy functions are kept in cache/memo
use crate::{
    assets, fastvm, functions,
    js::*,
    params::text as jtext,
    pattern::{Frac, Hap, ONE, Pat, Span},
    regex, webaudio,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::{Hash, Hasher},
    rc::Rc,
};
pub type Native = Rc<dyn Fn(&[J]) -> R<J>>;
/// A JavaScript value. Box1 is a variable shared with inner functions, Outer an outer name that has not been looked up yet
#[derive(Clone, Default)]
pub enum J {
    #[default]
    Undef,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Arr(Rc<RefCell<Vec<J>>>),
    Obj(Rc<O>),
    TypedArray(Rc<TypedArray>),
    Func(Rc<Func>),
    Native(Native),
    V(Rc<V>),
    Box1(Rc<RefCell<J>>),
    Outer(Rc<str>),
}
/// An object. p = properties, n = what it really is, if it is something special
#[derive(Default)]
pub struct O {
    pub p: RefCell<FnSpec>,
    pub n: Inner,
}
#[derive(Default)]
pub enum Inner {
    #[default]
    Plain,
    Global,
    JsMap(RefCell<JsMap>, bool),
    ErrorObj,
    Construct(Rc<str>),
    Buf(Rc<Buf>),
    View(Rc<Buf>, usize, usize),
    Blob(Rc<Vec<u8>>),
    ByteReply(u16, Rc<Vec<u8>>),
    Hap(Hap),
    Span(Span),
    Re(regex::Re, String),
    AudioObj(webaudio::AudioObj),
}
/// A table of names in insertion order. Builds an index once it gets large
#[derive(Default, Clone)]
pub struct FnSpec {
    v: Vec<(Rc<str>, J)>,
    m: HashMap<Rc<str>, usize>,
}
impl FnSpec {
    fn find_index(&self, k: &str) -> Option<usize> {
        if self.v.len() > 12 { self.m.get(k).copied() } else { self.v.iter().position(|x| &*x.0 == k) }
    }
    pub fn get(&self, k: &str) -> Option<&J> {
        self.find_index(k).map(|i| &self.v[i].1)
    }
    pub fn insert(&mut self, k: impl Into<Rc<str>> + AsRef<str>, v: J) {
        if let Some(i) = self.find_index(k.as_ref()) {
            self.v[i].1 = v;
            return;
        }
        let k = k.into();
        self.v.push((k.clone(), v));
        let n = self.v.len();
        if n == 13 {
            self.index_keys()
        } else if n > 13 {
            self.m.insert(k, n - 1);
        }
    }
    fn index_keys(&mut self) {
        self.m = self.v.iter().enumerate().map(|(i, x)| (x.0.clone(), i)).collect()
    }
    pub fn remove(&mut self, k: &str) -> bool {
        let Some(i) = self.find_index(k) else { return false };
        self.v.remove(i);
        if self.v.len() > 12 {
            self.index_keys()
        }
        true
    }
    /// integer keys come first in ascending order, the rest in insertion order
    pub fn iter(&self) -> Vec<(Rc<str>, J)> {
        let get_num = |k: &str| {
            if k.len() < 11 && !k.is_empty() && (k == "0" || !k.starts_with('0')) && k.bytes().all(|c| c.is_ascii_digit()) {
                k.parse::<u64>().ok()
            } else {
                None
            }
        };
        let mut v = self.v.clone();
        if v.iter().any(|x| get_num(&x.0).is_some()) {
            v.sort_by_key(|x| get_num(&x.0).unwrap_or(u64::MAX))
        }
        v
    }
}
/// The contents of Map and Set
#[derive(Default)]
pub struct JsMap {
    v: Vec<Option<(J, J)>>,
    m: HashMap<Key, usize>,
}
#[derive(PartialEq, Eq, Hash)]
enum Key {
    Str(Rc<str>),
    Num(u64),
    Ptr(usize),
    Other(u8),
}
fn hash_key(k: &J) -> Key {
    match k {
        J::Str(s) => Key::Str(s.clone()),
        J::Num(x) => Key::Num(if *x == 0.0 { 0 } else { x.to_bits() }),
        J::Undef => Key::Other(0),
        J::Null => Key::Other(1),
        J::Bool(b) => Key::Other(2 + *b as u8),
        k => Key::Ptr(ptr(k)),
    }
}
fn ptr(k: &J) -> usize {
    match k {
        J::Arr(x) => Rc::as_ptr(x) as usize,
        J::Obj(x) => Rc::as_ptr(x) as usize,
        J::TypedArray(x) => Rc::as_ptr(x) as usize,
        J::Func(x) => Rc::as_ptr(x) as usize,
        J::V(x) => Rc::as_ptr(x) as usize,
        J::Native(x) => Rc::as_ptr(x) as *const () as usize,
        _ => 0,
    }
}
impl JsMap {
    fn get(&self, k: &J) -> Option<J> {
        self.m.get(&hash_key(k)).and_then(|i| self.v[*i].as_ref()).map(|x| x.1.clone())
    }
    fn set(&mut self, k: J, v: J) {
        match self.m.get(&hash_key(&k)) {
            Some(i) => self.v[*i] = Some((k, v)),
            None => {
                self.m.insert(hash_key(&k), self.v.len());
                self.v.push(Some((k, v)))
            }
        }
    }
    fn erase(&mut self, k: &J) -> bool {
        self.m.remove(&hash_key(k)).is_some_and(|i| {
            self.v[i] = None;
            true
        })
    }
    fn program(&self) -> Vec<(J, J)> {
        self.v.iter().flatten().cloned().collect()
    }
}
// ---------- typed arrays ----------
/// Raw bytes, shared by several views
pub struct Buf {
    p: *mut u8,
    pub n: usize,
}
impl Buf {
    fn pat_kind(n: usize) -> std::alloc::Layout {
        std::alloc::Layout::from_size_align(n.max(8), 16).unwrap()
    }
    pub fn new(n: usize) -> Buf {
        Buf { p: unsafe { std::alloc::alloc_zeroed(Self::pat_kind(n)) }, n }
    }
    pub fn from_val(b: &[u8]) -> Rc<Buf> {
        let x = Buf::new(b.len());
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), x.p, b.len()) }
        Rc::new(x)
    }
    pub fn b(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.p, self.n) }
    }
    fn place(&self, i: usize, b: &[u8]) {
        assert!(i + b.len() <= self.n);
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), self.p.add(i), b.len()) }
    }
}
impl Drop for Buf {
    fn drop(&mut self) {
        unsafe { std::alloc::dealloc(self.p, Self::pat_kind(self.n)) }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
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
const KINDS: [(&str, Kind, usize); 9] = [
    ("Float32Array", Kind::F32, 4),
    ("Float64Array", Kind::F64, 8),
    ("Int8Array", Kind::I8, 1),
    ("Uint8Array", Kind::U8, 1),
    ("Uint8ClampedArray", Kind::U8c, 1),
    ("Int16Array", Kind::I16, 2),
    ("Uint16Array", Kind::U16, 2),
    ("Int32Array", Kind::I32, 4),
    ("Uint32Array", Kind::U32, 4),
];
pub struct TypedArray {
    pub s: Kind,
    pub b: Rc<Buf>,
    pub a: usize,
    pub n: usize,
}
impl TypedArray {
    pub fn width(s: Kind) -> usize {
        KINDS.iter().find(|x| x.1 == s).unwrap().2
    }
    pub fn new(s: Kind, n: usize) -> TypedArray {
        TypedArray { s, b: Rc::new(Buf::new(n * Self::width(s))), a: 0, n }
    }
    pub fn f32s(v: &[f32]) -> J {
        let t = TypedArray::new(Kind::F32, v.len());
        unsafe { std::ptr::copy_nonoverlapping(v.as_ptr(), t.p() as *mut f32, v.len()) }
        J::TypedArray(Rc::new(t))
    }
    pub fn p(&self) -> *mut u8 {
        unsafe { self.b.p.add(self.a) }
    }
    pub fn b(&self) -> &[u8] {
        &self.b.b()[self.a..self.a + self.n * Self::width(self.s)]
    }
    pub fn get(&self, i: usize) -> f64 {
        debug_assert!(i < self.n);
        unsafe { load_ta(self.s, self.p(), i) }
    }
    pub fn set(&self, i: usize, x: f64) {
        if i < self.n {
            unsafe { store_ta(self.s, self.p(), i, x) }
        }
    }
    pub fn vec(&self) -> Vec<f64> {
        (0..self.n).map(|i| self.get(i)).collect()
    }
    pub fn vec32(&self) -> Vec<f32> {
        (0..self.n).map(|i| self.get(i) as f32).collect()
    }
}
/// The caller makes sure that i is in range
#[inline(always)]
pub unsafe fn load_ta(s: Kind, p: *mut u8, i: usize) -> f64 {
    unsafe {
        match s {
            Kind::F32 => *(p as *const f32).add(i) as f64,
            Kind::F64 => *(p as *const f64).add(i),
            Kind::I8 => *(p as *const i8).add(i) as f64,
            Kind::U8 | Kind::U8c => *p.add(i) as f64,
            Kind::I16 => *(p as *const i16).add(i) as f64,
            Kind::U16 => *(p as *const u16).add(i) as f64,
            Kind::I32 => *(p as *const i32).add(i) as f64,
            Kind::U32 => *(p as *const u32).add(i) as f64,
        }
    }
}
#[inline(always)]
pub unsafe fn store_ta(s: Kind, p: *mut u8, i: usize, x: f64) {
    unsafe {
        match s {
            Kind::F32 => *(p as *mut f32).add(i) = x as f32,
            Kind::F64 => *(p as *mut f64).add(i) = x,
            Kind::U8c => *p.add(i) = x.clamp(0.0, 255.0).round_ties_even() as u8,
            Kind::I8 | Kind::U8 => *p.add(i) = i32w(x) as u8,
            Kind::I16 | Kind::U16 => *(p as *mut u16).add(i) = i32w(x) as u16,
            Kind::I32 | Kind::U32 => *(p as *mut i32).add(i) = i32w(x),
        }
    }
}
// ---------- functions ----------
pub struct Func {
    pub d: Rc<Def>,
    pub by_ref: Vec<J>,
}
thread_local! {
    static GLOBAL: Rc<O> = Rc::new(O { p: RefCell::default(), n: Inner::Global }); static LOOKED_UP: RefCell<HashMap<Rc<str>, J>> = RefCell::default();
    static THROWN: RefCell<Option<(String, J)>> = const { RefCell::new(None) }; pub static RNG: Cell<u64> = const { Cell::new(SEED) }; static RETRY_CODE: Cell<bool> = const { Cell::new(false) }; static DEPTH: Cell<usize> = const { Cell::new(0) };
}
const SEED: u64 = 0x2545F4914F6CDD1D;
/// Math.random, always in the same order
pub fn rng_next() -> f64 {
    let mut x = RNG.get();
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    RNG.set(x);
    (x.wrapping_mul(0x9E3779B97F4A7C15) >> 11) as f64 / (1u64 << 53) as f64
}
const OPT_CHAIN: &str = "?."; // signals that the left side of ?. was empty, so the whole chain is undefined
pub fn arr(v: Vec<J>) -> J {
    J::Arr(Rc::new(RefCell::new(v)))
}
pub fn obj<const N: usize>(v: [(&str, J); N]) -> J {
    object(Inner::Plain, v)
}
pub fn object<const N: usize>(n: Inner, v: [(&str, J); N]) -> J {
    let mut h = FnSpec::default();
    for (k, x) in v {
        h.insert(k, x)
    }
    J::Obj(Rc::new(O { p: RefCell::new(h), n }))
}
pub fn native(f: impl Fn(&[J]) -> R<J> + 'static) -> J {
    J::Native(Rc::new(f))
}
/// A failure that JavaScript can catch (like throw)
pub fn throw<X>(s: &str) -> R<X> {
    throw_value(make_error(s))
}
fn throw_value<X>(j: J) -> R<X> {
    let s = match &j {
        J::Obj(o) if let Some(m) = o.p.borrow().get("message") => m.text(),
        _ => j.text(),
    };
    THROWN.set(Some((s.clone(), j)));
    Err(s)
}
fn make_error(s: &str) -> J {
    object(Inner::ErrorObj, [("message", J::str(s)), ("name", J::str("Error"))])
}
fn catch(e: String) -> R<J> {
    match THROWN.take() {
        Some((s, j)) if e.ends_with(&s) => Ok(j),
        _ => Err(e),
    }
}
/// Writes a number the way JavaScript does
pub fn num_text(x: f64) -> String {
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
    pub fn truthy(&self) -> bool {
        match self {
            J::Undef | J::Null => false,
            J::Bool(b) => *b,
            J::Num(x) => *x != 0.0 && !x.is_nan(),
            J::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    pub fn absent(&self) -> bool {
        matches!(self, J::Undef | J::Null)
    }
    pub fn text(&self) -> String {
        match self {
            J::Undef => "undefined".into(),
            J::Null => "null".into(),
            J::Bool(b) => b.to_string(),
            J::Num(x) => num_text(*x),
            J::Str(s) => s.to_string(),
            J::Arr(a) => a.borrow().iter().map(|x| if x.absent() { String::new() } else { x.text() }).collect::<Vec<_>>().join(","),
            J::TypedArray(t) => t.vec().into_iter().map(num_text).collect::<Vec<_>>().join(","),
            J::Obj(o) => match &o.n {
                Inner::ErrorObj => format!(
                    "{}: {}",
                    o.p.borrow().get("name").map_or("Error".into(), |x| x.text()),
                    o.p.borrow().get("message").map_or(String::new(), |x| x.text())
                ),
                Inner::Re(_, s) => s.clone(),
                Inner::Plain if o.p.borrow().v.iter().any(|x| &*x.0 == "()") => "function".into(),
                Inner::Plain => format!(
                    "{{{}}}",
                    o.p.borrow()
                        .iter()
                        .iter()
                        .take(8)
                        .map(|(k, v)| format!("{k}:{}", if let J::Obj(_) = v { "{…}".into() } else { v.text() }))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
                _ => "[object Object]".into(),
            },
            J::V(v) => v.text(),
            _ => "function".into(),
        }
    }
    /// To a number. As in JavaScript, NaN if it is not one. Patterns and objects cannot be calculated with, so they stop the run
    pub fn number_of(&self) -> R<f64> {
        Ok(match self {
            J::Num(x) => *x,
            J::Undef => f64::NAN,
            J::Null => 0.0,
            J::Bool(b) => *b as u8 as f64,
            J::Str(s) => {
                if s.trim().is_empty() {
                    0.0
                } else {
                    parse_num(s).unwrap_or(match s.trim() {
                        "Infinity" => f64::INFINITY,
                        "-Infinity" => f64::NEG_INFINITY,
                        _ => f64::NAN,
                    })
                }
            }
            J::Arr(_) | J::TypedArray(_) => J::Str(self.text().into()).number_of()?,
            J::Obj(o) if !matches!(o.n, Inner::Plain) || o.p.borrow().get("()").is_some() => f64::NAN,
            J::V(v) if matches!(**v, V::Pat(_)) => return Err("a pattern cannot be used as a number (use .add or .mul)".into()),
            J::Obj(_) => return Err(format!("{} cannot be used as a number", self.text())),
            _ => f64::NAN,
        })
    }
    pub fn same_as(&self, o: &J) -> bool {
        match (self, o) {
            (J::Undef, J::Undef) | (J::Null, J::Null) => true,
            (J::Num(a), J::Num(b)) => a == b,
            (J::Str(a), J::Str(b)) => a == b,
            (J::Bool(a), J::Bool(b)) => a == b,
            (a, b) => ptr(a) != 0 && ptr(a) == ptr(b),
        }
    }
    fn loose_eq(&self, o: &J) -> bool {
        if self.same_as(o) || self.absent() && o.absent() {
            return true;
        }
        let k = |x: &J| matches!(x, J::Num(_) | J::Str(_) | J::Bool(_));
        k(self) && k(o) && !matches!((self, o), (J::Str(_), J::Str(_))) && self.number_of() == o.number_of()
    }
    pub fn from_val(v: &V) -> J {
        match v {
            V::Undef => J::Undef,
            V::Bool(b) => J::Bool(*b),
            V::Num(x) => J::Num(*x),
            V::Str(s) => J::Str(s.clone()),
            V::List(l) => arr(l.iter().map(J::from_val).collect()),
            V::Obj(o) => {
                let mut h = FnSpec::default();
                for (k, v) in o.iter() {
                    h.insert(k.clone(), J::from_val(v))
                }
                J::Obj(Rc::new(O { p: RefCell::new(h), n: Inner::Plain }))
            }
            v => J::V(Rc::new(v.clone())),
        }
    }
    /// To a form that Strudel's functions accept
    pub fn v(&self) -> V {
        match self {
            J::Undef | J::Null => V::Undef,
            J::Bool(b) => V::Bool(*b),
            J::Num(x) => V::Num(*x),
            J::Str(s) => V::Str(s.clone()),
            J::Arr(a) => V::list(a.borrow().iter().map(|x| x.v()).collect()),
            J::TypedArray(t) => V::list(t.vec().into_iter().map(V::Num).collect()),
            J::Obj(o) if matches!(o.n, Inner::Plain | Inner::ErrorObj) => {
                V::Obj(Rc::new(o.p.borrow().iter().into_iter().map(|(k, x)| (k, x.v())).collect()))
            }
            J::V(v) => (**v).clone(),
            J::Func(f) => {
                let n = f.d.params.len();
                let f = self.clone();
                V::tuple_fn(&format!("=>{n}"), move |a| Ok(call(&f, &a.iter().map(J::from_val).collect::<Vec<_>>())?.v()))
            }
            J::Native(f) => {
                let f = f.clone();
                V::tuple_fn("function", move |a| Ok(f(&a.iter().map(J::from_val).collect::<Vec<_>>())?.v()))
            }
            _ => V::Undef,
        }
    }
    pub fn callable(&self) -> bool {
        match self {
            J::Func(_) | J::Native(_) => true,
            J::V(v) => matches!(**v, V::Builder1(..)),
            J::Obj(o) => matches!(o.n, Inner::Construct(_)) || o.p.borrow().get("()").is_some(),
            _ => false,
        }
    }
}
fn vs(a: &[J]) -> Vec<V> {
    a.iter().map(|x| x.v()).collect()
}
pub fn exists(a: &[J], i: usize) -> J {
    a.get(i).cloned().unwrap_or(J::Undef)
}
pub fn num_arg(a: &[J], i: usize, d: f64) -> R<f64> {
    match a.get(i) {
        None | Some(J::Undef) => Ok(d),
        Some(x) => x.number_of(),
    }
}
/// Slice positions, where negative ones count from the end
fn clip_index(a: &[J], i: usize, d: usize, n: usize) -> R<usize> {
    let x = num_arg(a, i, d as f64)?;
    let x = if x.is_nan() { 0.0 } else { x.trunc() };
    Ok((if x < 0.0 { x + n as f64 } else { x }).clamp(0.0, n as f64) as usize)
}
pub fn call(f: &J, a: &[J]) -> R<J> {
    match f {
        J::Func(f) => call_fun(f, a),
        J::Native(f) => f(a),
        J::V(v) if matches!(**v, V::Builder1(..)) => Ok(J::from_val(&crate::js::call(v, &vs(a))?)),
        J::Obj(o) => {
            let g = o.p.borrow().get("()").cloned();
            match (g, &o.n) {
                (Some(g), _) => call(&g, a),
                (_, Inner::Construct(n)) => construct(n, a),
                _ => throw(&format!("{} is not a function", f.text())),
            }
        }
        J::Outer(n) => call(&outer(n)?, a),
        f => throw(&format!("{} is not a function", f.text())),
    }
}
fn call_fun(f: &Rc<Func>, a: &[J]) -> R<J> {
    let k = DEPTH.get();
    if k > 4000 {
        return throw("a function keeps calling itself forever");
    }
    DEPTH.set(k + 1);
    let r = call_inner(f, a);
    DEPTH.set(k);
    r
}
fn call_inner(f: &Rc<Func>, a: &[J]) -> R<J> {
    if f.d.is_heavy {
        return memo::fetch(f, a, || exec_fun(f, a));
    }
    exec_fun(f, a)
}
fn exec_fun(f: &Func, a: &[J]) -> R<J> {
    let d = &f.d;
    let mut e = vec![J::Undef; d.alloc_reg];
    for b in d.object.iter().filter(|b| b.object.get()) {
        e[b.i] = pending()
    }
    for ((_, i), x) in d.by_ref.iter().zip(&f.by_ref) {
        e[*i] = x.clone()
    }
    for (i, (k, with_default)) in d.params.iter().enumerate() {
        let v = if let PatternX::RestOf(_) = k {
            arr(a.get(i..).unwrap_or(&[]).to_vec())
        } else {
            match (a.get(i), with_default) {
                (None | Some(J::Undef), Some(d)) => value_of(d, &mut e)?,
                (Some(v), _) => v.clone(),
                _ => J::Undef,
            }
        };
        destructure(k, v, &mut e)?
    }
    match &d.as_pat {
        MiniX::ExprNode(s) => value_of(s, &mut e),
        MiniX::Stmt(b) => {
            for x in b {
                if let Flow::Repeat(v) = stmt(x, &mut e)? {
                    return Ok(v);
                }
            }
            Ok(J::Undef)
        }
    }
}
// ---------- variables ----------
/// Looks up an outer name: globalThis, then JavaScript's built-ins, then Strudel's functions
pub fn outer(n: &str) -> R<J> {
    if let Some(v) = GLOBAL.with(|s| s.p.borrow().get(n).cloned()) {
        return Ok(v);
    }
    let is_user_fn = functions::is_user_fn(n);
    if !is_user_fn && let Some(v) = LOOKED_UP.with_borrow(|s| s.get(n).cloned()) {
        return Ok(v);
    }
    let v = global_fn(n)
        .or_else(|| functions::name(n).map(|v| J::from_val(&v)))
        .ok_or_else(|| format!("unknown name {n} (not supported yet, or a typo)"))?;
    if !is_user_fn {
        LOOKED_UP.with_borrow_mut(|s| s.insert(n.into(), v.clone()));
    }
    Ok(v)
}
pub fn read_in(b: &Slot, e: &[J]) -> R<J> {
    let v = &e[b.i];
    if b.object.get() {
        match v {
            J::Box1(h) => {
                let v = h.borrow().clone();
                return if let J::Outer(_) = v { throw("a variable is used before its const or let") } else { Ok(v) };
            }
            J::Outer(n) => return outer(n),
            _ => {}
        }
    }
    Ok(v.clone())
}
pub fn place(b: &Slot, v: J, e: &mut [J]) {
    if b.object.get() {
        match &e[b.i] {
            J::Box1(h) => {
                h.replace(v);
            }
            J::Outer(n) => GLOBAL.with(|s| s.p.borrow_mut().insert(n.clone(), v)),
            _ => e[b.i] = J::Box1(Rc::new(RefCell::new(v))),
        }
    } else {
        e[b.i] = v
    }
}
fn destructure(k: &PatternX, v: J, e: &mut Vec<J>) -> R<()> {
    match k {
        PatternX::Name(b) | PatternX::RestOf(b) => place(b, v, e),
        PatternX::DefaultTo(k, d) => {
            let v = if let J::Undef = v { value_of(d, e)? } else { v };
            destructure(k, v, e)?
        }
        PatternX::List(ks, rest_of) => {
            let l = arranged(&v).map_err(|_| format!("[ ] on the left needs an array but got {}", v.text()))?;
            for (i, k) in ks.iter().enumerate() {
                if let Some(k) = k {
                    destructure(k, l.get(i).cloned().unwrap_or(J::Undef), e)?
                }
            }
            if let Some(n) = rest_of {
                place(n, arr(l.into_iter().skip(ks.len()).collect()), e)
            }
        }
        PatternX::Obj(ks, rest_of) => {
            if v.absent() {
                return throw(&format!("{{ }} on the left needs an object but got {}", v.text()));
            }
            for (n, k) in ks {
                destructure(k, fetch(&v, n)?, e)?
            }
            if let Some(n) = rest_of {
                let mut h = FnSpec::default();
                if let J::Obj(o) = &v {
                    for (k, x) in o.p.borrow().iter() {
                        if !ks.iter().any(|y| y.0 == k) {
                            h.insert(k, x)
                        }
                    }
                }
                place(n, J::Obj(Rc::new(O { p: RefCell::new(h), n: Inner::Plain })), e)
            }
        }
    }
    Ok(())
}
fn placement<X>(ln: usize, r: R<X>) -> R<X> {
    r.map_err(|e| if e.starts_with("line ") || e == OPT_CHAIN { e } else { format!("line {ln}: {e}") })
}
// ---------- statements ----------
pub enum Flow {
    Next1,
    Break,
    Continue,
    Repeat(J),
}
fn pending() -> J {
    J::Box1(Rc::new(RefCell::new(J::Outer("".into()))))
} // they do not exist until their const or let is reached
fn fresh_scope(s: &Line, e: &mut [J]) {
    for b in s {
        if b.object.get() {
            e[b.i] = pending()
        }
    }
}
pub fn stmt(b: &Stmt, e: &mut Vec<J>) -> R<Flow> {
    use Flow::*;
    match b {
        Stmt::NoneX => {}
        Stmt::ExprNode(s) => {
            value_of(s, e)?;
        }
        Stmt::Tags(n, s) => {
            let v = value_of(s, e)?;
            placement(s.ln, functions::play_name(n, &v.v()))?;
        }
        Stmt::Declare(v) => {
            for (k, s) in v {
                let x = match s {
                    Some(s) => value_of(s, e)?,
                    None => J::Undef,
                };
                placement(s.as_ref().map_or(0, |s| s.ln), destructure(k, x, e))?
            }
        }
        Stmt::Return(s) => {
            return Ok(Repeat(match s {
                Some(s) => value_of(s, e)?,
                None => J::Undef,
            }));
        }
        Stmt::Break => return Ok(Break),
        Stmt::Next1 => return Ok(Continue),
        Stmt::Throw(s) => {
            let v = value_of(s, e)?;
            return placement(s.ln, throw_value(v));
        }
        Stmt::If(c, a, z) => {
            let c = value_of(c, e)?.truthy();
            return stmt(if c { a } else { z }, e);
        }
        Stmt::Box1(v, s) => {
            fresh_scope(s, e);
            for x in v {
                match stmt(x, e)? {
                    Next1 => {}
                    n => return Ok(n),
                }
            }
        }
        Stmt::For(f) => {
            fresh_scope(&f.curve_of, e);
            if let Some(h) = &f.reset {
                stmt(h, e)?;
            }
            let mut cycle_pos = 0;
            loop {
                cycle_pos += 1;
                if fastvm::loop_stmt(f, e, cycle_pos)? {
                    break;
                }
                if let Some(c) = &f.cond
                    && !value_of(c, e)?.truthy()
                {
                    break;
                }
                match stmt(&f.as_pat, e)? {
                    Break => break,
                    Repeat(v) => return Ok(Repeat(v)),
                    _ => {}
                }
                for b in f.curve_of.iter().filter(|b| b.object.get()) {
                    let v = read_in(b, e)?;
                    e[b.i] = J::Box1(Rc::new(RefCell::new(v)))
                }
                if let Some(t) = &f.step_expr {
                    value_of(t, e)?;
                }
            }
        }
        Stmt::Degree(b, c) => loop {
            match stmt(b, e)? {
                Break => break,
                Repeat(v) => return Ok(Repeat(v)),
                _ => {}
            }
            if !value_of(c, e)?.truthy() {
                break;
            }
        },
        Stmt::Of(f, inner) => {
            let (k, s, b, curve_of) = &**f;
            let v = value_of(s, e)?;
            let l = if *inner { placement(s.ln, names(&v))?.into_iter().map(J::Str).collect() } else { placement(s.ln, arranged(&v))? };
            for x in l {
                fresh_scope(curve_of, e);
                placement(s.ln, destructure(k, x, e))?;
                match stmt(b, e)? {
                    Break => break,
                    Repeat(v) => return Ok(Repeat(v)),
                    _ => {}
                }
            }
        }
        Stmt::Try(b, c, f) => {
            let r = match (stmt(b, e), c) {
                (Err(x), Some(c)) => {
                    let v = catch(x)?;
                    fresh_scope(&c.2, e);
                    if let Some(k) = &c.0 {
                        destructure(k, v, e)?
                    }
                    stmt(&c.1, e)
                }
                (r, _) => r,
            };
            if let Some(f) = f {
                match stmt(f, e)? {
                    Next1 => {}
                    n => return Ok(n),
                }
            }
            return r;
        }
    }
    Ok(Next1)
}
/// Things that can be iterated
pub fn arranged(v: &J) -> R<Vec<J>> {
    Ok(match v {
        J::Arr(a) => a.borrow().clone(),
        J::TypedArray(t) => t.vec().into_iter().map(J::Num).collect(),
        J::Str(s) => s.chars().map(|c| J::Str(c.encode_utf8(&mut [0; 4]).into())).collect(),
        J::Obj(o) if let Inner::JsMap(m, set) = &o.n => {
            m.borrow().program().into_iter().map(|(k, v)| if *set { k } else { arr(vec![k, v]) }).collect()
        }
        v => return throw(&format!("{} is not iterable (use an array)", v.text())),
    })
}
fn names(v: &J) -> R<Vec<Rc<str>>> {
    Ok(match v {
        J::Obj(o) => o.p.borrow().iter().into_iter().map(|x| x.0).collect(),
        J::Arr(a) => (0..a.borrow().len()).map(|i| i.to_string().into()).collect(),
        J::TypedArray(t) => (0..t.n).map(|i| i.to_string().into()).collect(),
        J::Str(s) => (0..s.chars().count()).map(|i| i.to_string().into()).collect(),
        _ => vec![],
    })
}
// ---------- expressions ----------
fn sequence(v: &Args, e: &mut Vec<J>) -> R<Vec<J>> {
    let mut o = Vec::with_capacity(v.len());
    for (s, x) in v {
        let q = value_of(x, e)?;
        if *s { o.extend(placement(x.ln, arranged(&q))?) } else { o.push(q) }
    }
    Ok(o)
}
/// Binary operators
pub fn arith(k: &str, a: &J, b: &J) -> R<J> {
    if let (J::Num(x), J::Num(y)) = (a, b) {
        return Ok(calc(k, *x, *y));
    }
    Ok(match k {
        "===" => J::Bool(a.same_as(b)),
        "!==" => J::Bool(!a.same_as(b)),
        "==" => J::Bool(a.loose_eq(b)),
        "!=" => J::Bool(!a.loose_eq(b)),
        "+" if [a, b].iter().any(|x| matches!(x, J::Str(_))) || [a, b].iter().any(|x| matches!(x, J::Arr(_) | J::TypedArray(_))) => {
            J::Str((a.text() + &b.text()).into())
        }
        "<" | ">" | "<=" | ">=" if let (J::Str(a), J::Str(b)) = (a, b) => J::Bool(match k {
            "<" => a < b,
            ">" => a > b,
            "<=" => a <= b,
            _ => a >= b,
        }),
        "in" => J::Bool(match b {
            J::Obj(o) => o.p.borrow().get(&a.text()).is_some(),
            J::Arr(v) => a.number_of()? < v.borrow().len() as f64,
            _ => return throw("in needs an object on the right"),
        }),
        "instanceof" => {
            let J::Obj(o) = b else { return Err(format!("instanceof does not work with {}", b.text())) };
            let Inner::Construct(n) = &o.n else { return Err("instanceof needs a constructor on the right".into()) };
            J::Bool(
                pat_kind(a) == &**n
                    || &**n == "Object" && matches!(a, J::Obj(_) | J::Arr(_) | J::TypedArray(_))
                    || &**n == "Function" && a.callable(),
            )
        }
        k => {
            let g = |r: R<f64>| r.map_err(|_| format!("cannot compute {} {k} {} (for patterns, use .add or .mul)", a.text(), b.text()));
            calc(k, g(a.number_of())?, g(b.number_of())?)
        }
    })
}
/// The name of the constructor (for instanceof)
fn pat_kind(a: &J) -> &'static str {
    match a {
        J::Arr(_) => "Array",
        J::TypedArray(t) => KINDS.iter().find(|x| x.1 == t.s).unwrap().0,
        J::V(v) => match **v {
            V::Pat(_) => "Pattern",
            _ => "Function",
        },
        J::Func(_) | J::Native(_) => "Function",
        J::Obj(o) => match &o.n {
            Inner::JsMap(_, true) => "Set",
            Inner::JsMap(..) => "Map",
            Inner::ErrorObj => "Error",
            Inner::Buf(_) => "ArrayBuffer",
            Inner::View(..) => "DataView",
            Inner::Blob(_) => "Blob",
            Inner::Hap(_) => "Hap",
            Inner::Span(_) => "TimeSpan",
            Inner::Re(..) => "RegExp",
            Inner::AudioObj(m) => m.pat_kind(),
            _ => "Object",
        },
        _ => "",
    }
}
/// Remainder. Small integers use integer division (same answer, faster)
#[inline]
pub fn modulo(x: f64, y: f64) -> f64 {
    const M: f64 = 9007199254740992.0;
    if (0.0..M).contains(&x) && y > 0.0 && y < M {
        let (a, b) = (x as u64, y as u64);
        if a as f64 == x && b as f64 == y {
            return (a % b) as f64;
        }
    }
    x % y
}
fn calc(k: &str, x: f64, y: f64) -> J {
    J::Num(match k {
        "+" => x + y,
        "-" => x - y,
        "*" => x * y,
        "/" => x / y,
        "%" => modulo(x, y),
        "**" => js_pow(x, y),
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
pub fn math(f: NumLit, a: &[f64]) -> f64 {
    let g = |i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    match f {
        NumLit::Call1(f) => f(g(0)),
        NumLit::Call2(f) => f(g(0), g(1)),
        NumLit::Rand => rng_next(),
        NumLit::Hypot => a.iter().map(|x| x * x).sum::<f64>().sqrt(),
        NumLit::Max => a.iter().fold(f64::NEG_INFINITY, |a, b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else if *b > a {
                *b
            } else {
                a
            }
        }),
        NumLit::Min => a.iter().fold(f64::INFINITY, |a, b| {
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
pub fn value_of(s: &ExprNode, e: &mut Vec<J>) -> R<J> {
    let ln = s.ln;
    Ok(match &s.k {
        K::Num(x) => J::Num(*x),
        K::Str(x) => J::Str(x.clone()),
        K::Mini(p) => J::V(p.clone()),
        K::Constant(v) => v.clone(),
        K::Re(a, b) => object(Inner::Re(placement(ln, regex::Re::new(a, b))?, format!("/{a}/{b}")), []),
        K::Name(r) => placement(
            ln,
            match r.b.get() {
                Some(b) => read_in(b, e),
                None => outer(&r.name),
            },
        )?,
        K::List(v) => arr(sequence(v, e)?),
        K::Obj(v) => {
            let mut h = FnSpec::default();
            for (k, x) in v {
                match k {
                    Some(k) => {
                        let k: Rc<str> = match &k.k {
                            K::Str(s) => s.clone(),
                            _ => value_of(k, e)?.text().into(),
                        };
                        let q = value_of(x, e)?;
                        h.insert(k, q)
                    }
                    None => match value_of(x, e)? {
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
            J::Obj(Rc::new(O { p: RefCell::new(h), n: Inner::Plain }))
        }
        K::Func(d) => J::Func(Rc::new(Func {
            d: d.clone(),
            by_ref: d
                .by_ref
                .iter()
                .map(|(r, _)| match r.b.get() {
                    Some(b) => e[b.i].clone(),
                    None => J::Outer(r.name.clone()),
                })
                .collect(),
        })),
        K::Math(f, a) => {
            let v = sequence(a, e)?;
            if let (NumLit::Call1(f), [J::Num(x)]) = (f, &v[..]) {
                return Ok(J::Num(f(*x)));
            }
            J::Num(math(*f, &v.iter().map(|x| x.number_of()).collect::<R<Vec<_>>>().or_else(|e| placement(ln, Err(e)))?))
        }
        K::Call(f, a, optional) => {
            let (x, n, q) = match &f.k {
                K::Member(x, n, q) => (x, n.clone(), q),
                K::Key(x, k, q) => {
                    let o = value_of(x, e)?;
                    if *q && o.absent() {
                        return Err(OPT_CHAIN.into());
                    }
                    let k = value_of(k, e)?;
                    let a = sequence(a, e)?;
                    if let J::Str(n) = &k {
                        return placement(ln, method(&o, n, &a));
                    }
                    let g = placement(ln, get_key(&o, &k))?;
                    return placement(ln, call(&g, &a));
                }
                _ => {
                    let g = value_of(f, e)?;
                    if *optional && g.absent() {
                        return Err(OPT_CHAIN.into());
                    }
                    let a = sequence(a, e)?;
                    return placement(ln, call(&g, &a));
                }
            };
            let x = match value_of(x, e) {
                Err(m) if &*n == "catch" => {
                    let v = catch(m)?;
                    let a = sequence(a, e)?;
                    return placement(ln, call(&exists(&a, 0), &[v]));
                }
                x => x?,
            };
            if *q && x.absent() {
                return Err(OPT_CHAIN.into());
            }
            if *optional && fetch(&x, &n)?.absent() {
                return Err(OPT_CHAIN.into());
            }
            let a = sequence(a, e)?;
            placement(f.ln, method(&x, &n, &a))?
        }
        K::New(f, a) => {
            let g = value_of(f, e)?;
            let a = sequence(a, e)?;
            match &g {
                J::Obj(o) if let Inner::Construct(n) = &o.n => placement(ln, construct(n, &a))?,
                _ => return Err(format!("line {ln}: {} cannot be created with new", g.text())),
            }
        }
        K::Member(x, n, q) => {
            let x = value_of(x, e)?;
            if *q && x.absent() {
                return Err(OPT_CHAIN.into());
            }
            placement(ln, fetch(&x, n))?
        }
        K::Key(x, k, q) => {
            let x = value_of(x, e)?;
            if *q && x.absent() {
                return Err(OPT_CHAIN.into());
            }
            let k = value_of(k, e)?;
            placement(ln, get_key(&x, &k))?
        }
        K::Chain(x) => match value_of(x, e) {
            Err(m) if m == OPT_CHAIN => J::Undef,
            r => r?,
        },
        K::Seq(a, b) => {
            value_of(a, e)?;
            value_of(b, e)?
        }
        K::Ternary(c, a, b) => {
            let c = value_of(c, e)?.truthy();
            value_of(if c { a } else { b }, e)?
        }
        K::SubF(k, x) => match *k {
            "!" => J::Bool(!value_of(x, e)?.truthy()),
            "void" => {
                value_of(x, e)?;
                J::Undef
            }
            "typeof" => {
                let v = if let K::Name(r) = &x.k
                    && r.b.get().is_none()
                {
                    outer(&r.name).unwrap_or(J::Undef)
                } else {
                    value_of(x, e)?
                };
                J::str(match &v {
                    J::Undef => "undefined",
                    J::Bool(_) => "boolean",
                    J::Num(_) => "number",
                    J::Str(_) => "string",
                    v if v.callable() => "function",
                    _ => "object",
                })
            }
            "delete" => {
                let (o, k) = match &x.k {
                    K::Member(x, n, _) => (value_of(x, e)?, J::Str(n.clone())),
                    K::Key(x, k, _) => (value_of(x, e)?, value_of(k, e)?),
                    _ => return Err(format!("line {ln}: delete only works on object properties")),
                };
                if let J::Obj(o) = o {
                    o.p.borrow_mut().remove(&k.text());
                }
                J::Bool(true)
            }
            k => {
                let n = placement(ln, value_of(x, e)?.number_of())?;
                J::Num(match k {
                    "-" => -n,
                    "~" => !i32w(n) as f64,
                    _ => n,
                })
            }
        },
        K::Binary(k, a, b) => {
            let a = value_of(a, e)?;
            match *k {
                "&&" => return if a.truthy() { value_of(b, e) } else { Ok(a) },
                "||" => return if a.truthy() { Ok(a) } else { value_of(b, e) },
                "??" => return if a.absent() { value_of(b, e) } else { Ok(a) },
                _ => {}
            }
            let b = value_of(b, e)?;
            placement(ln, arith(k, &a, &b))?
        }
        K::DrawCurve(k, a, b) => write_out(k, a, e, &|_, e| value_of(b, e), ln)?.1,
        K::IncDec(d, before, a) => {
            let r = write_out("+", a, e, &|_, _| Ok(J::Num(*d)), ln)?;
            if *before { r.1 } else { J::Num(r.0.number_of()?) }
        }
    })
}
/// Assigns. Returns (old value, new value)
fn write_out(k: &str, a: &ExprNode, e: &mut Vec<J>, b: &dyn Fn(&J, &mut Vec<J>) -> R<J>, ln: usize) -> R<(J, J)> {
    let increment = |before: J, e: &mut Vec<J>| -> R<Option<(J, J)>> {
        Ok(Some(match k {
            "" => {
                let v = b(&before, e)?;
                (before, v)
            }
            "&&" if !before.truthy() => return Ok(None),
            "||" if before.truthy() => return Ok(None),
            "??" if !before.absent() => return Ok(None),
            "&&" | "||" | "??" => {
                let v = b(&before, e)?;
                (before, v)
            }
            k => {
                let v = b(&before, e)?;
                let before = if let J::Bool(b) = before { J::Num(b as u8 as f64) } else { before };
                let v = placement(ln, arith(k, &before, &v))?;
                (before, v)
            }
        }))
    };
    match &a.k {
        K::Name(r) => {
            let before = if k.is_empty() {
                J::Undef
            } else {
                match r.b.get() {
                    Some(b) => read_in(b, e)?,
                    None => placement(ln, outer(&r.name))?,
                }
            };
            let Some(v) = increment(before.clone(), e)? else { return Ok((before.clone(), before)) };
            match r.b.get() {
                Some(b) => place(b, v.1.clone(), e),
                None => GLOBAL.with(|s| s.p.borrow_mut().insert(r.name.clone(), v.1.clone())),
            }
            Ok(v)
        }
        K::List(l) => {
            let v = b(&J::Undef, e)?;
            for (i, x) in placement(ln, arranged(&v))?.into_iter().chain(std::iter::repeat(J::Undef)).take(l.len()).enumerate() {
                write_out("", &l[i].1, e, &|_, _| Ok(x.clone()), ln)?;
            }
            Ok((J::Undef, v))
        }
        K::Member(x, _, _) | K::Key(x, _, _) => {
            let x = value_of(x, e)?;
            let n = match &a.k {
                K::Member(_, n, _) => J::Str(n.clone()),
                K::Key(_, n, _) => value_of(n, e)?,
                _ => J::Undef,
            };
            let before = if k.is_empty() { J::Undef } else { placement(ln, get_key(&x, &n))? };
            let Some(v) = increment(before.clone(), e)? else { return Ok((before.clone(), before)) };
            placement(ln, put(&x, &n, v.1.clone()))?;
            Ok(v)
        }
        _ => Err(format!("line {ln}: this cannot be assigned to")),
    }
}
pub fn put(x: &J, k: &J, v: J) -> R<()> {
    match (x, k) {
        (J::Arr(a), J::Num(i)) if *i >= 0.0 && i.fract() == 0.0 => {
            let i = *i as usize;
            let mut a = a.borrow_mut();
            if i >= a.len() {
                if i > 1 << 28 {
                    return Err("the array is too large".into());
                }
                a.resize(i + 1, J::Undef)
            }
            a[i] = v
        }
        (J::Arr(a), J::Str(s)) if &**s == "length" => a.borrow_mut().resize(v.number_of()? as usize, J::Undef),
        (J::TypedArray(t), J::Num(i)) => {
            let x = v.number_of()?;
            if *i >= 0.0 && i.fract() == 0.0 {
                t.set(*i as usize, x)
            }
        }
        (J::Obj(o), k) => {
            if let Inner::AudioObj(m) = &o.n {
                m.put(&k.text(), &v)?
            }
            o.p.borrow_mut().insert(if let J::Str(s) = k { s.clone() } else { k.text().into() }, v)
        }
        (J::Arr(_) | J::TypedArray(_), J::Str(k)) if let Some(i) = parse_num(k) => return put(x, &J::Num(i), v),
        (J::TypedArray(_), _) => {}
        (J::Arr(_), J::Num(i)) => return Err(format!("cannot write to array index {}", num_text(*i))),
        (J::Func(_) | J::Arr(_), _) => {
            return Err(format!("cannot add .{1} to {0}", x.text().chars().take(20).collect::<String>(), k.text()));
        }
        _ => return throw(&format!("cannot change .{1} on {0}", x.text(), k.text())),
    }
    Ok(())
}
pub fn get_key(x: &J, k: &J) -> R<J> {
    match (x, k) {
        (J::Arr(a), J::Num(i)) => {
            let a = a.borrow();
            return Ok(if *i >= 0.0 && i.fract() == 0.0 { a.get(*i as usize).cloned().unwrap_or(J::Undef) } else { J::Undef });
        }
        (J::TypedArray(t), J::Num(i)) => {
            return Ok(if *i >= 0.0 && *i < t.n as f64 && i.fract() == 0.0 { J::Num(t.get(*i as usize)) } else { J::Undef });
        }
        (J::Str(s), J::Num(i)) => {
            let c = if s.is_ascii() { s.as_bytes().get(*i as usize).map(|c| *c as char) } else { s.chars().nth(*i as usize) };
            return Ok(if *i >= 0.0 && i.fract() == 0.0 {
                c.map_or(J::Undef, |c| J::Str(c.encode_utf8(&mut [0; 4]).into()))
            } else {
                J::Undef
            });
        }
        _ => {}
    }
    let n = k.text();
    if matches!(x, J::Arr(_) | J::TypedArray(_) | J::Str(_))
        && let Some(i) = parse_num(&n)
    {
        return get_key(x, &J::Num(i));
    }
    fetch(x, &n)
}
fn frac_js(b: Frac) -> J {
    J::Num(b.f())
}
pub fn span_js(h: Span) -> J {
    object(Inner::Span(h), [])
}
/// Gets a property by name. undefined if it is missing
pub fn fetch(x: &J, n: &str) -> R<J> {
    Ok(match x {
        J::Undef | J::Null => return throw(&format!("{} has no .{n}", x.text())),
        J::Arr(a) if n == "length" => J::Num(a.borrow().len() as f64),
        J::Str(s) if n == "length" => J::Num(s.chars().map(|c| c.len_utf16()).sum::<usize>() as f64),
        J::TypedArray(t) => match n {
            "length" => J::Num(t.n as f64),
            "byteLength" => J::Num(t.b().len() as f64),
            "byteOffset" => J::Num(t.a as f64),
            "BYTES_PER_ELEMENT" => J::Num(TypedArray::width(t.s) as f64),
            "buffer" => object(Inner::Buf(t.b.clone()), []),
            _ => J::Undef,
        },
        J::V(v) => match &**v {
            V::Pat(p) => J::from_val(&functions::inner(p, n).ok_or_else(|| format!("a pattern has no .{n}"))?),
            _ if n == "length" => J::Num(0.0),
            v => return Err(format!("{} has no .{n}", v.text())),
        },
        J::Obj(o) => {
            if let Some(v) = o.p.borrow().get(n) {
                return Ok(v.clone());
            }
            match (&o.n, n) {
                (Inner::Global, "globalThis" | "window" | "self") => x.clone(),
                (Inner::Global, n) => outer(n).unwrap_or(J::Undef),
                (Inner::JsMap(m, _), "size") => J::Num(m.borrow().m.len() as f64),
                (Inner::Buf(b), "byteLength") => J::Num(b.n as f64),
                (Inner::View(_, _, n), "byteLength") => J::Num(*n as f64),
                (Inner::View(b, ..), "buffer") => object(Inner::Buf(b.clone()), []),
                (Inner::Blob(b), "size") => J::Num(b.len() as f64),
                (Inner::ByteReply(s, _), "status") => J::Num(*s as f64),
                (Inner::ByteReply(s, _), "ok") => J::Bool((200..300).contains(s)),
                (Inner::Span(h), "begin") => frac_js(h.0),
                (Inner::Span(h), "end") => frac_js(h.1),
                (Inner::Span(h), "duration") => frac_js(h.1 - h.0),
                (Inner::Span(h), "midpoint") => frac_js(h.0 + (h.1 - h.0) / Frac(2, 1)),
                (Inner::Span(h), "spanCycles") => {
                    let mut v = vec![];
                    let (mut a, b) = *h;
                    if a == b {
                        v.push(span_js((a, b)))
                    }
                    while a < b {
                        let t = (a.floor_time() + ONE).min(b);
                        v.push(span_js((a, t)));
                        a = t
                    }
                    arr(v)
                }
                (Inner::Hap(h), "whole") => h.whole.map_or(J::Undef, span_js),
                (Inner::Hap(h), "part") => span_js(h.part),
                (Inner::Hap(h), "value") => J::from_val(&h.v),
                (Inner::Hap(h), "context") => h.tags.clone().map_or(obj([]), |f| J::from_val(&V::Obj(f))),
                (Inner::Hap(h), "duration") => h.whole.map_or(J::Undef, |w| frac_js(w.1 - w.0)),
                (Inner::AudioObj(m), n) => m.fetch(n)?,
                _ => J::Undef,
            }
        }
        J::Func(f) if n == "length" => J::Num(f.d.params.len() as f64),
        J::Outer(m) => return fetch(&outer(m)?, n),
        _ => J::Undef,
    })
}
// ---------- constructors ----------
fn bytes(x: &J) -> R<Vec<u8>> {
    Ok(match x {
        J::TypedArray(t) => t.b().to_vec(),
        J::Str(s) => s.as_bytes().to_vec(),
        J::Obj(o) => match &o.n {
            Inner::Buf(b) => b.b().to_vec(),
            Inner::View(b, a, n) => b.b()[*a..a + n].to_vec(),
            Inner::Blob(b) | Inner::ByteReply(_, b) => b.to_vec(),
            _ => return Err("cannot convert this to bytes".into()),
        },
        _ => return Err("cannot convert this to bytes".into()),
    })
}
fn seed_of(x: &J) -> R<Span> {
    if let J::Obj(o) = x
        && let Inner::Span(h) = &o.n
    {
        return Ok(*h);
    }
    let g = |n: &str| -> R<Frac> { frac(&fetch(x, n)?.v()) };
    Ok((g("begin")?, g("end")?))
}
fn haps(v: &J) -> R<Vec<Hap>> {
    arranged(v)?
        .iter()
        .map(|h| {
            if let J::Obj(o) = h
                && let Inner::Hap(h) = &o.n
            {
                Ok(h.clone())
            } else {
                let w = fetch(h, "whole")?;
                Ok(Hap {
                    whole: if w.absent() { None } else { Some(seed_of(&w)?) },
                    part: seed_of(&fetch(h, "part")?)?,
                    v: fetch(h, "value")?.v(),
                    tags: None,
                })
            }
        })
        .collect()
}
fn hap_j(h: Hap) -> J {
    object(Inner::Hap(h), [])
}
pub fn construct(n: &str, a: &[J]) -> R<J> {
    if let Some((_, s, w)) = KINDS.iter().find(|x| x.0 == n) {
        return Ok(J::TypedArray(Rc::new(match a.first() {
            None => TypedArray::new(*s, 0),
            Some(J::Num(k)) => {
                if !(0.0..=4e8).contains(k) {
                    return throw(&format!("{n}: invalid length {k}"));
                }
                TypedArray::new(*s, *k as usize)
            }
            Some(J::Obj(o)) if let Inner::Buf(b) = &o.n => {
                let at = num_arg(a, 1, 0.0)? as usize;
                if !at.is_multiple_of(*w) || at > b.n {
                    return throw(&format!("{n}: misaligned start offset"));
                }
                let k = num_arg(a, 2, ((b.n - at) / w) as f64)? as usize;
                if at + k * w > b.n || a.get(2).is_none() && !(b.n - at).is_multiple_of(*w) {
                    return throw(&format!("{n}: the length does not match the buffer"));
                }
                TypedArray { s: *s, b: b.clone(), a: at, n: k }
            }
            Some(x) => return typed_from(*s, &listed(x)?),
        })));
    }
    Ok(match n {
        "ArrayBuffer" => object(Inner::Buf(Rc::new(Buf::new(num_arg(a, 0, 0.0)? as usize))), []),
        "DataView" => {
            let J::Obj(o) = exists(a, 0) else { return throw("DataView needs an ArrayBuffer") };
            let Inner::Buf(b) = &o.n else { return throw("DataView needs an ArrayBuffer") };
            let at = num_arg(a, 1, 0.0)? as usize;
            object(Inner::View(b.clone(), at, num_arg(a, 2, (b.n - at.min(b.n)) as f64)? as usize), [])
        }
        "Blob" => {
            let mut v = vec![];
            for x in arranged(&exists(a, 0))? {
                v.extend(bytes(&x)?)
            }
            let t = if let Some(o) = a.get(1) { fetch(o, "type")? } else { J::str("") };
            object(Inner::Blob(Rc::new(v)), [("type", t)])
        }
        "Map" | "WeakMap" | "Set" | "WeakSet" => {
            let set = n.ends_with("Set");
            let mut m = JsMap::default();
            if !exists(a, 0).absent() {
                for x in arranged(&a[0])? {
                    if set { m.set(x, J::Undef) } else { m.set(get_key(&x, &J::Num(0.0))?, get_key(&x, &J::Num(1.0))?) }
                }
            }
            object(Inner::JsMap(RefCell::new(m), set), [])
        }
        "Error" | "TypeError" | "RangeError" => {
            let o = make_error(&a.first().map_or(String::new(), |x| x.text()));
            put(&o, &J::str("name"), J::str(n))?;
            o
        }
        "Object" => a.first().cloned().unwrap_or(obj([])),
        "Array" => {
            if let [J::Num(k)] = a {
                arr(vec![J::Undef; k.max(0.0) as usize])
            } else {
                arr(a.to_vec())
            }
        }
        "RegExp" => {
            let (p, f) = (
                match &exists(a, 0) {
                    J::Obj(o) if let Inner::Re(_, s) = &o.n => s[1..s.rfind('/').unwrap()].to_string(),
                    x => x.text(),
                },
                a.get(1).map_or(String::new(), |x| x.text()),
            );
            object(Inner::Re(regex::Re::new(&p, &f)?, format!("/{p}/{f}")), [])
        }
        "Promise" => {
            let with_result = Rc::new(RefCell::new(J::Undef));
            let k = with_result.clone();
            call(
                &exists(a, 0),
                &[
                    native(move |a| {
                        k.replace(exists(a, 0));
                        Ok(J::Undef)
                    }),
                    native(|a| throw_value(exists(a, 0))),
                ],
            )?;

            with_result.borrow().clone()
        }
        "Date" => object(Inner::Plain, [("getTime", native(|_| Ok(J::Num(0.0))))]),
        "TimeSpan" => span_js((frac(&exists(a, 0).v())?, frac(&exists(a, 1).v())?)),
        "Hap" => {
            let w = exists(a, 0);
            hap_j(Hap {
                whole: if w.absent() { None } else { Some(seed_of(&w)?) },
                part: seed_of(&exists(a, 1))?,
                v: exists(a, 2).v(),
                tags: match exists(a, 3).v() {
                    V::Obj(o) if o.len() > 0 => Some(o),
                    _ => None,
                },
            })
        }
        "Pattern" => {
            let f = exists(a, 0);
            J::V(Rc::new(V::Pat(
                Pat::new(move |s| {
                    call(&f, &[obj([("span", span_js(s)), ("controls", obj([]))])]).and_then(|v| haps(&v)).unwrap_or_else(|e| {
                        crate::pattern::fail(e);
                        vec![]
                    })
                })
                .with_steps(a.get(1).and_then(|x| if let J::Num(x) = x { Some(Frac::from_val(*x)) } else { None })),
            )))
        }
        "OfflineAudioContext" | "AudioContext" => webaudio::construct(n, a)?,
        n => return Err(format!("unknown constructor new {n}")),
    })
}
/// The items of whatever Array.from and the like accept. { length: n } gives n empty ones
fn listed(x: &J) -> R<Vec<J>> {
    if let J::Obj(o) = x
        && matches!(o.n, Inner::Plain)
    {
        let n = fetch(x, "length")?.number_of()?;
        return (0..if n > 0.0 { n as usize } else { 0 }).map(|i| fetch(x, &i.to_string())).collect::<R<_>>();
    }
    arranged(x)
}
fn typed_from(s: Kind, v: &[J]) -> R<J> {
    let t = TypedArray::new(s, v.len());
    for (i, x) in v.iter().enumerate() {
        t.set(i, x.number_of()?)
    }
    Ok(J::TypedArray(Rc::new(t)))
}
/// JavaScript's built-ins
fn global_fn(n: &str) -> Option<J> {
    let t = |n: &str, v: Vec<(&str, J)>| {
        let o = object(Inner::Construct(n.into()), []);
        if let J::Obj(o) = &o {
            let mut p = o.p.borrow_mut();
            for (k, x) in v {
                p.insert(k, x)
            }
        }
        Some(o)
    };
    if let Some((_, s, w)) = KINDS.iter().find(|x| x.0 == n).copied() {
        return t(
            n,
            vec![
                ("BYTES_PER_ELEMENT", J::Num(w as f64)),
                ("of", native(move |a| typed_from(s, a))),
                (
                    "from",
                    native(move |a| {
                        let x = exists(a, 0);
                        let f = exists(a, 1);
                        if f.absent() {
                            return typed_from(s, &listed(&x)?);
                        }
                        if let J::Obj(o) = &x
                            && matches!(o.n, Inner::Plain)
                        {
                            let k = fetch(&x, "length")?.number_of()?.max(0.0) as usize;
                            let t = TypedArray::new(s, k);
                            let mut f = fastvm::CallSpec::new(&f, 2);
                            for i in 0..k {
                                t.set(i, f.number_of(&[J::Undef, J::Num(i as f64)])?)
                            }
                            return Ok(J::TypedArray(Rc::new(t)));
                        }
                        let v = listed(&x)?;
                        let t = TypedArray::new(s, v.len());
                        let mut f = fastvm::CallSpec::new(&f, 2);
                        for (i, x) in v.into_iter().enumerate() {
                            t.set(i, f.number_of(&[x, J::Num(i as f64)])?)
                        }
                        Ok(J::TypedArray(Rc::new(t)))
                    }),
                ),
            ],
        );
    }
    fn kv(x: &J) -> R<Vec<(Rc<str>, J)>> {
        Ok(match x {
            J::Obj(o) => o.p.borrow().iter(),
            J::Arr(_) | J::TypedArray(_) | J::Str(_) => {
                arranged(x)?.into_iter().enumerate().map(|(i, v)| (i.to_string().into(), v)).collect()
            }
            J::Undef | J::Null => return throw("Object.… needs an object"),
            _ => vec![],
        })
    }
    match n {
        "globalThis" | "window" | "self" => Some(GLOBAL.with(|s| J::Obj(s.clone()))),
        "Object" => t(
            n,
            vec![
                ("keys", native(|a| Ok(arr(kv(&exists(a, 0))?.into_iter().map(|x| J::Str(x.0)).collect())))),
                ("values", native(|a| Ok(arr(kv(&exists(a, 0))?.into_iter().map(|x| x.1).collect())))),
                ("entries", native(|a| Ok(arr(kv(&exists(a, 0))?.into_iter().map(|x| arr(vec![J::Str(x.0), x.1])).collect())))),
                (
                    "fromEntries",
                    native(|a| {
                        let o = obj([]);
                        for x in arranged(&exists(a, 0))? {
                            put(&o, &J::Str(get_key(&x, &J::Num(0.0))?.text().into()), get_key(&x, &J::Num(1.0))?)?
                        }
                        Ok(o)
                    }),
                ),
                (
                    "assign",
                    native(|a| {
                        let o = exists(a, 0);
                        for x in a.iter().skip(1).filter(|x| !x.absent()) {
                            for (k, v) in kv(x)? {
                                put(&o, &J::Str(k), v)?
                            }
                        }
                        Ok(o)
                    }),
                ),
                ("freeze", native(|a| Ok(exists(a, 0)))),
                ("create", native(|_| Ok(obj([])))),
                ("hasOwn", native(|a| arith("in", &exists(a, 1), &exists(a, 0)))),
                ("is", native(|a| Ok(J::Bool(hash_key(&exists(a, 0)) == hash_key(&exists(a, 1)))))),
            ],
        ),
        "Array" => t(
            n,
            vec![
                ("isArray", native(|a| Ok(J::Bool(matches!(exists(a, 0), J::Arr(_)))))),
                ("of", native(|a| Ok(arr(a.to_vec())))),
                (
                    "from",
                    native(|a| {
                        let v = listed(&exists(a, 0))?;
                        let f = exists(a, 1);
                        if f.absent() {
                            return Ok(arr(v));
                        }
                        let mut f = fastvm::CallSpec::new(&f, 2);
                        Ok(arr(v.into_iter().enumerate().map(|(i, v)| f.call(&[v, J::Num(i as f64)])).collect::<R<_>>()?))
                    }),
                ),
            ],
        ),
        "Promise" => t(
            n,
            vec![
                ("all", native(|a| Ok(arr(arranged(&exists(a, 0))?)))),
                (
                    "allSettled",
                    native(|a| {
                        Ok(arr(arranged(&exists(a, 0))?
                            .into_iter()
                            .map(|v| obj([("status", J::str("fulfilled")), ("value", v)]))
                            .collect()))
                    }),
                ),
                ("race", native(|a| get_key(&exists(a, 0), &J::Num(0.0)))),
                ("resolve", native(|a| Ok(exists(a, 0)))),
                ("reject", native(|a| throw_value(exists(a, 0)))),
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
        "Date" => t(n, vec![("now", native(|_| Ok(J::Num(0.0))))]),
        "performance" => Some(obj([("now", native(|_| Ok(J::Num(0.0))))])),
        "String" => t(
            n,
            vec![
                ("()", native(|a| Ok(J::Str(a.first().map_or(String::new(), |x| x.text()).into())))),
                (
                    "fromCharCode",
                    native(|a| {
                        Ok(J::Str(
                            a.iter().map(|x| Ok(char::from_u32(x.number_of()? as u32).unwrap_or('?'))).collect::<R<String>>()?.into(),
                        ))
                    }),
                ),
            ],
        ),
        "Number" => {
            let o = J::from_val(&functions::name(n)?);
            put(
                &o,
                &J::str("()"),
                native(|a| {
                    Ok(J::Num(match a.first() {
                        Some(x) => x.number_of()?,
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
                native(|a| {
                    let s = exists(a, 0).text();
                    match json_parse(&s) {
                        Some(v) => Ok(v),
                        None => throw("JSON.parse: invalid JSON"),
                    }
                }),
            ),
            ("stringify", native(|a| Ok(json_write(&exists(a, 0)).map_or(J::Undef, |s| J::Str(s.into()))))),
        ])),
        "atob" => Some(native(|a| match assets::b64(exists(a, 0).text().as_bytes()) {
            Some(b) => Ok(J::Str(b.into_iter().map(|c| c as char).collect::<String>().into())),
            None => throw("atob: invalid base64"),
        })),
        "btoa" => {
            Some(native(|a| Ok(J::Str(assets::b64_kaku(&exists(a, 0).text().chars().map(|c| c as u32 as u8).collect::<Vec<_>>()).into()))))
        }
        "URL" => Some(obj([
            ("createObjectURL", native(|a| Ok(J::Str(assets::place(&bytes(&exists(a, 0))?)?.into())))),
            ("revokeObjectURL", native(|_| Ok(J::Undef))),
        ])),
        "fetch" => Some(native(|a| {
            let u = exists(a, 0).text();
            let h = if let Some(o) = a.get(1) {
                let h = fetch(o, "headers")?;
                if h.absent() {
                    h
                } else {
                    let r = fetch(&h, "Range")?;
                    if r.absent() { fetch(&h, "range")? } else { r }
                }
            } else {
                J::Undef
            };
            let h = if h.absent() { None } else { Some(h.text()) };
            match assets::fetch_range(&u, h.as_deref()) {
                Ok(b) => Ok(object(Inner::ByteReply(if h.is_some() { 206 } else { 200 }, Rc::new(b)), [])),
                Err(e) => throw(&format!("fetch: {e}")),
            }
        })),
        "setTimeout" | "queueMicrotask" | "requestAnimationFrame" => Some(native(|a| {
            if !RETRY_CODE.replace(true) {
                let r = call(&exists(a, 0), &[]);
                RETRY_CODE.set(false);
                r?;
            }
            Ok(J::Num(0.0))
        })),
        "setInterval" | "clearInterval" | "clearTimeout" | "cancelAnimationFrame" => Some(native(|_| Ok(J::Num(0.0)))),
        "structuredClone" => Some(native(|a| Ok(J::from_val(&exists(a, 0).v())))),
        "getAudioContext" => Some(native(|_| webaudio::construct("AudioContext", &[]))),
        "getSuperdoughAudioController" => Some(native(|_| Ok(webaudio::controller()))),
        _ => None,
    }
}
fn json_write(x: &J) -> Option<String> {
    Some(match x {
        J::Undef => return None,
        J::Num(x) if !x.is_finite() => "null".into(),
        J::Null | J::Bool(_) | J::Num(_) => x.text(),
        J::Str(s) => jtext(s),
        J::Arr(_) => {
            format!("[{}]", arranged(x).ok()?.iter().map(|x| json_write(x).unwrap_or("null".into())).collect::<Vec<_>>().join(","))
        }
        J::TypedArray(t) => {
            format!("{{{}}}", t.vec().iter().enumerate().map(|(i, x)| format!("\"{i}\":{}", num_text(*x))).collect::<Vec<_>>().join(","))
        }
        J::Obj(o) => format!(
            "{{{}}}",
            o.p.borrow().iter().iter().filter_map(|(k, v)| Some(format!("{}:{}", jtext(k), json_write(v)?))).collect::<Vec<_>>().join(",")
        ),
        J::V(v) if matches!(**v, V::Pat(_)) => "{}".into(),
        _ => return None,
    })
}
/// Reads JSON, such as a list of samples
pub fn json(t: &str) -> R<V> {
    json_parse(t.trim_start_matches('\u{feff}')).map(|v| v.v()).ok_or("invalid JSON".into())
}
fn json_parse(s: &str) -> Option<J> {
    fn read_in(c: &[u8], i: &mut usize) -> Option<J> {
        let eat_ws = |i: &mut usize| {
            while c.get(*i).is_some_and(|x| x.is_ascii_whitespace()) {
                *i += 1
            }
        };
        eat_ws(i);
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
                    eat_ws(i);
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
                    v.push(read_in(c, i)?)
                }
                arr(v)
            }
            b'{' => {
                *i += 1;
                let mut h = FnSpec::default();
                let mut n = 0;
                loop {
                    eat_ws(i);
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
                    let J::Str(k) = read_in(c, i)? else { return None };
                    eat_ws(i);
                    if c.get(*i) != Some(&b':') {
                        return None;
                    }
                    *i += 1;
                    h.insert(k, read_in(c, i)?)
                }
                J::Obj(Rc::new(O { p: RefCell::new(h), n: Inner::Plain }))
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
    let v = read_in(c, &mut i)?;
    if c[i..].iter().all(|x| x.is_ascii_whitespace()) { Some(v) } else { None }
}
// ---------- methods ----------
pub fn method(x: &J, n: &str, a: &[J]) -> R<J> {
    match x {
        J::Obj(o) => {
            let g = o.p.borrow().get(n).cloned();
            if let Some(g) = g {
                return call(&g, a);
            }
            if let Some(v) = obj_method(x, o, n, a)? {
                return Ok(v);
            }
        }
        J::Arr(_) | J::TypedArray(_) => {
            if let Some(v) = arr_method(x, n, a)? {
                return Ok(v);
            }
        }
        J::Str(s) => {
            if let Some(v) = str_method(s, n, a)? {
                return Ok(v);
            }
        }
        J::Undef | J::Null => return throw(&format!("{} has no .{n}()", x.text())),
        J::V(v) => {
            if let V::Pat(p) = &**v {
                match n {
                    "query" => {
                        let s = seed_of(&fetch(&exists(a, 0), "span")?)?;
                        return Ok(arr(p.query(s.0, s.1).into_iter().map(hap_j).collect()));
                    }
                    "queryArc" => {
                        return Ok(arr(p.query(frac(&exists(a, 0).v())?, frac(&exists(a, 1).v())?).into_iter().map(hap_j).collect()));
                    }
                    _ => {}
                }
            }
        }
        J::Func(_) | J::Native(_) => match n {
            "call" => return call(x, a.get(1..).unwrap_or(&[])),
            "apply" => return call(x, &if exists(a, 1).absent() { vec![] } else { arranged(&a[1])? }),
            "bind" => {
                let (f, m) = (x.clone(), a.get(1..).unwrap_or(&[]).to_vec());
                return Ok(native(move |a| call(&f, &[&m[..], a].concat())));
            }
            _ => {}
        },
        J::Outer(m) => return method(&outer(m)?, n, a),
        _ => {}
    }
    match n {
        "then" => {
            let f = exists(a, 0);
            return if f.absent() { Ok(x.clone()) } else { call(&f, std::slice::from_ref(x)) };
        }
        "catch" if !matches!(x, J::V(_)) => return Ok(x.clone()),
        "finally" => {
            call(&exists(a, 0), &[])?;
            return Ok(x.clone());
        }
        "toString" if !matches!(x, J::V(_)) && a.is_empty() => return Ok(J::Str(x.text().into())),
        _ => {}
    }
    if let J::Arr(_) | J::TypedArray(_) | J::Obj(_) = x {
        return Err(format!("{} has no .{n}() (not supported yet, or a typo)", x.text().chars().take(60).collect::<String>()));
    }
    Ok(J::from_val(&functions::method(&x.v(), n, &vs(a))?))
}
fn obj_method(x: &J, o: &Rc<O>, n: &str, a: &[J]) -> R<Option<J>> {
    let bb = |b: &Buf, at: usize, k: usize, i: f64| -> R<usize> {
        if i >= 0.0 && i as usize + k <= b.n - at { Ok(at + i as usize) } else { throw("access outside the DataView") }
    };
    Ok(Some(match (&o.n, n) {
        (Inner::JsMap(m, _), "get") => m.borrow().get(&exists(a, 0)).unwrap_or(J::Undef),
        (Inner::JsMap(m, _), "has") => J::Bool(m.borrow().m.contains_key(&hash_key(&exists(a, 0)))),
        (Inner::JsMap(m, false), "set") => {
            m.borrow_mut().set(exists(a, 0), exists(a, 1));
            x.clone()
        }
        (Inner::JsMap(m, true), "add") => {
            m.borrow_mut().set(exists(a, 0), J::Undef);
            x.clone()
        }
        (Inner::JsMap(m, _), "delete") => J::Bool(m.borrow_mut().erase(&exists(a, 0))),
        (Inner::JsMap(m, _), "clear") => {
            *m.borrow_mut() = JsMap::default();
            J::Undef
        }
        (Inner::JsMap(m, s), "keys" | "values" | "entries") => {
            let z = m.borrow().program();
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
        (Inner::JsMap(m, s), "forEach") => {
            let z = m.borrow().program();
            for (k, v) in z {
                call(&exists(a, 0), &[if *s { k.clone() } else { v }, k, x.clone()])?;
            }
            J::Undef
        }
        (Inner::Buf(b), "slice") => {
            let (p, q) = (clip_index(a, 0, 0, b.n)?, clip_index(a, 1, b.n, b.n)?);
            object(Inner::Buf(Buf::from_val(&b.b()[p..q.max(p)])), [])
        }
        (Inner::View(b, at, _), n) if n.starts_with("set") || n.starts_with("get") => {
            let write_out = n.starts_with("set");
            let le = exists(a, if write_out { 2 } else { 1 }).truthy();
            let i = num_arg(a, 0, 0.0)?;
            let w = match &n[3..] {
                "Int8" | "Uint8" => 1,
                "Int16" | "Uint16" => 2,
                "Int32" | "Uint32" | "Float32" => 4,
                "Float64" => 8,
                _ => return Ok(None),
            };
            let p = bb(b, *at, w, i)?;
            if write_out {
                let v = exists(a, 1).number_of()?;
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
                b.place(p, &q);
                J::Undef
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
        (Inner::ByteReply(_, b) | Inner::Blob(b), "arrayBuffer") => object(Inner::Buf(Buf::from_val(b)), []),
        (Inner::ByteReply(_, b) | Inner::Blob(b), "text") => J::Str(String::from_utf8_lossy(b).into()),
        (Inner::ByteReply(_, b), "json") => match json_parse(&String::from_utf8_lossy(b)) {
            Some(v) => v,
            None => return throw("json: invalid JSON"),
        },
        (Inner::ByteReply(_, b), "blob") => object(Inner::Blob(b.clone()), []),
        (Inner::Span(h), "intersection") => {
            let q = seed_of(&exists(a, 0))?;
            let (s, e) = (h.0.max(q.0), h.1.min(q.1));
            if s > e || s == e && (s == h.1 && h.0 < h.1 || s == q.1 && q.0 < q.1) { J::Undef } else { span_js((s, e)) }
        }
        (Inner::Span(h), "withTime") => {
            span_js((frac(&call(&exists(a, 0), &[frac_js(h.0)])?.v())?, frac(&call(&exists(a, 0), &[frac_js(h.1)])?.v())?))
        }
        (Inner::Span(h), "equals") => J::Bool(seed_of(&exists(a, 0))? == *h),
        (Inner::Hap(h), "hasOnset") => J::Bool(h.whole.is_some_and(|w| w.0 == h.part.0)),
        (Inner::Hap(h), "wholeOrPart") => span_js(h.whole.unwrap_or(h.part)),
        (Inner::Hap(h), "withValue") => {
            let v = call(&exists(a, 0), &[J::from_val(&h.v)])?.v();
            hap_j(Hap { v, ..h.clone() })
        }
        (Inner::Re(r, _), "test") => J::Bool(r.search(&exists(a, 0).text().chars().collect::<Vec<_>>(), 0).is_some()),
        (Inner::Re(..), "exec") => str_method(&exists(a, 0).text().into(), "match", std::slice::from_ref(x))?.unwrap(),
        (Inner::AudioObj(m), n) => return m.call(x, n, a),
        (_, "hasOwnProperty") => J::Bool(o.p.borrow().get(&exists(a, 0).text()).is_some()),
        _ => return Ok(None),
    }))
}
fn str_method(s: &Rc<str>, n: &str, a: &[J]) -> R<Option<J>> {
    let re = if let Some(J::Obj(o)) = a.first()
        && let Inner::Re(..) = &o.n
    {
        Some(o.clone())
    } else {
        None
    };
    let c = || s.chars().collect::<Vec<char>>();
    let m = |c: &[char]| J::Str(c.iter().collect::<String>().into());
    Ok(Some(match n {
        "charCodeAt" | "codePointAt" => {
            let i = num_arg(a, 0, 0.0)?;
            let q = if i < 0.0 {
                None
            } else if s.is_ascii() {
                s.as_bytes().get(i as usize).map(|c| *c as u32)
            } else {
                s.chars().nth(i as usize).map(|c| c as u32)
            };
            q.map_or(if n == "charCodeAt" { J::Num(f64::NAN) } else { J::Undef }, |c| J::Num(c as f64))
        }
        "replace" | "replaceAll" if re.is_some() || a.get(1).is_some_and(|x| x.callable()) => {
            let c = c();
            let r = re.as_ref().map(|o| if let Inner::Re(r, _) = &o.n { r } else { unreachable!() });
            let origin = regex::Re::text(&exists(a, 0).text());
            let r = r.unwrap_or(&origin);
            let total = r.g || re.is_none() && n == "replaceAll";
            let (mut o, mut i, mut before) = (String::new(), 0, 0);
            while i <= c.len()
                && let Some(t) = r.search(&c, i)
            {
                let (p, q) = t[0].unwrap();
                o.extend(&c[before..p]);
                let g = |k: usize| t.get(k).copied().flatten().map(|(p, q)| c[p..q].iter().collect::<String>());
                if a[1].callable() {
                    let mut h: Vec<J> = (0..t.len()).map(|k| g(k).map_or(J::Undef, |s| J::Str(s.into()))).collect();
                    h.push(J::Num(p as f64));
                    h.push(J::Str(s.clone()));
                    o += &call(&a[1], &h)?.text()
                } else {
                    let w: Vec<char> = exists(a, 1).text().chars().collect();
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
                before = q;
                i = if q == p { q + 1 } else { q };
                if !total {
                    break;
                }
            }
            o.extend(&c[before.min(c.len())..]);
            J::Str(o.into())
        }
        "split"
            if let Some(o) = &re
                && let Inner::Re(r, _) = &o.n =>
        {
            let c = c();
            let (mut v, mut i, mut before) = (vec![], 0, 0);
            while i < c.len()
                && let Some(t) = r.search(&c, i)
            {
                let (p, q) = t[0].unwrap();
                if p >= c.len() {
                    break;
                }
                if q == p && p == before {
                    i = p + 1;
                    if i >= c.len() {
                        break;
                    }
                    let Some(t) = r.search(&c, i) else { break };
                    let (p, _) = t[0].unwrap();
                    if p >= c.len() {
                        break;
                    }
                    v.push(m(&c[before..p]));
                    before = p;
                    i = p;
                    continue;
                }
                v.push(m(&c[before..p]));
                v.extend((1..t.len()).map(|k| t[k].map_or(J::Undef, |(p, q)| m(&c[p..q]))));
                before = q;
                i = q.max(p + 1)
            }
            v.push(m(&c[before..]));
            arr(v)
        }
        "match" | "matchAll" | "search" => {
            let c = c();
            let origin = regex::Re::new(&exists(a, 0).text(), if n == "matchAll" { "g" } else { "" });
            let r = match &re {
                Some(o) => {
                    if let Inner::Re(r, _) = &o.n {
                        r
                    } else {
                        unreachable!()
                    }
                }
                None => match &origin {
                    Ok(r) => r,
                    Err(e) => return Err(e.clone()),
                },
            };
            let tuple_fn = |t: &regex::Hit| t.iter().map(|x| x.map_or(J::Undef, |(p, q)| m(&c[p..q]))).collect::<Vec<_>>();
            if n == "search" {
                return Ok(Some(J::Num(r.search(&c, 0).map_or(-1.0, |t| t[0].unwrap().0 as f64))));
            }
            if !r.g {
                return Ok(Some(r.search(&c, 0).map_or(J::Null, |t| arr(tuple_fn(&t)))));
            }
            let (mut v, mut i) = (vec![], 0);
            while i <= c.len()
                && let Some(t) = r.search(&c, i)
            {
                let (p, q) = t[0].unwrap();
                v.push(if n == "match" { m(&c[p..q]) } else { arr(tuple_fn(&t)) });
                i = if q == p { q + 1 } else { q }
            }
            if v.is_empty() && n == "match" { J::Null } else { arr(v) }
        }
        "indexOf" | "lastIndexOf" if n == "lastIndexOf" || a.len() > 1 => {
            let (c, k) = (c(), exists(a, 0).text().chars().collect::<Vec<_>>());
            let f = |i: &usize| c[*i..].starts_with(&k);
            let upper = (c.len() + 1).saturating_sub(k.len());
            J::Num(
                if n == "indexOf" { (clip_index(a, 1, 0, c.len())?..upper).find(f) } else { (0..upper).rev().find(f) }
                    .map_or(-1.0, |i| i as f64),
            )
        }
        "slice" | "substring" | "substr" if s.is_ascii() => {
            let l = s.len();
            let (p, q) = match n {
                "slice" => (clip_index(a, 0, 0, l)?, clip_index(a, 1, l, l)?),
                "substr" => {
                    let p = clip_index(a, 0, 0, l)?;
                    (p, (p + num_arg(a, 1, l as f64)?.max(0.0) as usize).min(l))
                }
                _ => {
                    let g = |i: usize, d: usize| num_arg(a, i, d as f64).map(|x| x.max(0.0).min(l as f64) as usize);
                    let (p, q) = (g(0, 0)?, g(1, l)?);
                    (p.min(q), p.max(q))
                }
            };
            J::Str(s[p..q.max(p)].into())
        }
        "localeCompare" => {
            let o = exists(a, 0).text();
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
/// What arrays and typed arrays have in common
fn arr_method(x: &J, n: &str, a: &[J]) -> R<Option<J>> {
    let length = || match x {
        J::Arr(v) => v.borrow().len(),
        J::TypedArray(t) => t.n,
        _ => 0,
    };
    let g = |i: usize| match x {
        J::Arr(v) => v.borrow().get(i).cloned().unwrap_or(J::Undef),
        J::TypedArray(t) if i < t.n => J::Num(t.get(i)),
        _ => J::Undef,
    };
    let l = length();
    let same_as = |v: Vec<J>| -> R<J> { if let J::TypedArray(t) = x { typed_from(t.s, &v) } else { Ok(arr(v)) } };
    let f = |i: usize| -> R<fastvm::CallSpec> {
        let f = exists(a, 0);
        if !f.callable() {
            return throw(&format!(".{n}() needs a function"));
        }
        Ok(fastvm::CallSpec::new(&f, i))
    };
    Ok(Some(match n {
        "map" if let J::TypedArray(t) = x => {
            let mut f = f(3)?;
            let o = TypedArray::new(t.s, l);
            for i in 0..l {
                o.set(i, f.number_of(&[g(i), J::Num(i as f64), x.clone()])?)
            }
            J::TypedArray(Rc::new(o))
        }
        "map" | "flatMap" | "filter" | "forEach" | "find" | "findIndex" | "some" | "every" | "findLast" | "findLastIndex" => {
            let mut f = f(3)?;
            let mut o = vec![];
            let from_end = n.starts_with("findLast");
            for i in 0..l {
                let i = if from_end { l - 1 - i } else { i };
                let v = g(i);
                let q = f.call(&[v.clone(), J::Num(i as f64), x.clone()])?;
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
                        if q.truthy() {
                            o.push(v)
                        }
                    }
                    "find" | "findLast" => {
                        if q.truthy() {
                            return Ok(Some(v));
                        }
                    }
                    "findIndex" | "findLastIndex" => {
                        if q.truthy() {
                            return Ok(Some(J::Num(i as f64)));
                        }
                    }
                    "some" => {
                        if q.truthy() {
                            return Ok(Some(J::Bool(true)));
                        }
                    }
                    "every" if !q.truthy() => {
                        return Ok(Some(J::Bool(false)));
                    }
                    _ => {}
                }
            }
            match n {
                "find" | "findLast" | "forEach" => J::Undef,
                "findIndex" | "findLastIndex" => J::Num(-1.0),
                "some" => J::Bool(false),
                "every" => J::Bool(true),
                _ => same_as(o)?,
            }
        }
        "reduce" | "reduceRight" => {
            let mut f = f(4)?;
            let right = n == "reduceRight";
            let at = |i: usize| if right { l - 1 - i } else { i };
            let (mut s, h) = match a.get(1) {
                Some(v) => (v.clone(), 0),
                None if l == 0 => return throw("cannot reduce an empty array"),
                None => (g(at(0)), 1),
            };
            for i in h..l {
                s = f.call(&[s, g(at(i)), J::Num(at(i) as f64), x.clone()])?
            }
            s
        }
        "includes" => {
            let q = exists(a, 0);
            J::Bool((0..l).any(|i| hash_key(&g(i)) == hash_key(&q)))
        }
        "indexOf" => {
            let q = exists(a, 0);
            J::Num((clip_index(a, 1, 0, l)?..l).find(|i| g(*i).same_as(&q)).map_or(-1.0, |i| i as f64))
        }
        "lastIndexOf" => {
            let q = exists(a, 0);
            J::Num((0..l).rev().find(|i| g(*i).same_as(&q)).map_or(-1.0, |i| i as f64))
        }
        "join" => {
            let k = if exists(a, 0).absent() { ",".into() } else { a[0].text() };
            J::Str(
                (0..l)
                    .map(|i| {
                        let v = g(i);
                        if v.absent() { String::new() } else { v.text() }
                    })
                    .collect::<Vec<_>>()
                    .join(&k)
                    .into(),
            )
        }
        "slice" => {
            let (p, q) = (clip_index(a, 0, 0, l)?, clip_index(a, 1, l, l)?);
            let q = q.max(p);
            match x {
                J::TypedArray(t) => {
                    let w = TypedArray::width(t.s);
                    J::TypedArray(Rc::new(TypedArray { s: t.s, b: Buf::from_val(&t.b()[p * w..q * w]), a: 0, n: q - p }))
                }
                J::Arr(v) => arr(v.borrow()[p..q].to_vec()),
                _ => J::Undef,
            }
        }
        "at" => {
            let i = num_arg(a, 0, 0.0)?;
            let i = if i < 0.0 { i + l as f64 } else { i };
            if i < 0.0 { J::Undef } else { g(i as usize) }
        }
        "keys" => arr((0..l).map(|i| J::Num(i as f64)).collect()),
        "values" => arr(arranged(x)?),
        "entries" => arr((0..l).map(|i| arr(vec![J::Num(i as f64), g(i)])).collect()),
        "toReversed" => same_as((0..l).rev().map(g).collect())?,
        "with" => {
            let mut v = arranged(x)?;
            let i = num_arg(a, 0, 0.0)?;
            let i = if i < 0.0 { i + l as f64 } else { i } as usize;
            if i >= l {
                return throw("with: index out of range");
            }
            v[i] = exists(a, 1);
            same_as(v)?
        }
        "sort" | "toSorted" => {
            let mut v = arranged(x)?;
            let f = exists(a, 0);
            if f.absent() {
                if let J::TypedArray(_) = x {
                    v.sort_by(|p, q| p.number_of().unwrap().total_cmp(&q.number_of().unwrap()))
                } else {
                    let mut w: Vec<(String, J)> = v.into_iter().map(|x| (x.text(), x)).collect();
                    w.sort_by(|p, q| p.0.encode_utf16().cmp(q.0.encode_utf16()));
                    v = w.into_iter().map(|x| x.1).collect()
                }
            } else {
                let mut f = fastvm::CallSpec::new(&f, 2);
                let mut e = None;
                sort_js(&mut v, &mut |p, q| match f.number_of(&[p.clone(), q.clone()]) {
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
                same_as(v)?
            } else {
                write_back(x, v)?;
                x.clone()
            }
        }
        "reverse" => {
            write_back(x, (0..l).rev().map(g).collect())?;
            x.clone()
        }
        "fill" => {
            let (v, p, q) = (exists(a, 0), clip_index(a, 1, 0, l)?, clip_index(a, 2, l, l)?);
            match x {
                J::TypedArray(t) => {
                    let v = v.number_of()?;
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
        "set" if let J::TypedArray(t) = x => {
            let at = num_arg(a, 1, 0.0)? as usize;
            let v = match exists(a, 0) {
                J::TypedArray(s) => s.vec(),
                v => listed(&v)?.iter().map(|x| x.number_of()).collect::<R<_>>()?,
            };
            if at + v.len() > l {
                return throw("set: the source does not fit");
            }
            for (i, x) in v.into_iter().enumerate() {
                t.set(at + i, x)
            }
            J::Undef
        }
        "subarray" if let J::TypedArray(t) = x => {
            let (p, q) = (clip_index(a, 0, 0, l)?, clip_index(a, 1, l, l)?);
            J::TypedArray(Rc::new(TypedArray { s: t.s, b: t.b.clone(), a: t.a + p * TypedArray::width(t.s), n: q.max(p) - p }))
        }
        _ => {
            let J::Arr(v) = x else { return Ok(None) };
            match n {
                "push" => {
                    v.borrow_mut().extend(a.iter().cloned());
                    J::Num(v.borrow().len() as f64)
                }
                "pop" => v.borrow_mut().pop().unwrap_or(J::Undef),
                "shift" => {
                    if l == 0 {
                        J::Undef
                    } else {
                        v.borrow_mut().remove(0)
                    }
                }
                "unshift" => {
                    v.borrow_mut().splice(0..0, a.iter().cloned());
                    J::Num(v.borrow().len() as f64)
                }
                "splice" | "toSpliced" => {
                    let p = clip_index(a, 0, 0, l)?;
                    let k = if a.len() < 2 { l - p } else { num_arg(a, 1, 0.0)?.clamp(0.0, (l - p) as f64) as usize };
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
                    fn flatten_into(v: &[J], d: f64, o: &mut Vec<J>) {
                        for x in v {
                            if let J::Arr(q) = x
                                && d >= 1.0
                            {
                                flatten_into(&q.borrow(), d - 1.0, o)
                            } else {
                                o.push(x.clone())
                            }
                        }
                    }
                    let mut o = vec![];
                    flatten_into(&v.borrow(), num_arg(a, 0, 1.0)?, &mut o);
                    arr(o)
                }
                _ => return Ok(None),
            }
        }
    }))
}
fn write_back(x: &J, v: Vec<J>) -> R<()> {
    match x {
        J::Arr(a) => {
            a.replace(v);
        }
        J::TypedArray(t) => {
            for (i, x) in v.iter().enumerate() {
                t.set(i, x.number_of()?)
            }
        }
        _ => {}
    }
    Ok(())
}
/// Stable sort. Finishes even if the comparison is inconsistent
fn sort_js(v: &mut Vec<J>, target: &mut dyn FnMut(&J, &J) -> bool) {
    if v.len() < 2 {
        return;
    }
    let mut b = v.split_off(v.len() / 2);
    sort_js(v, target);
    sort_js(&mut b, target);
    let mut o = Vec::with_capacity(v.len() + b.len());
    let (mut p, mut q) = (std::mem::take(v).into_iter().peekable(), b.into_iter().peekable());
    loop {
        match (p.peek(), q.peek()) {
            (Some(x), Some(y)) => {
                if target(x, y) {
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
// ---------- keeping computed results ----------
#[path = "memo.rs"]
mod memo;
// ---------- entry points ----------
/// A name made inside the score
pub struct Env {
    name: HashMap<String, Rc<Slot>>,
    e: Vec<J>,
}
impl Env {
    pub fn lookup(&self, n: &str) -> Option<V> {
        self.name.get(n).and_then(|b| read_in(b, &self.e).ok()).map(|j| j.v())
    }
}
/// Reads a file and runs it. Returns the value of the last expression and the table of names
pub fn run_script(src: &str) -> R<(V, Env)> {
    let (v, e) = run_js(src)?;
    Ok((v.v(), e))
}
fn run_js(src: &str) -> R<(J, Env)> {
    let mut p = P::new(src)?;
    let v = p.program()?;
    let (name, n) = p.close();
    let mut e = vec![J::Undef; n];
    fresh_scope(&name.values().cloned().collect(), &mut e);
    let mut last = J::Undef;
    for b in &v {
        if let Stmt::ExprNode(s) = b {
            last = value_of(s, &mut e)?
        } else {
            stmt(b, &mut e)?;
        }
    }
    Ok((last, Env { name, e }))
}
/// Resets globalThis and the random numbers before reading a new score
pub fn reset() {
    GLOBAL.with(|s| *s.p.borrow_mut() = FnSpec::default());
    LOOKED_UP.with_borrow_mut(|s| s.clear());
    RNG.set(SEED);
    webaudio::reset()
}
/// Turns a bytebeat formula into a function of t
pub fn expr_of(src: &str) -> R<impl FnMut(f64) -> f64> {
    let f = run_js(&format!("const sinf = (x) => Math.sin(x * Math.PI / 128), cosf = (x) => Math.cos(x * Math.PI / 128), tanf = (x) => Math.tan(x * Math.PI / 128);\n(t) => ({})", P::bytebeat(src)?))?.0;
    call(&f, &[J::Num(1.0)])?;
    let mut f = fastvm::CallSpec::new(&f, 1);
    Ok(move |t: f64| f.number_of(&[J::Num(t)]).unwrap_or(0.0))
}
