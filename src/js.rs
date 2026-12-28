//! Reads the score's script (JavaScript) into a tree. interp.rs runs it, and fastvm.rs speeds up heavy loops such as computing a waveform
//! It uses no clock and no real random numbers, so a score always gives the same list of notes. Unknown syntax and unknown functions stop with a line number
pub use crate::interp::{expr_of, run_script};
use crate::{
    interp::J,
    mini::mini,
    pattern::{Frac, Pat},
};
use std::{
    cell::{Cell, OnceCell},
    collections::HashMap,
    hash::{Hash, Hasher},
    rc::Rc,
};
pub type R<T> = Result<T, String>;
/// A map that remembers insertion order (like a JS object)
#[derive(Clone, Default, Debug)]
pub struct Obj(Vec<(Rc<str>, V)>);
impl Obj {
    pub fn new() -> Self {
        Obj(vec![])
    }
    pub fn get(&self, k: &str) -> Option<&V> {
        self.0.iter().find(|x| &*x.0 == k).map(|x| &x.1)
    }
    pub fn contains_key(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    pub fn insert(&mut self, k: impl Into<Rc<str>>, v: V) {
        let k = k.into();
        match self.0.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 = v,
            None => self.0.push((k, v)),
        }
    }
    pub fn remove(&mut self, k: &str) -> Option<V> {
        self.0.iter().position(|x| &*x.0 == k).map(|i| self.0.remove(i).1)
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&Rc<str>, &V)> {
        self.0.iter().map(|x| (&x.0, &x.1))
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn construct<const N: usize>(a: [(&str, V); N]) -> V {
        V::Obj(Rc::new(a.into_iter().collect()))
    }
}
impl<K: Into<Rc<str>>> FromIterator<(K, V)> for Obj {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(i: I) -> Self {
        let mut o = Obj::new();
        for (k, v) in i {
            o.insert(k, v)
        }
        o
    }
}
pub type Builder1 = Rc<dyn Fn(&[V]) -> R<V>>;
#[derive(Clone)]
pub enum V {
    Undef,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    List(Rc<Vec<V>>),
    Obj(Rc<Obj>),
    Pat(Pat),
    Builder1(Rc<str>, Builder1),
}
impl std::fmt::Debug for V {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}
impl V {
    pub fn truthy(&self) -> bool {
        match self {
            V::Undef => false,
            V::Bool(b) => *b,
            V::Num(x) => *x != 0.0 && !x.is_nan(),
            V::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            V::Num(x) => Some(*x),
            V::Bool(b) => Some(*b as u8 as f64),
            V::Str(s) => parse_num(s),
            _ => None,
        }
    }
    pub fn tuple_fn(n: &str, f: impl Fn(&[V]) -> R<V> + 'static) -> V {
        V::Builder1(n.into(), Rc::new(f))
    }
    pub fn list(v: Vec<V>) -> V {
        V::List(Rc::new(v))
    }
    pub fn str(s: &str) -> V {
        V::Str(s.into())
    }
    pub fn text(&self) -> String {
        match self {
            V::Undef => "undefined".into(),
            V::Bool(b) => b.to_string(),
            V::Num(x) => x.to_string(),
            V::Str(s) => s.to_string(),
            V::List(l) => l.iter().map(|x| x.text()).collect::<Vec<_>>().join(","),
            V::Obj(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{k}:{}", v.text())).collect::<Vec<_>>().join(" ")),
            V::Pat(_) => "pattern".into(),
            _ => "function".into(),
        }
    }
    pub fn same_as(&self, o: &V) -> bool {
        match (self, o) {
            (V::Undef, V::Undef) => true,
            (V::Str(a), V::Str(b)) => a == b,
            (V::Undef, _) | (_, V::Undef) => false,
            (V::Bool(a), V::Bool(b)) => a == b,
            _ => matches!((self.num(), o.num()), (Some(a), Some(b)) if a == b),
        }
    }
    /// Turns anything into a pattern (functions and undefined stay plain values). '…' is plain text. Only "…" and mini('…') are mini-notation
    pub fn pat(&self) -> R<Pat> {
        match self {
            V::Pat(p) => Ok(p.clone()),
            V::Str(s) => Ok(Pat::pure(V::Str(s.clone()))),
            v => Ok(Pat::pure(v.clone())),
        }
    }
}
/// Text to number. None if it cannot be read ("e3" and "inf" are not numbers)
pub fn parse_num(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix("0x") {
        return i64::from_str_radix(h, 16).ok().map(|x| x as f64);
    }
    if s.trim_start_matches(['-', '+', '.']).starts_with(|c: char| c.is_ascii_digit()) { s.parse().ok() } else { None }
}
pub fn call(f: &V, a: &[V]) -> R<V> {
    match f {
        V::Builder1(_, f) => f(a),
        V::Obj(o) if o.contains_key("()") => call(&o.get("()").unwrap().clone(), a),
        v => Err(format!("{} is not a function", v.text())),
    }
}
// ---------- splitting the text into tokens ----------
#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(f64),
    Str(String, bool),
    Re(String, String),
    Name(String),
    Punct(&'static str),
    End,
} // the bool of Str = written in a way that means mini-notation ("" or ``)
const GOLDEN: u64 = 0x9E3779B97F4A7C15;
impl T {
    fn number(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        match self {
            T::Num(x) => (1u8, x.to_bits()).hash(&mut h),
            T::Str(s, m) => (2u8, s, m).hash(&mut h),
            T::Re(a, b) => (3u8, a, b).hash(&mut h),
            T::Name(n) => (4u8, n).hash(&mut h),
            T::Punct(k) => (5u8, k).hash(&mut h),
            T::End => {}
        }
        h.finish()
    }
}
const SYMBOLS: [&str; 58] = [
    ">>>=", "...", "===", "!==", ">>>", "<<=", ">>=", "**=", "&&=", "||=", "??=", "<<", ">>", "**", "=>", "==", "!=", "<=", ">=", "&&",
    "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "(", ")", "[", "]", "{", "}", ",", ";", ":", "?", ".",
    "+", "-", "*", "/", "%", "<", ">", "=", "!", "&", "|", "~", "^", "#",
];
fn tokenize(s: &str) -> R<Vec<(T, usize)>> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut ln, mut o): (usize, usize, Vec<(T, usize)>) = (0, 1, vec![]);
    'soto: while i < c.len() {
        let ch = c[i];
        let before = |k: &str| c[i..].iter().take(k.len()).copied().eq(k.chars());
        if ch == '\n' {
            ln += 1;
            i += 1
        } else if ch.is_whitespace() {
            i += 1
        } else if before("//") {
            while i < c.len() && c[i] != '\n' {
                i += 1
            }
        } else if before("/*") {
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                if c[i] == '\n' {
                    ln += 1
                }
                i += 1
            }
            i += 2
        } else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|x| x.is_ascii_digit())) {
            let a = i;
            while i < c.len()
                && (c[i].is_ascii_alphanumeric()
                    || c[i] == '.'
                    || c[i] == '_'
                    || "+-".contains(c[i])
                        && "eE".contains(c[i - 1])
                        && i > a
                        && c.get(a + 1) != Some(&'x')
                        && c.get(i + 1).is_some_and(|x| x.is_ascii_digit()))
            {
                i += 1
            }
            let w: String = c[a..i].iter().collect();
            o.push((T::Num(parse_num(&w.replace('_', "")).ok_or(format!("line {ln}: cannot read the number {w}"))?), ln))
        } else if ch.is_alphabetic() || ch == '_' || ch == '$' {
            let a = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') {
                i += 1
            }
            o.push((T::Name(c[a..i].iter().collect()), ln))
        } else if "'\"`".contains(ch) {
            let l0 = ln;
            i += 1;
            let mut w = String::new();
            loop {
                match c.get(i) {
                    None => return Err(format!("line {l0}: this string is never closed")),
                    Some(x) if *x == ch => break,
                    Some('\\') => {
                        i += 1;
                        let hex = |a: usize, n: usize| {
                            c.get(a..a + n)
                                .and_then(|x| u32::from_str_radix(&x.iter().collect::<String>(), 16).ok())
                                .and_then(char::from_u32)
                        };
                        match c.get(i) {
                            Some('n') => w.push('\n'),
                            Some('t') => w.push('\t'),
                            Some('r') => w.push('\r'),
                            Some('0') => w.push('\0'),
                            Some('\n') => ln += 1,
                            Some('x') if let Some(x) = hex(i + 1, 2) => {
                                w.push(x);
                                i += 2
                            }
                            Some('u') if let Some(x) = hex(i + 1, 4) => {
                                w.push(x);
                                i += 4
                            }
                            Some(x) => w.push(*x),
                            None => {}
                        }
                    }
                    Some('$') if ch == '`' && c.get(i + 1) == Some(&'{') => {
                        return Err(format!("line {ln}: `${{}}` does not work in Strudel either. Join strings with +"));
                    }
                    Some(x) => {
                        if *x == '\n' {
                            ln += 1;
                            if ch != '`' {
                                return Err(format!("line {l0}: this string is never closed"));
                            }
                        }
                        w.push(*x)
                    }
                }
                i += 1
            }
            i += 1;
            o.push((T::Str(w, ch != '\''), l0))
        } else if ch == '/'
            && match o.last().map(|x| &x.0) {
                None => true,
                Some(T::Punct(k)) => ![")", "]", "}", "++", "--"].contains(k),
                Some(T::Name(n)) => n == "return",
                _ => false,
            }
        {
            let (mut w, mut automated) = (String::new(), false);
            i += 1;
            loop {
                match c.get(i) {
                    None | Some('\n') => return Err(format!("line {ln}: this regular expression is never closed")),
                    Some('/') if !automated => break,
                    Some('\\') => {
                        w.push('\\');
                        i += 1;
                        w.push(*c.get(i).unwrap_or(&' '))
                    }
                    Some(x) => {
                        automated = match x {
                            '[' => true,
                            ']' => false,
                            _ => automated,
                        };
                        w.push(*x)
                    }
                }
                i += 1
            }
            i += 1;
            let a = i;
            while c.get(i).is_some_and(|x| x.is_ascii_alphabetic()) {
                i += 1
            }
            o.push((T::Re(w, c[a..i].iter().collect()), ln))
        } else {
            for k in SYMBOLS {
                if before(k) && !(k == "?." && c.get(i + 2).is_some_and(|x| x.is_ascii_digit())) {
                    o.push((T::Punct(k), ln));
                    i += k.len();
                    continue 'soto;
                }
            }
            return Err(format!("line {ln}: unexpected character {ch}"));
        }
    }
    o.push((T::End, ln));
    Ok(o)
}
// ---------- the tree ----------
/// Where one variable lives. A variable that inner functions use too goes into a shared box (J::Box1)
pub struct Slot {
    pub i: usize,
    pub object: Cell<bool>,
}
/// A place where a variable name appears. If it has no home here, it is an outer name such as a Strudel function
pub struct VarRef {
    pub name: Rc<str>,
    pub b: OnceCell<Rc<Slot>>,
    by_ref: bool,
}
pub enum PatternX {
    Name(Rc<Slot>),
    RestOf(Rc<Slot>),
    DefaultTo(Box<PatternX>, ExprNode),
    List(Vec<Option<PatternX>>, Option<Rc<Slot>>),
    Obj(Vec<(Rc<str>, PatternX)>, Option<Rc<Slot>>),
} // parameters: x, ...x, x = 1, [a, , b, ...c], {a, b: c, ...d}
pub type ParamList = Vec<(PatternX, Option<ExprNode>)>;
pub enum MiniX {
    ExprNode(ExprNode),
    Stmt(Vec<Stmt>),
}
/// One function: how many slots it needs, which outer variables it captures, a key for its source, whether it looks heavy, and how often it turned out lighter than it looked
pub struct Def {
    pub params: ParamList,
    pub as_pat: MiniX,
    pub alloc_reg: usize,
    pub object: Vec<Rc<Slot>>,
    pub by_ref: Vec<(Rc<VarRef>, usize)>,
    pub hash_key: u64,
    pub is_heavy: bool,
    pub is_light: Cell<u8>,
}
pub type Line = Vec<Rc<Slot>>;
pub struct Loop {
    pub ln: usize,
    pub reset: Option<Stmt>,
    pub cond: Option<ExprNode>,
    pub step_expr: Option<ExprNode>,
    pub as_pat: Stmt,
    pub curve_of: Line,
    pub rejects: Cell<u8>,
}
pub enum Stmt {
    NoneX,
    Tags(String, ExprNode),
    Declare(Vec<(PatternX, Option<ExprNode>)>),
    Return(Option<ExprNode>),
    If(ExprNode, Box<Stmt>, Box<Stmt>),
    For(Box<Loop>),
    Of(Box<(PatternX, ExprNode, Stmt, Line)>, bool),
    Degree(Box<Stmt>, ExprNode),
    Box1(Vec<Stmt>, Line),
    Break,
    Next1,
    Throw(ExprNode),
    Try(Box<Stmt>, Option<Box<(Option<PatternX>, Stmt, Line)>>, Option<Box<Stmt>>),
    ExprNode(ExprNode),
}
pub struct ExprNode {
    pub ln: usize,
    pub k: K,
}
#[derive(Clone, Copy)]
pub enum NumLit {
    Call1(fn(f64) -> f64),
    Call2(fn(f64, f64) -> f64),
    Max,
    Min,
    Hypot,
    Rand,
}
pub type Args = Vec<(bool, ExprNode)>;
pub enum K {
    Num(f64),
    Str(Rc<str>),
    Mini(Rc<V>),
    Constant(J),
    Re(Rc<str>, Rc<str>),
    Name(Rc<VarRef>),
    List(Args),
    Obj(Vec<(Option<ExprNode>, ExprNode)>),
    Func(Rc<Def>),
    Call(Box<ExprNode>, Args, bool),
    New(Box<ExprNode>, Args),
    Math(NumLit, Args),
    Member(Box<ExprNode>, Rc<str>, bool),
    Key(Box<ExprNode>, Box<ExprNode>, bool),
    Chain(Box<ExprNode>),
    SubF(&'static str, Box<ExprNode>),
    Binary(&'static str, Box<ExprNode>, Box<ExprNode>),
    Ternary(Box<ExprNode>, Box<ExprNode>, Box<ExprNode>),
    DrawCurve(&'static str, Box<ExprNode>, Box<ExprNode>),
    IncDec(f64, bool, Box<ExprNode>),
    Seq(Box<ExprNode>, Box<ExprNode>),
}
fn number_of(n: &str) -> Option<NumLit> {
    use NumLit::*;
    Some(match n {
        "floor" => Call1(f64::floor),
        "ceil" => Call1(f64::ceil),
        "round" => Call1(|x| (x + 0.5).floor()),
        "trunc" => Call1(f64::trunc),
        "abs" => Call1(f64::abs),
        "sign" => Call1(|x| if x == 0.0 || x.is_nan() { x } else { x.signum() }),
        "sqrt" => Call1(f64::sqrt),
        "cbrt" => Call1(f64::cbrt),
        "sin" => Call1(f64::sin),
        "cos" => Call1(f64::cos),
        "tan" => Call1(f64::tan),
        "asin" => Call1(f64::asin),
        "acos" => Call1(f64::acos),
        "atan" => Call1(f64::atan),
        "sinh" => Call1(f64::sinh),
        "cosh" => Call1(f64::cosh),
        "tanh" => Call1(f64::tanh),
        "asinh" => Call1(f64::asinh),
        "acosh" => Call1(f64::acosh),
        "atanh" => Call1(f64::atanh),
        "exp" => Call1(f64::exp),
        "expm1" => Call1(f64::exp_m1),
        "log" => Call1(f64::ln),
        "log1p" => Call1(f64::ln_1p),
        "log2" => Call1(f64::log2),
        "log10" => Call1(f64::log10),
        "fround" => Call1(|x| x as f32 as f64),
        "clz32" => Call1(|x| (i32w(x) as u32).leading_zeros() as f64),
        "pow" => Call2(js_pow),
        "atan2" => Call2(f64::atan2),
        "imul" => Call2(|x, y| i32w(x).wrapping_mul(i32w(y)) as f64),
        "max" => Max,
        "min" => Min,
        "hypot" => Hypot,
        "random" => Rand,
        _ => return None,
    })
}
/// Power. Only in JavaScript, 1 to the power of infinity is not a number
pub fn js_pow(x: f64, y: f64) -> f64 {
    if y == 2.0 {
        x * x
    } else if y.is_nan() || y.is_infinite() && x.abs() == 1.0 {
        f64::NAN
    } else {
        x.powf(y)
    }
}
struct Scope {
    name: HashMap<String, Rc<Slot>>,
    pending: Vec<Rc<VarRef>>,
} // names made inside one { }, and names that have no home yet
struct Inner {
    within: Vec<Scope>,
    alloc_reg: usize,
} // a function being read
pub struct P {
    t: Vec<(T, usize)>,
    i: usize,
    f: Vec<Inner>,
    prefix: Vec<u64>,
} // running hash of the tokens so far
impl P {
    pub fn new(src: &str) -> R<P> {
        let t = tokenize(src)?;
        let mut r = vec![0u64];
        for x in &t {
            r.push(r[r.len() - 1].wrapping_mul(GOLDEN).wrapping_add(x.0.number()))
        }
        Ok(P { t, i: 0, f: vec![Inner { within: vec![Scope { name: HashMap::new(), pending: vec![] }], alloc_reg: 0 }], prefix: r })
    }
    fn hash_key(&self, a: usize) -> u64 {
        self.prefix[self.i].wrapping_sub(self.prefix[a].wrapping_mul(GOLDEN.wrapping_pow((self.i - a) as u32)))
    }
    /// Reads to the end. Functions written with `function` move to the front
    pub fn program(&mut self) -> R<Vec<Stmt>> {
        let (mut v, mut f) = (vec![], vec![]);
        while self.t[self.i].0 != T::End {
            let fun = self.is_fn_stmt();
            let b = self.stmt()?;
            if fun {
                f.push(b)
            } else if !matches!(b, Stmt::NoneX) {
                v.push(b)
            }
        }
        f.extend(v);
        Ok(f)
    }
    fn is_fn_stmt(&self) -> bool {
        self.is_name("function") || self.is_name("async") && matches!(&self.t[self.i + 1].0, T::Name(x) if x == "function")
    }
    /// bytebeat does not need the Math. prefix
    pub fn bytebeat(src: &str) -> R<String> {
        let mut o = String::new();
        for (t, _) in tokenize(src)? {
            o += &match t {
                T::Num(x) => crate::interp::num_text(x),
                T::Str(s, _) => crate::params::text(&s),
                T::Name(n) if n == "int" => "Math.floor".into(),
                T::Name(n) if number_of(&n).is_some() || ["PI", "E", "SQRT2", "LN2"].contains(&n.as_str()) => format!("Math.{n}"),
                T::Name(n) => n,
                T::Punct(k) => k.into(),
                T::Re(a, b) => format!("/{a}/{b}"),
                T::End => String::new(),
            };
            o.push(' ')
        }
        Ok(o)
    }
    /// The outermost names and their slots, after everything has been read
    pub fn close(mut self) -> (HashMap<String, Rc<Slot>>, usize) {
        let h = self.f[0].within.pop().unwrap();
        for r in h.pending {
            if let Some(b) = h.name.get(&*r.name) {
                Self::resolve(&r, b)
            }
        }
        (h.name, self.f[0].alloc_reg)
    }
    fn resolve(r: &Rc<VarRef>, b: &Rc<Slot>) {
        if r.by_ref {
            b.object.set(true)
        }
        let _ = r.b.set(b.clone());
    }
    fn place(&mut self, n: &str) -> Rc<Slot> {
        let f = self.f.last_mut().unwrap();
        let b = Rc::new(Slot { i: f.alloc_reg, object: Cell::new(false) });
        f.alloc_reg += 1;
        f.within.last_mut().unwrap().name.insert(n.into(), b.clone());
        b
    }
    fn refer(&mut self, n: &str, by_ref: bool) -> Rc<VarRef> {
        let r = Rc::new(VarRef { name: n.into(), b: OnceCell::new(), by_ref });
        self.f.last_mut().unwrap().within.last_mut().unwrap().pending.push(r.clone());
        r
    }
    fn open_scope(&mut self) {
        self.f.last_mut().unwrap().within.push(Scope { name: HashMap::new(), pending: vec![] })
    }
    fn leave(&mut self) -> Line {
        let f = self.f.last_mut().unwrap();
        let h = f.within.pop().unwrap();
        for r in h.pending {
            match h.name.get(&*r.name) {
                Some(b) => Self::resolve(&r, b),
                None => f.within.last_mut().unwrap().pending.push(r),
            }
        }
        h.name.into_values().collect()
    }
    fn ln(&self) -> usize {
        self.t[self.i].1
    }
    fn is(&self, k: &str) -> bool {
        matches!(&self.t[self.i].0, T::Punct(x) if *x == k)
    }
    fn is_name(&self, k: &str) -> bool {
        matches!(&self.t[self.i].0, T::Name(x) if x == k)
    }
    fn eat(&mut self, k: &str) -> bool {
        let b = self.is(k);
        if b {
            self.i += 1
        }
        b
    }
    fn eat_name(&mut self, k: &str) -> bool {
        let b = self.is_name(k);
        if b {
            self.i += 1
        }
        b
    }
    pub fn e<X>(&self, s: &str) -> R<X> {
        Err(format!("line {}: {s}", self.ln()))
    }
    /// The current token, as shown in errors
    fn token_text(&self) -> String {
        match &self.t[self.i].0 {
            T::Punct(x) => x.to_string(),
            T::Name(x) => x.clone(),
            T::Num(x) => x.to_string(),
            T::Str(x, _) => format!("\"{}\"", x.chars().take(12).collect::<String>()),
            T::Re(x, _) => format!("/{x}/"),
            T::End => "end of file".into(),
        }
    }
    fn expect(&mut self, k: &str) -> R<()> {
        if self.eat(k) {
            Ok(())
        } else {
            let q = self.token_text();
            self.e(&format!("expected {k} but found {q}"))
        }
    }
    fn name(&mut self) -> R<String> {
        if let T::Name(x) = self.t[self.i].0.clone() {
            self.i += 1;
            Ok(x)
        } else {
            self.e("expected a name")
        }
    }
    fn pat_kind(&mut self) -> R<PatternX> {
        if self.eat("[") {
            let (mut v, mut rest_of) = (vec![], None);
            while !self.eat("]") {
                if self.eat(",") {
                    v.push(None);
                    continue;
                }
                if self.eat("...") {
                    let n = self.name()?;
                    rest_of = Some(self.place(&n))
                } else {
                    let k = self.pat_kind()?;
                    v.push(Some(self.with_default(k)?))
                }
                if !self.is("]") {
                    self.expect(",")?
                }
            }
            Ok(PatternX::List(v, rest_of))
        } else if self.eat("{") {
            let (mut v, mut rest_of) = (vec![], None);
            while !self.eat("}") {
                if self.eat("...") {
                    let n = self.name()?;
                    rest_of = Some(self.place(&n))
                } else {
                    let n = self.name()?;
                    let k = if self.eat(":") { self.pat_kind()? } else { PatternX::Name(self.place(&n)) };
                    v.push((n.into(), self.with_default(k)?))
                }
                if !self.is("}") {
                    self.expect(",")?
                }
            }
            Ok(PatternX::Obj(v, rest_of))
        } else {
            let n = self.name()?;
            Ok(PatternX::Name(self.place(&n)))
        }
    }
    fn with_default(&mut self, k: PatternX) -> R<PatternX> {
        if self.eat("=") { Ok(PatternX::DefaultTo(k.into(), self.expr_of()?)) } else { Ok(k) }
    }
    fn declare(&mut self) -> R<Stmt> {
        let mut v = vec![];
        loop {
            let k = self.pat_kind()?;
            if !self.is("=") && !matches!(k, PatternX::Name(_)) {
                self.expect("=")?
            }
            v.push((k, if self.eat("=") { Some(self.expr_of()?) } else { None }));
            if !self.eat(",") {
                break;
            }
        }
        Ok(Stmt::Declare(v))
    }
    pub fn stmt(&mut self) -> R<Stmt> {
        let ln = self.ln();
        if self.eat(";") {
            return Ok(Stmt::NoneX);
        }
        if self.is("{") {
            return self.block();
        }
        let b = if self.is_name("const") || self.is_name("let") {
            self.i += 1;
            self.declare()?
        } else if let (T::Name(n), T::Punct(":")) = (self.t[self.i].0.clone(), &self.t[self.i + 1].0) {
            self.i += 2;
            Stmt::Tags(n, self.expr_of()?)
        } else if self.eat_name("return") {
            Stmt::Return(if self.is(";") || self.is("}") || self.ln() != ln { None } else { Some(self.sequence()?) })
        } else if self.eat_name("break") {
            Stmt::Break
        } else if self.eat_name("continue") {
            Stmt::Next1
        } else if self.eat_name("throw") {
            Stmt::Throw(self.expr_of()?)
        } else if self.eat_name("if") {
            self.expect("(")?;
            let c = self.sequence()?;
            self.expect(")")?;
            let a = self.stmt()?;
            while self.is(";") && matches!(&self.t[self.i + 1].0, T::Name(x) if x == "else") {
                self.i += 1
            }
            let b = if self.eat_name("else") { self.stmt()? } else { Stmt::NoneX };
            Stmt::If(c, a.into(), b.into())
        } else if self.eat_name("while") {
            self.expect("(")?;
            let c = self.sequence()?;
            self.expect(")")?;
            Stmt::For(
                Loop { ln, reset: None, cond: Some(c), step_expr: None, as_pat: self.stmt()?, curve_of: vec![], rejects: Cell::new(0) }
                    .into(),
            )
        } else if self.eat_name("do") {
            let b = self.stmt()?;
            while self.eat(";") {}
            if !self.eat_name("while") {
                return self.e("do must be followed by while");
            }
            self.expect("(")?;
            let c = self.sequence()?;
            self.expect(")")?;
            Stmt::Degree(b.into(), c)
        } else if self.eat_name("for") {
            self.expect("(")?;
            self.open_scope();
            let here = self.i;
            if self.is_name("const") || self.is_name("let") {
                self.i += 1;
                let k = self.pat_kind()?;
                let of = self.is_name("of");
                if of || self.is_name("in") {
                    self.i += 1;
                    let s = self.sequence()?;
                    self.expect(")")?;
                    let b = self.stmt()?;
                    let curve_of = self.leave();
                    while self.eat(";") {}
                    return Ok(Stmt::Of((k, s, b, curve_of).into(), !of));
                }
                self.i = here
            }
            let reset = if self.is(";") {
                None
            } else if self.is_name("const") || self.is_name("let") {
                self.i += 1;
                Some(self.declare()?)
            } else {
                Some(Stmt::ExprNode(self.sequence()?))
            };
            self.expect(";")?;
            let cond = if self.is(";") { None } else { Some(self.sequence()?) };
            self.expect(";")?;
            let step_expr = if self.is(")") { None } else { Some(self.sequence()?) };
            self.expect(")")?;
            let as_pat = self.stmt()?;
            let curve_of = self.leave();
            Stmt::For(Loop { ln, reset, cond, step_expr, as_pat, curve_of, rejects: Cell::new(0) }.into())
        } else if self.eat_name("try") {
            let b = self.block()?;
            let c = if self.eat_name("catch") {
                self.open_scope();
                let k = if self.eat("(") {
                    let k = self.pat_kind()?;
                    self.expect(")")?;
                    Some(k)
                } else {
                    None
                };
                let b = self.block()?;
                Some((k, b, self.leave()).into())
            } else {
                None
            };
            let f = if self.eat_name("finally") { Some(self.block()?.into()) } else { None };
            Stmt::Try(b.into(), c, f)
        } else if self.is_fn_stmt() {
            self.eat_name("async");
            self.i += 1;
            let n = self.name()?;
            let b = self.place(&n);
            let k = self.fn_paren(false)?;
            Stmt::Declare(vec![(PatternX::Name(b), Some(ExprNode { ln, k }))])
        } else if let T::Name(x) = &self.t[self.i].0
            && ["var", "class", "switch", "import", "export"].contains(&x.as_str())
            && !matches!(self.t[self.i + 1].0, T::Punct("(" | "." | ","))
        {
            return self.e(&format!("{x} is not supported (use const, let and =>)"));
        } else {
            Stmt::ExprNode(self.sequence()?)
        };
        while self.eat(";") {}
        Ok(b)
    }
    /// Inside braces. Functions written with `function` can be called before the place they are written
    fn body(&mut self) -> R<Vec<Stmt>> {
        self.expect("{")?;
        let (mut v, mut f) = (vec![], vec![]);
        while !self.eat("}") {
            let fun = self.is_fn_stmt();
            let b = self.stmt()?;
            if fun {
                f.push(b)
            } else if !matches!(b, Stmt::NoneX) {
                v.push(b)
            }
        }
        f.extend(v);
        Ok(f)
    }
    fn block(&mut self) -> R<Stmt> {
        self.open_scope();
        let v = self.body()?;
        let s = self.leave();
        while self.eat(";") {}
        Ok(Stmt::Box1(v, s))
    }
    fn is_arrow(&self) -> bool {
        // does ( start a function or is it just a parenthesis?
        let mut d = 0;
        let mut j = self.i;
        loop {
            match &self.t[j].0 {
                T::Punct("(" | "[" | "{") => d += 1,
                T::Punct(")" | "]" | "}") => {
                    d -= 1;
                    if d == 0 {
                        return self.t[j + 1].0 == T::Punct("=>");
                    }
                }
                T::End => return false,
                _ => {}
            }
            j += 1
        }
    }
    /// From (a, b = 1, ...c) on. The flag says whether => is required
    fn fn_paren(&mut self, arrow: bool) -> R<K> {
        let a = self.i;
        self.f.push(Inner { within: vec![Scope { name: HashMap::new(), pending: vec![] }], alloc_reg: 0 });
        let mut h = vec![];
        if self.eat("(") {
            while !self.eat(")") {
                if self.eat("...") {
                    let n = self.name()?;
                    h.push((PatternX::RestOf(self.place(&n)), None));
                    continue;
                }
                let k = self.pat_kind()?;
                let d = if self.eat("=") { Some(self.expr_of()?) } else { None };
                h.push((k, d));
                if !self.is(")") {
                    self.expect(",")?
                }
            }
        } else {
            h.push((self.pat_kind()?, None))
        }
        if arrow {
            self.expect("=>")?
        }
        let as_pat = if self.is("{") { MiniX::Stmt(self.body()?) } else { MiniX::ExprNode(self.expr_of()?) };
        let mut f = self.f.pop().unwrap();
        let within = f.within.pop().unwrap();
        let mut outer: Vec<(Rc<str>, Rc<Slot>)> = vec![];
        for r in within.pending {
            if let Some(b) = within.name.get(&*r.name) {
                Self::resolve(&r, b);
                continue;
            }
            let b = match outer.iter().find(|x| x.0 == r.name) {
                Some(x) => x.1.clone(),
                None => {
                    let b = Rc::new(Slot { i: f.alloc_reg, object: Cell::new(true) });
                    f.alloc_reg += 1;
                    outer.push((r.name.clone(), b.clone()));
                    b
                }
            };
            Self::resolve(&r, &b)
        }
        let by_ref = outer.into_iter().map(|(n, b)| (self.refer(&n, true), b.i)).collect();
        let t = &self.t[a..self.i];
        let is_heavy = t.iter().any(|x| match &x.0 {
            T::Name(n) => {
                matches!(n.as_str(), "for" | "while" | "OfflineAudioContext") || n.ends_with("Array") && n != "Array" && n != "isArray"
            }
            _ => false,
        });
        Ok(K::Func(Rc::new(Def {
            params: h,
            as_pat,
            alloc_reg: f.alloc_reg,
            object: within.name.into_values().collect(),
            by_ref,
            hash_key: self.hash_key(a),
            is_heavy,
            is_light: Cell::new(0),
        })))
    }
    /// Expressions joined with a comma. The answer is the last one
    pub fn sequence(&mut self) -> R<ExprNode> {
        let mut a = self.expr_of()?;
        while self.is(",") {
            let ln = self.ln();
            self.i += 1;
            let b = self.expr_of()?;
            a = ExprNode { ln, k: K::Seq(a.into(), b.into()) }
        }
        Ok(a)
    }
    pub fn expr_of(&mut self) -> R<ExprNode> {
        if self.is_name("async") && matches!(self.t[self.i + 1].0, T::Name(_) | T::Punct("(")) {
            self.i += 1
        }
        let ln = self.ln();
        if self.eat_name("function") {
            if !self.is("(") {
                return self.e("expected ( after function");
            }
            let k = self.fn_paren(false)?;
            return Ok(ExprNode { ln, k });
        }
        if matches!(self.t[self.i].0, T::Name(_)) && self.t[self.i + 1].0 == T::Punct("=>") || self.is("(") && self.is_arrow() {
            let k = self.fn_paren(true)?;
            return Ok(ExprNode { ln, k });
        }
        let c = self.binary(0)?;
        if self.eat("?") {
            let a = self.expr_of()?;
            self.expect(":")?;
            let b = self.expr_of()?;
            return Ok(ExprNode { ln, k: K::Ternary(c.into(), a.into(), b.into()) });
        }
        if let T::Punct(k) = self.t[self.i].0
            && let Some(op) = ["=", "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=", "&&=", "||=", "??="]
                .iter()
                .find(|x| **x == k)
        {
            let ln = self.ln();
            if !matches!(c.k, K::Name(_) | K::Member(..) | K::Key(..)) && !(k == "=" && matches!(c.k, K::List(_))) {
                return self.e(&format!("the left side of {k} cannot be assigned to"));
            }
            self.i += 1;
            let x = self.expr_of()?;
            return Ok(ExprNode { ln, k: K::DrawCurve(&op[..op.len() - 1], c.into(), x.into()) });
        }
        Ok(c)
    }
    fn binary(&mut self, min: u8) -> R<ExprNode> {
        let ln = self.ln();
        let mut a = if let Some(k) = ["-", "!", "+", "~"].into_iter().find(|k| self.is(k)) {
            self.i += 1;
            let x = self.binary(12)?;
            ExprNode { ln, k: if let (K::Num(n), "-") = (&x.k, k) { K::Num(-n) } else { K::SubF(k, x.into()) } }
        } else if let Some(k) = ["typeof", "delete", "void"].into_iter().find(|k| self.is_name(k)) {
            self.i += 1;
            ExprNode { ln, k: K::SubF(k, self.binary(12)?.into()) }
        } else if self.is("++") || self.is("--") {
            let d = if self.is("++") { 1.0 } else { -1.0 };
            self.i += 1;
            ExprNode { ln, k: K::IncDec(d, true, self.binary(12)?.into()) }
        } else {
            self.postfix()?
        };
        loop {
            let k = match &self.t[self.i].0 {
                T::Punct(k) => *k,
                T::Name(n) if n == "instanceof" => "instanceof",
                T::Name(n) if n == "in" => "in",
                _ => break,
            };
            let p = match k {
                "??" | "||" => 1,
                "&&" => 2,
                "|" => 3,
                "^" => 4,
                "&" => 5,
                "==" | "!=" | "===" | "!==" => 6,
                "<" | ">" | "<=" | ">=" | "instanceof" | "in" => 7,
                "<<" | ">>" | ">>>" => 8,
                "+" | "-" => 9,
                "*" | "/" | "%" => 10,
                "**" => 13,
                _ => break,
            };
            if p <= min {
                break;
            }
            let ln = self.ln();
            self.i += 1;
            let b = self.binary(if k == "**" { p - 1 } else { p })?;
            a = ExprNode { ln, k: K::Binary(k, a.into(), b.into()) }
        }
        Ok(a)
    }
    fn args_list(&mut self, t: &str) -> R<Args> {
        let mut v = vec![];
        while !self.eat(t) {
            let s = self.eat("...");
            v.push((s, self.expr_of()?));
            if !self.is(t) {
                self.expect(",")?
            }
        }
        Ok(v)
    }
    fn postfix(&mut self) -> R<ExprNode> {
        let ln = self.ln();
        let t = self.t[self.i].0.clone();
        self.i += 1;
        let mut optional = false;
        let k = match t {
            T::Num(x) => K::Num(x),
            T::Str(s, false) => K::Str(s.into()),
            T::Str(s, true) => K::Mini(Rc::new(V::Pat(mini(&s).map_err(|e| format!("line {ln}: {e}"))?))),
            T::Re(a, b) => K::Re(a.into(), b.into()),
            T::Name(n) if n == "await" => return self.binary(12),
            T::Name(n) if n == "new" => {
                let l = self.ln();
                let n = self.name()?;
                let mut f = ExprNode { ln: l, k: K::Name(self.refer(&n, false)) };
                while self.eat(".") {
                    f = ExprNode { ln: l, k: K::Member(f.into(), self.name()?.into(), false) }
                }
                K::New(f.into(), if self.eat("(") { self.args_list(")")? } else { vec![] })
            }
            T::Name(n) if n == "Math" && self.is(".") => {
                let T::Name(m) = self.t[self.i + 1].0.clone() else { return self.e("expected a name after Math.") };
                use std::f64::consts::*;
                let c = match m.as_str() {
                    "PI" => Some(PI),
                    "E" => Some(E),
                    "SQRT2" => Some(SQRT_2),
                    "SQRT1_2" => Some(FRAC_1_SQRT_2),
                    "LN2" => Some(LN_2),
                    "LN10" => Some(LN_10),
                    "LOG2E" => Some(LOG2_E),
                    "LOG10E" => Some(LOG10_E),
                    _ => None,
                };
                if let Some(c) = c {
                    self.i += 2;
                    K::Num(c)
                } else if self.t[self.i + 2].0 == T::Punct("(")
                    && let Some(f) = number_of(&m)
                {
                    self.i += 3;
                    K::Math(f, self.args_list(")")?)
                } else {
                    K::Name(self.refer(&n, false))
                }
            }
            T::Name(n) => match n.as_str() {
                "true" => K::Constant(J::Bool(true)),
                "false" => K::Constant(J::Bool(false)),
                "null" => K::Constant(J::Null),
                "undefined" => K::Constant(J::Undef),
                "this" | "super" | "yield" => {
                    self.i -= 1;
                    return self.e(&format!("{n} is not supported"));
                }
                _ => K::Name(self.refer(&n, false)),
            },
            T::Punct("(") => {
                let s = self.sequence()?;
                self.expect(")")?;
                s.k
            }
            T::Punct("[") => {
                let mut v = vec![];
                while !self.eat("]") {
                    if self.is(",") {
                        self.i += 1;
                        v.push((false, ExprNode { ln, k: K::Constant(J::Undef) }));
                        continue;
                    }
                    let s = self.eat("...");
                    v.push((s, self.expr_of()?));
                    if !self.is("]") {
                        self.expect(",")?
                    }
                }
                K::List(v)
            }
            T::Punct("{") => {
                let mut v = vec![];
                while !self.eat("}") {
                    let l = self.ln();
                    if self.eat("...") {
                        v.push((None, self.expr_of()?))
                    } else {
                        if self.is_name("async") && matches!(self.t[self.i + 1].0, T::Name(_)) {
                            self.i += 1
                        }
                        let (n, same_as) = match self.t[self.i].0.clone() {
                            T::Name(n) => {
                                self.i += 1;
                                (ExprNode { ln: l, k: K::Str(n.as_str().into()) }, Some(n))
                            }
                            T::Str(n, _) => {
                                self.i += 1;
                                (ExprNode { ln: l, k: K::Str(n.into()) }, None)
                            }
                            T::Num(n) => {
                                self.i += 1;
                                (ExprNode { ln: l, k: K::Str(crate::interp::num_text(n).into()) }, None)
                            }
                            T::Punct("[") => {
                                self.i += 1;
                                let s = self.expr_of()?;
                                self.expect("]")?;
                                (s, None)
                            }
                            _ => return self.e("expected a property name"),
                        };
                        let x = if self.eat(":") {
                            self.expr_of()?
                        } else if self.is("(") {
                            ExprNode { ln: l, k: self.fn_paren(false)? }
                        } else if let Some(n) = same_as {
                            ExprNode { ln: l, k: K::Name(self.refer(&n, false)) }
                        } else {
                            return self.e("expected :");
                        };
                        v.push((Some(n), x))
                    }
                    if !self.is("}") {
                        self.expect(",")?
                    }
                }
                K::Obj(v)
            }
            _ => {
                self.i -= 1;
                let q = self.token_text();
                return self.e(&format!("unexpected {q}"));
            }
        };
        let mut a = ExprNode { ln, k };
        loop {
            let ln = self.ln();
            if self.eat("(") {
                a = ExprNode { ln, k: K::Call(a.into(), self.args_list(")")?, false) }
            } else if self.eat("?.") {
                optional = true;
                a = ExprNode {
                    ln,
                    k: if self.eat("(") {
                        K::Call(a.into(), self.args_list(")")?, true)
                    } else if self.eat("[") {
                        let b = self.sequence()?;
                        self.expect("]")?;
                        K::Key(a.into(), b.into(), true)
                    } else {
                        K::Member(a.into(), self.name()?.into(), true)
                    },
                }
            } else if self.eat(".") {
                a = ExprNode { ln, k: K::Member(a.into(), self.name()?.into(), false) }
            } else if self.eat("[") {
                let b = self.sequence()?;
                self.expect("]")?;
                a = ExprNode { ln, k: K::Key(a.into(), b.into(), false) }
            } else {
                break;
            }
        }
        if optional {
            a = ExprNode { ln, k: K::Chain(a.into()) }
        }
        if (self.is("++") || self.is("--")) && self.ln() == self.t[self.i - 1].1 {
            let d = if self.is("++") { 1.0 } else { -1.0 };
            self.i += 1;
            a = ExprNode { ln, k: K::IncDec(d, false, a.into()) }
        }
        Ok(a)
    }
}
/// Bit operations use 32-bit integers
pub fn i32w(x: f64) -> i32 {
    if x.is_finite() { x.trunc().rem_euclid(4294967296.0) as u32 as i32 } else { 0 }
}
pub fn frac(v: &V) -> R<Frac> {
    v.num().filter(|x| x.is_finite()).map(Frac::from_val).ok_or(format!("expected a number but got {}", v.text()))
}
