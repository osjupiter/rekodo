//! The control values of one note. They convert to one line of text and back, so they can be stored
use crate::js::V;
use std::{collections::BTreeMap, iter::Peekable, str::Chars};
#[derive(Clone, PartialEq, Debug)]
pub enum ParamVal {
    Undef,
    Num(f64),
    Str(String),
    List(Vec<ParamVal>),
    Obj(Vec<(String, ParamVal)>),
}
pub type Params = BTreeMap<String, ParamVal>;
impl ParamVal {
    pub fn from_value(v: &V) -> ParamVal {
        match v {
            V::Num(x) if x.is_finite() => ParamVal::Num(*x),
            V::Bool(b) => ParamVal::Num(*b as u8 as f64),
            V::Str(s) => ParamVal::Str(s.to_string()),
            V::List(l) => ParamVal::List(l.iter().map(ParamVal::from_value).collect()),
            V::Obj(o) => ParamVal::Obj(o.iter().map(|(k, v)| (k.to_string(), ParamVal::from_value(v))).collect()),
            _ => ParamVal::Undef,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            ParamVal::Num(x) => Some(*x),
            ParamVal::Str(s) => crate::js::parse_num(s),
            _ => None,
        }
    }
    pub fn str(&self) -> String {
        match self {
            ParamVal::Num(x) => x.to_string(),
            ParamVal::Str(s) => s.clone(),
            ParamVal::List(l) => l.iter().map(|x| x.str()).collect::<Vec<_>>().join(","),
            _ => String::new(),
        }
    }
    pub fn get(&self, k: &str) -> Option<&ParamVal> {
        if let ParamVal::Obj(o) = self { o.iter().find(|x| x.0 == k).map(|x| &x.1).filter(|x| **x != ParamVal::Undef) } else { None }
    }
    pub fn n(&self, k: &str) -> Option<f64> {
        self.get(k).and_then(|x| x.num())
    }
    pub fn to_text(&self) -> String {
        match self {
            ParamVal::Undef => "null".into(),
            ParamVal::Num(x) => x.to_string(),
            ParamVal::Str(s) => quote(s),
            ParamVal::List(l) => format!("[{}]", l.iter().map(|x| x.to_text()).collect::<Vec<_>>().join(",")),
            ParamVal::Obj(o) => {
                format!("{{{}}}", o.iter().map(|(k, v)| format!("{}:{}", quote(k), v.to_text())).collect::<Vec<_>>().join(","))
            }
        }
    }
}
pub fn quote(s: &str) -> String {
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
pub fn n(v: &Params, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.num())
}
pub fn s(v: &Params, k: &str) -> Option<String> {
    v.get(k).filter(|x| **x != ParamVal::Undef).map(|x| x.str())
}
/// One note as one line: start bar, length, {controls}
pub fn to_line(x: &(f64, f64, Params)) -> String {
    format!("{}\t{}\t{{{}}}", x.0, x.1, x.2.iter().map(|(k, v)| format!("{}:{}", quote(k), v.to_text())).collect::<Vec<_>>().join(","))
}
pub fn from_line(l: &str) -> Option<(f64, f64, Params)> {
    let mut w = l.splitn(3, '\t');
    let (a, d) = (w.next()?.parse().ok()?, w.next()?.parse().ok()?);
    let ParamVal::Obj(o) = parse_value(&mut w.next()?.chars().peekable())? else { return None };
    Some((a, d, o.into_iter().collect()))
}
fn parse_value(c: &mut Peekable<Chars>) -> Option<ParamVal> {
    fn read_token(c: &mut Peekable<Chars>) -> Option<String> {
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
        '"' => ParamVal::Str(read_token(c)?),
        '[' => {
            c.next();
            let mut v = vec![];
            while *c.peek()? != ']' {
                if *c.peek()? == ',' {
                    c.next();
                }
                v.push(parse_value(c)?)
            }
            c.next();
            ParamVal::List(v)
        }
        '{' => {
            c.next();
            let mut v = vec![];
            while *c.peek()? != '}' {
                if *c.peek()? == ',' {
                    c.next();
                }
                let k = read_token(c)?;
                c.next();
                v.push((k, parse_value(c)?))
            }
            c.next();
            ParamVal::Obj(v)
        }
        _ => {
            let mut o = String::new();
            while let Some(x) = c.peek().filter(|x| !",]}".contains(**x)) {
                o.push(*x);
                c.next();
            }
            o.parse().map_or(ParamVal::Undef, ParamVal::Num)
        }
    })
}
/// From a value in the score
pub fn collect_params(o: &crate::js::Obj) -> Params {
    o.iter().filter(|x| !matches!(x.1, V::Undef)).map(|(k, v)| (k.to_string(), ParamVal::from_value(v))).collect()
}
