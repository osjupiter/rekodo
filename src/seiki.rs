//! 正規表現。譜面の文字いじりに使うぶん: . [ ] ( ) (?: ) (?= ) (?! ) | * + ? {n,m} ^ $ \d \w \s \b \1 と g i s m
use crate::js::R;
pub type Atari = Vec<Option<(usize, usize)>>;
enum Fushi {
    Moji(char),
    Dore,
    Kumi(Vec<(char, char)>, bool),
    Kakko(Option<usize>, Eda),
    Kaesu(Box<Fushi>, usize, usize, bool),
    Atama,
    Shiri,
    Sakai(bool),
    Saki(bool, Eda),
    Mae(usize),
}
type Eda = Vec<Vec<Fushi>>;
pub struct Re {
    e: Eda,
    kazu: usize,
    pub g: bool,
    i: bool,
    s: bool,
    m: bool,
}
struct Y {
    c: Vec<char>,
    i: usize,
    k: usize,
}
fn kihon(c: char) -> Option<(Vec<(char, char)>, bool)> {
    Some(match c {
        'd' | 'D' => (vec![('0', '9')], c == 'D'),
        'w' | 'W' => (vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')], c == 'W'),
        's' | 'S' => (vec![('\t', '\r'), (' ', ' '), ('\u{a0}', '\u{a0}'), ('\u{3000}', '\u{3000}')], c == 'S'),
        _ => return None,
    })
}
impl Y {
    fn nige(&mut self) -> char {
        let c = self.c[self.i];
        self.i += 1;
        match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            'x' | 'u' => {
                let n = if c == 'x' { 2 } else { 4 };
                match self
                    .c
                    .get(self.i..self.i + n)
                    .and_then(|x| u32::from_str_radix(&x.iter().collect::<String>(), 16).ok())
                    .and_then(char::from_u32)
                {
                    Some(x) => {
                        self.i += n;
                        x
                    }
                    None => c,
                }
            }
            c => c,
        }
    }
    fn eda(&mut self) -> R<Eda> {
        let mut o = vec![vec![]];
        while let Some(&c) = self.c.get(self.i) {
            self.i += 1;
            let f = match c {
                ')' => {
                    self.i -= 1;
                    break;
                }
                '|' => {
                    o.push(vec![]);
                    continue;
                }
                '.' => Fushi::Dore,
                '^' => Fushi::Atama,
                '$' => Fushi::Shiri,
                '\\' => {
                    let Some(&d) = self.c.get(self.i) else { return Err("the regular expression ends with \\".into()) };
                    if let Some((v, n)) = kihon(d) {
                        self.i += 1;
                        Fushi::Kumi(v, n)
                    } else if d == 'b' || d == 'B' {
                        self.i += 1;
                        Fushi::Sakai(d == 'b')
                    } else if ('1'..='9').contains(&d) {
                        self.i += 1;
                        Fushi::Mae(d as usize - 48)
                    } else {
                        Fushi::Moji(self.nige())
                    }
                }
                '[' => {
                    let n = self.c.get(self.i) == Some(&'^');
                    if n {
                        self.i += 1
                    }
                    let mut v = vec![];
                    loop {
                        let Some(&c) = self.c.get(self.i) else { return Err("the regular expression has an unclosed [".into()) };
                        self.i += 1;
                        if c == ']' {
                            break;
                        }
                        let a = if c == '\\' {
                            if let Some((w, false)) = self.c.get(self.i).and_then(|d| kihon(*d)) {
                                self.i += 1;
                                v.extend(w);
                                continue;
                            }
                            self.nige()
                        } else {
                            c
                        };
                        if self.c.get(self.i) == Some(&'-') && self.c.get(self.i + 1).is_some_and(|x| *x != ']') {
                            self.i += 1;
                            let mut b = self.c[self.i];
                            self.i += 1;
                            if b == '\\' {
                                b = self.nige()
                            }
                            v.push((a, b))
                        } else {
                            v.push((a, a))
                        }
                    }
                    Fushi::Kumi(v, n)
                }
                '(' => {
                    let f = if self.c.get(self.i) == Some(&'?') {
                        let d = self.c.get(self.i + 1).copied();
                        self.i += 2;
                        match d {
                            Some(':') => Fushi::Kakko(None, self.eda()?),
                            Some('=') => Fushi::Saki(true, self.eda()?),
                            Some('!') => Fushi::Saki(false, self.eda()?),
                            _ => return Err("(?… in regular expressions is not supported yet".into()),
                        }
                    } else {
                        self.k += 1;
                        let k = self.k;
                        Fushi::Kakko(Some(k), self.eda()?)
                    };
                    if self.c.get(self.i) != Some(&')') {
                        return Err("the regular expression has an unclosed (".into());
                    }
                    self.i += 1;
                    f
                }
                c => Fushi::Moji(c),
            };
            let kai = match self.c.get(self.i) {
                Some('*') => Some((0, usize::MAX)),
                Some('+') => Some((1, usize::MAX)),
                Some('?') => Some((0, 1)),
                Some('{') => {
                    let t: String = self.c[self.i + 1..].iter().take_while(|x| **x != '}').collect();
                    let mut w = t.split(',');
                    match (w.next().and_then(|x| x.parse().ok()), w.next()) {
                        (Some(a), None) => {
                            self.i += t.chars().count() + 1;
                            Some((a, a))
                        }
                        (Some(a), Some(b)) => {
                            self.i += t.chars().count() + 1;
                            Some((a, b.parse().unwrap_or(usize::MAX)))
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            let f = if let Some((a, b)) = kai {
                self.i += 1;
                let y = self.c.get(self.i) == Some(&'?');
                if y {
                    self.i += 1
                }
                Fushi::Kaesu(f.into(), a, b, !y)
            } else {
                f
            };
            o.last_mut().unwrap().push(f)
        }
        Ok(o)
    }
}
impl Re {
    pub fn new(p: &str, f: &str) -> R<Re> {
        let mut y = Y { c: p.chars().collect(), i: 0, k: 0 };
        let e = y.eda()?;
        if y.i < y.c.len() {
            return Err(format!("cannot read the regular expression /{p}/"));
        }
        Ok(Re { e, kazu: y.k + 1, g: f.contains('g'), i: f.contains('i'), s: f.contains('s'), m: f.contains('m') })
    }
    /// ただの文字をそのまま探す
    pub fn moji(s: &str) -> Re {
        Re { e: vec![s.chars().map(Fushi::Moji).collect()], kazu: 1, g: false, i: false, s: false, m: false }
    }
    pub fn sagasu(&self, c: &[char], a: usize) -> Option<Atari> {
        (a..=c.len()).find_map(|i| {
            let mut k = vec![None; self.kazu];
            let mut owari = 0;
            if self.eda(&self.e, c, i, &mut k, &mut |j, _| {
                owari = j;
                true
            }) {
                k[0] = Some((i, owari));
                Some(k)
            } else {
                None
            }
        })
    }
    fn eda(&self, e: &Eda, c: &[char], i: usize, k: &mut Atari, tsugi: &mut dyn FnMut(usize, &mut Atari) -> bool) -> bool {
        e.iter().any(|v| self.retsu(v, c, i, k, tsugi))
    }
    fn retsu(&self, v: &[Fushi], c: &[char], i: usize, k: &mut Atari, tsugi: &mut dyn FnMut(usize, &mut Atari) -> bool) -> bool {
        let Some(f) = v.first() else { return tsugi(i, k) };
        self.hitotsu(f, c, i, k, &mut |j, k| self.retsu(&v[1..], c, j, k, tsugi))
    }
    fn hitotsu(&self, f: &Fushi, c: &[char], i: usize, k: &mut Atari, tsugi: &mut dyn FnMut(usize, &mut Atari) -> bool) -> bool {
        let ko = |x: char| if self.i { x.to_lowercase().next().unwrap_or(x) } else { x };
        let w = |i: usize| c.get(i).is_some_and(|x| x.is_ascii_alphanumeric() || *x == '_');
        match f {
            Fushi::Moji(x) => c.get(i).is_some_and(|y| ko(*y) == ko(*x)) && tsugi(i + 1, k),
            Fushi::Dore => c.get(i).is_some_and(|y| self.s || *y != '\n') && tsugi(i + 1, k),
            Fushi::Kumi(v, n) => {
                c.get(i).is_some_and(|y| {
                    v.iter().any(|(a, b)| {
                        (*a..=*b).contains(y)
                            || self.i && ((*a..=*b).contains(&ko(*y)) || (*a..=*b).contains(&y.to_uppercase().next().unwrap_or(*y)))
                    }) != *n
                }) && tsugi(i + 1, k)
            }
            Fushi::Kakko(None, e) => self.eda(e, c, i, k, tsugi),
            Fushi::Kakko(Some(n), e) => {
                let mae = k[*n];
                if self.eda(e, c, i, k, &mut |j, k| {
                    let m = k[*n];
                    k[*n] = Some((i, j));
                    tsugi(j, k) || {
                        k[*n] = m;
                        false
                    }
                }) {
                    true
                } else {
                    k[*n] = mae;
                    false
                }
            }
            Fushi::Atama => (i == 0 || self.m && c[i - 1] == '\n') && tsugi(i, k),
            Fushi::Shiri => (i == c.len() || self.m && c[i] == '\n') && tsugi(i, k),
            Fushi::Sakai(b) => ((i > 0 && w(i - 1)) != w(i)) == *b && tsugi(i, k),
            Fushi::Saki(b, e) => {
                let mut q = k.clone();
                let r = self.eda(e, c, i, &mut q, &mut |_, _| true);
                if r && *b {
                    *k = q
                }
                r == *b && tsugi(i, k)
            }
            Fushi::Mae(n) => {
                let (a, b) = k.get(*n).copied().flatten().unwrap_or((0, 0));
                c[i..].starts_with(&c[a..b]) && tsugi(i + b - a, k)
            }
            Fushi::Kaesu(f, a, b, y) => self.kaesu(f, *a, *b, *y, c, i, k, tsugi),
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn kaesu(
        &self,
        f: &Fushi,
        a: usize,
        b: usize,
        y: bool,
        c: &[char],
        i: usize,
        k: &mut Atari,
        tsugi: &mut dyn FnMut(usize, &mut Atari) -> bool,
    ) -> bool {
        if let (Fushi::Moji(_) | Fushi::Dore | Fushi::Kumi(..), true) = (f, y) {
            let mut n = 0;
            while n < b && self.hitotsu(f, c, i + n, k, &mut |_, _| true) {
                n += 1
            }
            return n >= a && (a..=n).rev().any(|n| tsugi(i + n, k));
        }
        if !y && a == 0 && tsugi(i, k) {
            return true;
        }
        if b > 0
            && self.hitotsu(f, c, i, k, &mut |j, k| {
                (j > i || a > 0) && self.kaesu(f, a.saturating_sub(1), if b == usize::MAX { b } else { b - 1 }, y, c, j, k, tsugi)
            })
        {
            return true;
        }
        y && a == 0 && tsugi(i, k)
    }
}
