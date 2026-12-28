//! Regular expressions, as far as scores need them for text: . [ ] ( ) (?: ) (?= ) (?! ) | * + ? {n,m} ^ $ \d \w \s \b \1 and the flags g i s m
use crate::js::R;
pub type Hit = Vec<Option<(usize, usize)>>;
enum Node {
    Char(char),
    AnyOf,
    Builder1(Vec<(char, char)>, bool),
    Group(Option<usize>, Alts),
    Repeat(Box<Node>, usize, usize, bool),
    Start,
    Finish,
    Boundary(bool),
    Dest(bool, Alts),
    Prev(usize),
}
type Alts = Vec<Vec<Node>>;
pub struct Re {
    e: Alts,
    groups: usize,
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
fn with_default(c: char) -> Option<(Vec<(char, char)>, bool)> {
    Some(match c {
        'd' | 'D' => (vec![('0', '9')], c == 'D'),
        'w' | 'W' => (vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')], c == 'W'),
        's' | 'S' => (vec![('\t', '\r'), (' ', ' '), ('\u{a0}', '\u{a0}'), ('\u{3000}', '\u{3000}')], c == 'S'),
        _ => return None,
    })
}
impl Y {
    fn escape(&mut self) -> char {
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
    fn alternatives(&mut self) -> R<Alts> {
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
                '.' => Node::AnyOf,
                '^' => Node::Start,
                '$' => Node::Finish,
                '\\' => {
                    let Some(&d) = self.c.get(self.i) else { return Err("the regular expression ends with \\".into()) };
                    if let Some((v, n)) = with_default(d) {
                        self.i += 1;
                        Node::Builder1(v, n)
                    } else if d == 'b' || d == 'B' {
                        self.i += 1;
                        Node::Boundary(d == 'b')
                    } else if ('1'..='9').contains(&d) {
                        self.i += 1;
                        Node::Prev(d as usize - 48)
                    } else {
                        Node::Char(self.escape())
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
                            if let Some((w, false)) = self.c.get(self.i).and_then(|d| with_default(*d)) {
                                self.i += 1;
                                v.extend(w);
                                continue;
                            }
                            self.escape()
                        } else {
                            c
                        };
                        if self.c.get(self.i) == Some(&'-') && self.c.get(self.i + 1).is_some_and(|x| *x != ']') {
                            self.i += 1;
                            let mut b = self.c[self.i];
                            self.i += 1;
                            if b == '\\' {
                                b = self.escape()
                            }
                            v.push((a, b))
                        } else {
                            v.push((a, a))
                        }
                    }
                    Node::Builder1(v, n)
                }
                '(' => {
                    let f = if self.c.get(self.i) == Some(&'?') {
                        let d = self.c.get(self.i + 1).copied();
                        self.i += 2;
                        match d {
                            Some(':') => Node::Group(None, self.alternatives()?),
                            Some('=') => Node::Dest(true, self.alternatives()?),
                            Some('!') => Node::Dest(false, self.alternatives()?),
                            _ => return Err("(?… in regular expressions is not supported yet".into()),
                        }
                    } else {
                        self.k += 1;
                        let k = self.k;
                        Node::Group(Some(k), self.alternatives()?)
                    };
                    if self.c.get(self.i) != Some(&')') {
                        return Err("the regular expression has an unclosed (".into());
                    }
                    self.i += 1;
                    f
                }
                c => Node::Char(c),
            };
            let cycle_pos = match self.c.get(self.i) {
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
            let f = if let Some((a, b)) = cycle_pos {
                self.i += 1;
                let y = self.c.get(self.i) == Some(&'?');
                if y {
                    self.i += 1
                }
                Node::Repeat(f.into(), a, b, !y)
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
        let e = y.alternatives()?;
        if y.i < y.c.len() {
            return Err(format!("cannot read the regular expression /{p}/"));
        }
        Ok(Re { e, groups: y.k + 1, g: f.contains('g'), i: f.contains('i'), s: f.contains('s'), m: f.contains('m') })
    }
    /// Searches for plain text
    pub fn literal(s: &str) -> Re {
        Re { e: vec![s.chars().map(Node::Char).collect()], groups: 1, g: false, i: false, s: false, m: false }
    }
    pub fn find(&self, c: &[char], a: usize) -> Option<Hit> {
        (a..=c.len()).find_map(|i| {
            let mut k = vec![None; self.groups];
            let mut end = 0;
            if self.alternatives(&self.e, c, i, &mut k, &mut |j, _| {
                end = j;
                true
            }) {
                k[0] = Some((i, end));
                Some(k)
            } else {
                None
            }
        })
    }
    fn alternatives(&self, e: &Alts, c: &[char], i: usize, k: &mut Hit, step_expr: &mut dyn FnMut(usize, &mut Hit) -> bool) -> bool {
        e.iter().any(|v| self.match_seq(v, c, i, k, step_expr))
    }
    fn match_seq(&self, v: &[Node], c: &[char], i: usize, k: &mut Hit, step_expr: &mut dyn FnMut(usize, &mut Hit) -> bool) -> bool {
        let Some(f) = v.first() else { return step_expr(i, k) };
        self.match_node(f, c, i, k, &mut |j, k| self.match_seq(&v[1..], c, j, k, step_expr))
    }
    fn match_node(&self, f: &Node, c: &[char], i: usize, k: &mut Hit, step_expr: &mut dyn FnMut(usize, &mut Hit) -> bool) -> bool {
        let coef = |x: char| if self.i { x.to_lowercase().next().unwrap_or(x) } else { x };
        let w = |i: usize| c.get(i).is_some_and(|x| x.is_ascii_alphanumeric() || *x == '_');
        match f {
            Node::Char(x) => c.get(i).is_some_and(|y| coef(*y) == coef(*x)) && step_expr(i + 1, k),
            Node::AnyOf => c.get(i).is_some_and(|y| self.s || *y != '\n') && step_expr(i + 1, k),
            Node::Builder1(v, n) => {
                c.get(i).is_some_and(|y| {
                    v.iter().any(|(a, b)| {
                        (*a..=*b).contains(y)
                            || self.i && ((*a..=*b).contains(&coef(*y)) || (*a..=*b).contains(&y.to_uppercase().next().unwrap_or(*y)))
                    }) != *n
                }) && step_expr(i + 1, k)
            }
            Node::Group(None, e) => self.alternatives(e, c, i, k, step_expr),
            Node::Group(Some(n), e) => {
                let before = k[*n];
                if self.alternatives(e, c, i, k, &mut |j, k| {
                    let m = k[*n];
                    k[*n] = Some((i, j));
                    step_expr(j, k) || {
                        k[*n] = m;
                        false
                    }
                }) {
                    true
                } else {
                    k[*n] = before;
                    false
                }
            }
            Node::Start => (i == 0 || self.m && c[i - 1] == '\n') && step_expr(i, k),
            Node::Finish => (i == c.len() || self.m && c[i] == '\n') && step_expr(i, k),
            Node::Boundary(b) => ((i > 0 && w(i - 1)) != w(i)) == *b && step_expr(i, k),
            Node::Dest(b, e) => {
                let mut q = k.clone();
                let r = self.alternatives(e, c, i, &mut q, &mut |_, _| true);
                if r && *b {
                    *k = q
                }
                r == *b && step_expr(i, k)
            }
            Node::Prev(n) => {
                let (a, b) = k.get(*n).copied().flatten().unwrap_or((0, 0));
                c[i..].starts_with(&c[a..b]) && step_expr(i + b - a, k)
            }
            Node::Repeat(f, a, b, y) => self.do_repeat(f, *a, *b, *y, c, i, k, step_expr),
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn do_repeat(
        &self,
        f: &Node,
        a: usize,
        b: usize,
        y: bool,
        c: &[char],
        i: usize,
        k: &mut Hit,
        step_expr: &mut dyn FnMut(usize, &mut Hit) -> bool,
    ) -> bool {
        if let (Node::Char(_) | Node::AnyOf | Node::Builder1(..), true) = (f, y) {
            let mut n = 0;
            while n < b && self.match_node(f, c, i + n, k, &mut |_, _| true) {
                n += 1
            }
            return n >= a && (a..=n).rev().any(|n| step_expr(i + n, k));
        }
        if !y && a == 0 && step_expr(i, k) {
            return true;
        }
        if b > 0
            && self.match_node(f, c, i, k, &mut |j, k| {
                (j > i || a > 0) && self.do_repeat(f, a.saturating_sub(1), if b == usize::MAX { b } else { b - 1 }, y, c, j, k, step_expr)
            })
        {
            return true;
        }
        y && a == 0 && step_expr(i, k)
    }
}
