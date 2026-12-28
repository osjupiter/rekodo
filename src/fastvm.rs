//! Speeds up heavy loops over numbers, such as computing a waveform. On entering a loop it looks at the current values of the variables,
//! compiles the loop to short instructions on numbered registers, and runs them. If anything in the loop cannot be compiled, it does nothing and interp.rs runs the loop as usual. The answer is the same either way
use crate::{
    interp::{
        Func, Inner, J, Kind, TypedArray, arith, arr, call, construct, get_key, get_prop, iterate, lazy, load_ta, method, modulo, outer,
        rng_next, set_key, store_ta,
    },
    js::*,
};
use std::{collections::HashMap, rc::Rc};
/// Turns this off, for testing, together with the cache of function results
pub fn slow_mode() -> bool {
    thread_local!(static Y: bool = std::env::var_os("REKODO_SLOW").is_some());
    Y.with(|y| *y)
}
type D = u16;
#[derive(Clone, Copy, Debug)]
enum I {
    Copy1(D, D),
    AddF(D, D, D),
    SubF(D, D, D),
    MulF(D, D, D),
    DivF(D, D, D),
    Rem(D, D, D),
    Expo(D, D, D),
    MulAdd(D, D, D, D),
    Sign(D, D),
    Call2(D, D, D, u16),
    Call1(D, D, u16),
    Abs(D, D),
    Floor(D, D),
    ParamVal(D, D),
    Max(D, D, D),
    Min(D, D, D),
    Rand(D),
    Bit(D, D, D, u8),
    Neg(D, D),
    Lt(D, D, D),
    Le(D, D, D),
    Dupes(D, D, D),
    Ne(D, D, D),
    Jump(u32),
    JumpTrue(D, u32),
    JumpFalse(D, u32),
    JumpLt(D, D, u32),
    JumpNlt(D, D, u32),
    JumpLe(D, D, u32),
    JumpNle(D, D, u32),
    JumpEq(D, D, u32),
    JumpNe(D, D, u32),
    JumpInside(D, D, u32),
    Load32(D, D, D),
    Load(D, D, D),
    Store32(D, D, D),
    DrawCurve(D, D, D),
    StoreB(D, D, D, u8),
    JCopy(D, D),
    JGet(D, D, D),
    JGetJ(D, D, D),
    JGetN(D, D, D),
    JName(D, D, D),
    JNumber(D, D),
    JBox(D, D),
    JBoxB(D, D),
    JSet(D, D, D),
    JSetN(D, D, D),
    JSetJ(D, D, D),
    JTruthy(D, u32),
    JFalsy(D, u32),
    JNullish(D, u32),
    JUndef(D, u32),
    JArith(D, D, D, u8),
    JCompare(D, D, D, u8),
    JList(D, D, D),
    JMethod(D, D, D, D, D),
    JCall(D, D, D, D),
    JNew(D, D, D, D),
    JSort(D, D),
}
const EN: [&str; 21] =
    ["+", "-", "*", "/", "%", "**", "&", "|", "^", "<<", ">>", ">>>", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "in"];
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Key {
    Store(usize, usize),
    Box1(usize),
    ExprNode(usize, usize),
} // which slot of which function, whether it is a shared box, and whether it holds the result of a branch
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kt {
    NumLit,
    Method,
    J,
}
/// The result of an expression: a known value, a number register (true if it is a boolean) or a register for anything
#[derive(Clone)]
enum At {
    K(J),
    F(D, bool),
    J(D),
}
type Q<T> = Result<T, ()>;
#[derive(Default)]
struct Memory {
    kind_of: HashMap<Key, Kt>,
    refit: bool,
} // variables that get reassigned and their types. When a type changes, compile again from the start
struct Function {
    id: usize,
    f: Option<Rc<Func>>,
    resume: Option<(Key, Vec<usize>)>,
}
struct Compiler<'a> {
    e: &'a [J],
    m: &'a mut Memory,
    read_slot: HashMap<Key, At>,
    outer: Vec<(Key, At, J)>,
    c: Vec<I>,
    f0: Vec<f64>,
    j0: Vec<J>,
    fixed: Vec<bool>,
    jfixed: Vec<bool>,
    kf: HashMap<u64, D>,
    typed: Vec<Rc<TypedArray>>,
    h1: Vec<fn(f64) -> f64>,
    h2: Vec<fn(f64, f64) -> f64>,
    funcs: Vec<Function>,
    id: usize,
    returns: Vec<(Vec<usize>, Vec<usize>)>,
    mark: usize,
}
fn kind_of(a: &At) -> Kt {
    match a {
        At::K(J::Num(_)) | At::F(_, false) => Kt::NumLit,
        At::K(J::Bool(_)) | At::F(_, true) => Kt::Method,
        _ => Kt::J,
    }
}
/// Could this expression assign to a variable?
fn may_assign(s: &ExprNode) -> bool {
    let n = |v: &Args| v.iter().any(|x| may_assign(&x.1));
    match &s.k {
        K::DrawCurve(..) | K::IncDec(..) | K::Call(..) | K::New(..) => true,
        K::Math(_, a) | K::List(a) => n(a),
        K::Member(a, ..) | K::SubF(_, a) | K::Chain(a) => may_assign(a),
        K::Key(a, b, _) | K::Binary(_, a, b) | K::Seq(a, b) => may_assign(a) || may_assign(b),
        K::Ternary(a, b, c) => may_assign(a) || may_assign(b) || may_assign(c),
        _ => false,
    }
}
/// DataView setters: name, type, size in bytes
const VIEWS: [(&str, Kind, usize); 8] = [
    ("Int8", Kind::I8, 1),
    ("Uint8", Kind::U8, 1),
    ("Int16", Kind::I16, 2),
    ("Uint16", Kind::U16, 2),
    ("Int32", Kind::I32, 4),
    ("Uint32", Kind::U32, 4),
    ("Float32", Kind::F32, 4),
    ("Float64", Kind::F64, 8),
];
impl Compiler<'_> {
    fn new_reg(&mut self) -> Q<D> {
        self.f0.push(0.0);
        self.fixed.push(false);
        (self.f0.len() - 1).try_into().map_err(|_| ())
    }
    fn new_jreg(&mut self) -> Q<D> {
        self.j0.push(J::Undef);
        self.jfixed.push(false);
        (self.j0.len() - 1).try_into().map_err(|_| ())
    }
    fn kf(&mut self, x: f64) -> Q<D> {
        if let Some(d) = self.kf.get(&x.to_bits()) {
            return Ok(*d);
        }
        let d = self.new_reg()?;
        self.f0[d as usize] = x;
        self.fixed[d as usize] = true;
        self.kf.insert(x.to_bits(), d);
        Ok(d)
    }
    fn kj(&mut self, x: J) -> Q<D> {
        let d = self.new_jreg()?;
        self.j0[d as usize] = x;
        self.jfixed[d as usize] = true;
        Ok(d)
    }
    fn land_here(&mut self, v: Vec<usize>) {
        self.land_at(v, self.c.len());
        self.mark = self.c.len()
    }
    fn land_at(&mut self, v: Vec<usize>, t: usize) {
        for i in v {
            use I::*;
            match &mut self.c[i] {
                Jump(x)
                | JumpTrue(_, x)
                | JumpFalse(_, x)
                | JumpLt(_, _, x)
                | JumpNlt(_, _, x)
                | JumpLe(_, _, x)
                | JumpNle(_, _, x)
                | JumpEq(_, _, x)
                | JumpNe(_, _, x)
                | JumpInside(_, _, x)
                | JTruthy(_, x)
                | JFalsy(_, x)
                | JNullish(_, x)
                | JUndef(_, x) => *x = t as u32,
                _ => {}
            }
        }
    }
    fn t(&mut self, i: I) -> usize {
        self.c.push(i);
        self.c.len() - 1
    }
    fn f(&mut self, a: &At) -> Q<D> {
        match a {
            At::K(j) => {
                let x = j.num().map_err(|_| ())?;
                self.kf(x)
            }
            At::F(d, _) => Ok(*d),
            At::J(j) => {
                if let Some(I::JGet(d, x, k)) = self.c.last().copied()
                    && d == *j
                    && !self.jfixed[d as usize]
                    && self.mark < self.c.len()
                {
                    let f = self.new_reg()?;
                    *self.c.last_mut().unwrap() = I::JGetN(f, x, k);
                    return Ok(f);
                }
                let d = self.new_reg()?;
                self.t(I::JNumber(d, *j));
                Ok(d)
            }
        }
    }
    fn j(&mut self, a: &At) -> Q<D> {
        match a {
            At::K(j) => self.kj(j.clone()),
            At::F(f, b) => {
                let d = self.new_jreg()?;
                self.t(if *b { I::JBoxB(d, *f) } else { I::JBox(d, *f) });
                Ok(d)
            }
            At::J(d) => Ok(*d),
        }
    }
    /// Makes the last instruction write straight to another register
    fn copy_reg(&mut self, d: D, a: &At) -> Q<()> {
        let s = self.f(a)?;
        if s == d {
            return Ok(());
        }
        if !self.fixed[s as usize] && self.mark < self.c.len() {
            use I::*;
            if let Some(
                AddF(x, ..)
                | SubF(x, ..)
                | MulF(x, ..)
                | DivF(x, ..)
                | Rem(x, ..)
                | Expo(x, ..)
                | MulAdd(x, ..)
                | Sign(x, _)
                | Call2(x, ..)
                | Call1(x, ..)
                | Abs(x, _)
                | Floor(x, _)
                | ParamVal(x, _)
                | Max(x, ..)
                | Min(x, ..)
                | Rand(x)
                | Bit(x, ..)
                | Load32(x, ..)
                | Load(x, ..)
                | JGetN(x, ..)
                | JNumber(x, _)
                | Lt(x, ..)
                | Le(x, ..)
                | Dupes(x, ..)
                | Ne(x, ..),
            ) = self.c.last_mut()
                && *x == s
            {
                *x = d;
                return Ok(());
            }
        }
        self.t(I::Copy1(d, s));
        Ok(())
    }
    // ----- variables -----
    fn slot_key(&self, b: &Slot) -> Q<(Key, Option<J>)> {
        let k = self.funcs.last().unwrap();
        let r = match &k.f {
            None => match &self.e.get(b.i).ok_or(())? {
                J::Box1(h) if b.object.get() => Ok((Key::Box1(Rc::as_ptr(h) as usize), Some(h.borrow().clone()))),
                _ if b.object.get() => Err(()),
                v => Ok((Key::Store(0, b.i), Some((*v).clone()))),
            },
            Some(f) => {
                if let Some(i) = f.d.by_ref.iter().position(|x| x.1 == b.i) {
                    return match &f.by_ref[i] {
                        J::Box1(h) => Ok((Key::Box1(Rc::as_ptr(h) as usize), Some(h.borrow().clone()))),
                        J::Outer(n) => Ok((Key::Store(usize::MAX, 0), Some(outer(n).map_err(|_| ())?))),
                        _ => Err(()),
                    };
                }
                if b.object.get() {
                    return Err(());
                }
                Ok((Key::Store(k.id, b.i), None))
            }
        };
        if let Ok((_, Some(J::Outer(_)))) = r { Err(()) } else { r }
    }
    fn read_slot(&mut self, b: &Slot) -> Q<At> {
        let (k, v) = self.slot_key(b)?;
        if let Key::Store(usize::MAX, _) = k {
            return Ok(At::K(v.unwrap()));
        }
        if let Some(a) = self.read_slot.get(&k) {
            return Ok(a.clone());
        }
        let v = v.ok_or(())?;
        if let Some(t) = self.m.kind_of.get(&k).copied() {
            let a = self.alloc_reg(t)?;
            self.outer.push((k, a.clone(), v));
            self.read_slot.insert(k, a.clone());
            Ok(a)
        } else {
            Ok(At::K(v))
        }
    }
    fn alloc_reg(&mut self, t: Kt) -> Q<At> {
        Ok(if t == Kt::J {
            let d = self.new_jreg()?;
            self.jfixed[d as usize] = true;
            At::J(d)
        } else {
            let d = self.new_reg()?;
            self.fixed[d as usize] = true;
            At::F(d, t == Kt::Method)
        })
    }
    /// Writes a value of matching type. If it does not match, widens the type and starts over
    fn store(&mut self, k: Key, a: &At) -> Q<At> {
        let t = kind_of(a);
        let Some(b) = self.read_slot.get(&k).cloned() else { return Err(()) };
        let bt = self.m.kind_of.get(&k).copied().unwrap_or(t);
        if bt != Kt::J && t != bt {
            self.m.kind_of.insert(k, Kt::J);
            self.m.refit = true;
            return Err(());
        }
        match b {
            At::F(d, _) => self.copy_reg(d, a)?,
            At::J(d) => {
                let s = self.j(a)?;
                self.t(I::JCopy(d, s));
            }
            At::K(_) => return Err(()),
        }
        Ok(b)
    }
    /// A new variable. If it is never reassigned, it just names the value
    fn declare(&mut self, b: &Slot, a: At) -> Q<()> {
        if self.funcs.last().unwrap().f.is_none() && b.object.get() {
            return Err(());
        }
        let k = self.slot_key(b)?.0;
        if let Some(t) = self.m.kind_of.get(&k).copied() {
            if !self.read_slot.contains_key(&k) {
                let v = self.alloc_reg(t)?;
                self.read_slot.insert(k, v);
            }
            self.store(k, &a)?;
            return Ok(());
        }
        let v = match a {
            At::F(s, h) if self.fixed[s as usize] => {
                let d = self.new_reg()?;
                self.fixed[d as usize] = true;
                self.t(I::Copy1(d, s));
                At::F(d, h)
            }
            At::J(s) if self.jfixed[s as usize] => {
                let d = self.new_jreg()?;
                self.jfixed[d as usize] = true;
                self.t(I::JCopy(d, s));
                At::J(d)
            }
            At::F(s, h) => {
                self.fixed[s as usize] = true;
                At::F(s, h)
            }
            At::J(s) => {
                self.jfixed[s as usize] = true;
                At::J(s)
            }
            a => a,
        };
        self.read_slot.insert(k, v);
        Ok(())
    }
    /// Assigns to a variable
    fn assign(&mut self, b: &Slot, a: &At) -> Q<At> {
        let (k, v) = self.slot_key(b)?;
        if let Key::Store(usize::MAX, _) = k {
            return Err(());
        }
        if !self.m.kind_of.contains_key(&k) {
            let before = match self.read_slot.get(&k) {
                Some(At::K(J::Undef)) => kind_of(a),
                Some(x) => kind_of(x),
                None => match &v {
                    Some(v) => kind_of(&At::K(v.clone())),
                    None => kind_of(a),
                },
            };
            self.m.kind_of.insert(k, if before == kind_of(a) { before } else { Kt::J });
            self.m.refit = true;
            return Err(());
        }
        if !self.read_slot.contains_key(&k) {
            self.read_slot(b)?;
        }
        self.store(k, a)
    }
    fn destructure(&mut self, k: &PatternX, a: At) -> Q<()> {
        match k {
            PatternX::Name(b) => self.declare(b, a),
            PatternX::DefaultTo(k, d) => {
                let v = match &a {
                    At::K(J::Undef) => self.expr(d)?,
                    At::K(_) | At::F(..) => a,
                    At::J(j) => {
                        let g = Key::ExprNode(k as *const _ as usize, self.funcs.last().unwrap().id);
                        let t = self.t(I::JUndef(*j, 0));
                        self.merge_into(g, &a)?;
                        let o = self.t(I::Jump(0));
                        self.land_here(vec![t]);
                        let b = self.expr(d)?;
                        let r = self.merge_into(g, &b)?;
                        self.land_here(vec![o]);
                        r
                    }
                };
                self.destructure(k, v)
            }
            PatternX::List(v, None) => {
                let j = self.j(&a)?;
                for (i, k) in v.iter().enumerate() {
                    if let Some(k) = k {
                        let i = self.kf(i as f64)?;
                        let d = self.new_jreg()?;
                        self.t(I::JGet(d, j, i));
                        self.destructure(k, At::J(d))?
                    }
                }
                Ok(())
            }
            PatternX::Obj(v, None) => {
                let j = self.j(&a)?;
                for (n, k) in v {
                    let n = self.kj(J::Str(n.clone()))?;
                    let d = self.new_jreg()?;
                    self.t(I::JName(d, j, n));
                    self.destructure(k, At::J(d))?
                }
                Ok(())
            }
            _ => Err(()),
        }
    }
    /// Brings the results of both branches into one register
    fn merge_into(&mut self, k: Key, a: &At) -> Q<At> {
        self.m.kind_of.entry(k).or_insert_with(|| kind_of(a));
        if !self.read_slot.contains_key(&k) {
            let o = self.alloc_reg(self.m.kind_of[&k])?;
            self.read_slot.insert(k, o);
        }
        self.store(k, a)
    }
    // ----- expressions -----
    fn binary(&mut self, k: &str, a: At, b: At) -> Q<At> {
        if let (At::K(x), At::K(y)) = (&a, &b)
            && !matches!((x, y), (J::Arr(_), _) | (_, J::Arr(_)) | (J::TypedArray(_), _) | (_, J::TypedArray(_)))
        {
            return Ok(At::K(arith(k, x, y).map_err(|_| ())?));
        }
        let (typed, tb) = (kind_of(&a), kind_of(&b));
        let en = EN.iter().position(|x| *x == k).ok_or(())? as u8;
        let comparing = matches!(k, "<" | ">" | "<=" | ">=");
        let same_as = matches!(k, "==" | "===" | "!=" | "!==");
        if same_as && [(&a, &b), (&b, &a)].iter().any(|x| matches!(x, (At::F(..), At::K(J::Undef | J::Null)))) {
            return Err(());
        }
        if (k == "+" || comparing) && typed == Kt::J && tb == Kt::J
            || k == "+" && (typed == Kt::J || tb == Kt::J)
            || same_as && (typed != tb || typed == Kt::J)
            || k == "in"
        {
            let (x, y) = (self.j(&a)?, self.j(&b)?);
            return Ok(if comparing || same_as || k == "in" {
                let d = self.new_reg()?;
                self.t(I::JCompare(d, x, y, en));
                At::F(d, true)
            } else {
                let d = self.new_jreg()?;
                self.t(I::JArith(d, x, y, en));
                At::J(d)
            });
        }
        let y = self.f(&b)?;
        let x = self.f(&a)?;
        if k == "+"
            && self.mark < self.c.len()
            && let Some(I::MulF(d, p, q)) = self.c.last().copied()
            && !self.fixed[d as usize]
            && x != y
            && d == y
        {
            *self.c.last_mut().unwrap() = I::MulAdd(d, p, q, x);
            return Ok(At::F(d, false));
        }
        let d = self.new_reg()?;
        let i = match k {
            "+" => I::AddF(d, x, y),
            "-" => I::SubF(d, x, y),
            "*" => I::MulF(d, x, y),
            "/" => I::DivF(d, x, y),
            "%" => I::Rem(d, x, y),
            "**" => I::Expo(d, x, y),
            "<" => I::Lt(d, x, y),
            ">" => I::Lt(d, y, x),
            "<=" => I::Le(d, x, y),
            ">=" => I::Le(d, y, x),
            "==" | "===" => I::Dupes(d, x, y),
            "!=" | "!==" => I::Ne(d, x, y),
            _ => I::Bit(d, x, y, en),
        };
        self.t(i);
        Ok(At::F(d, comparing || same_as))
    }
    fn left_first(&mut self, a: &ExprNode, b: &ExprNode, call_number: bool) -> Q<At> {
        let mut x = self.expr(a)?;
        if call_number && let At::J(_) = x {
            x = At::F(self.f(&x)?, false)
        }
        if may_assign(b) {
            if let At::F(s, h) = x
                && self.fixed[s as usize]
            {
                let d = self.new_reg()?;
                self.t(I::Copy1(d, s));
                self.fixed[d as usize] = true;
                return Ok(At::F(d, h));
            }
            if let At::J(s) = x
                && self.jfixed[s as usize]
            {
                let d = self.new_jreg()?;
                self.t(I::JCopy(d, s));
                self.jfixed[d as usize] = true;
                return Ok(At::J(d));
            }
        }
        if let At::F(s, _) = x {
            self.fixed[s as usize] = true
        }
        Ok(x)
    }
    /// Jumps if true or false. The target is filled in later
    fn branch(&mut self, s: &ExprNode, truthy: bool) -> Q<Vec<usize>> {
        match &s.k {
            K::SubF("!", a) => return self.branch(a, !truthy),
            K::Binary("&&", a, b) if !truthy => {
                let mut v = self.branch(a, false)?;
                v.extend(self.branch(b, false)?);
                return Ok(v);
            }
            K::Binary("||", a, b) if truthy => {
                let mut v = self.branch(a, true)?;
                v.extend(self.branch(b, true)?);
                return Ok(v);
            }
            K::Binary("&&", a, b) => {
                let n = self.branch(a, false)?;
                let v = self.branch(b, true)?;
                self.land_here(n);
                return Ok(v);
            }
            K::Binary("||", a, b) => {
                let n = self.branch(a, true)?;
                let v = self.branch(b, false)?;
                self.land_here(n);
                return Ok(v);
            }
            _ => {}
        }
        let a = self.expr(s)?;
        Ok(match a {
            At::K(j) => {
                if j.truthy() == truthy {
                    vec![self.t(I::Jump(0))]
                } else {
                    vec![]
                }
            }
            At::J(d) => vec![self.t(if truthy { I::JTruthy(d, 0) } else { I::JFalsy(d, 0) })],
            At::F(d, _) => {
                let l = self.c.last().copied();
                let i = match l {
                    Some(I::Lt(x, a, b)) if x == d => Some(if truthy { I::JumpLt(a, b, 0) } else { I::JumpNlt(a, b, 0) }),
                    Some(I::Le(x, a, b)) if x == d => Some(if truthy { I::JumpLe(a, b, 0) } else { I::JumpNle(a, b, 0) }),
                    Some(I::Dupes(x, a, b)) if x == d => Some(if truthy { I::JumpEq(a, b, 0) } else { I::JumpNe(a, b, 0) }),
                    Some(I::Ne(x, a, b)) if x == d => Some(if truthy { I::JumpNe(a, b, 0) } else { I::JumpEq(a, b, 0) }),
                    _ => None,
                };
                if let Some(i) = i
                    && self.mark < self.c.len()
                    && !self.fixed[d as usize]
                {
                    *self.c.last_mut().unwrap() = i;
                    vec![self.c.len() - 1]
                } else {
                    vec![self.t(if truthy { I::JumpTrue(d, 0) } else { I::JumpFalse(d, 0) })]
                }
            }
        })
    }
    fn jargs(&mut self, a: &Args) -> Q<(D, D)> {
        let mut v = vec![];
        for (s, x) in a {
            if *s {
                return Err(());
            }
            let q = self.expr(x)?;
            if let At::K(j) = &q
                && j.callable()
            {
                return Err(());
            }
            let q = if let At::F(s, h) = q
                && self.fixed[s as usize]
                && a.iter().any(|x| may_assign(&x.1))
            {
                let d = self.new_reg()?;
                self.t(I::Copy1(d, s));
                At::F(d, h)
            } else if let At::J(s) = q
                && self.jfixed[s as usize]
                && a.iter().any(|x| may_assign(&x.1))
            {
                let d = self.new_jreg()?;
                self.t(I::JCopy(d, s));
                At::J(d)
            } else {
                q
            };
            v.push(q)
        }
        let h = self.j0.len() as D;
        for _ in &v {
            self.new_jreg()?;
        }
        for (i, x) in v.iter().enumerate() {
            let s = self.j(x)?;
            self.t(I::JCopy(h + i as D, s));
        }
        Ok((h, v.len() as D))
    }
    fn array_slot(&mut self, t: &Rc<TypedArray>) -> Q<D> {
        if let Some(i) = self.typed.iter().position(|x| Rc::ptr_eq(x, t)) {
            return Ok(i as D);
        }
        self.typed.push(t.clone());
        Ok(self.typed.len() as D - 1)
    }
    fn load_index(&mut self, x: &At, k: &At) -> Q<At> {
        if let (At::K(J::TypedArray(t)), Kt::NumLit) = (x, kind_of(k)) {
            let (s, i, k) = (t.s, self.array_slot(t)?, self.f(k)?);
            let d = self.new_reg()?;
            self.t(if s == Kind::F32 { I::Load32(d, i, k) } else { I::Load(d, i, k) });
            return Ok(At::F(d, false));
        }
        let j = self.j(x)?;
        let d = self.new_jreg()?;
        if kind_of(k) == Kt::NumLit {
            let k = self.f(k)?;
            self.t(I::JGet(d, j, k));
        } else {
            let k = self.j(k)?;
            self.t(I::JGetJ(d, j, k));
        }
        Ok(At::J(d))
    }
    fn expr(&mut self, s: &ExprNode) -> Q<At> {
        if self.c.len() > 20000 {
            return Err(());
        }
        let id = self.funcs.last().unwrap().id;
        let g = Key::ExprNode(s as *const _ as usize, id);
        Ok(match &s.k {
            K::Num(x) => At::K(J::Num(*x)),
            K::Str(x) => At::K(J::Str(x.clone())),
            K::Constant(v) => At::K(v.clone()),
            K::Mini(_) | K::Re(..) | K::Obj(_) | K::Func(_) | K::Chain(_) => return Err(()),
            K::Name(r) => match r.b.get() {
                Some(b) => self.read_slot(b)?,
                None => At::K(outer(&r.name).map_err(|_| ())?),
            },
            K::List(v) => {
                let (h, n) = self.jargs(v)?;
                let d = self.new_jreg()?;
                self.t(I::JList(d, h, n));
                At::J(d)
            }
            K::Math(f, a) => {
                if a.iter().any(|x| x.0) {
                    return Err(());
                }
                let mut v = vec![];
                for (i, x) in a.iter().enumerate() {
                    let q = if let Some((_, y)) = a[i + 1..].iter().find(|y| may_assign(&y.1)) {
                        self.left_first(&x.1, y, true)?
                    } else {
                        self.expr(&x.1)?
                    };
                    if let At::F(d, h) = q
                        && !self.fixed[d as usize]
                        && i + 1 < a.len()
                    {
                        self.fixed[d as usize] = true;
                        v.push(At::F(d, h))
                    } else {
                        v.push(q)
                    }
                }
                if !matches!(f, NumLit::Rand) && v.iter().all(|x| matches!(x, At::K(_))) {
                    let v = v.iter().map(|x| if let At::K(j) = x { j.num().map_err(|_| ()) } else { Err(()) }).collect::<Q<Vec<_>>>()?;
                    return Ok(At::K(J::Num(crate::interp::math(*f, &v))));
                }
                let v = v.iter().map(|x| self.f(x)).collect::<Q<Vec<_>>>()?;
                let d = self.new_reg()?;
                match (f, &v[..]) {
                    (NumLit::Rand, _) => {
                        self.t(I::Rand(d));
                    }
                    (NumLit::Call1(f), [x, ..]) => {
                        let p = *f as usize;
                        let i = if p == f64::abs as fn(f64) -> f64 as usize {
                            I::Abs(d, *x)
                        } else if p == f64::floor as fn(f64) -> f64 as usize {
                            I::Floor(d, *x)
                        } else if p == f64::sqrt as fn(f64) -> f64 as usize {
                            I::ParamVal(d, *x)
                        } else {
                            let i = match self.h1.iter().position(|q| *q as usize == p) {
                                Some(i) => i,
                                None => {
                                    self.h1.push(*f);
                                    self.h1.len() - 1
                                }
                            };
                            I::Call1(d, *x, i as u16)
                        };
                        self.t(i);
                    }
                    (NumLit::Call2(f), [x, y, ..]) => {
                        self.h2.push(*f);
                        let i = self.h2.len() - 1;
                        self.t(I::Call2(d, *x, *y, i as u16));
                    }
                    (NumLit::Max | NumLit::Min, [x, r @ ..]) if !r.is_empty() => {
                        let m = |d, x, y| if matches!(f, NumLit::Max) { I::Max(d, x, y) } else { I::Min(d, x, y) };
                        let mut x = *x;
                        for (i, y) in r.iter().enumerate() {
                            let e = if i + 1 == r.len() { d } else { self.new_reg()? };
                            self.t(m(e, x, *y));
                            x = e
                        }
                    }
                    (NumLit::Hypot, [x, y]) => {
                        let q = self.new_reg()?;
                        self.t(I::MulF(q, *x, *x));
                        self.t(I::MulAdd(q, *y, *y, q));
                        self.t(I::ParamVal(d, q));
                    }
                    _ => return Err(()),
                }
                At::F(d, false)
            }
            K::Call(f, a, false) => {
                if let K::Member(x, n, false) = &f.k {
                    if let Some(s) = n.strip_prefix("set").and_then(|n| VIEWS.iter().position(|x| x.0 == n))
                        && let [(false, i), (false, v), r @ ..] = &a[..]
                        && (VIEWS[s].2 == 1 || matches!(r, [(false, ExprNode { k: K::Constant(J::Bool(true)), .. })]))
                    {
                        let At::K(J::Obj(o)) = self.expr(x)? else { return Err(()) };
                        let Inner::View(b, a, n) = &o.n else { return Err(()) };
                        let i = self.left_first(i, v, true)?;
                        let v = self.expr(v)?;
                        let (v, i) = (self.f(&v)?, self.f(&i)?);
                        let t = Rc::new(TypedArray { s: Kind::U8, b: b.clone(), a: *a, n: *n });
                        let t = match self.typed.iter().position(|x| x.s == Kind::U8 && Rc::ptr_eq(&x.b, b) && x.a == *a && x.n == *n) {
                            Some(i) => i as D,
                            None => self.array_slot(&t)?,
                        };
                        self.t(I::StoreB(t, i, v, s as u8));
                        return Ok(At::K(J::Undef));
                    }
                    if !["charCodeAt", "includes", "indexOf", "push", "pop", "slice", "fill", "at", "toFixed", "subarray", "set", "join"]
                        .contains(&&**n)
                    {
                        return Err(());
                    }
                    let x = self.expr(x)?;
                    if let At::K(J::Obj(_) | J::V(_) | J::Func(_) | J::Native(_)) = x {
                        return Err(());
                    }
                    let j = self.j(&x)?;
                    let n = self.kj(J::Str(n.clone()))?;
                    let (h, k) = self.jargs(a)?;
                    let d = self.new_jreg()?;
                    self.t(I::JMethod(d, j, n, h, k));
                    return Ok(At::J(d));
                }
                match self.expr(f)? {
                    At::K(J::Func(f)) if lazy::gives_address(&f, 0) => return Err(()), // interp.rs may put this off
                    At::K(J::Func(f)) => {
                        let mut v = vec![];
                        for (s, x) in a {
                            if *s {
                                return Err(());
                            }
                            let q = self.expr(x)?;
                            let q = match q {
                                At::F(s, h) if self.fixed[s as usize] => {
                                    let d = self.new_reg()?;
                                    self.t(I::Copy1(d, s));
                                    At::F(d, h)
                                }
                                At::J(s) if self.jfixed[s as usize] => {
                                    let d = self.new_jreg()?;
                                    self.t(I::JCopy(d, s));
                                    At::J(d)
                                }
                                q => q,
                            };
                            if let At::F(d, _) = q {
                                self.fixed[d as usize] = true
                            }
                            if let At::J(d) = q {
                                self.jfixed[d as usize] = true
                            }
                            v.push(q)
                        }
                        self.inline_fn(&f, v)?
                    }
                    At::K(f @ (J::Native(_) | J::V(_))) => {
                        let j = self.kj(f)?;
                        let (h, k) = self.jargs(a)?;
                        let d = self.new_jreg()?;
                        self.t(I::JCall(d, j, h, k));
                        At::J(d)
                    }
                    _ => return Err(()),
                }
            }
            K::New(f, a) => {
                let At::K(J::Obj(o)) = self.expr(f)? else { return Err(()) };
                let Inner::Construct(n) = &o.n else { return Err(()) };
                if !n.ends_with("Array") {
                    return Err(());
                }
                let n = self.kj(J::Str(n.clone()))?;
                let (h, k) = self.jargs(a)?;
                let d = self.new_jreg()?;
                self.t(I::JNew(d, n, h, k));
                At::J(d)
            }
            K::Member(x, n, false) => {
                let x = self.expr(x)?;
                if let (At::K(J::TypedArray(t)), "length") = (&x, &**n) {
                    return Ok(At::K(J::Num(t.n as f64)));
                }
                if let At::F(..) = x {
                    return Err(());
                }
                let j = self.j(&x)?;
                let n = self.kj(J::Str(n.clone()))?;
                let d = self.new_jreg()?;
                self.t(I::JName(d, j, n));
                At::J(d)
            }
            K::Key(x, k, false) => {
                if let K::List(v) = &x.k
                    && v.iter().all(|x| !x.0 && matches!(x.1.k, K::Num(_) | K::Str(_)))
                {
                    let l = arr(v
                        .iter()
                        .map(|x| match &x.1.k {
                            K::Num(x) => J::Num(*x),
                            K::Str(s) => J::Str(s.clone()),
                            _ => J::Undef,
                        })
                        .collect());
                    let k = self.expr(k)?;
                    return self.load_index(&At::K(l), &k);
                }
                let x = self.left_first(x, k, false)?;
                let k = self.expr(k)?;
                self.load_index(&x, &k)?
            }
            K::SubF(k, x) => match *k {
                "-" => {
                    let a = self.expr(x)?;
                    if let At::K(j) = &a {
                        return Ok(At::K(J::Num(-j.num().map_err(|_| ())?)));
                    }
                    let x = self.f(&a)?;
                    let d = self.new_reg()?;
                    self.t(I::Sign(d, x));
                    At::F(d, false)
                }
                "+" => {
                    let a = self.expr(x)?;
                    if let At::K(j) = &a {
                        return Ok(At::K(J::Num(j.num().map_err(|_| ())?)));
                    }
                    At::F(self.f(&a)?, false)
                }
                "~" => {
                    let a = self.expr(x)?;
                    let x = self.f(&a)?;
                    let d = self.new_reg()?;
                    self.t(I::Neg(d, x));
                    At::F(d, false)
                }
                "!" => {
                    let t = self.branch(x, true)?;
                    let a = self.merge_into(g, &At::K(J::Bool(true)))?;
                    let o = self.t(I::Jump(0));
                    self.land_here(t);
                    self.merge_into(g, &At::K(J::Bool(false)))?;
                    self.land_here(vec![o]);
                    a
                }
                _ => return Err(()),
            },
            K::Binary("&&", a, b) | K::Binary("||", a, b) => {
                let ou = matches!(s.k, K::Binary("||", ..));
                let a = self.expr(a)?;
                if let At::K(j) = &a {
                    return if j.truthy() == ou { Ok(a) } else { self.expr(b) };
                }
                let r = self.merge_into(g, &a)?;
                let t = match r {
                    At::F(d, _) => self.t(if ou { I::JumpTrue(d, 0) } else { I::JumpFalse(d, 0) }),
                    At::J(d) => self.t(if ou { I::JTruthy(d, 0) } else { I::JFalsy(d, 0) }),
                    _ => return Err(()),
                };
                let b = self.expr(b)?;
                self.merge_into(g, &b)?;
                self.land_here(vec![t]);
                r
            }
            K::Binary("??", a, b) => {
                if let K::Key(x, k, false) = &a.k {
                    let x = self.left_first(x, k, false)?;
                    if let At::K(J::TypedArray(t)) = &x {
                        let k = self.expr(k)?;
                        if kind_of(&k) != Kt::NumLit {
                            return Err(());
                        }
                        let (i, kk) = (self.array_slot(t)?, self.f(&k)?);
                        let n = self.t(I::JumpInside(i, kk, 0));
                        let v = self.expr(b)?;
                        self.merge_into(g, &v)?;
                        let o = self.t(I::Jump(0));
                        self.land_here(vec![n]);
                        let v = self.load_index(&x, &At::F(kk, false))?;
                        let r = self.merge_into(g, &v)?;
                        self.land_here(vec![o]);
                        return Ok(r);
                    }
                }
                let a = self.expr(a)?;
                match a {
                    At::K(j) => {
                        if j.absent() {
                            self.expr(b)?
                        } else {
                            At::K(j)
                        }
                    }
                    At::F(..) => return Err(()),
                    At::J(d) => {
                        let n = self.t(I::JNullish(d, 0));
                        self.merge_into(g, &a)?;
                        let o = self.t(I::Jump(0));
                        self.land_here(vec![n]);
                        let b = self.expr(b)?;
                        let r = self.merge_into(g, &b)?;
                        self.land_here(vec![o]);
                        r
                    }
                }
            }
            K::Binary(k, a, b) => {
                let a = self.left_first(a, b, matches!(*k, "-" | "*" | "/" | "%" | "**"))?;
                let b = self.expr(b)?;
                self.binary(k, a, b)?
            }
            K::Ternary(c, a, b) => {
                if let At::K(j) = &{ if let K::Name(_) = c.k { self.expr(c)? } else { At::F(0, false) } } {
                    return self.expr(if j.truthy() { a } else { b });
                }
                let t = self.branch(c, false)?;
                let x = self.expr(a)?;
                self.merge_into(g, &x)?;
                let o = self.t(I::Jump(0));
                self.land_here(t);
                let y = self.expr(b)?;
                let r = self.merge_into(g, &y)?;
                self.land_here(vec![o]);
                r
            }
            K::Seq(a, b) => {
                self.expr(a)?;
                self.expr(b)?
            }
            K::DrawCurve(k, a, b) => self.assign_op(k, a, |z| z.expr(b), may_assign(b))?.1,
            K::IncDec(d, before, a) => {
                let r = self.assign_op("+", a, |_| Ok(At::K(J::Num(*d))), !*before)?;
                if *before { r.1 } else { r.0 }
            }
            _ => return Err(()),
        })
    }
    /// An expression whose result is not used
    fn discard(&mut self, s: &ExprNode) -> Q<()> {
        match &s.k {
            K::IncDec(d, _, a) => {
                self.assign_op("+", a, |_| Ok(At::K(J::Num(*d))), false)?;
            }
            K::Seq(a, b) => {
                self.discard(a)?;
                self.discard(b)?
            }
            _ => {
                self.expr(s)?;
            }
        }
        Ok(())
    }
    /// (old value, new value). Keeps a copy of the old one if asked to
    fn assign_op(&mut self, k: &str, a: &ExprNode, b: impl FnOnce(&mut Self) -> Q<At>, fetch: bool) -> Q<(At, At)> {
        if matches!(k, "&&" | "||" | "??") {
            return Err(());
        }
        let copied_reg = |z: &mut Self, a: At| -> Q<At> {
            Ok(match a {
                At::F(s, h) if fetch => {
                    let d = z.new_reg()?;
                    z.t(I::Copy1(d, s));
                    z.fixed[d as usize] = true;
                    At::F(d, h)
                }
                At::J(s) if fetch => {
                    let d = z.new_jreg()?;
                    z.t(I::JCopy(d, s));
                    z.jfixed[d as usize] = true;
                    At::J(d)
                }
                a => a,
            })
        };
        match &a.k {
            K::Name(r) => {
                let c = r.b.get().ok_or(())?;
                if k.is_empty() {
                    let v = b(self)?;
                    let r = self.assign(c, &v)?;
                    return Ok((At::K(J::Undef), r));
                }
                let m = self.read_slot(c)?;
                let before = copied_reg(self, m)?;
                let v = b(self)?;
                let n = self.binary(k, before.clone(), v)?;
                Ok((before, self.assign(c, &n)?))
            }
            K::Key(x, i, false) => {
                let x = self.expr(x)?;
                let x = copied_reg(self, x)?;
                let i = self.expr(i)?;
                let i = copied_reg(self, i)?;
                if let At::F(d, _) = i {
                    self.fixed[d as usize] = true
                }
                let before = if k.is_empty() {
                    At::K(J::Undef)
                } else {
                    let m = self.load_index(&x, &i)?;
                    copied_reg(self, m)?
                };
                let v = b(self)?;
                let n = if k.is_empty() { v } else { self.binary(k, before.clone(), v)? };
                if let (At::K(J::TypedArray(t)), Kt::NumLit) = (&x, kind_of(&i)) {
                    let (s, t, i, v) = (t.s, self.array_slot(t)?, self.f(&i)?, self.f(&n)?);
                    self.t(if s == Kind::F32 { I::Store32(t, i, v) } else { I::DrawCurve(t, i, v) });
                    return Ok((before, if let At::K(_) = n { n } else { At::F(v, kind_of(&n) == Kt::Method) }));
                }
                let j = self.j(&x)?;
                if kind_of(&i) == Kt::NumLit {
                    let i = self.f(&i)?;
                    if let At::F(v, false) = n {
                        self.t(I::JSetN(j, i, v));
                    } else {
                        let v = self.j(&n)?;
                        self.t(I::JSet(j, i, v));
                    }
                } else {
                    let (i, v) = (self.j(&i)?, self.j(&n)?);
                    self.t(I::JSetJ(j, i, v));
                }
                Ok((before, n))
            }
            K::Member(x, n, false) => {
                let x = self.expr(x)?;
                let x = copied_reg(self, x)?;
                let j = self.j(&x)?;
                let i = self.kj(J::Str(n.clone()))?;
                let before = if k.is_empty() {
                    At::K(J::Undef)
                } else {
                    let d = self.new_jreg()?;
                    self.t(I::JName(d, j, i));
                    At::J(d)
                };
                let v = b(self)?;
                let n = if k.is_empty() { v } else { self.binary(k, before.clone(), v)? };
                let v = self.j(&n)?;
                self.t(I::JSetJ(j, i, v));
                Ok((before, n))
            }
            _ => Err(()),
        }
    }
    /// Inlines a function of the score at the place it is called
    fn inline_fn(&mut self, f: &Rc<Func>, a: Vec<At>) -> Q<At> {
        if self.funcs.len() > 8 {
            return Err(());
        }
        self.id += 1;
        let id = self.id;
        let slot_key = Key::ExprNode(Rc::as_ptr(f) as usize, id);
        self.funcs.push(Function { id, f: Some(f.clone()), resume: Some((slot_key, vec![])) });
        let returns = std::mem::take(&mut self.returns);
        for (i, (k, d)) in f.d.params.iter().enumerate() {
            if let PatternX::RestOf(_) = k {
                return Err(());
            }
            let v = match (a.get(i), d) {
                (None | Some(At::K(J::Undef)), Some(d)) => self.expr(d)?,
                (Some(At::J(_)), Some(_)) => return Err(()),
                (Some(v), _) => v.clone(),
                _ => At::K(J::Undef),
            };
            self.destructure(k, v)?
        }
        let r = match &f.d.as_pat {
            MiniX::ExprNode(s) => {
                let a = self.expr(s)?;
                match a {
                    At::F(d, _) => self.fixed[d as usize] = true,
                    At::J(d) => self.jfixed[d as usize] = true,
                    _ => {}
                }
                a
            }
            MiniX::Stmt(b) => {
                let mut finish = false;
                for x in b {
                    if finish {
                        return Err(());
                    }
                    if let Stmt::Return(Some(s)) = x
                        && self.funcs.last().unwrap().resume.as_ref().unwrap().1.is_empty()
                        && !self.read_slot.contains_key(&slot_key)
                    {
                        let a = self.expr(s)?;
                        match a {
                            At::F(d, _) => self.fixed[d as usize] = true,
                            At::J(d) => self.jfixed[d as usize] = true,
                            _ => {}
                        }
                        self.funcs.pop();
                        self.returns = returns;
                        return Ok(a);
                    }
                    self.stmt(x)?;
                    if let Stmt::Return(_) = x {
                        finish = true
                    }
                }
                if !finish {
                    self.merge_into(slot_key, &At::K(J::Undef))?;
                }
                let v = std::mem::take(&mut self.funcs.last_mut().unwrap().resume.as_mut().unwrap().1);
                self.land_here(v);
                self.read_slot[&slot_key].clone()
            }
        };
        self.funcs.pop();
        self.returns = returns;
        Ok(r)
    }
    // ----- statements -----
    fn stmt(&mut self, b: &Stmt) -> Q<()> {
        match b {
            Stmt::NoneX => {}
            Stmt::ExprNode(s) => self.discard(s)?,
            Stmt::Declare(v) => {
                for (k, s) in v {
                    let a = match s {
                        Some(s) => self.expr(s)?,
                        None => {
                            let PatternX::Name(b) = k else { return Err(()) };
                            let g = self.slot_key(b)?.0;
                            match self.m.kind_of.get(&g) {
                                Some(Kt::NumLit) => At::K(J::Num(f64::NAN)),
                                Some(Kt::Method) => At::K(J::Bool(false)),
                                Some(Kt::J) => At::K(J::Undef),
                                None => {
                                    self.read_slot.insert(g, At::K(J::Undef));
                                    continue;
                                }
                            }
                        }
                    };
                    self.destructure(k, a)?
                }
            }
            Stmt::Box1(v, _) => {
                for x in v {
                    self.stmt(x)?
                }
            }
            Stmt::If(c, a, b) => {
                let t = self.branch(c, false)?;
                self.stmt(a)?;
                if let Stmt::NoneX = **b {
                    self.land_here(t)
                } else {
                    let o = self.t(I::Jump(0));
                    self.land_here(t);
                    self.stmt(b)?;
                    self.land_here(vec![o])
                }
            }
            Stmt::For(f) => {
                if let Some(h) = &f.reset {
                    self.stmt(h)?
                }
                self.loop_stmt(f)?
            }
            Stmt::Degree(b, c) => {
                let t = self.c.len();
                self.mark = t;
                self.returns.push((vec![], vec![]));
                self.stmt(b)?;
                let (y, n) = self.returns.pop().unwrap();
                self.land_here(n);
                let v = self.branch(c, true)?;
                self.land_at(v, t);
                self.land_here(y)
            }
            Stmt::Of(f, false) => {
                let (k, s, b, _) = &**f;
                let v = self.expr(s)?;
                let j = self.j(&v)?;
                let l = self.new_jreg()?;
                self.t(I::JSort(l, j));
                self.jfixed[l as usize] = true;
                let (i, n, unit) = (self.new_reg()?, self.new_reg()?, self.kf(1.0)?);
                self.fixed[i as usize] = true;
                self.fixed[n as usize] = true;
                let z = self.kf(0.0)?;
                self.t(I::Copy1(i, z));
                let name = self.kj(J::str("length"))?;
                let q = self.new_jreg()?;
                self.t(I::JName(q, l, name));
                self.t(I::JNumber(n, q));
                let t = self.c.len();
                self.mark = t;
                let o = self.t(I::JumpNlt(i, n, 0));
                let d = self.new_jreg()?;
                self.t(I::JGet(d, l, i));
                self.jfixed[d as usize] = true;
                self.destructure(k, At::J(d))?;
                self.returns.push((vec![o], vec![]));
                self.stmt(b)?;
                let (y, c) = self.returns.pop().unwrap();
                self.land_here(c);
                self.t(I::AddF(i, i, unit));
                self.t(I::Jump(t as u32));
                self.land_here(y)
            }
            Stmt::Break => {
                let t = self.t(I::Jump(0));
                self.returns.last_mut().ok_or(())?.0.push(t)
            }
            Stmt::Next1 => {
                let t = self.t(I::Jump(0));
                self.returns.last_mut().ok_or(())?.1.push(t)
            }
            Stmt::Return(s) => {
                let a = match s {
                    Some(s) => self.expr(s)?,
                    None => At::K(J::Undef),
                };
                let g = self.funcs.last().unwrap().resume.as_ref().ok_or(())?.0;
                self.merge_into(g, &a)?;
                let t = self.t(I::Jump(0));
                self.funcs.last_mut().unwrap().resume.as_mut().unwrap().1.push(t)
            }
            _ => return Err(()),
        }
        Ok(())
    }
    fn loop_stmt(&mut self, f: &Loop) -> Q<()> {
        let mut o = match &f.cond {
            Some(c) => self.branch(c, false)?,
            None => vec![],
        };
        let t = self.c.len();
        self.mark = t;
        self.returns.push((vec![], vec![]));
        self.stmt(&f.as_pat)?;
        let (y, n) = self.returns.pop().unwrap();
        self.land_here(n);
        if let Some(s) = &f.step_expr {
            self.discard(s)?
        }
        match &f.cond {
            Some(c) => {
                let v = self.branch(c, true)?;
                self.land_at(v, t)
            }
            None => {
                self.t(I::Jump(t as u32));
            }
        }
        o.extend(y);
        self.land_here(o);
        Ok(())
    }
}
// ---------- running ----------
/// Compiled instructions. outer = exchange with the variables outside
struct Compiled {
    c: Vec<I>,
    f: Vec<f64>,
    j: Vec<J>,
    typed: Vec<(Kind, *mut u8, usize, Rc<TypedArray>)>,
    h1: Vec<fn(f64) -> f64>,
    h2: Vec<fn(f64, f64) -> f64>,
    outer: Vec<(Key, At)>,
    params: Vec<At>,
    with_result: Option<At>,
}
fn compile(e: &[J], f: impl Fn(&mut Compiler) -> Q<(Vec<At>, Option<At>)>) -> Option<Compiled> {
    let mut m = Memory::default();
    for _ in 0..60 {
        m.refit = false;
        let mut k = Compiler {
            e,
            m: &mut m,
            read_slot: HashMap::new(),
            outer: vec![],
            c: vec![],
            f0: vec![],
            j0: vec![],
            fixed: vec![],
            jfixed: vec![],
            kf: HashMap::new(),
            typed: vec![],
            h1: vec![],
            h2: vec![],
            funcs: vec![Function { id: 0, f: None, resume: None }],
            id: 0,
            returns: vec![],
            mark: 0,
        };
        let r = f(&mut k);
        let Compiler { outer, c, mut f0, mut j0, typed, h1, h2, .. } = k;
        if m.refit {
            continue;
        }
        let (params, with_result) = r.ok()?;
        let mut s = vec![];
        for (g, a, v) in outer {
            match &a {
                At::F(d, _) => f0[*d as usize] = v.num().ok()?,
                At::J(d) => j0[*d as usize] = v,
                _ => {}
            }
            s.push((g, a))
        }
        return Some(Compiled {
            c,
            f: f0,
            j: j0,
            typed: typed.into_iter().map(|t| (t.s, t.p(), t.n, t)).collect(),
            h1,
            h2,
            outer: s,
            params,
            with_result,
        });
    }
    None
}
impl Compiled {
    fn load(&self, a: &At) -> J {
        match a {
            At::K(j) => j.clone(),
            At::F(d, false) => J::Num(self.f[*d as usize]),
            At::F(d, _) => J::Bool(self.f[*d as usize] != 0.0),
            At::J(d) => self.j[*d as usize].clone(),
        }
    }
    /// Writes the changed variables back to where they came from
    fn write_back(&self, e: &mut [J]) {
        for (k, a) in &self.outer {
            let v = self.load(a);
            match k {
                Key::Store(0, i) => e[*i] = v,
                Key::Box1(p) => unsafe {
                    (*(*p as *const std::cell::RefCell<J>)).replace(v);
                },
                _ => {}
            }
        }
    }
    fn run(&mut self) -> R<()> {
        use I::*;
        let n = self.c.len();
        let c = self.c.as_ptr();
        let f = self.f.as_mut_ptr();
        let mut p = 0usize;
        let truthy = |x: f64| x != 0.0 && !x.is_nan();
        // all register numbers were made by the compiler above, so they are always in range
        macro_rules! f {
            ($i:expr) => {
                unsafe { *f.add($i as usize) }
            };
        }
        macro_rules! s {
            ($i:expr, $x:expr) => {{
                let x = $x;
                unsafe { *f.add($i as usize) = x }
            }};
        }
        macro_rules! j {
            ($i:expr) => {
                self.j[$i as usize]
            };
        }
        macro_rules! t {
            ($c:expr, $t:expr) => {
                if $c {
                    p = $t as usize
                }
            };
        }
        while p < n {
            let i = unsafe { *c.add(p) };
            p += 1;
            match i {
                Copy1(d, a) => s!(d, f!(a)),
                AddF(d, a, b) => s!(d, f!(a) + f!(b)),
                SubF(d, a, b) => s!(d, f!(a) - f!(b)),
                MulF(d, a, b) => s!(d, f!(a) * f!(b)),
                DivF(d, a, b) => s!(d, f!(a) / f!(b)),
                Rem(d, a, b) => s!(d, modulo(f!(a), f!(b))),
                Expo(d, a, b) => s!(d, js_pow(f!(a), f!(b))),
                MulAdd(d, a, b, c) => s!(d, f!(a) * f!(b) + f!(c)),
                Sign(d, a) => s!(d, -f!(a)),
                Call2(d, a, b, k) => s!(d, self.h2[k as usize](f!(a), f!(b))),
                Call1(d, a, k) => s!(d, self.h1[k as usize](f!(a))),
                Abs(d, a) => s!(d, f!(a).abs()),
                Floor(d, a) => s!(d, f!(a).floor()),
                ParamVal(d, a) => s!(d, f!(a).sqrt()),
                Max(d, a, b) => {
                    let (a, b) = (f!(a), f!(b));
                    s!(d, if a > b || a.is_nan() { a } else { b })
                }
                Min(d, a, b) => {
                    let (a, b) = (f!(a), f!(b));
                    s!(d, if a < b || a.is_nan() { a } else { b })
                }
                Rand(d) => s!(d, rng_next()),
                Neg(d, a) => s!(d, !i32w(f!(a)) as f64),
                Bit(d, a, b, k) => {
                    let (x, y) = (i32w(f!(a)), i32w(f!(b)));
                    s!(
                        d,
                        match k {
                            6 => (x & y) as f64,
                            7 => (x | y) as f64,
                            8 => (x ^ y) as f64,
                            9 => x.wrapping_shl(y as u32) as f64,
                            10 => x.wrapping_shr(y as u32) as f64,
                            _ => (x as u32).wrapping_shr(y as u32) as f64,
                        }
                    )
                }
                Lt(d, a, b) => s!(d, (f!(a) < f!(b)) as u8 as f64),
                Le(d, a, b) => s!(d, (f!(a) <= f!(b)) as u8 as f64),
                Dupes(d, a, b) => s!(d, (f!(a) == f!(b)) as u8 as f64),
                Ne(d, a, b) => s!(d, (f!(a) != f!(b)) as u8 as f64),
                Jump(t) => p = t as usize,
                JumpTrue(a, t) => t!(truthy(f!(a)), t),
                JumpFalse(a, t) => t!(!truthy(f!(a)), t),
                JumpLt(a, b, t) => t!(f!(a) < f!(b), t),
                JumpNlt(a, b, t) => t!(!(f!(a) < f!(b)), t),
                JumpLe(a, b, t) => t!(f!(a) <= f!(b), t),
                JumpNle(a, b, t) => t!(!(f!(a) <= f!(b)), t),
                JumpEq(a, b, t) => t!(f!(a) == f!(b), t),
                JumpNe(a, b, t) => t!(f!(a) != f!(b), t),
                JumpInside(a, k, t) => {
                    let x = f!(k);
                    t!(x >= 0.0 && x < self.typed[a as usize].2 as f64 && x.fract() == 0.0, t)
                }
                Load32(d, a, k) => {
                    let (_, q, n, _) = &self.typed[a as usize];
                    let x = f!(k);
                    let i = x as usize;
                    s!(d, if i < *n && i as f64 == x { unsafe { *(*q as *const f32).add(i) as f64 } } else { f64::NAN })
                }
                Store32(a, k, v) => {
                    let (_, q, n, _) = &self.typed[a as usize];
                    let (x, v) = (f!(k), f!(v));
                    let i = x as usize;
                    if i < *n && i as f64 == x {
                        unsafe { *(*q as *mut f32).add(i) = v as f32 }
                    }
                }
                Load(d, a, k) => {
                    let (s, q, n, _) = &self.typed[a as usize];
                    let x = f!(k);
                    let i = x as usize;
                    s!(d, if i < *n && i as f64 == x { unsafe { load_ta(*s, *q, i) } } else { f64::NAN })
                }
                DrawCurve(a, k, v) => {
                    let (s, q, n, _) = &self.typed[a as usize];
                    let (x, v) = (f!(k), f!(v));
                    let i = x as usize;
                    if i < *n && i as f64 == x {
                        unsafe { store_ta(*s, *q, i, v) }
                    }
                }
                StoreB(a, k, v, s) => {
                    let (_, q, n, _) = &self.typed[a as usize];
                    let (x, v) = (f!(k), f!(v));
                    let (_, _, w) = VIEWS[s as usize];
                    if !(x >= 0.0 && x as usize + w <= *n) {
                        return Err("write outside the DataView".into());
                    }
                    let i = x as usize;
                    let g = |b: &[u8]| unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), q.add(i), w) };
                    match s {
                        0 | 1 => g(&[i32w(v) as u8]),
                        2 | 3 => g(&(i32w(v) as u16).to_le_bytes()),
                        4 | 5 => g(&i32w(v).to_le_bytes()),
                        6 => g(&(v as f32).to_le_bytes()),
                        _ => g(&v.to_le_bytes()),
                    }
                }
                JCopy(d, a) => j!(d) = j!(a).clone(),
                JGet(d, x, k) => {
                    let v = get_key(&j!(x), &J::Num(f!(k)))?;
                    j!(d) = v
                }
                JGetN(d, x, k) => {
                    let k = f!(k);
                    let i = k as usize;
                    let v = match &j!(x) {
                        J::Arr(a) if i as f64 == k => match a.borrow().get(i) {
                            Some(J::Num(x)) => *x,
                            Some(v) => v.num()?,
                            None => f64::NAN,
                        },
                        J::TypedArray(t) if i as f64 == k && i < t.n => t.get(i),
                        x => get_key(x, &J::Num(k))?.num()?,
                    };
                    s!(d, v)
                }
                JGetJ(d, x, k) => {
                    let v = get_key(&j!(x), &j!(k))?;
                    j!(d) = v
                }
                JName(d, x, k) => {
                    let J::Str(k) = &j!(k) else { unreachable!() };
                    let v = get_prop(&j!(x), k)?;
                    j!(d) = v
                }
                JNumber(d, a) => s!(d, j!(a).num()?),
                JBox(d, a) => j!(d) = J::Num(f!(a)),
                JBoxB(d, a) => j!(d) = J::Bool(f!(a) != 0.0),
                JSet(x, k, v) => set_key(&j!(x), &J::Num(f!(k)), j!(v).clone())?,
                JSetN(x, k, v) => set_key(&j!(x), &J::Num(f!(k)), J::Num(f!(v)))?,
                JSetJ(x, k, v) => set_key(&j!(x), &j!(k), j!(v).clone())?,
                JTruthy(a, t) => t!(j!(a).truthy(), t),
                JFalsy(a, t) => t!(!j!(a).truthy(), t),
                JNullish(a, t) => t!(j!(a).absent(), t),
                JUndef(a, t) => t!(matches!(j!(a), J::Undef), t),
                JArith(d, a, b, k) => {
                    let v = arith(EN[k as usize], &j!(a), &j!(b))?;
                    j!(d) = v
                }
                JCompare(d, a, b, k) => s!(d, arith(EN[k as usize], &j!(a), &j!(b))?.truthy() as u8 as f64),
                JList(d, h, n) => {
                    let v = self.j[h as usize..(h + n) as usize].to_vec();
                    j!(d) = arr(v)
                }
                JMethod(d, x, k, h, n) => {
                    let J::Str(k) = &j!(k) else { unreachable!() };
                    let v = method(&j!(x), k, &self.j[h as usize..(h + n) as usize])?;
                    j!(d) = v
                }
                JCall(d, g, h, n) => {
                    let v = call(&j!(g), &self.j[h as usize..(h + n) as usize])?;
                    j!(d) = v
                }
                JNew(d, k, h, n) => {
                    let J::Str(k) = &j!(k) else { unreachable!() };
                    let v = construct(k, &self.j[h as usize..(h + n) as usize])?;
                    j!(d) = v
                }
                JSort(d, a) => {
                    let v = arr(iterate(&j!(a))?);
                    j!(d) = v
                }
            }
        }
        Ok(())
    }
}
const WARMUP: usize = 12; // short loops are not worth compiling, so go around a few times first
/// Runs a for loop. Returns true if it ran to the end. The loop may already have advanced the slow way
pub fn loop_stmt(f: &Loop, e: &mut [J], cycle_pos: usize) -> R<bool> {
    if cycle_pos != WARMUP || f.rejects.get() >= 2 || slow_mode() {
        return Ok(false);
    }
    match compile(e, |k| {
        k.loop_stmt(f)?;
        Ok((vec![], None))
    }) {
        Some(mut d) => {
            let r = d.run();
            d.write_back(e);
            r.map_err(|x| if x.starts_with("line ") { x } else { format!("line {}: in this loop: {x}", f.ln) })?;
            Ok(true)
        }
        None => {
            f.rejects.set(f.rejects.get() + 1);
            Ok(false)
        }
    }
}
/// Calls the function given to map, reduce and so on many times in a row
pub struct CallSpec {
    f: J,
    n: usize,
    cycle_pos: usize,
    d: Option<(Compiled, Vec<Kt>)>,
}
impl CallSpec {
    pub fn new(f: &J, n: usize) -> CallSpec {
        CallSpec { f: f.clone(), n, cycle_pos: 0, d: None }
    }
    fn finish(&mut self) {
        if let Some((d, _)) = self.d.take() {
            d.write_back(&mut [])
        }
    }
    fn prepare(&mut self, a: &[J]) -> bool {
        let k = |x: &J| kind_of(&At::K(x.clone()));
        if let Some((_, t)) = &self.d {
            if t.iter().zip(a).all(|(t, x)| *t == k(x)) {
                return true;
            }
            self.finish();
            self.cycle_pos = WARMUP + 1;
            return false;
        }
        self.cycle_pos += 1;
        if self.cycle_pos != WARMUP || slow_mode() {
            return false;
        }
        let J::Func(f) = &self.f else { return false };
        let n = self.n.min(a.len()).min(f.d.params.len());
        let t: Vec<Kt> = a[..n].iter().map(k).collect();
        let ff = f.clone();
        let tt = t.clone();
        self.d = compile(&[], |k| {
            let mut h = vec![];
            for t in &tt {
                let o = k.alloc_reg(*t)?;
                h.push(o)
            }
            let r = k.inline_fn(&ff, h.clone())?;
            Ok((h, Some(r)))
        })
        .map(|d| (d, t));
        self.d.is_some()
    }
    fn with_result<X>(&mut self, a: &[J], g: impl Fn(&Compiled, &At) -> R<X>) -> R<X> {
        let (d, _) = self.d.as_mut().unwrap();
        for (h, x) in d.params.iter().zip(a) {
            match h {
                At::F(i, _) => {
                    d.f[*i as usize] = match x {
                        J::Num(x) => *x,
                        x => x.num()?,
                    }
                }
                At::J(i) => d.j[*i as usize] = x.clone(),
                _ => {}
            }
        }
        if let Err(e) = d.run() {
            self.finish();
            self.cycle_pos = WARMUP + 1;
            return Err(e);
        }
        g(d, d.with_result.as_ref().unwrap())
    }
    pub fn call(&mut self, a: &[J]) -> R<J> {
        if !self.prepare(a) {
            return call(&self.f, a);
        }
        self.with_result(a, |d, k| Ok(d.load(k)))
    }
    pub fn call_number(&mut self, a: &[J]) -> R<f64> {
        if !self.prepare(a) {
            return call(&self.f, a)?.num();
        }
        self.with_result(a, |d, k| match k {
            At::F(i, _) => Ok(d.f[*i as usize]),
            k => d.load(k).num(),
        })
    }
}
impl Drop for CallSpec {
    fn drop(&mut self) {
        self.finish()
    }
}
