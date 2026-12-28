//! 譜面のスクリプト(JavaScript)を読んで、式の木にする。動かすのは ugoku.rs、波形の計算のような重い くり返し を速くするのは hayai.rs
//! 時計も本物の乱数も使わないので、同じ譜面からは必ず同じ音の一覧が出る。知らない書き方と知らない関数は行番号つきで止まる
pub use crate::ugoku::{hashiru, shiki};
use crate::{
    mini::mini,
    pat::{Bu, Pat},
    ugoku::J,
};
use std::{
    cell::{Cell, OnceCell},
    collections::HashMap,
    hash::{Hash, Hasher},
    rc::Rc,
};
pub type R<T> = Result<T, String>;
/// 入れた順番を覚えている名前つきの箱 (JSのオブジェクトと同じ)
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
    pub fn tsukuru<const N: usize>(a: [(&str, V); N]) -> V {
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
pub type Kumi = Rc<dyn Fn(&[V]) -> R<V>>;
#[derive(Clone)]
pub enum V {
    Nai,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    List(Rc<Vec<V>>),
    Obj(Rc<Obj>),
    Pat(Pat),
    Kumi(Rc<str>, Kumi),
}
impl std::fmt::Debug for V {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.moji())
    }
}
impl V {
    pub fn shin(&self) -> bool {
        match self {
            V::Nai => false,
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
            V::Str(s) => suuji(s),
            _ => None,
        }
    }
    pub fn kumi(n: &str, f: impl Fn(&[V]) -> R<V> + 'static) -> V {
        V::Kumi(n.into(), Rc::new(f))
    }
    pub fn list(v: Vec<V>) -> V {
        V::List(Rc::new(v))
    }
    pub fn str(s: &str) -> V {
        V::Str(s.into())
    }
    pub fn moji(&self) -> String {
        match self {
            V::Nai => "undefined".into(),
            V::Bool(b) => b.to_string(),
            V::Num(x) => x.to_string(),
            V::Str(s) => s.to_string(),
            V::List(l) => l.iter().map(|x| x.moji()).collect::<Vec<_>>().join(","),
            V::Obj(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{k}:{}", v.moji())).collect::<Vec<_>>().join(" ")),
            V::Pat(_) => "pattern".into(),
            _ => "function".into(),
        }
    }
    pub fn onaji(&self, o: &V) -> bool {
        match (self, o) {
            (V::Nai, V::Nai) => true,
            (V::Str(a), V::Str(b)) => a == b,
            (V::Nai, _) | (_, V::Nai) => false,
            (V::Bool(a), V::Bool(b)) => a == b,
            _ => matches!((self.num(), o.num()), (Some(a), Some(b)) if a == b),
        }
    }
    /// 何でもパターンにする (関数や undefined も、そのままの値として)。'…' はただの文字で、ミニ記法になるのは "…" と mini('…')
    pub fn pat(&self) -> R<Pat> {
        match self {
            V::Pat(p) => Ok(p.clone()),
            V::Str(s) => Ok(Pat::pure(V::Str(s.clone()))),
            v => Ok(Pat::pure(v.clone())),
        }
    }
}
/// 文字を数に。読めないものは None ("e3" や "inf" は数ではない)
pub fn suuji(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix("0x") {
        return i64::from_str_radix(h, 16).ok().map(|x| x as f64);
    }
    if s.trim_start_matches(['-', '+', '.']).starts_with(|c: char| c.is_ascii_digit()) { s.parse().ok() } else { None }
}
pub fn yobu(f: &V, a: &[V]) -> R<V> {
    match f {
        V::Kumi(_, f) => f(a),
        V::Obj(o) if o.contains_key("()") => yobu(&o.get("()").unwrap().clone(), a),
        v => Err(format!("{} is not a function", v.moji())),
    }
}
// ---------- 文字を言葉に切る ----------
#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(f64),
    Str(String, bool),
    Re(String, String),
    Na(String),
    Ki(&'static str),
    Owari,
} // Str の bool = ミニ記法になる書き方("" か ``)
const KAKE: u64 = 0x9E3779B97F4A7C15;
impl T {
    fn bangou(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        match self {
            T::Num(x) => (1u8, x.to_bits()).hash(&mut h),
            T::Str(s, m) => (2u8, s, m).hash(&mut h),
            T::Re(a, b) => (3u8, a, b).hash(&mut h),
            T::Na(n) => (4u8, n).hash(&mut h),
            T::Ki(k) => (5u8, k).hash(&mut h),
            T::Owari => {}
        }
        h.finish()
    }
}
const KIGOU: [&str; 58] = [
    ">>>=", "...", "===", "!==", ">>>", "<<=", ">>=", "**=", "&&=", "||=", "??=", "<<", ">>", "**", "=>", "==", "!=", "<=", ">=", "&&",
    "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "(", ")", "[", "]", "{", "}", ",", ";", ":", "?", ".",
    "+", "-", "*", "/", "%", "<", ">", "=", "!", "&", "|", "~", "^", "#",
];
fn kiru(s: &str) -> R<Vec<(T, usize)>> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut ln, mut o): (usize, usize, Vec<(T, usize)>) = (0, 1, vec![]);
    'soto: while i < c.len() {
        let ch = c[i];
        let mae = |k: &str| c[i..].iter().take(k.len()).copied().eq(k.chars());
        if ch == '\n' {
            ln += 1;
            i += 1
        } else if ch.is_whitespace() {
            i += 1
        } else if mae("//") {
            while i < c.len() && c[i] != '\n' {
                i += 1
            }
        } else if mae("/*") {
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
            o.push((T::Num(suuji(&w.replace('_', "")).ok_or(format!("line {ln}: cannot read the number {w}"))?), ln))
        } else if ch.is_alphabetic() || ch == '_' || ch == '$' {
            let a = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') {
                i += 1
            }
            o.push((T::Na(c[a..i].iter().collect()), ln))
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
                Some(T::Ki(k)) => ![")", "]", "}", "++", "--"].contains(k),
                Some(T::Na(n)) => n == "return",
                _ => false,
            }
        {
            let (mut w, mut ka) = (String::new(), false);
            i += 1;
            loop {
                match c.get(i) {
                    None | Some('\n') => return Err(format!("line {ln}: this regular expression is never closed")),
                    Some('/') if !ka => break,
                    Some('\\') => {
                        w.push('\\');
                        i += 1;
                        w.push(*c.get(i).unwrap_or(&' '))
                    }
                    Some(x) => {
                        ka = match x {
                            '[' => true,
                            ']' => false,
                            _ => ka,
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
            for k in KIGOU {
                if mae(k) && !(k == "?." && c.get(i + 2).is_some_and(|x| x.is_ascii_digit())) {
                    o.push((T::Ki(k), ln));
                    i += k.len();
                    continue 'soto;
                }
            }
            return Err(format!("line {ln}: unexpected character {ch}"));
        }
    }
    o.push((T::Owari, ln));
    Ok(o)
}
// ---------- 式の木 ----------
/// 変数1つの置き場所。中の関数からも使われる変数は、箱(J::Hako)に入れて分けあう
pub struct Basho {
    pub i: usize,
    pub hako: Cell<bool>,
}
/// 変数の名前が出てきた所。置き場所が決まらなければ、Strudelの関数など外の名前
pub struct Sasu {
    pub na: Rc<str>,
    pub b: OnceCell<Rc<Basho>>,
    tori: bool,
}
pub enum Kata {
    Na(Rc<Basho>),
    Nokori(Rc<Basho>),
    Kihon(Box<Kata>, Shiki),
    List(Vec<Option<Kata>>, Option<Rc<Basho>>),
    Obj(Vec<(Rc<str>, Kata)>, Option<Rc<Basho>>),
} // 受け取り方: x, ...x, x = 1, [a, , b, ...c], {a, b: c, ...d}
pub type Hiki = Vec<(Kata, Option<Shiki>)>;
pub enum Mi {
    Shiki(Shiki),
    Bun(Vec<Bun>),
}
/// 関数1つ。okiba = 変数の置き場所の数, tori = 外から持ってくる変数, kagi = 書いてあることの番号, omoi = 計算が重そうか, karui = 思ったより軽かった回数
pub struct Def {
    pub hiki: Hiki,
    pub mi: Mi,
    pub okiba: usize,
    pub hako: Vec<Rc<Basho>>,
    pub tori: Vec<(Rc<Sasu>, usize)>,
    pub kagi: u64,
    pub omoi: bool,
    pub karui: Cell<u8>,
}
pub type Sen = Vec<Rc<Basho>>;
pub struct Kurikaeshi {
    pub ln: usize,
    pub hajime: Option<Bun>,
    pub jouken: Option<Shiki>,
    pub tsugi: Option<Shiki>,
    pub mi: Bun,
    pub sen: Sen,
    pub dame: Cell<u8>,
}
pub enum Bun {
    Nashi,
    Fuda(String, Shiki),
    Sengen(Vec<(Kata, Option<Shiki>)>),
    Return(Option<Shiki>),
    Moshi(Shiki, Box<Bun>, Box<Bun>),
    For(Box<Kurikaeshi>),
    Of(Box<(Kata, Shiki, Bun, Sen)>, bool),
    Do(Box<Bun>, Shiki),
    Hako(Vec<Bun>, Sen),
    Yameru,
    Tsugi,
    Nageru(Shiki),
    Tamesu(Box<Bun>, Option<Box<(Option<Kata>, Bun, Sen)>>, Option<Box<Bun>>),
    Shiki(Shiki),
}
pub struct Shiki {
    pub ln: usize,
    pub k: K,
}
#[derive(Clone, Copy)]
pub enum Suu {
    Hito(fn(f64) -> f64),
    Futa(fn(f64, f64) -> f64),
    Max,
    Min,
    Hypot,
    Ran,
}
pub type Narabi = Vec<(bool, Shiki)>;
pub enum K {
    Num(f64),
    Str(Rc<str>),
    Mini(Rc<V>),
    Tei(J),
    Re(Rc<str>, Rc<str>),
    Na(Rc<Sasu>),
    List(Narabi),
    Obj(Vec<(Option<Shiki>, Shiki)>),
    Fun(Rc<Def>),
    Yobu(Box<Shiki>, Narabi, bool),
    New(Box<Shiki>, Narabi),
    Math(Suu, Narabi),
    Ten(Box<Shiki>, Rc<str>, bool),
    Kagi(Box<Shiki>, Box<Shiki>, bool),
    Kusari(Box<Shiki>),
    Hiku(&'static str, Box<Shiki>),
    Niko(&'static str, Box<Shiki>, Box<Shiki>),
    Sanko(Box<Shiki>, Box<Shiki>, Box<Shiki>),
    Kaku(&'static str, Box<Shiki>, Box<Shiki>),
    Zou(f64, bool, Box<Shiki>),
    Jun(Box<Shiki>, Box<Shiki>),
}
fn suu(n: &str) -> Option<Suu> {
    use Suu::*;
    Some(match n {
        "floor" => Hito(f64::floor),
        "ceil" => Hito(f64::ceil),
        "round" => Hito(|x| (x + 0.5).floor()),
        "trunc" => Hito(f64::trunc),
        "abs" => Hito(f64::abs),
        "sign" => Hito(|x| if x == 0.0 || x.is_nan() { x } else { x.signum() }),
        "sqrt" => Hito(f64::sqrt),
        "cbrt" => Hito(f64::cbrt),
        "sin" => Hito(f64::sin),
        "cos" => Hito(f64::cos),
        "tan" => Hito(f64::tan),
        "asin" => Hito(f64::asin),
        "acos" => Hito(f64::acos),
        "atan" => Hito(f64::atan),
        "sinh" => Hito(f64::sinh),
        "cosh" => Hito(f64::cosh),
        "tanh" => Hito(f64::tanh),
        "asinh" => Hito(f64::asinh),
        "acosh" => Hito(f64::acosh),
        "atanh" => Hito(f64::atanh),
        "exp" => Hito(f64::exp),
        "expm1" => Hito(f64::exp_m1),
        "log" => Hito(f64::ln),
        "log1p" => Hito(f64::ln_1p),
        "log2" => Hito(f64::log2),
        "log10" => Hito(f64::log10),
        "fround" => Hito(|x| x as f32 as f64),
        "clz32" => Hito(|x| (i32w(x) as u32).leading_zeros() as f64),
        "pow" => Futa(beki),
        "atan2" => Futa(f64::atan2),
        "imul" => Futa(|x, y| i32w(x).wrapping_mul(i32w(y)) as f64),
        "max" => Max,
        "min" => Min,
        "hypot" => Hypot,
        "random" => Ran,
        _ => return None,
    })
}
/// べき乗。1の無限乗だけJavaScriptは数じゃない
pub fn beki(x: f64, y: f64) -> f64 {
    if y == 2.0 {
        x * x
    } else if y.is_nan() || y.is_infinite() && x.abs() == 1.0 {
        f64::NAN
    } else {
        x.powf(y)
    }
}
struct Han {
    na: HashMap<String, Rc<Basho>>,
    mada: Vec<Rc<Sasu>>,
} // 1つの { } の中で作った名前と、置き場所がまだ決まっていない名前
struct Naka {
    han: Vec<Han>,
    okiba: usize,
} // 読んでいる途中の関数
pub struct P {
    t: Vec<(T, usize)>,
    i: usize,
    f: Vec<Naka>,
    ruiseki: Vec<u64>,
} // ruiseki = 言葉の番号を前から足していったもの
impl P {
    pub fn new(src: &str) -> R<P> {
        let t = kiru(src)?;
        let mut r = vec![0u64];
        for x in &t {
            r.push(r[r.len() - 1].wrapping_mul(KAKE).wrapping_add(x.0.bangou()))
        }
        Ok(P { t, i: 0, f: vec![Naka { han: vec![Han { na: HashMap::new(), mada: vec![] }], okiba: 0 }], ruiseki: r })
    }
    fn kagi(&self, a: usize) -> u64 {
        self.ruiseki[self.i].wrapping_sub(self.ruiseki[a].wrapping_mul(KAKE.wrapping_pow((self.i - a) as u32)))
    }
    /// 最後まで読む。function で書いた関数は前に出す
    pub fn zenbu(&mut self) -> R<Vec<Bun>> {
        let (mut v, mut f) = (vec![], vec![]);
        while self.t[self.i].0 != T::Owari {
            let fun = self.fun_bun();
            let b = self.bun()?;
            if fun {
                f.push(b)
            } else if !matches!(b, Bun::Nashi) {
                v.push(b)
            }
        }
        f.extend(v);
        Ok(f)
    }
    fn fun_bun(&self) -> bool {
        self.na_is("function") || self.na_is("async") && matches!(&self.t[self.i + 1].0, T::Na(x) if x == "function")
    }
    /// bytebeat では Math. を書かなくていい
    pub fn bytebeat(src: &str) -> R<String> {
        let mut o = String::new();
        for (t, _) in kiru(src)? {
            o += &match t {
                T::Num(x) => crate::ugoku::kazu_moji(x),
                T::Str(s, _) => crate::atai::moji(&s),
                T::Na(n) if n == "int" => "Math.floor".into(),
                T::Na(n) if suu(&n).is_some() || ["PI", "E", "SQRT2", "LN2"].contains(&n.as_str()) => format!("Math.{n}"),
                T::Na(n) => n,
                T::Ki(k) => k.into(),
                T::Re(a, b) => format!("/{a}/{b}"),
                T::Owari => String::new(),
            };
            o.push(' ')
        }
        Ok(o)
    }
    /// 全部読み終わったあとの、いちばん外の名前と置き場所
    pub fn shimeru(mut self) -> (HashMap<String, Rc<Basho>>, usize) {
        let h = self.f[0].han.pop().unwrap();
        for r in h.mada {
            if let Some(b) = h.na.get(&*r.na) {
                Self::kimeru(&r, b)
            }
        }
        (h.na, self.f[0].okiba)
    }
    fn kimeru(r: &Rc<Sasu>, b: &Rc<Basho>) {
        if r.tori {
            b.hako.set(true)
        }
        let _ = r.b.set(b.clone());
    }
    fn oku(&mut self, n: &str) -> Rc<Basho> {
        let f = self.f.last_mut().unwrap();
        let b = Rc::new(Basho { i: f.okiba, hako: Cell::new(false) });
        f.okiba += 1;
        f.han.last_mut().unwrap().na.insert(n.into(), b.clone());
        b
    }
    fn sasu(&mut self, n: &str, tori: bool) -> Rc<Sasu> {
        let r = Rc::new(Sasu { na: n.into(), b: OnceCell::new(), tori });
        self.f.last_mut().unwrap().han.last_mut().unwrap().mada.push(r.clone());
        r
    }
    fn akeru(&mut self) {
        self.f.last_mut().unwrap().han.push(Han { na: HashMap::new(), mada: vec![] })
    }
    fn tojiru(&mut self) -> Sen {
        let f = self.f.last_mut().unwrap();
        let h = f.han.pop().unwrap();
        for r in h.mada {
            match h.na.get(&*r.na) {
                Some(b) => Self::kimeru(&r, b),
                None => f.han.last_mut().unwrap().mada.push(r),
            }
        }
        h.na.into_values().collect()
    }
    fn ln(&self) -> usize {
        self.t[self.i].1
    }
    fn is(&self, k: &str) -> bool {
        matches!(&self.t[self.i].0, T::Ki(x) if *x == k)
    }
    fn na_is(&self, k: &str) -> bool {
        matches!(&self.t[self.i].0, T::Na(x) if x == k)
    }
    fn eat(&mut self, k: &str) -> bool {
        let b = self.is(k);
        if b {
            self.i += 1
        }
        b
    }
    fn na_eat(&mut self, k: &str) -> bool {
        let b = self.na_is(k);
        if b {
            self.i += 1
        }
        b
    }
    pub fn e<X>(&self, s: &str) -> R<X> {
        Err(format!("line {}: {s}", self.ln()))
    }
    /// いまの言葉を、エラーに出す形で
    fn ima_moji(&self) -> String {
        match &self.t[self.i].0 {
            T::Ki(x) => x.to_string(),
            T::Na(x) => x.clone(),
            T::Num(x) => x.to_string(),
            T::Str(x, _) => format!("\"{}\"", x.chars().take(12).collect::<String>()),
            T::Re(x, _) => format!("/{x}/"),
            T::Owari => "end of file".into(),
        }
    }
    fn iru(&mut self, k: &str) -> R<()> {
        if self.eat(k) {
            Ok(())
        } else {
            let q = self.ima_moji();
            self.e(&format!("expected {k} but found {q}"))
        }
    }
    fn na(&mut self) -> R<String> {
        if let T::Na(x) = self.t[self.i].0.clone() {
            self.i += 1;
            Ok(x)
        } else {
            self.e("expected a name")
        }
    }
    fn kata(&mut self) -> R<Kata> {
        if self.eat("[") {
            let (mut v, mut nokori) = (vec![], None);
            while !self.eat("]") {
                if self.eat(",") {
                    v.push(None);
                    continue;
                }
                if self.eat("...") {
                    let n = self.na()?;
                    nokori = Some(self.oku(&n))
                } else {
                    let k = self.kata()?;
                    v.push(Some(self.kihon(k)?))
                }
                if !self.is("]") {
                    self.iru(",")?
                }
            }
            Ok(Kata::List(v, nokori))
        } else if self.eat("{") {
            let (mut v, mut nokori) = (vec![], None);
            while !self.eat("}") {
                if self.eat("...") {
                    let n = self.na()?;
                    nokori = Some(self.oku(&n))
                } else {
                    let n = self.na()?;
                    let k = if self.eat(":") { self.kata()? } else { Kata::Na(self.oku(&n)) };
                    v.push((n.into(), self.kihon(k)?))
                }
                if !self.is("}") {
                    self.iru(",")?
                }
            }
            Ok(Kata::Obj(v, nokori))
        } else {
            let n = self.na()?;
            Ok(Kata::Na(self.oku(&n)))
        }
    }
    fn kihon(&mut self, k: Kata) -> R<Kata> {
        if self.eat("=") { Ok(Kata::Kihon(k.into(), self.shiki()?)) } else { Ok(k) }
    }
    fn sengen(&mut self) -> R<Bun> {
        let mut v = vec![];
        loop {
            let k = self.kata()?;
            if !self.is("=") && !matches!(k, Kata::Na(_)) {
                self.iru("=")?
            }
            v.push((k, if self.eat("=") { Some(self.shiki()?) } else { None }));
            if !self.eat(",") {
                break;
            }
        }
        Ok(Bun::Sengen(v))
    }
    pub fn bun(&mut self) -> R<Bun> {
        let ln = self.ln();
        if self.eat(";") {
            return Ok(Bun::Nashi);
        }
        if self.is("{") {
            return self.block();
        }
        let b = if self.na_is("const") || self.na_is("let") {
            self.i += 1;
            self.sengen()?
        } else if let (T::Na(n), T::Ki(":")) = (self.t[self.i].0.clone(), &self.t[self.i + 1].0) {
            self.i += 2;
            Bun::Fuda(n, self.shiki()?)
        } else if self.na_eat("return") {
            Bun::Return(if self.is(";") || self.is("}") || self.ln() != ln { None } else { Some(self.retsu()?) })
        } else if self.na_eat("break") {
            Bun::Yameru
        } else if self.na_eat("continue") {
            Bun::Tsugi
        } else if self.na_eat("throw") {
            Bun::Nageru(self.shiki()?)
        } else if self.na_eat("if") {
            self.iru("(")?;
            let c = self.retsu()?;
            self.iru(")")?;
            let a = self.bun()?;
            while self.is(";") && matches!(&self.t[self.i + 1].0, T::Na(x) if x == "else") {
                self.i += 1
            }
            let b = if self.na_eat("else") { self.bun()? } else { Bun::Nashi };
            Bun::Moshi(c, a.into(), b.into())
        } else if self.na_eat("while") {
            self.iru("(")?;
            let c = self.retsu()?;
            self.iru(")")?;
            Bun::For(Kurikaeshi { ln, hajime: None, jouken: Some(c), tsugi: None, mi: self.bun()?, sen: vec![], dame: Cell::new(0) }.into())
        } else if self.na_eat("do") {
            let b = self.bun()?;
            while self.eat(";") {}
            if !self.na_eat("while") {
                return self.e("do must be followed by while");
            }
            self.iru("(")?;
            let c = self.retsu()?;
            self.iru(")")?;
            Bun::Do(b.into(), c)
        } else if self.na_eat("for") {
            self.iru("(")?;
            self.akeru();
            let kon = self.i;
            if self.na_is("const") || self.na_is("let") {
                self.i += 1;
                let k = self.kata()?;
                let of = self.na_is("of");
                if of || self.na_is("in") {
                    self.i += 1;
                    let s = self.retsu()?;
                    self.iru(")")?;
                    let b = self.bun()?;
                    let sen = self.tojiru();
                    while self.eat(";") {}
                    return Ok(Bun::Of((k, s, b, sen).into(), !of));
                }
                self.i = kon
            }
            let hajime = if self.is(";") {
                None
            } else if self.na_is("const") || self.na_is("let") {
                self.i += 1;
                Some(self.sengen()?)
            } else {
                Some(Bun::Shiki(self.retsu()?))
            };
            self.iru(";")?;
            let jouken = if self.is(";") { None } else { Some(self.retsu()?) };
            self.iru(";")?;
            let tsugi = if self.is(")") { None } else { Some(self.retsu()?) };
            self.iru(")")?;
            let mi = self.bun()?;
            let sen = self.tojiru();
            Bun::For(Kurikaeshi { ln, hajime, jouken, tsugi, mi, sen, dame: Cell::new(0) }.into())
        } else if self.na_eat("try") {
            let b = self.block()?;
            let c = if self.na_eat("catch") {
                self.akeru();
                let k = if self.eat("(") {
                    let k = self.kata()?;
                    self.iru(")")?;
                    Some(k)
                } else {
                    None
                };
                let b = self.block()?;
                Some((k, b, self.tojiru()).into())
            } else {
                None
            };
            let f = if self.na_eat("finally") { Some(self.block()?.into()) } else { None };
            Bun::Tamesu(b.into(), c, f)
        } else if self.fun_bun() {
            self.na_eat("async");
            self.i += 1;
            let n = self.na()?;
            let b = self.oku(&n);
            let k = self.fun_kakko(false)?;
            Bun::Sengen(vec![(Kata::Na(b), Some(Shiki { ln, k }))])
        } else if let T::Na(x) = &self.t[self.i].0
            && ["var", "class", "switch", "import", "export"].contains(&x.as_str())
            && !matches!(self.t[self.i + 1].0, T::Ki("(" | "." | ","))
        {
            return self.e(&format!("{x} is not supported (use const, let and =>)"));
        } else {
            Bun::Shiki(self.retsu()?)
        };
        while self.eat(";") {}
        Ok(b)
    }
    /// 中かっこの中。function で書いた関数は、書いてある場所より前からでも呼べる
    fn nakami(&mut self) -> R<Vec<Bun>> {
        self.iru("{")?;
        let (mut v, mut f) = (vec![], vec![]);
        while !self.eat("}") {
            let fun = self.fun_bun();
            let b = self.bun()?;
            if fun {
                f.push(b)
            } else if !matches!(b, Bun::Nashi) {
                v.push(b)
            }
        }
        f.extend(v);
        Ok(f)
    }
    fn block(&mut self) -> R<Bun> {
        self.akeru();
        let v = self.nakami()?;
        let s = self.tojiru();
        while self.eat(";") {}
        Ok(Bun::Hako(v, s))
    }
    fn yaji(&self) -> bool {
        // ( から始まるのが関数か、ただの括弧か
        let mut d = 0;
        let mut j = self.i;
        loop {
            match &self.t[j].0 {
                T::Ki("(" | "[" | "{") => d += 1,
                T::Ki(")" | "]" | "}") => {
                    d -= 1;
                    if d == 0 {
                        return self.t[j + 1].0 == T::Ki("=>");
                    }
                }
                T::Owari => return false,
                _ => {}
            }
            j += 1
        }
    }
    /// (a, b = 1, ...c) から後ろ。ya = => がいる書き方
    fn fun_kakko(&mut self, ya: bool) -> R<K> {
        let a = self.i;
        self.f.push(Naka { han: vec![Han { na: HashMap::new(), mada: vec![] }], okiba: 0 });
        let mut h = vec![];
        if self.eat("(") {
            while !self.eat(")") {
                if self.eat("...") {
                    let n = self.na()?;
                    h.push((Kata::Nokori(self.oku(&n)), None));
                    continue;
                }
                let k = self.kata()?;
                let d = if self.eat("=") { Some(self.shiki()?) } else { None };
                h.push((k, d));
                if !self.is(")") {
                    self.iru(",")?
                }
            }
        } else {
            h.push((self.kata()?, None))
        }
        if ya {
            self.iru("=>")?
        }
        let mi = if self.is("{") { Mi::Bun(self.nakami()?) } else { Mi::Shiki(self.shiki()?) };
        let mut f = self.f.pop().unwrap();
        let han = f.han.pop().unwrap();
        let mut soto: Vec<(Rc<str>, Rc<Basho>)> = vec![];
        for r in han.mada {
            if let Some(b) = han.na.get(&*r.na) {
                Self::kimeru(&r, b);
                continue;
            }
            let b = match soto.iter().find(|x| x.0 == r.na) {
                Some(x) => x.1.clone(),
                None => {
                    let b = Rc::new(Basho { i: f.okiba, hako: Cell::new(true) });
                    f.okiba += 1;
                    soto.push((r.na.clone(), b.clone()));
                    b
                }
            };
            Self::kimeru(&r, &b)
        }
        let tori = soto.into_iter().map(|(n, b)| (self.sasu(&n, true), b.i)).collect();
        let t = &self.t[a..self.i];
        let omoi = t.iter().any(|x| match &x.0 {
            T::Na(n) => {
                matches!(n.as_str(), "for" | "while" | "OfflineAudioContext") || n.ends_with("Array") && n != "Array" && n != "isArray"
            }
            _ => false,
        });
        Ok(K::Fun(Rc::new(Def {
            hiki: h,
            mi,
            okiba: f.okiba,
            hako: han.na.into_values().collect(),
            tori,
            kagi: self.kagi(a),
            omoi,
            karui: Cell::new(0),
        })))
    }
    /// , でつないだ式。答えは最後のもの
    pub fn retsu(&mut self) -> R<Shiki> {
        let mut a = self.shiki()?;
        while self.is(",") {
            let ln = self.ln();
            self.i += 1;
            let b = self.shiki()?;
            a = Shiki { ln, k: K::Jun(a.into(), b.into()) }
        }
        Ok(a)
    }
    pub fn shiki(&mut self) -> R<Shiki> {
        if self.na_is("async") && matches!(self.t[self.i + 1].0, T::Na(_) | T::Ki("(")) {
            self.i += 1
        }
        let ln = self.ln();
        if self.na_eat("function") {
            if !self.is("(") {
                return self.e("expected ( after function");
            }
            let k = self.fun_kakko(false)?;
            return Ok(Shiki { ln, k });
        }
        if matches!(self.t[self.i].0, T::Na(_)) && self.t[self.i + 1].0 == T::Ki("=>") || self.is("(") && self.yaji() {
            let k = self.fun_kakko(true)?;
            return Ok(Shiki { ln, k });
        }
        let c = self.niko(0)?;
        if self.eat("?") {
            let a = self.shiki()?;
            self.iru(":")?;
            let b = self.shiki()?;
            return Ok(Shiki { ln, k: K::Sanko(c.into(), a.into(), b.into()) });
        }
        if let T::Ki(k) = self.t[self.i].0
            && let Some(op) = ["=", "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=", "&&=", "||=", "??="]
                .iter()
                .find(|x| **x == k)
        {
            let ln = self.ln();
            if !matches!(c.k, K::Na(_) | K::Ten(..) | K::Kagi(..)) && !(k == "=" && matches!(c.k, K::List(_))) {
                return self.e(&format!("the left side of {k} cannot be assigned to"));
            }
            self.i += 1;
            let x = self.shiki()?;
            return Ok(Shiki { ln, k: K::Kaku(&op[..op.len() - 1], c.into(), x.into()) });
        }
        Ok(c)
    }
    fn niko(&mut self, min: u8) -> R<Shiki> {
        let ln = self.ln();
        let mut a = if let Some(k) = ["-", "!", "+", "~"].into_iter().find(|k| self.is(k)) {
            self.i += 1;
            let x = self.niko(12)?;
            Shiki { ln, k: if let (K::Num(n), "-") = (&x.k, k) { K::Num(-n) } else { K::Hiku(k, x.into()) } }
        } else if let Some(k) = ["typeof", "delete", "void"].into_iter().find(|k| self.na_is(k)) {
            self.i += 1;
            Shiki { ln, k: K::Hiku(k, self.niko(12)?.into()) }
        } else if self.is("++") || self.is("--") {
            let d = if self.is("++") { 1.0 } else { -1.0 };
            self.i += 1;
            Shiki { ln, k: K::Zou(d, true, self.niko(12)?.into()) }
        } else {
            self.ato()?
        };
        loop {
            let k = match &self.t[self.i].0 {
                T::Ki(k) => *k,
                T::Na(n) if n == "instanceof" => "instanceof",
                T::Na(n) if n == "in" => "in",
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
            let b = self.niko(if k == "**" { p - 1 } else { p })?;
            a = Shiki { ln, k: K::Niko(k, a.into(), b.into()) }
        }
        Ok(a)
    }
    fn narabi(&mut self, t: &str) -> R<Narabi> {
        let mut v = vec![];
        while !self.eat(t) {
            let s = self.eat("...");
            v.push((s, self.shiki()?));
            if !self.is(t) {
                self.iru(",")?
            }
        }
        Ok(v)
    }
    fn ato(&mut self) -> R<Shiki> {
        let ln = self.ln();
        let t = self.t[self.i].0.clone();
        self.i += 1;
        let mut nazo = false;
        let k = match t {
            T::Num(x) => K::Num(x),
            T::Str(s, false) => K::Str(s.into()),
            T::Str(s, true) => K::Mini(Rc::new(V::Pat(mini(&s).map_err(|e| format!("line {ln}: {e}"))?))),
            T::Re(a, b) => K::Re(a.into(), b.into()),
            T::Na(n) if n == "await" => return self.niko(12),
            T::Na(n) if n == "new" => {
                let l = self.ln();
                let n = self.na()?;
                let mut f = Shiki { ln: l, k: K::Na(self.sasu(&n, false)) };
                while self.eat(".") {
                    f = Shiki { ln: l, k: K::Ten(f.into(), self.na()?.into(), false) }
                }
                K::New(f.into(), if self.eat("(") { self.narabi(")")? } else { vec![] })
            }
            T::Na(n) if n == "Math" && self.is(".") => {
                let T::Na(m) = self.t[self.i + 1].0.clone() else { return self.e("expected a name after Math.") };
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
                } else if self.t[self.i + 2].0 == T::Ki("(")
                    && let Some(f) = suu(&m)
                {
                    self.i += 3;
                    K::Math(f, self.narabi(")")?)
                } else {
                    K::Na(self.sasu(&n, false))
                }
            }
            T::Na(n) => match n.as_str() {
                "true" => K::Tei(J::Bool(true)),
                "false" => K::Tei(J::Bool(false)),
                "null" => K::Tei(J::Null),
                "undefined" => K::Tei(J::Nai),
                "this" | "super" | "yield" => {
                    self.i -= 1;
                    return self.e(&format!("{n} is not supported"));
                }
                _ => K::Na(self.sasu(&n, false)),
            },
            T::Ki("(") => {
                let s = self.retsu()?;
                self.iru(")")?;
                s.k
            }
            T::Ki("[") => {
                let mut v = vec![];
                while !self.eat("]") {
                    if self.is(",") {
                        self.i += 1;
                        v.push((false, Shiki { ln, k: K::Tei(J::Nai) }));
                        continue;
                    }
                    let s = self.eat("...");
                    v.push((s, self.shiki()?));
                    if !self.is("]") {
                        self.iru(",")?
                    }
                }
                K::List(v)
            }
            T::Ki("{") => {
                let mut v = vec![];
                while !self.eat("}") {
                    let l = self.ln();
                    if self.eat("...") {
                        v.push((None, self.shiki()?))
                    } else {
                        if self.na_is("async") && matches!(self.t[self.i + 1].0, T::Na(_)) {
                            self.i += 1
                        }
                        let (n, onaji) = match self.t[self.i].0.clone() {
                            T::Na(n) => {
                                self.i += 1;
                                (Shiki { ln: l, k: K::Str(n.as_str().into()) }, Some(n))
                            }
                            T::Str(n, _) => {
                                self.i += 1;
                                (Shiki { ln: l, k: K::Str(n.into()) }, None)
                            }
                            T::Num(n) => {
                                self.i += 1;
                                (Shiki { ln: l, k: K::Str(crate::ugoku::kazu_moji(n).into()) }, None)
                            }
                            T::Ki("[") => {
                                self.i += 1;
                                let s = self.shiki()?;
                                self.iru("]")?;
                                (s, None)
                            }
                            _ => return self.e("expected a property name"),
                        };
                        let x = if self.eat(":") {
                            self.shiki()?
                        } else if self.is("(") {
                            Shiki { ln: l, k: self.fun_kakko(false)? }
                        } else if let Some(n) = onaji {
                            Shiki { ln: l, k: K::Na(self.sasu(&n, false)) }
                        } else {
                            return self.e("expected :");
                        };
                        v.push((Some(n), x))
                    }
                    if !self.is("}") {
                        self.iru(",")?
                    }
                }
                K::Obj(v)
            }
            _ => {
                self.i -= 1;
                let q = self.ima_moji();
                return self.e(&format!("unexpected {q}"));
            }
        };
        let mut a = Shiki { ln, k };
        loop {
            let ln = self.ln();
            if self.eat("(") {
                a = Shiki { ln, k: K::Yobu(a.into(), self.narabi(")")?, false) }
            } else if self.eat("?.") {
                nazo = true;
                a = Shiki {
                    ln,
                    k: if self.eat("(") {
                        K::Yobu(a.into(), self.narabi(")")?, true)
                    } else if self.eat("[") {
                        let b = self.retsu()?;
                        self.iru("]")?;
                        K::Kagi(a.into(), b.into(), true)
                    } else {
                        K::Ten(a.into(), self.na()?.into(), true)
                    },
                }
            } else if self.eat(".") {
                a = Shiki { ln, k: K::Ten(a.into(), self.na()?.into(), false) }
            } else if self.eat("[") {
                let b = self.retsu()?;
                self.iru("]")?;
                a = Shiki { ln, k: K::Kagi(a.into(), b.into(), false) }
            } else {
                break;
            }
        }
        if nazo {
            a = Shiki { ln, k: K::Kusari(a.into()) }
        }
        if (self.is("++") || self.is("--")) && self.ln() == self.t[self.i - 1].1 {
            let d = if self.is("++") { 1.0 } else { -1.0 };
            self.i += 1;
            a = Shiki { ln, k: K::Zou(d, false, a.into()) }
        }
        Ok(a)
    }
}
/// ビットの計算は32桁の整数で
pub fn i32w(x: f64) -> i32 {
    if x.is_finite() { x.trunc().rem_euclid(4294967296.0) as u32 as i32 } else { 0 }
}
pub fn bu(v: &V) -> R<Bu> {
    v.num().filter(|x| x.is_finite()).map(Bu::kara).ok_or(format!("expected a number but got {}", v.moji()))
}
