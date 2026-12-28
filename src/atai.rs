//! 音1つぶんのつまみの値。取っておけるように、1行の文字にしたり戻したりできる
use crate::js::V;
use std::{collections::BTreeMap, iter::Peekable, str::Chars};
#[derive(Clone, PartialEq, Debug)]
pub enum Ne {
    Nai,
    Num(f64),
    Str(String),
    List(Vec<Ne>),
    Obj(Vec<(String, Ne)>),
}
pub type Atai = BTreeMap<String, Ne>;
impl Ne {
    pub fn kara(v: &V) -> Ne {
        match v {
            V::Num(x) if x.is_finite() => Ne::Num(*x),
            V::Bool(b) => Ne::Num(*b as u8 as f64),
            V::Str(s) => Ne::Str(s.to_string()),
            V::List(l) => Ne::List(l.iter().map(Ne::kara).collect()),
            V::Obj(o) => Ne::Obj(o.iter().map(|(k, v)| (k.to_string(), Ne::kara(v))).collect()),
            _ => Ne::Nai,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Ne::Num(x) => Some(*x),
            Ne::Str(s) => crate::js::suuji(s),
            _ => None,
        }
    }
    pub fn str(&self) -> String {
        match self {
            Ne::Num(x) => x.to_string(),
            Ne::Str(s) => s.clone(),
            Ne::List(l) => l.iter().map(|x| x.str()).collect::<Vec<_>>().join(","),
            _ => String::new(),
        }
    }
    pub fn get(&self, k: &str) -> Option<&Ne> {
        if let Ne::Obj(o) = self { o.iter().find(|x| x.0 == k).map(|x| &x.1).filter(|x| **x != Ne::Nai) } else { None }
    }
    pub fn n(&self, k: &str) -> Option<f64> {
        self.get(k).and_then(|x| x.num())
    }
    pub fn kaku(&self) -> String {
        match self {
            Ne::Nai => "null".into(),
            Ne::Num(x) => x.to_string(),
            Ne::Str(s) => moji(s),
            Ne::List(l) => format!("[{}]", l.iter().map(|x| x.kaku()).collect::<Vec<_>>().join(",")),
            Ne::Obj(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}:{}", moji(k), v.kaku())).collect::<Vec<_>>().join(",")),
        }
    }
}
pub fn moji(s: &str) -> String {
    let mut o = String::from('"');
    for c in s.chars() {
        match c {
            '"' => o += "\\\"",
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            '\t' => o += "\\t",
            c => o.push(c),
        }
    }
    o + "\""
}
pub fn n(v: &Atai, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.num())
}
pub fn s(v: &Atai, k: &str) -> Option<String> {
    v.get(k).filter(|x| **x != Ne::Nai).map(|x| x.str())
}
/// 1音を1行に: 頭の小節 長さ {つまみ}
pub fn gyou(x: &(f64, f64, Atai)) -> String {
    format!("{}\t{}\t{{{}}}", x.0, x.1, x.2.iter().map(|(k, v)| format!("{}:{}", moji(k), v.kaku())).collect::<Vec<_>>().join(","))
}
pub fn yomu(l: &str) -> Option<(f64, f64, Atai)> {
    let mut w = l.splitn(3, '\t');
    let (a, d) = (w.next()?.parse().ok()?, w.next()?.parse().ok()?);
    let Ne::Obj(o) = hodoku(&mut w.next()?.chars().peekable())? else { return None };
    Some((a, d, o.into_iter().collect()))
}
fn hodoku(c: &mut Peekable<Chars>) -> Option<Ne> {
    fn tango(c: &mut Peekable<Chars>) -> Option<String> {
        c.next();
        let mut o = String::new();
        loop {
            match c.next()? {
                '"' => return Some(o),
                '\\' => o.push(match c.next()? {
                    'n' => '\n',
                    't' => '\t',
                    x => x,
                }),
                x => o.push(x),
            }
        }
    }
    Some(match *c.peek()? {
        '"' => Ne::Str(tango(c)?),
        '[' => {
            c.next();
            let mut v = vec![];
            while *c.peek()? != ']' {
                if *c.peek()? == ',' {
                    c.next();
                }
                v.push(hodoku(c)?)
            }
            c.next();
            Ne::List(v)
        }
        '{' => {
            c.next();
            let mut v = vec![];
            while *c.peek()? != '}' {
                if *c.peek()? == ',' {
                    c.next();
                }
                let k = tango(c)?;
                c.next();
                v.push((k, hodoku(c)?))
            }
            c.next();
            Ne::Obj(v)
        }
        _ => {
            let mut o = String::new();
            while let Some(x) = c.peek().filter(|x| !",]}".contains(**x)) {
                o.push(*x);
                c.next();
            }
            o.parse().map_or(Ne::Nai, Ne::Num)
        }
    })
}
/// 譜面の値から
pub fn atsumeru(o: &crate::js::Obj) -> Atai {
    o.iter().filter(|x| !matches!(x.1, V::Nai)).map(|(k, v)| (k.to_string(), Ne::kara(v))).collect()
}
