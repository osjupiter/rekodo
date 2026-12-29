// Keeps the answers of slow functions in cache/memo. The key covers the build of rekodo, the source of the function, the outer values it uses and its arguments, so a change in any of them computes it again
use super::*;
type H = std::collections::hash_map::DefaultHasher;
/// Mixes a value into the key. None if it holds something opaque such as a pattern (not cached)
pub fn hash_into(x: &J, h: &mut H, seen: &mut Vec<usize>) -> Option<()> {
    let p = ptr(x);
    if p != 0 {
        if let Some(i) = seen.iter().position(|y| *y == p) {
            (99u8, i).hash(h);
            return Some(());
        }
        seen.push(p)
    }
    if seen.len() > 4000 {
        return None;
    }
    match x {
        J::Undef => 0u8.hash(h),
        J::Null => 1u8.hash(h),
        J::Bool(b) => (2u8, b).hash(h),
        J::Num(x) => (3u8, x.to_bits()).hash(h),
        J::Str(s) => (4u8, s).hash(h),
        J::Arr(a) => {
            let a = a.borrow();
            (5u8, a.len()).hash(h);
            for x in a.iter() {
                hash_into(x, h, seen)?
            }
        }
        J::TypedArray(t) => (6u8, t.s as u8, t.b()).hash(h),
        J::Obj(o) => {
            match &o.n {
                Inner::Plain => 7u8.hash(h),
                Inner::Buf(b) => (8u8, b.b()).hash(h),
                Inner::AudioObj(m) => m.hash_into()?.iter().for_each(|x| x.hash(h)),
                _ => return None,
            }
            let p = o.p.borrow();
            for (k, v) in &p.v {
                k.hash(h);
                hash_into(v, h, seen)?
            }
        }
        J::Func(f) => {
            (9u8, f.d.hash_key).hash(h);
            for ((r, _), x) in f.d.by_ref.iter().zip(&f.by_ref) {
                r.name.hash(h);
                hash_into(x, h, seen)?
            }
        }
        J::Box1(b) => {
            let p = Rc::as_ptr(b) as usize;
            if let Some(i) = seen.iter().position(|y| *y == p) {
                (98u8, i).hash(h)
            } else {
                seen.push(p);
                hash_into(&b.borrow(), h, seen)?
            }
        }
        J::Outer(n) => {
            if ["globalThis", "window", "self"].contains(&&**n) {
                return None;
            }
            if let Some(v) = GLOBAL.with(|s| s.p.borrow().get(n).cloned()) {
                hash_into(&v, h, seen)?
            }
            (10u8, n).hash(h)
        }
        _ => return None,
    }
    Some(())
}
fn number(f: &Rc<Func>, a: &[J]) -> Option<u64> {
    let mut h = H::new();
    let mut m = vec![];
    4u8.hash(&mut h);
    crate::assets::build_time().hash(&mut h);
    hash_into(&J::Func(f.clone()), &mut h, &mut m)?;
    for x in a {
        hash_into(x, &mut h, &mut m)?
    }
    Some(h.finish())
}
fn serialize(x: &J, o: &mut Vec<u8>) -> Option<()> {
    let length = |o: &mut Vec<u8>, n: usize| o.extend((n as u64).to_le_bytes());
    match x {
        J::Undef => o.push(0),
        J::Null => o.push(1),
        J::Bool(b) => o.extend([2, *b as u8]),
        J::Num(x) => {
            o.push(3);
            o.extend(x.to_le_bytes())
        }
        J::Str(s) => {
            o.push(4);
            length(o, s.len());
            o.extend(s.bytes())
        }
        J::Arr(a) => {
            let a = a.borrow();
            o.push(5);
            length(o, a.len());
            for x in a.iter() {
                serialize(x, o)?
            }
        }
        J::TypedArray(t) => {
            o.extend([6, t.s as u8]);
            length(o, t.n);
            o.extend(t.b())
        }
        J::Obj(b) if let Inner::Plain = b.n => {
            o.push(7);
            let p = b.p.borrow();
            length(o, p.v.len());
            for (k, v) in &p.v {
                length(o, k.len());
                o.extend(k.bytes());
                serialize(v, o)?
            }
        }
        J::Obj(b) if let Inner::AudioObj(m) = &b.n => {
            o.push(8);
            m.serialize(o)?
        }
        _ => return None,
    }
    Some(())
}
fn deserialize(b: &[u8], i: &mut usize) -> Option<J> {
    fn n(b: &[u8], i: &mut usize) -> Option<usize> {
        *i += 8;
        Some(u64::from_le_bytes(b.get(*i - 8..*i)?.try_into().ok()?) as usize)
    }
    fn s(b: &[u8], i: &mut usize) -> Option<Rc<str>> {
        let k = n(b, i)?;
        *i += k;
        Some(std::str::from_utf8(b.get(*i - k..*i)?).ok()?.into())
    }
    *i += 1;
    Some(match *b.get(*i - 1)? {
        0 => J::Undef,
        1 => J::Null,
        2 => {
            *i += 1;
            J::Bool(b[*i - 1] != 0)
        }
        3 => {
            *i += 8;
            J::Num(f64::from_le_bytes(b.get(*i - 8..*i)?.try_into().ok()?))
        }
        4 => J::Str(s(b, i)?),
        5 => {
            let k = n(b, i)?;
            arr((0..k).map(|_| deserialize(b, i)).collect::<Option<_>>()?)
        }
        6 => {
            let s = KINDS.iter().find(|x| x.1 as u8 == b[*i])?;
            *i += 1;
            let k = n(b, i)?;
            *i += k * s.2;
            J::TypedArray(Rc::new(TypedArray { s: s.1, b: Buf::from_val(b.get(*i - k * s.2..*i)?), a: 0, n: k }))
        }
        7 => {
            let k = n(b, i)?;
            let mut h = FnSpec::default();
            for _ in 0..k {
                let s = s(b, i)?;
                h.insert(s, deserialize(b, i)?)
            }
            J::Obj(Rc::new(O { p: RefCell::new(h), n: Inner::Plain }))
        }
        8 => crate::webaudio::deserialize(b, i)?,
        _ => return None,
    })
}
pub fn cached_call(f: &Rc<Func>, a: &[J], compute: impl FnOnce() -> R<J>) -> R<J> {
    if f.d.is_light.get() >= 3 || fastvm::slow_mode() {
        return compute();
    }
    let Some(k) = number(f, a) else { return compute() };
    let p = format!("cache/memo/{k:016x}");
    let r0 = RNG.get();
    if let Ok(b) = std::fs::read(&p)
        && b.len() > 16
    {
        let g = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        if (g(0) == 0 || g(0) == r0)
            && let Some(v) = deserialize(&b, &mut 16)
        {
            if g(0) != 0 {
                RNG.set(g(8))
            }
            return Ok(v);
        }
    }
    let t = std::time::Instant::now();
    let v = compute()?;
    if t.elapsed().as_millis() < 20 {
        f.d.is_light.set(f.d.is_light.get() + 1);
        return Ok(v);
    }
    let r1 = RNG.get();
    let (x, y) = if r0 == r1 { (0, 0) } else { (r0, r1) };
    let mut o = [x.to_le_bytes(), y.to_le_bytes()].concat();
    if serialize(&v, &mut o).is_some() && number(f, a) == Some(k) {
        let _ = std::fs::create_dir_all("cache/memo");
        let t = crate::assets::temp_path(&p);
        if std::fs::write(&t, o).is_ok() {
            let _ = std::fs::rename(t, p);
        }
    }
    Ok(v)
}
