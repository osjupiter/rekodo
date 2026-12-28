// Sounds that a score computes by itself, such as toWav(makeString(60)), are computed when a note first needs them.
// Until then the score holds an address (blob:…). In a browser that is an arbitrary name too, so a score cannot tell the difference.
// Only calls that end in URL.createObjectURL and touch nothing outside themselves are put off. If one turns out to behave differently after all
// (it fails, or something it used has changed since), the score starts over without this. A sound that no note uses is never computed, so an error in it does not show
use super::*;

/// An argument: a value, or another call that can wait as well
enum Arg {
    Value(J),
    Later(Rc<Func>, Vec<Arg>),
}
struct Call {
    f: Rc<Func>,
    a: Vec<Arg>,
}
thread_local! {
    static WAITING: RefCell<HashMap<u64, Call>> = RefCell::default();
    static OFF: Cell<bool> = const { Cell::new(false) };
}
/// Runs f with nothing put off, because the score wants to know if it fails
pub fn right_away<X>(f: impl FnOnce() -> X) -> X {
    let was_off = OFF.replace(true);
    let r = f();
    OFF.set(was_off);
    r
}
/// Computes everything right away from now on
pub fn turn_off() {
    OFF.set(true)
}

// ---------- which calls can wait ----------
/// What the variables outside a function hold. The numbers are its slots
type Outside = Vec<(usize, J)>;
fn outside(f: &Func) -> Outside {
    f.d.by_ref.iter().zip(&f.by_ref).map(|((_, i), x)| (*i, x.clone())).collect()
}
/// The value behind a shared variable or an outer name
fn unwrap(x: &J) -> J {
    match x {
        J::Box1(b) => unwrap(&b.borrow().clone()),
        J::Outer(n) => GLOBAL.with(|s| s.p.borrow().get(n).cloned()).unwrap_or(x.clone()),
        x => x.clone(),
    }
}
fn value_of(r: &VarRef, o: &Outside) -> Option<J> {
    let b = r.b.get()?;
    o.iter().find(|x| x.0 == b.i).map(|x| unwrap(&x.1))
}
/// Does this expression end in URL.createObjectURL, directly or through other functions?
fn is_address(x: &ExprNode, f: &Func, o: &Outside, depth: usize) -> bool {
    match &x.k {
        K::Call(g, _, false) => match &g.k {
            K::Member(u, n, false) if &**n == "createObjectURL" => {
                matches!(&u.k, K::Name(r) if matches!(value_of(r, o), Some(J::Outer(n)) if &*n == "URL"))
            }
            K::Name(r) => matches!(value_of(r, o), Some(J::Func(g)) if gives_address(&g, depth + 1)),
            _ => false,
        },
        K::Ternary(_, a, b) => is_address(a, f, o, depth) && is_address(b, f, o, depth),
        K::Name(r) => {
            // const url = URL.createObjectURL(…); return url
            let (Some(b), MiniX::Stmt(v)) = (r.b.get(), &f.d.as_pat) else { return false };
            v.iter().any(|s| {
                matches!(s, Stmt::Declare(v) if v.iter().any(|(k, x)| {
                    matches!((k, x), (PatternX::Name(n), Some(x)) if n.i == b.i && !matches!(x.k, K::Name(_)) && is_address(x, f, o, depth))
                }))
            })
        }
        _ => false,
    }
}
/// Does this function always return the address of a sound it made?
pub fn gives_address(f: &Func, depth: usize) -> bool {
    let last = match &f.d.as_pat {
        MiniX::ExprNode(x) => x,
        MiniX::Stmt(v) => match v.last() {
            Some(Stmt::Return(Some(x))) => x,
            _ => return false,
        },
    };
    depth < 8 && matches!(last.k, K::Call(..) | K::Ternary(..) | K::Name(_)) && is_address(last, f, &outside(f), depth)
}
/// Built-ins that only make new things
const HARMLESS: [&str; 24] = [
    "Array",
    "ArrayBuffer",
    "Blob",
    "Boolean",
    "DataView",
    "Date",
    "Error",
    "Infinity",
    "JSON",
    "Map",
    "Math",
    "NaN",
    "Number",
    "Object",
    "RangeError",
    "Set",
    "String",
    "TypeError",
    "URL",
    "atob",
    "btoa",
    "isNaN",
    "parseFloat",
    "parseInt",
];
/// Can this be used later without anyone noticing? Data is fine too, because compute() checks that it is still the same
fn is_plain(x: &J, seen: &mut Vec<usize>) -> bool {
    let p = ptr(x);
    if p != 0 {
        if seen.contains(&p) {
            return true;
        }
        seen.push(p);
        if seen.len() > 1000 {
            return false;
        }
    }
    match x {
        J::Undef | J::Null | J::Bool(_) | J::Num(_) | J::Str(_) | J::TypedArray(_) => true,
        J::Arr(a) => a.borrow().iter().all(|x| is_plain(x, seen)),
        J::Obj(o) => matches!(o.n, Inner::Plain | Inner::Buf(_)) && o.p.borrow().v.iter().all(|x| is_plain(&x.1, seen)),
        J::Func(f) => stays_inside(&f.d) && f.by_ref.iter().all(|x| is_plain(x, seen)),
        J::Box1(b) => is_plain(&b.borrow().clone(), seen),
        J::Outer(n) => match GLOBAL.with(|s| s.p.borrow().get(n).cloned()) {
            Some(x) => is_plain(&x, seen),
            None => HARMLESS.contains(&&**n) || KINDS.iter().any(|x| x.0 == &**n),
        },
        _ => false,
    }
}
/// Does the function leave outer variables, random numbers and the list of patterns alone?
fn stays_inside(d: &Def) -> bool {
    if d.stays_inside.get().is_none() {
        d.stays_inside.set(Some(Walk { outer: d.by_ref.iter().map(|x| x.1).collect() }.def(d)))
    }
    d.stays_inside.get().unwrap()
}
struct Walk {
    outer: Vec<usize>,
}
impl Walk {
    fn def(&self, d: &Def) -> bool {
        d.params.iter().all(|(k, x)| self.pattern(k) && x.iter().all(|x| self.expr(x)))
            && match &d.as_pat {
                MiniX::ExprNode(x) => self.expr(x),
                MiniX::Stmt(v) => v.iter().all(|x| self.stmt(x)),
            }
    }
    fn slot(&self, b: &Slot) -> bool {
        !self.outer.contains(&b.i)
    }
    fn pattern(&self, k: &PatternX) -> bool {
        let rest = |r: &Option<Rc<Slot>>| r.iter().all(|b| self.slot(b));
        match k {
            PatternX::Name(b) | PatternX::RestOf(b) => self.slot(b),
            PatternX::DefaultTo(k, x) => self.pattern(k) && self.expr(x),
            PatternX::List(v, r) => v.iter().flatten().all(|k| self.pattern(k)) && rest(r),
            PatternX::Obj(v, r) => v.iter().all(|x| self.pattern(&x.1)) && rest(r),
        }
    }
    fn stmt(&self, s: &Stmt) -> bool {
        match s {
            Stmt::NoneX | Stmt::Break | Stmt::Next1 | Stmt::Return(None) => true,
            Stmt::Tags(..) => false,
            Stmt::Declare(v) => v.iter().all(|(k, x)| self.pattern(k) && x.iter().all(|x| self.expr(x))),
            Stmt::Return(Some(x)) | Stmt::Throw(x) | Stmt::ExprNode(x) => self.expr(x),
            Stmt::If(c, a, b) => self.expr(c) && self.stmt(a) && self.stmt(b),
            Stmt::For(f) => {
                f.reset.iter().all(|x| self.stmt(x)) && f.cond.iter().chain(&f.step_expr).all(|x| self.expr(x)) && self.stmt(&f.as_pat)
            }
            Stmt::Of(f, _) => self.pattern(&f.0) && self.expr(&f.1) && self.stmt(&f.2),
            Stmt::Degree(b, c) => self.stmt(b) && self.expr(c),
            Stmt::Box1(v, _) => v.iter().all(|x| self.stmt(x)),
            Stmt::Try(a, c, f) => {
                self.stmt(a) && c.iter().all(|c| c.0.iter().all(|k| self.pattern(k)) && self.stmt(&c.1)) && f.iter().all(|x| self.stmt(x))
            }
        }
    }
    /// The left side of an assignment. Writing into data that came from outside is noticed by compute()
    fn target(&self, x: &ExprNode) -> bool {
        match &x.k {
            K::Name(r) => r.b.get().is_some_and(|b| self.slot(b)),
            K::List(v) => v.iter().all(|x| self.target(&x.1)),
            _ => self.expr(x),
        }
    }
    fn expr(&self, x: &ExprNode) -> bool {
        let all = |v: &Args| v.iter().all(|x| self.expr(&x.1));
        match &x.k {
            K::Num(_) | K::Str(_) | K::Mini(_) | K::Constant(_) | K::Re(..) => true,
            K::Name(r) => r.b.get().is_some(),
            K::List(v) => all(v),
            K::Obj(v) => v.iter().all(|(k, x)| k.iter().all(|k| self.expr(k)) && self.expr(x)),
            K::Func(d) => {
                let is_outer = |r: &VarRef| r.b.get().is_none_or(|b| self.outer.contains(&b.i));
                Walk { outer: d.by_ref.iter().filter(|x| is_outer(&x.0)).map(|x| x.1).collect() }.def(d)
            }
            // a method of a pattern could put it on the list of patterns to play
            K::Call(f, a, _) => !matches!(&f.k, K::Member(x, ..) | K::Key(x, ..) if matches!(x.k, K::Mini(_))) && self.expr(f) && all(a),
            K::New(f, a) => self.expr(f) && all(a),
            K::Math(f, a) => !matches!(f, NumLit::Rand) && all(a),
            K::Member(x, n, _) => !matches!(&**n, "random" | "p" | "d1" | "p1" | "q1") && self.expr(x),
            K::Key(a, b, _) | K::Seq(a, b) | K::Binary(_, a, b) => self.expr(a) && self.expr(b),
            K::Chain(x) | K::SubF(_, x) => self.expr(x),
            K::Ternary(a, b, c) => self.expr(a) && self.expr(b) && self.expr(c),
            K::DrawCurve(_, a, b) => self.target(a) && self.expr(b),
            K::IncDec(_, _, a) => self.target(a),
        }
    }
}

// ---------- putting off and catching up ----------
/// Nobody else can change this value between now and then
fn is_ours(x: &J) -> bool {
    match x {
        J::Undef | J::Null | J::Bool(_) | J::Num(_) | J::Str(_) => true,
        J::Arr(a) => Rc::strong_count(a) == 1 && a.borrow().iter().all(is_ours),
        J::Obj(o) => Rc::strong_count(o) == 1 && matches!(o.n, Inner::Plain) && o.p.borrow().v.iter().all(|x| is_ours(&x.1)),
        _ => false,
    }
}
fn can_wait(f: &Rc<Func>) -> bool {
    let x = J::Func(f.clone());
    let mut all = vec![];
    is_plain(&x, &mut vec![]) && {
        let has_data = collect(&x, &mut all);
        // a function that has lists or objects from outside must not write into them
        !has_data || all.iter().all(|f| writes_to_its_own(f))
    }
}
/// Gathers the functions that x can call. Returns whether there are lists or objects among what they use
fn collect(x: &J, all: &mut Vec<Rc<Func>>) -> bool {
    match unwrap(x) {
        J::Func(f) => {
            if all.iter().any(|y| Rc::ptr_eq(y, &f)) {
                return false;
            }
            all.push(f.clone());
            f.by_ref.iter().fold(false, |b, x| collect(x, all) | b)
        }
        J::Arr(_) | J::Obj(_) | J::TypedArray(_) => true,
        _ => false,
    }
}
fn is_flat(x: &J) -> bool {
    let simple = |x: &J| matches!(x, J::Undef | J::Null | J::Bool(_) | J::Num(_) | J::Str(_));
    match x {
        J::Arr(a) => a.borrow().iter().all(simple),
        J::Obj(o) => o.p.borrow().v.iter().all(|x| simple(&x.1)),
        J::TypedArray(_) => true,
        x => simple(x),
    }
}
/// Looks at everything a function writes to, and says no unless it is a list or object that the function has just made
fn writes_to_its_own(f: &Func) -> bool {
    let o = outside(f);
    let mut w = Writes { flat: vec![], not_new: vec![], makers: vec![], is_fine: true };
    for (i, x) in &o {
        match unwrap(x) {
            x if is_flat(&x) => w.flat.push(*i),
            x @ J::Func(_) if !collect(&x, &mut vec![]) => w.makers.push(*i),
            _ => w.not_new.push(*i),
        }
    }
    for (k, _) in &f.d.params {
        w.pattern(k)
    }
    // the second time knows every variable that ever holds something else than a new list
    for _ in 0..2 {
        w.is_fine = true;
        w.def(&f.d)
    }
    w.is_fine
}
struct Writes {
    /// Variables from outside that hold a simple value, or a list of simple values
    flat: Vec<usize>,
    not_new: Vec<usize>,
    /// Functions that use no lists or objects from outside. Given simple values, they can only return something new
    makers: Vec<usize>,
    is_fine: bool,
}
impl Writes {
    fn pattern(&mut self, k: &PatternX) {
        match k {
            PatternX::Name(b) | PatternX::RestOf(b) => self.not_new.push(b.i),
            PatternX::DefaultTo(k, _) => self.pattern(k),
            PatternX::List(v, _) => v.iter().flatten().for_each(|k| self.pattern(k)),
            PatternX::Obj(v, _) => v.iter().for_each(|x| self.pattern(&x.1)),
        }
    }
    /// Is the value a list or object that nothing else holds, or a simple value?
    fn is_new(&self, x: &ExprNode) -> bool {
        let all = |a: &Args| a.iter().all(|x| self.is_simple(&x.1));
        match &x.k {
            K::List(_) | K::Obj(_) | K::Func(_) => true,
            K::New(_, a) => all(a) || a.iter().all(|x| self.is_new(&x.1)),
            K::Name(r) => r.b.get().is_some_and(|b| !self.not_new.contains(&b.i) && !self.flat.contains(&b.i)),
            K::Call(f, a, _) => match &f.k {
                K::Member(_, n, _) if matches!(&**n, "map" | "slice" | "concat" | "filter" | "from" | "of") => true,
                K::Member(x, n, _) => &**n == "fill" && self.is_new(x),
                K::Name(r) => all(a) && r.b.get().is_some_and(|b| self.makers.contains(&b.i)),
                _ => false,
            },
            _ => self.is_simple(x),
        }
    }
    /// Is the value a number, a string and so on?
    fn is_simple(&self, x: &ExprNode) -> bool {
        match &x.k {
            K::Num(_) | K::Str(_) | K::Mini(_) | K::Constant(_) | K::Math(..) | K::SubF(..) | K::IncDec(..) => true,
            K::Binary(k, a, b) => !matches!(*k, "&&" | "||" | "??") || self.is_simple(a) && self.is_simple(b),
            K::Ternary(_, a, b) => self.is_simple(a) && self.is_simple(b),
            K::Member(_, n, _) if &**n == "length" => true,
            // T[i], where T is a list of numbers
            K::Member(x, _, _) | K::Key(x, _, _) => matches!(&x.k, K::Name(r) if r.b.get().is_some_and(|b| self.flat.contains(&b.i))),
            _ => false,
        }
    }
    fn write(&mut self, x: &ExprNode) {
        self.is_fine &= matches!(x.k, K::Name(_) | K::New(..) | K::List(_) | K::Call(..)) && self.is_new(x)
    }
    fn assign(&mut self, target: &ExprNode, x: Option<&ExprNode>) {
        match &target.k {
            K::Name(r) => {
                if let Some(b) = r.b.get()
                    && !x.is_some_and(|x| self.is_new(x))
                {
                    self.not_new.push(b.i)
                }
            }
            K::List(v) => v.iter().for_each(|x| self.assign(&x.1, None)),
            K::Member(x, ..) => self.write(x),
            K::Key(x, k, _) => {
                self.write(x);
                self.expr(k)
            }
            _ => self.is_fine = false,
        }
    }
    fn def(&mut self, d: &Def) {
        for (_, x) in &d.params {
            x.iter().for_each(|x| self.expr(x))
        }
        match &d.as_pat {
            MiniX::ExprNode(x) => self.expr(x),
            MiniX::Stmt(v) => v.iter().for_each(|x| self.stmt(x)),
        }
    }
    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Declare(v) => {
                for (k, x) in v {
                    x.iter().for_each(|x| self.expr(x));
                    if !(matches!(k, PatternX::Name(_)) && x.as_ref().is_none_or(|x| self.is_new(x))) {
                        self.pattern(k)
                    }
                }
            }
            Stmt::Return(Some(x)) | Stmt::Throw(x) | Stmt::ExprNode(x) | Stmt::Tags(_, x) => self.expr(x),
            Stmt::If(c, a, b) => {
                self.expr(c);
                self.stmt(a);
                self.stmt(b)
            }
            Stmt::For(f) => {
                f.reset.iter().for_each(|x| self.stmt(x));
                f.cond.iter().chain(&f.step_expr).for_each(|x| self.expr(x));
                self.stmt(&f.as_pat)
            }
            Stmt::Of(f, _) => {
                self.pattern(&f.0);
                self.expr(&f.1);
                self.stmt(&f.2)
            }
            Stmt::Degree(b, c) => {
                self.stmt(b);
                self.expr(c)
            }
            Stmt::Box1(v, _) => v.iter().for_each(|x| self.stmt(x)),
            Stmt::Try(a, c, f) => {
                self.stmt(a);
                if let Some(c) = c {
                    c.0.iter().for_each(|k| self.pattern(k));
                    self.stmt(&c.1)
                }
                f.iter().for_each(|x| self.stmt(x))
            }
            Stmt::NoneX | Stmt::Break | Stmt::Next1 | Stmt::Return(None) => {}
        }
    }
    fn expr(&mut self, x: &ExprNode) {
        match &x.k {
            K::Num(_) | K::Str(_) | K::Mini(_) | K::Constant(_) | K::Re(..) | K::Name(_) => {}
            K::List(v) | K::Math(_, v) => v.iter().for_each(|x| self.expr(&x.1)),
            K::Obj(v) => v.iter().for_each(|(k, x)| {
                k.iter().for_each(|k| self.expr(k));
                self.expr(x)
            }),
            K::Func(d) => {
                // the same variables have other numbers in there
                let inside = |v: &[usize]| d.by_ref.iter().filter(|x| x.0.b.get().is_some_and(|b| v.contains(&b.i))).map(|x| x.1).collect();
                let mut w =
                    Writes { flat: inside(&self.flat), not_new: inside(&self.not_new), makers: inside(&self.makers), is_fine: true };
                for (k, _) in &d.params {
                    w.pattern(k)
                }
                for _ in 0..2 {
                    w.is_fine = true;
                    w.def(d)
                }
                self.is_fine &= w.is_fine;
                for (r, i) in &d.by_ref {
                    if let Some(b) = r.b.get()
                        && w.not_new.contains(i)
                    {
                        self.not_new.push(b.i)
                    }
                }
            }
            K::Call(f, a, _) => {
                a.iter().for_each(|x| self.expr(&x.1));
                if let K::Member(x, n, _) = &f.k {
                    self.expr(x);
                    match &**n {
                        "push" | "pop" | "shift" | "unshift" | "splice" | "sort" | "reverse" | "fill" | "copyWithin" | "add" | "delete"
                        | "clear" => self.write(x),
                        n if n.starts_with("set") => self.write(x),
                        "assign" | "call" | "apply" | "bind" => self.is_fine = false,
                        _ => {}
                    }
                } else {
                    // x[name]() could be any of those
                    self.is_fine &= !matches!(f.k, K::Key(..));
                    self.expr(f)
                }
            }
            K::New(f, a) => {
                self.expr(f);
                a.iter().for_each(|x| self.expr(&x.1))
            }
            K::SubF("delete", _) => self.is_fine = false,
            K::Member(x, ..) | K::Chain(x) | K::SubF(_, x) => self.expr(x),
            K::Key(a, b, _) | K::Seq(a, b) | K::Binary(_, a, b) => {
                self.expr(a);
                self.expr(b)
            }
            K::Ternary(a, b, c) => {
                self.expr(a);
                self.expr(b);
                self.expr(c)
            }
            K::DrawCurve(k, a, b) => {
                self.expr(b);
                match (&**k, &a.k) {
                    ("" | "&&" | "||" | "??", _) => self.assign(a, Some(b)),
                    (_, K::Name(_)) => {} // += and so on give a number or a string
                    _ => self.assign(a, None),
                }
            }
            K::IncDec(_, _, a) => {
                if !matches!(a.k, K::Name(_)) {
                    self.assign(a, None)
                }
            }
        }
    }
}
fn arguments(a: &Args, e: &mut Vec<J>) -> R<Vec<Arg>> {
    let mut o = Vec::with_capacity(a.len());
    for (_, x) in a {
        o.push(match &x.k {
            K::Call(g, b, false) if matches!(g.k, K::Name(_)) && b.iter().all(|x| !x.0) => match eval(g, e)? {
                J::Func(g) if can_wait(&g) => Arg::Later(g, arguments(b, e)?),
                _ => Arg::Value(eval(x, e)?),
            },
            _ => Arg::Value(eval(x, e)?),
        })
    }
    Ok(o)
}
fn all_ours(a: &[Arg]) -> bool {
    a.iter().all(|x| match x {
        Arg::Value(x) => is_ours(x),
        Arg::Later(_, a) => all_ours(a),
    })
}
fn values(a: &[Arg]) -> R<Vec<J>> {
    a.iter()
        .map(|x| match x {
            Arg::Value(x) => Ok(x.clone()),
            Arg::Later(f, a) => call_fun(f, &values(a)?),
        })
        .collect()
}
fn number(f: &Rc<Func>, a: &[Arg]) -> Option<u64> {
    fn add(f: &Rc<Func>, a: &[Arg], h: &mut std::collections::hash_map::DefaultHasher, m: &mut Vec<usize>) -> Option<()> {
        memo::hash_into(&J::Func(f.clone()), h, m)?;
        a.len().hash(h);
        for x in a {
            match x {
                Arg::Value(x) => memo::hash_into(x, h, m)?,
                Arg::Later(f, a) => {
                    100u8.hash(h);
                    add(f, a, h, m)?
                }
            }
        }
        Some(())
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    "later".hash(&mut h);
    add(f, a, &mut h, &mut vec![])?;
    Some(h.finish())
}
/// Calls a function of the score. If it only makes a sound, writes down the call instead and returns the address. None if this is not such a call
pub fn call(f: &Rc<Func>, a: &Args, e: &mut Vec<J>) -> R<Option<J>> {
    if OFF.get() || !gives_address(f, 0) || fastvm::slow_mode() || a.iter().any(|x| x.0) || !can_wait(f) {
        return Ok(None);
    }
    let a = arguments(a, e)?;
    if all_ours(&a)
        && let Some(k) = number(f, &a)
    {
        WAITING.with_borrow_mut(|w| w.insert(k, Call { f: f.clone(), a }));
        return Ok(Some(J::Str(format!("blob:{k:016x}").into())));
    }
    call_fun(f, &values(&a)?).map(Some)
}
/// Computes one that was put off. An error means that it did not go as expected, and that the score has to start over with turn_off()
pub fn compute(k: u64) -> R<()> {
    let changed = || Err("a sound changed after it was made".to_string());
    let Some(Call { f, a }) = WAITING.with_borrow_mut(|w| w.remove(&k)) else { return changed() };
    if number(&f, &a) != Some(k) {
        return changed();
    }
    let rng = RNG.get();
    assets::NEW_BLOB.set(None);
    let v = right_away(|| values(&a).and_then(|a| call_fun(&f, &a)))?;
    let J::Str(v) = v else { return changed() };
    let Some(made) = v.strip_prefix("blob:").and_then(|x| u64::from_str_radix(x, 16).ok()) else { return changed() };
    if RNG.get() != rng || number(&f, &a) != Some(k) {
        return changed();
    }
    assets::rename_blob(made, k)
}
