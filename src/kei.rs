// 重い関数の答えを cache/kei に取っておく。番号は、関数の書き方・外から使う値・渡した値から決める。どれかが変われば計算し直す
use super::*;
type H = std::collections::hash_map::DefaultHasher;
/// 値を番号に混ぜる。パターンのように中が見えないものがあれば None (取っておかない)
fn mazeru(x: &J, h: &mut H, mita: &mut Vec<usize>) -> Option<()> {
    let p = ptr(x);
    if p != 0 {
        if let Some(i) = mita.iter().position(|y| *y == p) {
            (99u8, i).hash(h);
            return Some(());
        }
        mita.push(p)
    }
    if mita.len() > 4000 {
        return None;
    }
    match x {
        J::Nai => 0u8.hash(h),
        J::Null => 1u8.hash(h),
        J::Bool(b) => (2u8, b).hash(h),
        J::Num(x) => (3u8, x.to_bits()).hash(h),
        J::Str(s) => (4u8, s).hash(h),
        J::Arr(a) => {
            let a = a.borrow();
            (5u8, a.len()).hash(h);
            for x in a.iter() {
                mazeru(x, h, mita)?
            }
        }
        J::Ta(t) => (6u8, t.s as u8, t.b()).hash(h),
        J::Obj(o) => {
            match &o.n {
                Naka::Tada => 7u8.hash(h),
                Naka::Buf(b) => (8u8, b.b()).hash(h),
                Naka::Mado(m) => m.mazeru()?.iter().for_each(|x| x.hash(h)),
                _ => return None,
            }
            let p = o.p.borrow();
            for (k, v) in &p.v {
                k.hash(h);
                mazeru(v, h, mita)?
            }
        }
        J::Fun(f) => {
            (9u8, f.d.kagi).hash(h);
            for ((r, _), x) in f.d.tori.iter().zip(&f.tori) {
                r.na.hash(h);
                mazeru(x, h, mita)?
            }
        }
        J::Hako(b) => {
            let p = Rc::as_ptr(b) as usize;
            if let Some(i) = mita.iter().position(|y| *y == p) {
                (98u8, i).hash(h)
            } else {
                mita.push(p);
                mazeru(&b.borrow(), h, mita)?
            }
        }
        J::Soto(n) => {
            if ["globalThis", "window", "self"].contains(&&**n) {
                return None;
            }
            if let Some(v) = SEKAI.with(|s| s.p.borrow().get(n).cloned()) {
                mazeru(&v, h, mita)?
            }
            (10u8, n).hash(h)
        }
        _ => return None,
    }
    Some(())
}
fn bangou(f: &Rc<Fun>, a: &[J]) -> Option<u64> {
    let mut h = H::new();
    let mut m = vec![];
    4u8.hash(&mut h);
    mazeru(&J::Fun(f.clone()), &mut h, &mut m)?;
    for x in a {
        mazeru(x, &mut h, &mut m)?
    }
    Some(h.finish())
}
fn kaku(x: &J, o: &mut Vec<u8>) -> Option<()> {
    let nagasa = |o: &mut Vec<u8>, n: usize| o.extend((n as u64).to_le_bytes());
    match x {
        J::Nai => o.push(0),
        J::Null => o.push(1),
        J::Bool(b) => o.extend([2, *b as u8]),
        J::Num(x) => {
            o.push(3);
            o.extend(x.to_le_bytes())
        }
        J::Str(s) => {
            o.push(4);
            nagasa(o, s.len());
            o.extend(s.bytes())
        }
        J::Arr(a) => {
            let a = a.borrow();
            o.push(5);
            nagasa(o, a.len());
            for x in a.iter() {
                kaku(x, o)?
            }
        }
        J::Ta(t) => {
            o.extend([6, t.s as u8]);
            nagasa(o, t.n);
            o.extend(t.b())
        }
        J::Obj(b) if let Naka::Tada = b.n => {
            o.push(7);
            let p = b.p.borrow();
            nagasa(o, p.v.len());
            for (k, v) in &p.v {
                nagasa(o, k.len());
                o.extend(k.bytes());
                kaku(v, o)?
            }
        }
        J::Obj(b) if let Naka::Mado(m) = &b.n => {
            o.push(8);
            m.kaku(o)?
        }
        _ => return None,
    }
    Some(())
}
fn yomu(b: &[u8], i: &mut usize) -> Option<J> {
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
        0 => J::Nai,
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
            arr((0..k).map(|_| yomu(b, i)).collect::<Option<_>>()?)
        }
        6 => {
            let s = SHU.iter().find(|x| x.1 as u8 == b[*i])?;
            *i += 1;
            let k = n(b, i)?;
            *i += k * s.2;
            J::Ta(Rc::new(Ta { s: s.1, b: Buf::kara(b.get(*i - k * s.2..*i)?), a: 0, n: k }))
        }
        7 => {
            let k = n(b, i)?;
            let mut h = Hyou::default();
            for _ in 0..k {
                let s = s(b, i)?;
                h.insert(s, yomu(b, i)?)
            }
            J::Obj(Rc::new(O { p: RefCell::new(h), n: Naka::Tada }))
        }
        8 => crate::mado::yomu(b, i)?,
        _ => return None,
    })
}
pub fn toru(f: &Rc<Fun>, a: &[J], yaru: impl FnOnce() -> R<J>) -> R<J> {
    if f.d.karui.get() >= 3 || hayai::yukkuri() {
        return yaru();
    }
    let Some(k) = bangou(f, a) else { return yaru() };
    let p = format!("cache/kei/{k:016x}");
    let r0 = RAN.get();
    if let Ok(b) = std::fs::read(&p)
        && b.len() > 16
    {
        let g = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        if (g(0) == 0 || g(0) == r0)
            && let Some(v) = yomu(&b, &mut 16)
        {
            if g(0) != 0 {
                RAN.set(g(8))
            }
            return Ok(v);
        }
    }
    let t = std::time::Instant::now();
    let v = yaru()?;
    if t.elapsed().as_millis() < 20 {
        f.d.karui.set(f.d.karui.get() + 1);
        return Ok(v);
    }
    let r1 = RAN.get();
    let (x, y) = if r0 == r1 { (0, 0) } else { (r0, r1) };
    let mut o = [x.to_le_bytes(), y.to_le_bytes()].concat();
    if kaku(&v, &mut o).is_some() && bangou(f, a) == Some(k) {
        let _ = std::fs::create_dir_all("cache/kei");
        let t = crate::buhin::kari(&p);
        if std::fs::write(&t, o).is_ok() {
            let _ = std::fs::rename(t, p);
        }
    }
    Ok(v)
}
