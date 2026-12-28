//! 波形の計算のような、数ばかりの重い くり返し を速くする。くり返しに入ったところで、そのときの変数の中身を見て
//! 番号のついた置き場所と短い命令の列に直し、まとめて動かす。直せない書き方が1つでもあれば何もせず、ugoku.rs がふつうに動かす。答えはどちらでも同じ
use crate::{
    js::*,
    ugoku::{
        Fun, J, Naka, Shu, Ta, amari, arr, ireru, kaku_ta, keisan, method, narabe, ran, soto, toru, toru_kagi, tsukuru, yobu, yomu_ta,
    },
};
use std::{collections::HashMap, rc::Rc};
/// 速くするのをやめる(確かめ用)。答えを取っておくのもやめる
pub fn yukkuri() -> bool {
    thread_local!(static Y: bool = std::env::var_os("REKODO_YUKKURI").is_some());
    Y.with(|y| *y)
}
type D = u16;
#[derive(Clone, Copy, Debug)]
enum I {
    Utsu(D, D),
    Tasu(D, D, D),
    Hiku(D, D, D),
    Kake(D, D, D),
    Waru(D, D, D),
    Amari(D, D, D),
    Beki(D, D, D),
    KakeTasu(D, D, D, D),
    Fu(D, D),
    Futa(D, D, D, u16),
    Hito(D, D, u16),
    Zettai(D, D),
    Yuka(D, D),
    Ne(D, D),
    Max(D, D, D),
    Min(D, D, D),
    Ran(D),
    Bit(D, D, D, u8),
    Uragaeshi(D, D),
    Chii(D, D, D),
    Ika(D, D, D),
    Onaji(D, D, D),
    Chigau(D, D, D),
    Tobu(u32),
    TobuShin(D, u32),
    TobuUso(D, u32),
    TobuChii(D, D, u32),
    TobuNChii(D, D, u32),
    TobuIka(D, D, u32),
    TobuNIka(D, D, u32),
    TobuOnaji(D, D, u32),
    TobuChigau(D, D, u32),
    TobuNaka(D, D, u32),
    Yomu32(D, D, D),
    Yomu(D, D, D),
    Kaku32(D, D, D),
    Kaku(D, D, D),
    KakuB(D, D, D, u8),
    JUtsu(D, D),
    JToru(D, D, D),
    JToruJ(D, D, D),
    JToruN(D, D, D),
    JNa(D, D, D),
    JSuu(D, D),
    JHako(D, D),
    JHakoB(D, D),
    JOku(D, D, D),
    JOkuN(D, D, D),
    JOkuJ(D, D, D),
    JShin(D, u32),
    JUso(D, u32),
    JNashi(D, u32),
    JNai(D, u32),
    JKeisan(D, D, D, u8),
    JKurabe(D, D, D, u8),
    JList(D, D, D),
    JMethod(D, D, D, D, D),
    JYobu(D, D, D, D),
    JTsukuru(D, D, D, D),
    JNarabe(D, D),
}
const EN: [&str; 21] =
    ["+", "-", "*", "/", "%", "**", "&", "|", "^", "<<", ">>", ">>>", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "in"];
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kagi {
    Oku(usize, usize),
    Hako(usize),
    Shiki(usize, usize),
} // 何番目の関数の何番目の置き場所か、分けあう箱か、枝分かれした式の答えか
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kt {
    Suu,
    Hou,
    J,
}
/// 式の答え: 決まっている値か、数の置き場所か(trueなら真偽)、何でもの置き場所か
#[derive(Clone)]
enum At {
    K(J),
    F(D, bool),
    J(D),
}
type Q<T> = Result<T, ()>;
#[derive(Default)]
struct Kioku {
    kata: HashMap<Kagi, Kt>,
    naoshi: bool,
} // 書きかえる変数と、その種類。種類が変わったら最初から直し直す
struct Kansuu {
    id: usize,
    f: Option<Rc<Fun>>,
    modoru: Option<(Kagi, Vec<usize>)>,
}
struct Kumi<'a> {
    e: &'a [J],
    m: &'a mut Kioku,
    hen: HashMap<Kagi, At>,
    soto: Vec<(Kagi, At, J)>,
    c: Vec<I>,
    f0: Vec<f64>,
    j0: Vec<J>,
    kotei: Vec<bool>,
    jkotei: Vec<bool>,
    kf: HashMap<u64, D>,
    ta: Vec<Rc<Ta>>,
    h1: Vec<fn(f64) -> f64>,
    h2: Vec<fn(f64, f64) -> f64>,
    kan: Vec<Kansuu>,
    id: usize,
    kaeshi: Vec<(Vec<usize>, Vec<usize>)>,
    shirushi: usize,
}
fn kata(a: &At) -> Kt {
    match a {
        At::K(J::Num(_)) | At::F(_, false) => Kt::Suu,
        At::K(J::Bool(_)) | At::F(_, true) => Kt::Hou,
        _ => Kt::J,
    }
}
/// 変数を書きかえるかもしれない式か
fn kaeru(s: &Shiki) -> bool {
    let n = |v: &Narabi| v.iter().any(|x| kaeru(&x.1));
    match &s.k {
        K::Kaku(..) | K::Zou(..) | K::Yobu(..) | K::New(..) => true,
        K::Math(_, a) | K::List(a) => n(a),
        K::Ten(a, ..) | K::Hiku(_, a) | K::Kusari(a) => kaeru(a),
        K::Kagi(a, b, _) | K::Niko(_, a, b) | K::Jun(a, b) => kaeru(a) || kaeru(b),
        K::Sanko(a, b, c) => kaeru(a) || kaeru(b) || kaeru(c),
        _ => false,
    }
}
/// DataView の set… の名前と種類とバイト数
const MIRU: [(&str, Shu, usize); 8] = [
    ("Int8", Shu::I8, 1),
    ("Uint8", Shu::U8, 1),
    ("Int16", Shu::I16, 2),
    ("Uint16", Shu::U16, 2),
    ("Int32", Shu::I32, 4),
    ("Uint32", Shu::U32, 4),
    ("Float32", Shu::F32, 4),
    ("Float64", Shu::F64, 8),
];
impl Kumi<'_> {
    fn saki(&mut self) -> Q<D> {
        self.f0.push(0.0);
        self.kotei.push(false);
        (self.f0.len() - 1).try_into().map_err(|_| ())
    }
    fn jsaki(&mut self) -> Q<D> {
        self.j0.push(J::Nai);
        self.jkotei.push(false);
        (self.j0.len() - 1).try_into().map_err(|_| ())
    }
    fn kf(&mut self, x: f64) -> Q<D> {
        if let Some(d) = self.kf.get(&x.to_bits()) {
            return Ok(*d);
        }
        let d = self.saki()?;
        self.f0[d as usize] = x;
        self.kotei[d as usize] = true;
        self.kf.insert(x.to_bits(), d);
        Ok(d)
    }
    fn kj(&mut self, x: J) -> Q<D> {
        let d = self.jsaki()?;
        self.j0[d as usize] = x;
        self.jkotei[d as usize] = true;
        Ok(d)
    }
    fn koko(&mut self, v: Vec<usize>) {
        self.koko_ni(v, self.c.len());
        self.shirushi = self.c.len()
    }
    fn koko_ni(&mut self, v: Vec<usize>, t: usize) {
        for i in v {
            use I::*;
            match &mut self.c[i] {
                Tobu(x)
                | TobuShin(_, x)
                | TobuUso(_, x)
                | TobuChii(_, _, x)
                | TobuNChii(_, _, x)
                | TobuIka(_, _, x)
                | TobuNIka(_, _, x)
                | TobuOnaji(_, _, x)
                | TobuChigau(_, _, x)
                | TobuNaka(_, _, x)
                | JShin(_, x)
                | JUso(_, x)
                | JNashi(_, x)
                | JNai(_, x) => *x = t as u32,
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
                let x = j.suu().map_err(|_| ())?;
                self.kf(x)
            }
            At::F(d, _) => Ok(*d),
            At::J(j) => {
                if let Some(I::JToru(d, x, k)) = self.c.last().copied()
                    && d == *j
                    && !self.jkotei[d as usize]
                    && self.shirushi < self.c.len()
                {
                    let f = self.saki()?;
                    *self.c.last_mut().unwrap() = I::JToruN(f, x, k);
                    return Ok(f);
                }
                let d = self.saki()?;
                self.t(I::JSuu(d, *j));
                Ok(d)
            }
        }
    }
    fn j(&mut self, a: &At) -> Q<D> {
        match a {
            At::K(j) => self.kj(j.clone()),
            At::F(f, b) => {
                let d = self.jsaki()?;
                self.t(if *b { I::JHakoB(d, *f) } else { I::JHako(d, *f) });
                Ok(d)
            }
            At::J(d) => Ok(*d),
        }
    }
    /// 計算したばかりの答えを、別の置き場所に直接出させる
    fn utsu(&mut self, d: D, a: &At) -> Q<()> {
        let s = self.f(a)?;
        if s == d {
            return Ok(());
        }
        if !self.kotei[s as usize] && self.shirushi < self.c.len() {
            use I::*;
            if let Some(
                Tasu(x, ..)
                | Hiku(x, ..)
                | Kake(x, ..)
                | Waru(x, ..)
                | Amari(x, ..)
                | Beki(x, ..)
                | KakeTasu(x, ..)
                | Fu(x, _)
                | Futa(x, ..)
                | Hito(x, ..)
                | Zettai(x, _)
                | Yuka(x, _)
                | Ne(x, _)
                | Max(x, ..)
                | Min(x, ..)
                | Ran(x)
                | Bit(x, ..)
                | Yomu32(x, ..)
                | Yomu(x, ..)
                | JToruN(x, ..)
                | JSuu(x, _)
                | Chii(x, ..)
                | Ika(x, ..)
                | Onaji(x, ..)
                | Chigau(x, ..),
            ) = self.c.last_mut()
                && *x == s
            {
                *x = d;
                return Ok(());
            }
        }
        self.t(I::Utsu(d, s));
        Ok(())
    }
    // ----- 変数 -----
    fn kagi(&self, b: &Basho) -> Q<(Kagi, Option<J>)> {
        let k = self.kan.last().unwrap();
        let r = match &k.f {
            None => match &self.e.get(b.i).ok_or(())? {
                J::Hako(h) if b.hako.get() => Ok((Kagi::Hako(Rc::as_ptr(h) as usize), Some(h.borrow().clone()))),
                _ if b.hako.get() => Err(()),
                v => Ok((Kagi::Oku(0, b.i), Some((*v).clone()))),
            },
            Some(f) => {
                if let Some(i) = f.d.tori.iter().position(|x| x.1 == b.i) {
                    return match &f.tori[i] {
                        J::Hako(h) => Ok((Kagi::Hako(Rc::as_ptr(h) as usize), Some(h.borrow().clone()))),
                        J::Soto(n) => Ok((Kagi::Oku(usize::MAX, 0), Some(soto(n).map_err(|_| ())?))),
                        _ => Err(()),
                    };
                }
                if b.hako.get() {
                    return Err(());
                }
                Ok((Kagi::Oku(k.id, b.i), None))
            }
        };
        if let Ok((_, Some(J::Soto(_)))) = r { Err(()) } else { r }
    }
    fn hen(&mut self, b: &Basho) -> Q<At> {
        let (k, v) = self.kagi(b)?;
        if let Kagi::Oku(usize::MAX, _) = k {
            return Ok(At::K(v.unwrap()));
        }
        if let Some(a) = self.hen.get(&k) {
            return Ok(a.clone());
        }
        let v = v.ok_or(())?;
        if let Some(t) = self.m.kata.get(&k).copied() {
            let a = self.okiba(t)?;
            self.soto.push((k, a.clone(), v));
            self.hen.insert(k, a.clone());
            Ok(a)
        } else {
            Ok(At::K(v))
        }
    }
    fn okiba(&mut self, t: Kt) -> Q<At> {
        Ok(if t == Kt::J {
            let d = self.jsaki()?;
            self.jkotei[d as usize] = true;
            At::J(d)
        } else {
            let d = self.saki()?;
            self.kotei[d as usize] = true;
            At::F(d, t == Kt::Hou)
        })
    }
    /// 種類を合わせて書く。合わなければ種類を広げて、最初からやり直す
    fn oku(&mut self, k: Kagi, a: &At) -> Q<At> {
        let t = kata(a);
        let Some(b) = self.hen.get(&k).cloned() else { return Err(()) };
        let bt = self.m.kata.get(&k).copied().unwrap_or(t);
        if bt != Kt::J && t != bt {
            self.m.kata.insert(k, Kt::J);
            self.m.naoshi = true;
            return Err(());
        }
        match b {
            At::F(d, _) => self.utsu(d, a)?,
            At::J(d) => {
                let s = self.j(a)?;
                self.t(I::JUtsu(d, s));
            }
            At::K(_) => return Err(()),
        }
        Ok(b)
    }
    /// 新しい変数。後で書きかえないものは、答えをそのまま名前にする
    fn sengen(&mut self, b: &Basho, a: At) -> Q<()> {
        if self.kan.last().unwrap().f.is_none() && b.hako.get() {
            return Err(());
        }
        let k = self.kagi(b)?.0;
        if let Some(t) = self.m.kata.get(&k).copied() {
            if !self.hen.contains_key(&k) {
                let v = self.okiba(t)?;
                self.hen.insert(k, v);
            }
            self.oku(k, &a)?;
            return Ok(());
        }
        let v = match a {
            At::F(s, h) if self.kotei[s as usize] => {
                let d = self.saki()?;
                self.kotei[d as usize] = true;
                self.t(I::Utsu(d, s));
                At::F(d, h)
            }
            At::J(s) if self.jkotei[s as usize] => {
                let d = self.jsaki()?;
                self.jkotei[d as usize] = true;
                self.t(I::JUtsu(d, s));
                At::J(d)
            }
            At::F(s, h) => {
                self.kotei[s as usize] = true;
                At::F(s, h)
            }
            At::J(s) => {
                self.jkotei[s as usize] = true;
                At::J(s)
            }
            a => a,
        };
        self.hen.insert(k, v);
        Ok(())
    }
    /// 変数に入れる
    fn ireru(&mut self, b: &Basho, a: &At) -> Q<At> {
        let (k, v) = self.kagi(b)?;
        if let Kagi::Oku(usize::MAX, _) = k {
            return Err(());
        }
        if !self.m.kata.contains_key(&k) {
            let mae = match self.hen.get(&k) {
                Some(At::K(J::Nai)) => kata(a),
                Some(x) => kata(x),
                None => match &v {
                    Some(v) => kata(&At::K(v.clone())),
                    None => kata(a),
                },
            };
            self.m.kata.insert(k, if mae == kata(a) { mae } else { Kt::J });
            self.m.naoshi = true;
            return Err(());
        }
        if !self.hen.contains_key(&k) {
            self.hen(b)?;
        }
        self.oku(k, a)
    }
    fn ukeru(&mut self, k: &Kata, a: At) -> Q<()> {
        match k {
            Kata::Na(b) => self.sengen(b, a),
            Kata::Kihon(k, d) => {
                let v = match &a {
                    At::K(J::Nai) => self.shiki(d)?,
                    At::K(_) | At::F(..) => a,
                    At::J(j) => {
                        let g = Kagi::Shiki(k as *const _ as usize, self.kan.last().unwrap().id);
                        let t = self.t(I::JNai(*j, 0));
                        self.eda(g, &a)?;
                        let o = self.t(I::Tobu(0));
                        self.koko(vec![t]);
                        let b = self.shiki(d)?;
                        let r = self.eda(g, &b)?;
                        self.koko(vec![o]);
                        r
                    }
                };
                self.ukeru(k, v)
            }
            Kata::List(v, None) => {
                let j = self.j(&a)?;
                for (i, k) in v.iter().enumerate() {
                    if let Some(k) = k {
                        let i = self.kf(i as f64)?;
                        let d = self.jsaki()?;
                        self.t(I::JToru(d, j, i));
                        self.ukeru(k, At::J(d))?
                    }
                }
                Ok(())
            }
            Kata::Obj(v, None) => {
                let j = self.j(&a)?;
                for (n, k) in v {
                    let n = self.kj(J::Str(n.clone()))?;
                    let d = self.jsaki()?;
                    self.t(I::JNa(d, j, n));
                    self.ukeru(k, At::J(d))?
                }
                Ok(())
            }
            _ => Err(()),
        }
    }
    /// 枝分かれの答えを1か所に集める
    fn eda(&mut self, k: Kagi, a: &At) -> Q<At> {
        self.m.kata.entry(k).or_insert_with(|| kata(a));
        if !self.hen.contains_key(&k) {
            let o = self.okiba(self.m.kata[&k])?;
            self.hen.insert(k, o);
        }
        self.oku(k, a)
    }
    // ----- 式 -----
    fn niko(&mut self, k: &str, a: At, b: At) -> Q<At> {
        if let (At::K(x), At::K(y)) = (&a, &b)
            && !matches!((x, y), (J::Arr(_), _) | (_, J::Arr(_)) | (J::Ta(_), _) | (_, J::Ta(_)))
        {
            return Ok(At::K(keisan(k, x, y).map_err(|_| ())?));
        }
        let (ta, tb) = (kata(&a), kata(&b));
        let en = EN.iter().position(|x| *x == k).ok_or(())? as u8;
        let hikaku = matches!(k, "<" | ">" | "<=" | ">=");
        let onaji = matches!(k, "==" | "===" | "!=" | "!==");
        if onaji && [(&a, &b), (&b, &a)].iter().any(|x| matches!(x, (At::F(..), At::K(J::Nai | J::Null)))) {
            return Err(());
        }
        if (k == "+" || hikaku) && ta == Kt::J && tb == Kt::J
            || k == "+" && (ta == Kt::J || tb == Kt::J)
            || onaji && (ta != tb || ta == Kt::J)
            || k == "in"
        {
            let (x, y) = (self.j(&a)?, self.j(&b)?);
            return Ok(if hikaku || onaji || k == "in" {
                let d = self.saki()?;
                self.t(I::JKurabe(d, x, y, en));
                At::F(d, true)
            } else {
                let d = self.jsaki()?;
                self.t(I::JKeisan(d, x, y, en));
                At::J(d)
            });
        }
        let y = self.f(&b)?;
        let x = self.f(&a)?;
        if k == "+"
            && self.shirushi < self.c.len()
            && let Some(I::Kake(d, p, q)) = self.c.last().copied()
            && !self.kotei[d as usize]
            && x != y
            && d == y
        {
            *self.c.last_mut().unwrap() = I::KakeTasu(d, p, q, x);
            return Ok(At::F(d, false));
        }
        let d = self.saki()?;
        let i = match k {
            "+" => I::Tasu(d, x, y),
            "-" => I::Hiku(d, x, y),
            "*" => I::Kake(d, x, y),
            "/" => I::Waru(d, x, y),
            "%" => I::Amari(d, x, y),
            "**" => I::Beki(d, x, y),
            "<" => I::Chii(d, x, y),
            ">" => I::Chii(d, y, x),
            "<=" => I::Ika(d, x, y),
            ">=" => I::Ika(d, y, x),
            "==" | "===" => I::Onaji(d, x, y),
            "!=" | "!==" => I::Chigau(d, x, y),
            _ => I::Bit(d, x, y, en),
        };
        self.t(i);
        Ok(At::F(d, hikaku || onaji))
    }
    fn hidari(&mut self, a: &Shiki, b: &Shiki, suu: bool) -> Q<At> {
        let mut x = self.shiki(a)?;
        if suu && let At::J(_) = x {
            x = At::F(self.f(&x)?, false)
        }
        if kaeru(b) {
            if let At::F(s, h) = x
                && self.kotei[s as usize]
            {
                let d = self.saki()?;
                self.t(I::Utsu(d, s));
                self.kotei[d as usize] = true;
                return Ok(At::F(d, h));
            }
            if let At::J(s) = x
                && self.jkotei[s as usize]
            {
                let d = self.jsaki()?;
                self.t(I::JUtsu(d, s));
                self.jkotei[d as usize] = true;
                return Ok(At::J(d));
            }
        }
        if let At::F(s, _) = x {
            self.kotei[s as usize] = true
        }
        Ok(x)
    }
    /// 本当かうそかで飛ぶ。飛び先は後で決める
    fn tobu(&mut self, s: &Shiki, shin: bool) -> Q<Vec<usize>> {
        match &s.k {
            K::Hiku("!", a) => return self.tobu(a, !shin),
            K::Niko("&&", a, b) if !shin => {
                let mut v = self.tobu(a, false)?;
                v.extend(self.tobu(b, false)?);
                return Ok(v);
            }
            K::Niko("||", a, b) if shin => {
                let mut v = self.tobu(a, true)?;
                v.extend(self.tobu(b, true)?);
                return Ok(v);
            }
            K::Niko("&&", a, b) => {
                let n = self.tobu(a, false)?;
                let v = self.tobu(b, true)?;
                self.koko(n);
                return Ok(v);
            }
            K::Niko("||", a, b) => {
                let n = self.tobu(a, true)?;
                let v = self.tobu(b, false)?;
                self.koko(n);
                return Ok(v);
            }
            _ => {}
        }
        let a = self.shiki(s)?;
        Ok(match a {
            At::K(j) => {
                if j.shin() == shin {
                    vec![self.t(I::Tobu(0))]
                } else {
                    vec![]
                }
            }
            At::J(d) => vec![self.t(if shin { I::JShin(d, 0) } else { I::JUso(d, 0) })],
            At::F(d, _) => {
                let l = self.c.last().copied();
                let i = match l {
                    Some(I::Chii(x, a, b)) if x == d => Some(if shin { I::TobuChii(a, b, 0) } else { I::TobuNChii(a, b, 0) }),
                    Some(I::Ika(x, a, b)) if x == d => Some(if shin { I::TobuIka(a, b, 0) } else { I::TobuNIka(a, b, 0) }),
                    Some(I::Onaji(x, a, b)) if x == d => Some(if shin { I::TobuOnaji(a, b, 0) } else { I::TobuChigau(a, b, 0) }),
                    Some(I::Chigau(x, a, b)) if x == d => Some(if shin { I::TobuChigau(a, b, 0) } else { I::TobuOnaji(a, b, 0) }),
                    _ => None,
                };
                if let Some(i) = i
                    && self.shirushi < self.c.len()
                    && !self.kotei[d as usize]
                {
                    *self.c.last_mut().unwrap() = i;
                    vec![self.c.len() - 1]
                } else {
                    vec![self.t(if shin { I::TobuShin(d, 0) } else { I::TobuUso(d, 0) })]
                }
            }
        })
    }
    fn jretsu(&mut self, a: &Narabi) -> Q<(D, D)> {
        let mut v = vec![];
        for (s, x) in a {
            if *s {
                return Err(());
            }
            let q = self.shiki(x)?;
            if let At::K(j) = &q
                && j.yoberu()
            {
                return Err(());
            }
            let q = if let At::F(s, h) = q
                && self.kotei[s as usize]
                && a.iter().any(|x| kaeru(&x.1))
            {
                let d = self.saki()?;
                self.t(I::Utsu(d, s));
                At::F(d, h)
            } else if let At::J(s) = q
                && self.jkotei[s as usize]
                && a.iter().any(|x| kaeru(&x.1))
            {
                let d = self.jsaki()?;
                self.t(I::JUtsu(d, s));
                At::J(d)
            } else {
                q
            };
            v.push(q)
        }
        let h = self.j0.len() as D;
        for _ in &v {
            self.jsaki()?;
        }
        for (i, x) in v.iter().enumerate() {
            let s = self.j(x)?;
            self.t(I::JUtsu(h + i as D, s));
        }
        Ok((h, v.len() as D))
    }
    fn tane(&mut self, t: &Rc<Ta>) -> Q<D> {
        if let Some(i) = self.ta.iter().position(|x| Rc::ptr_eq(x, t)) {
            return Ok(i as D);
        }
        self.ta.push(t.clone());
        Ok(self.ta.len() as D - 1)
    }
    fn toru(&mut self, x: &At, k: &At) -> Q<At> {
        if let (At::K(J::Ta(t)), Kt::Suu) = (x, kata(k)) {
            let (s, i, k) = (t.s, self.tane(t)?, self.f(k)?);
            let d = self.saki()?;
            self.t(if s == Shu::F32 { I::Yomu32(d, i, k) } else { I::Yomu(d, i, k) });
            return Ok(At::F(d, false));
        }
        let j = self.j(x)?;
        let d = self.jsaki()?;
        if kata(k) == Kt::Suu {
            let k = self.f(k)?;
            self.t(I::JToru(d, j, k));
        } else {
            let k = self.j(k)?;
            self.t(I::JToruJ(d, j, k));
        }
        Ok(At::J(d))
    }
    fn shiki(&mut self, s: &Shiki) -> Q<At> {
        if self.c.len() > 20000 {
            return Err(());
        }
        let id = self.kan.last().unwrap().id;
        let g = Kagi::Shiki(s as *const _ as usize, id);
        Ok(match &s.k {
            K::Num(x) => At::K(J::Num(*x)),
            K::Str(x) => At::K(J::Str(x.clone())),
            K::Tei(v) => At::K(v.clone()),
            K::Mini(_) | K::Re(..) | K::Obj(_) | K::Fun(_) | K::Kusari(_) => return Err(()),
            K::Na(r) => match r.b.get() {
                Some(b) => self.hen(b)?,
                None => At::K(soto(&r.na).map_err(|_| ())?),
            },
            K::List(v) => {
                let (h, n) = self.jretsu(v)?;
                let d = self.jsaki()?;
                self.t(I::JList(d, h, n));
                At::J(d)
            }
            K::Math(f, a) => {
                if a.iter().any(|x| x.0) {
                    return Err(());
                }
                let mut v = vec![];
                for (i, x) in a.iter().enumerate() {
                    let q = if let Some((_, y)) = a[i + 1..].iter().find(|y| kaeru(&y.1)) {
                        self.hidari(&x.1, y, true)?
                    } else {
                        self.shiki(&x.1)?
                    };
                    if let At::F(d, h) = q
                        && !self.kotei[d as usize]
                        && i + 1 < a.len()
                    {
                        self.kotei[d as usize] = true;
                        v.push(At::F(d, h))
                    } else {
                        v.push(q)
                    }
                }
                if !matches!(f, Suu::Ran) && v.iter().all(|x| matches!(x, At::K(_))) {
                    let v = v.iter().map(|x| if let At::K(j) = x { j.suu().map_err(|_| ()) } else { Err(()) }).collect::<Q<Vec<_>>>()?;
                    return Ok(At::K(J::Num(crate::ugoku::math(*f, &v))));
                }
                let v = v.iter().map(|x| self.f(x)).collect::<Q<Vec<_>>>()?;
                let d = self.saki()?;
                match (f, &v[..]) {
                    (Suu::Ran, _) => {
                        self.t(I::Ran(d));
                    }
                    (Suu::Hito(f), [x, ..]) => {
                        let p = *f as usize;
                        let i = if p == f64::abs as fn(f64) -> f64 as usize {
                            I::Zettai(d, *x)
                        } else if p == f64::floor as fn(f64) -> f64 as usize {
                            I::Yuka(d, *x)
                        } else if p == f64::sqrt as fn(f64) -> f64 as usize {
                            I::Ne(d, *x)
                        } else {
                            let i = match self.h1.iter().position(|q| *q as usize == p) {
                                Some(i) => i,
                                None => {
                                    self.h1.push(*f);
                                    self.h1.len() - 1
                                }
                            };
                            I::Hito(d, *x, i as u16)
                        };
                        self.t(i);
                    }
                    (Suu::Futa(f), [x, y, ..]) => {
                        self.h2.push(*f);
                        let i = self.h2.len() - 1;
                        self.t(I::Futa(d, *x, *y, i as u16));
                    }
                    (Suu::Max | Suu::Min, [x, r @ ..]) if !r.is_empty() => {
                        let m = |d, x, y| if matches!(f, Suu::Max) { I::Max(d, x, y) } else { I::Min(d, x, y) };
                        let mut x = *x;
                        for (i, y) in r.iter().enumerate() {
                            let e = if i + 1 == r.len() { d } else { self.saki()? };
                            self.t(m(e, x, *y));
                            x = e
                        }
                    }
                    (Suu::Hypot, [x, y]) => {
                        let q = self.saki()?;
                        self.t(I::Kake(q, *x, *x));
                        self.t(I::KakeTasu(q, *y, *y, q));
                        self.t(I::Ne(d, q));
                    }
                    _ => return Err(()),
                }
                At::F(d, false)
            }
            K::Yobu(f, a, false) => {
                if let K::Ten(x, n, false) = &f.k {
                    if let Some(s) = n.strip_prefix("set").and_then(|n| MIRU.iter().position(|x| x.0 == n))
                        && let [(false, i), (false, v), r @ ..] = &a[..]
                        && (MIRU[s].2 == 1 || matches!(r, [(false, Shiki { k: K::Tei(J::Bool(true)), .. })]))
                    {
                        let At::K(J::Obj(o)) = self.shiki(x)? else { return Err(()) };
                        let Naka::View(b, a, n) = &o.n else { return Err(()) };
                        let i = self.hidari(i, v, true)?;
                        let v = self.shiki(v)?;
                        let (v, i) = (self.f(&v)?, self.f(&i)?);
                        let t = Rc::new(Ta { s: Shu::U8, b: b.clone(), a: *a, n: *n });
                        let t = match self.ta.iter().position(|x| x.s == Shu::U8 && Rc::ptr_eq(&x.b, b) && x.a == *a && x.n == *n) {
                            Some(i) => i as D,
                            None => self.tane(&t)?,
                        };
                        self.t(I::KakuB(t, i, v, s as u8));
                        return Ok(At::K(J::Nai));
                    }
                    if !["charCodeAt", "includes", "indexOf", "push", "pop", "slice", "fill", "at", "toFixed", "subarray", "set", "join"]
                        .contains(&&**n)
                    {
                        return Err(());
                    }
                    let x = self.shiki(x)?;
                    if let At::K(J::Obj(_) | J::V(_) | J::Fun(_) | J::Dogu(_)) = x {
                        return Err(());
                    }
                    let j = self.j(&x)?;
                    let n = self.kj(J::Str(n.clone()))?;
                    let (h, k) = self.jretsu(a)?;
                    let d = self.jsaki()?;
                    self.t(I::JMethod(d, j, n, h, k));
                    return Ok(At::J(d));
                }
                match self.shiki(f)? {
                    At::K(J::Fun(f)) => {
                        let mut v = vec![];
                        for (s, x) in a {
                            if *s {
                                return Err(());
                            }
                            let q = self.shiki(x)?;
                            let q = match q {
                                At::F(s, h) if self.kotei[s as usize] => {
                                    let d = self.saki()?;
                                    self.t(I::Utsu(d, s));
                                    At::F(d, h)
                                }
                                At::J(s) if self.jkotei[s as usize] => {
                                    let d = self.jsaki()?;
                                    self.t(I::JUtsu(d, s));
                                    At::J(d)
                                }
                                q => q,
                            };
                            if let At::F(d, _) = q {
                                self.kotei[d as usize] = true
                            }
                            if let At::J(d) = q {
                                self.jkotei[d as usize] = true
                            }
                            v.push(q)
                        }
                        self.kansuu(&f, v)?
                    }
                    At::K(f @ (J::Dogu(_) | J::V(_))) => {
                        let j = self.kj(f)?;
                        let (h, k) = self.jretsu(a)?;
                        let d = self.jsaki()?;
                        self.t(I::JYobu(d, j, h, k));
                        At::J(d)
                    }
                    _ => return Err(()),
                }
            }
            K::New(f, a) => {
                let At::K(J::Obj(o)) = self.shiki(f)? else { return Err(()) };
                let Naka::Tsukuru(n) = &o.n else { return Err(()) };
                if !n.ends_with("Array") {
                    return Err(());
                }
                let n = self.kj(J::Str(n.clone()))?;
                let (h, k) = self.jretsu(a)?;
                let d = self.jsaki()?;
                self.t(I::JTsukuru(d, n, h, k));
                At::J(d)
            }
            K::Ten(x, n, false) => {
                let x = self.shiki(x)?;
                if let (At::K(J::Ta(t)), "length") = (&x, &**n) {
                    return Ok(At::K(J::Num(t.n as f64)));
                }
                if let At::F(..) = x {
                    return Err(());
                }
                let j = self.j(&x)?;
                let n = self.kj(J::Str(n.clone()))?;
                let d = self.jsaki()?;
                self.t(I::JNa(d, j, n));
                At::J(d)
            }
            K::Kagi(x, k, false) => {
                if let K::List(v) = &x.k
                    && v.iter().all(|x| !x.0 && matches!(x.1.k, K::Num(_) | K::Str(_)))
                {
                    let l = arr(v
                        .iter()
                        .map(|x| match &x.1.k {
                            K::Num(x) => J::Num(*x),
                            K::Str(s) => J::Str(s.clone()),
                            _ => J::Nai,
                        })
                        .collect());
                    let k = self.shiki(k)?;
                    return self.toru(&At::K(l), &k);
                }
                let x = self.hidari(x, k, false)?;
                let k = self.shiki(k)?;
                self.toru(&x, &k)?
            }
            K::Hiku(k, x) => match *k {
                "-" => {
                    let a = self.shiki(x)?;
                    if let At::K(j) = &a {
                        return Ok(At::K(J::Num(-j.suu().map_err(|_| ())?)));
                    }
                    let x = self.f(&a)?;
                    let d = self.saki()?;
                    self.t(I::Fu(d, x));
                    At::F(d, false)
                }
                "+" => {
                    let a = self.shiki(x)?;
                    if let At::K(j) = &a {
                        return Ok(At::K(J::Num(j.suu().map_err(|_| ())?)));
                    }
                    At::F(self.f(&a)?, false)
                }
                "~" => {
                    let a = self.shiki(x)?;
                    let x = self.f(&a)?;
                    let d = self.saki()?;
                    self.t(I::Uragaeshi(d, x));
                    At::F(d, false)
                }
                "!" => {
                    let t = self.tobu(x, true)?;
                    let a = self.eda(g, &At::K(J::Bool(true)))?;
                    let o = self.t(I::Tobu(0));
                    self.koko(t);
                    self.eda(g, &At::K(J::Bool(false)))?;
                    self.koko(vec![o]);
                    a
                }
                _ => return Err(()),
            },
            K::Niko("&&", a, b) | K::Niko("||", a, b) => {
                let ou = matches!(s.k, K::Niko("||", ..));
                let a = self.shiki(a)?;
                if let At::K(j) = &a {
                    return if j.shin() == ou { Ok(a) } else { self.shiki(b) };
                }
                let r = self.eda(g, &a)?;
                let t = match r {
                    At::F(d, _) => self.t(if ou { I::TobuShin(d, 0) } else { I::TobuUso(d, 0) }),
                    At::J(d) => self.t(if ou { I::JShin(d, 0) } else { I::JUso(d, 0) }),
                    _ => return Err(()),
                };
                let b = self.shiki(b)?;
                self.eda(g, &b)?;
                self.koko(vec![t]);
                r
            }
            K::Niko("??", a, b) => {
                if let K::Kagi(x, k, false) = &a.k {
                    let x = self.hidari(x, k, false)?;
                    if let At::K(J::Ta(t)) = &x {
                        let k = self.shiki(k)?;
                        if kata(&k) != Kt::Suu {
                            return Err(());
                        }
                        let (i, kk) = (self.tane(t)?, self.f(&k)?);
                        let n = self.t(I::TobuNaka(i, kk, 0));
                        let v = self.shiki(b)?;
                        self.eda(g, &v)?;
                        let o = self.t(I::Tobu(0));
                        self.koko(vec![n]);
                        let v = self.toru(&x, &At::F(kk, false))?;
                        let r = self.eda(g, &v)?;
                        self.koko(vec![o]);
                        return Ok(r);
                    }
                }
                let a = self.shiki(a)?;
                match a {
                    At::K(j) => {
                        if j.nashi() {
                            self.shiki(b)?
                        } else {
                            At::K(j)
                        }
                    }
                    At::F(..) => return Err(()),
                    At::J(d) => {
                        let n = self.t(I::JNashi(d, 0));
                        self.eda(g, &a)?;
                        let o = self.t(I::Tobu(0));
                        self.koko(vec![n]);
                        let b = self.shiki(b)?;
                        let r = self.eda(g, &b)?;
                        self.koko(vec![o]);
                        r
                    }
                }
            }
            K::Niko(k, a, b) => {
                let a = self.hidari(a, b, matches!(*k, "-" | "*" | "/" | "%" | "**"))?;
                let b = self.shiki(b)?;
                self.niko(k, a, b)?
            }
            K::Sanko(c, a, b) => {
                if let At::K(j) = &{ if let K::Na(_) = c.k { self.shiki(c)? } else { At::F(0, false) } } {
                    return self.shiki(if j.shin() { a } else { b });
                }
                let t = self.tobu(c, false)?;
                let x = self.shiki(a)?;
                self.eda(g, &x)?;
                let o = self.t(I::Tobu(0));
                self.koko(t);
                let y = self.shiki(b)?;
                let r = self.eda(g, &y)?;
                self.koko(vec![o]);
                r
            }
            K::Jun(a, b) => {
                self.shiki(a)?;
                self.shiki(b)?
            }
            K::Kaku(k, a, b) => self.kaku(k, a, |z| z.shiki(b), kaeru(b))?.1,
            K::Zou(d, mae, a) => {
                let r = self.kaku("+", a, |_| Ok(At::K(J::Num(*d))), !*mae)?;
                if *mae { r.1 } else { r.0 }
            }
            _ => return Err(()),
        })
    }
    /// 答えを使わない式
    fn suteru(&mut self, s: &Shiki) -> Q<()> {
        match &s.k {
            K::Zou(d, _, a) => {
                self.kaku("+", a, |_| Ok(At::K(J::Num(*d))), false)?;
            }
            K::Jun(a, b) => {
                self.suteru(a)?;
                self.suteru(b)?
            }
            _ => {
                self.shiki(s)?;
            }
        }
        Ok(())
    }
    /// (前の値, 新しい値)。toru なら前の値を別に取っておく
    fn kaku(&mut self, k: &str, a: &Shiki, b: impl FnOnce(&mut Self) -> Q<At>, toru: bool) -> Q<(At, At)> {
        if matches!(k, "&&" | "||" | "??") {
            return Err(());
        }
        let utsushi = |z: &mut Self, a: At| -> Q<At> {
            Ok(match a {
                At::F(s, h) if toru => {
                    let d = z.saki()?;
                    z.t(I::Utsu(d, s));
                    z.kotei[d as usize] = true;
                    At::F(d, h)
                }
                At::J(s) if toru => {
                    let d = z.jsaki()?;
                    z.t(I::JUtsu(d, s));
                    z.jkotei[d as usize] = true;
                    At::J(d)
                }
                a => a,
            })
        };
        match &a.k {
            K::Na(r) => {
                let c = r.b.get().ok_or(())?;
                if k.is_empty() {
                    let v = b(self)?;
                    let r = self.ireru(c, &v)?;
                    return Ok((At::K(J::Nai), r));
                }
                let m = self.hen(c)?;
                let mae = utsushi(self, m)?;
                let v = b(self)?;
                let n = self.niko(k, mae.clone(), v)?;
                Ok((mae, self.ireru(c, &n)?))
            }
            K::Kagi(x, i, false) => {
                let x = self.shiki(x)?;
                let x = utsushi(self, x)?;
                let i = self.shiki(i)?;
                let i = utsushi(self, i)?;
                if let At::F(d, _) = i {
                    self.kotei[d as usize] = true
                }
                let mae = if k.is_empty() {
                    At::K(J::Nai)
                } else {
                    let m = self.toru(&x, &i)?;
                    utsushi(self, m)?
                };
                let v = b(self)?;
                let n = if k.is_empty() { v } else { self.niko(k, mae.clone(), v)? };
                if let (At::K(J::Ta(t)), Kt::Suu) = (&x, kata(&i)) {
                    let (s, t, i, v) = (t.s, self.tane(t)?, self.f(&i)?, self.f(&n)?);
                    self.t(if s == Shu::F32 { I::Kaku32(t, i, v) } else { I::Kaku(t, i, v) });
                    return Ok((mae, if let At::K(_) = n { n } else { At::F(v, kata(&n) == Kt::Hou) }));
                }
                let j = self.j(&x)?;
                if kata(&i) == Kt::Suu {
                    let i = self.f(&i)?;
                    if let At::F(v, false) = n {
                        self.t(I::JOkuN(j, i, v));
                    } else {
                        let v = self.j(&n)?;
                        self.t(I::JOku(j, i, v));
                    }
                } else {
                    let (i, v) = (self.j(&i)?, self.j(&n)?);
                    self.t(I::JOkuJ(j, i, v));
                }
                Ok((mae, n))
            }
            K::Ten(x, n, false) => {
                let x = self.shiki(x)?;
                let x = utsushi(self, x)?;
                let j = self.j(&x)?;
                let i = self.kj(J::Str(n.clone()))?;
                let mae = if k.is_empty() {
                    At::K(J::Nai)
                } else {
                    let d = self.jsaki()?;
                    self.t(I::JNa(d, j, i));
                    At::J(d)
                };
                let v = b(self)?;
                let n = if k.is_empty() { v } else { self.niko(k, mae.clone(), v)? };
                let v = self.j(&n)?;
                self.t(I::JOkuJ(j, i, v));
                Ok((mae, n))
            }
            _ => Err(()),
        }
    }
    /// 譜面の関数を、呼んだ場所に中身ごと書きこむ
    fn kansuu(&mut self, f: &Rc<Fun>, a: Vec<At>) -> Q<At> {
        if self.kan.len() > 8 {
            return Err(());
        }
        self.id += 1;
        let id = self.id;
        let kagi = Kagi::Shiki(Rc::as_ptr(f) as usize, id);
        self.kan.push(Kansuu { id, f: Some(f.clone()), modoru: Some((kagi, vec![])) });
        let kaeshi = std::mem::take(&mut self.kaeshi);
        for (i, (k, d)) in f.d.hiki.iter().enumerate() {
            if let Kata::Nokori(_) = k {
                return Err(());
            }
            let v = match (a.get(i), d) {
                (None | Some(At::K(J::Nai)), Some(d)) => self.shiki(d)?,
                (Some(At::J(_)), Some(_)) => return Err(()),
                (Some(v), _) => v.clone(),
                _ => At::K(J::Nai),
            };
            self.ukeru(k, v)?
        }
        let r = match &f.d.mi {
            Mi::Shiki(s) => {
                let a = self.shiki(s)?;
                match a {
                    At::F(d, _) => self.kotei[d as usize] = true,
                    At::J(d) => self.jkotei[d as usize] = true,
                    _ => {}
                }
                a
            }
            Mi::Bun(b) => {
                let mut owari = false;
                for x in b {
                    if owari {
                        return Err(());
                    }
                    if let Bun::Return(Some(s)) = x
                        && self.kan.last().unwrap().modoru.as_ref().unwrap().1.is_empty()
                        && !self.hen.contains_key(&kagi)
                    {
                        let a = self.shiki(s)?;
                        match a {
                            At::F(d, _) => self.kotei[d as usize] = true,
                            At::J(d) => self.jkotei[d as usize] = true,
                            _ => {}
                        }
                        self.kan.pop();
                        self.kaeshi = kaeshi;
                        return Ok(a);
                    }
                    self.bun(x)?;
                    if let Bun::Return(_) = x {
                        owari = true
                    }
                }
                if !owari {
                    self.eda(kagi, &At::K(J::Nai))?;
                }
                let v = std::mem::take(&mut self.kan.last_mut().unwrap().modoru.as_mut().unwrap().1);
                self.koko(v);
                self.hen[&kagi].clone()
            }
        };
        self.kan.pop();
        self.kaeshi = kaeshi;
        Ok(r)
    }
    // ----- 文 -----
    fn bun(&mut self, b: &Bun) -> Q<()> {
        match b {
            Bun::Nashi => {}
            Bun::Shiki(s) => self.suteru(s)?,
            Bun::Sengen(v) => {
                for (k, s) in v {
                    let a = match s {
                        Some(s) => self.shiki(s)?,
                        None => {
                            let Kata::Na(b) = k else { return Err(()) };
                            let g = self.kagi(b)?.0;
                            match self.m.kata.get(&g) {
                                Some(Kt::Suu) => At::K(J::Num(f64::NAN)),
                                Some(Kt::Hou) => At::K(J::Bool(false)),
                                Some(Kt::J) => At::K(J::Nai),
                                None => {
                                    self.hen.insert(g, At::K(J::Nai));
                                    continue;
                                }
                            }
                        }
                    };
                    self.ukeru(k, a)?
                }
            }
            Bun::Hako(v, _) => {
                for x in v {
                    self.bun(x)?
                }
            }
            Bun::Moshi(c, a, b) => {
                let t = self.tobu(c, false)?;
                self.bun(a)?;
                if let Bun::Nashi = **b {
                    self.koko(t)
                } else {
                    let o = self.t(I::Tobu(0));
                    self.koko(t);
                    self.bun(b)?;
                    self.koko(vec![o])
                }
            }
            Bun::For(f) => {
                if let Some(h) = &f.hajime {
                    self.bun(h)?
                }
                self.kurikaesu(f)?
            }
            Bun::Do(b, c) => {
                let t = self.c.len();
                self.shirushi = t;
                self.kaeshi.push((vec![], vec![]));
                self.bun(b)?;
                let (y, n) = self.kaeshi.pop().unwrap();
                self.koko(n);
                let v = self.tobu(c, true)?;
                self.koko_ni(v, t);
                self.koko(y)
            }
            Bun::Of(f, false) => {
                let (k, s, b, _) = &**f;
                let v = self.shiki(s)?;
                let j = self.j(&v)?;
                let l = self.jsaki()?;
                self.t(I::JNarabe(l, j));
                self.jkotei[l as usize] = true;
                let (i, n, ichi) = (self.saki()?, self.saki()?, self.kf(1.0)?);
                self.kotei[i as usize] = true;
                self.kotei[n as usize] = true;
                let z = self.kf(0.0)?;
                self.t(I::Utsu(i, z));
                let na = self.kj(J::str("length"))?;
                let q = self.jsaki()?;
                self.t(I::JNa(q, l, na));
                self.t(I::JSuu(n, q));
                let t = self.c.len();
                self.shirushi = t;
                let o = self.t(I::TobuNChii(i, n, 0));
                let d = self.jsaki()?;
                self.t(I::JToru(d, l, i));
                self.jkotei[d as usize] = true;
                self.ukeru(k, At::J(d))?;
                self.kaeshi.push((vec![o], vec![]));
                self.bun(b)?;
                let (y, c) = self.kaeshi.pop().unwrap();
                self.koko(c);
                self.t(I::Tasu(i, i, ichi));
                self.t(I::Tobu(t as u32));
                self.koko(y)
            }
            Bun::Yameru => {
                let t = self.t(I::Tobu(0));
                self.kaeshi.last_mut().ok_or(())?.0.push(t)
            }
            Bun::Tsugi => {
                let t = self.t(I::Tobu(0));
                self.kaeshi.last_mut().ok_or(())?.1.push(t)
            }
            Bun::Return(s) => {
                let a = match s {
                    Some(s) => self.shiki(s)?,
                    None => At::K(J::Nai),
                };
                let g = self.kan.last().unwrap().modoru.as_ref().ok_or(())?.0;
                self.eda(g, &a)?;
                let t = self.t(I::Tobu(0));
                self.kan.last_mut().unwrap().modoru.as_mut().unwrap().1.push(t)
            }
            _ => return Err(()),
        }
        Ok(())
    }
    fn kurikaesu(&mut self, f: &Kurikaeshi) -> Q<()> {
        let mut o = match &f.jouken {
            Some(c) => self.tobu(c, false)?,
            None => vec![],
        };
        let t = self.c.len();
        self.shirushi = t;
        self.kaeshi.push((vec![], vec![]));
        self.bun(&f.mi)?;
        let (y, n) = self.kaeshi.pop().unwrap();
        self.koko(n);
        if let Some(s) = &f.tsugi {
            self.suteru(s)?
        }
        match &f.jouken {
            Some(c) => {
                let v = self.tobu(c, true)?;
                self.koko_ni(v, t)
            }
            None => {
                self.t(I::Tobu(t as u32));
            }
        }
        o.extend(y);
        self.koko(o);
        Ok(())
    }
}
// ---------- 動かす ----------
/// 直しおわった命令の列。soto = 外の変数との行き来
struct Dekita {
    c: Vec<I>,
    f: Vec<f64>,
    j: Vec<J>,
    ta: Vec<(Shu, *mut u8, usize, Rc<Ta>)>,
    h1: Vec<fn(f64) -> f64>,
    h2: Vec<fn(f64, f64) -> f64>,
    soto: Vec<(Kagi, At)>,
    hiki: Vec<At>,
    kotae: Option<At>,
}
fn naosu(e: &[J], f: impl Fn(&mut Kumi) -> Q<(Vec<At>, Option<At>)>) -> Option<Dekita> {
    let mut m = Kioku::default();
    for _ in 0..60 {
        m.naoshi = false;
        let mut k = Kumi {
            e,
            m: &mut m,
            hen: HashMap::new(),
            soto: vec![],
            c: vec![],
            f0: vec![],
            j0: vec![],
            kotei: vec![],
            jkotei: vec![],
            kf: HashMap::new(),
            ta: vec![],
            h1: vec![],
            h2: vec![],
            kan: vec![Kansuu { id: 0, f: None, modoru: None }],
            id: 0,
            kaeshi: vec![],
            shirushi: 0,
        };
        let r = f(&mut k);
        let Kumi { soto, c, mut f0, mut j0, ta, h1, h2, .. } = k;
        if m.naoshi {
            continue;
        }
        let (hiki, kotae) = r.ok()?;
        let mut s = vec![];
        for (g, a, v) in soto {
            match &a {
                At::F(d, _) => f0[*d as usize] = v.suu().ok()?,
                At::J(d) => j0[*d as usize] = v,
                _ => {}
            }
            s.push((g, a))
        }
        return Some(Dekita { c, f: f0, j: j0, ta: ta.into_iter().map(|t| (t.s, t.p(), t.n, t)).collect(), h1, h2, soto: s, hiki, kotae });
    }
    None
}
impl Dekita {
    fn atai(&self, a: &At) -> J {
        match a {
            At::K(j) => j.clone(),
            At::F(d, false) => J::Num(self.f[*d as usize]),
            At::F(d, _) => J::Bool(self.f[*d as usize] != 0.0),
            At::J(d) => self.j[*d as usize].clone(),
        }
    }
    /// 書きかえた変数を元の場所に戻す
    fn modosu(&self, e: &mut [J]) {
        for (k, a) in &self.soto {
            let v = self.atai(a);
            match k {
                Kagi::Oku(0, i) => e[*i] = v,
                Kagi::Hako(p) => unsafe {
                    (*(*p as *const std::cell::RefCell<J>)).replace(v);
                },
                _ => {}
            }
        }
    }
    fn ugoku(&mut self) -> R<()> {
        use I::*;
        let n = self.c.len();
        let c = self.c.as_ptr();
        let f = self.f.as_mut_ptr();
        let mut p = 0usize;
        let shin = |x: f64| x != 0.0 && !x.is_nan();
        // 置き場所の番号は全部 Kumi が作ったものなので、外に出ることはない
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
                Utsu(d, a) => s!(d, f!(a)),
                Tasu(d, a, b) => s!(d, f!(a) + f!(b)),
                Hiku(d, a, b) => s!(d, f!(a) - f!(b)),
                Kake(d, a, b) => s!(d, f!(a) * f!(b)),
                Waru(d, a, b) => s!(d, f!(a) / f!(b)),
                Amari(d, a, b) => s!(d, amari(f!(a), f!(b))),
                Beki(d, a, b) => s!(d, beki(f!(a), f!(b))),
                KakeTasu(d, a, b, c) => s!(d, f!(a) * f!(b) + f!(c)),
                Fu(d, a) => s!(d, -f!(a)),
                Futa(d, a, b, k) => s!(d, self.h2[k as usize](f!(a), f!(b))),
                Hito(d, a, k) => s!(d, self.h1[k as usize](f!(a))),
                Zettai(d, a) => s!(d, f!(a).abs()),
                Yuka(d, a) => s!(d, f!(a).floor()),
                Ne(d, a) => s!(d, f!(a).sqrt()),
                Max(d, a, b) => {
                    let (a, b) = (f!(a), f!(b));
                    s!(d, if a > b || a.is_nan() { a } else { b })
                }
                Min(d, a, b) => {
                    let (a, b) = (f!(a), f!(b));
                    s!(d, if a < b || a.is_nan() { a } else { b })
                }
                Ran(d) => s!(d, ran()),
                Uragaeshi(d, a) => s!(d, !i32w(f!(a)) as f64),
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
                Chii(d, a, b) => s!(d, (f!(a) < f!(b)) as u8 as f64),
                Ika(d, a, b) => s!(d, (f!(a) <= f!(b)) as u8 as f64),
                Onaji(d, a, b) => s!(d, (f!(a) == f!(b)) as u8 as f64),
                Chigau(d, a, b) => s!(d, (f!(a) != f!(b)) as u8 as f64),
                Tobu(t) => p = t as usize,
                TobuShin(a, t) => t!(shin(f!(a)), t),
                TobuUso(a, t) => t!(!shin(f!(a)), t),
                TobuChii(a, b, t) => t!(f!(a) < f!(b), t),
                TobuNChii(a, b, t) => t!(!(f!(a) < f!(b)), t),
                TobuIka(a, b, t) => t!(f!(a) <= f!(b), t),
                TobuNIka(a, b, t) => t!(!(f!(a) <= f!(b)), t),
                TobuOnaji(a, b, t) => t!(f!(a) == f!(b), t),
                TobuChigau(a, b, t) => t!(f!(a) != f!(b), t),
                TobuNaka(a, k, t) => {
                    let x = f!(k);
                    t!(x >= 0.0 && x < self.ta[a as usize].2 as f64 && x.fract() == 0.0, t)
                }
                Yomu32(d, a, k) => {
                    let (_, q, n, _) = &self.ta[a as usize];
                    let x = f!(k);
                    let i = x as usize;
                    s!(d, if i < *n && i as f64 == x { unsafe { *(*q as *const f32).add(i) as f64 } } else { f64::NAN })
                }
                Kaku32(a, k, v) => {
                    let (_, q, n, _) = &self.ta[a as usize];
                    let (x, v) = (f!(k), f!(v));
                    let i = x as usize;
                    if i < *n && i as f64 == x {
                        unsafe { *(*q as *mut f32).add(i) = v as f32 }
                    }
                }
                Yomu(d, a, k) => {
                    let (s, q, n, _) = &self.ta[a as usize];
                    let x = f!(k);
                    let i = x as usize;
                    s!(d, if i < *n && i as f64 == x { unsafe { yomu_ta(*s, *q, i) } } else { f64::NAN })
                }
                Kaku(a, k, v) => {
                    let (s, q, n, _) = &self.ta[a as usize];
                    let (x, v) = (f!(k), f!(v));
                    let i = x as usize;
                    if i < *n && i as f64 == x {
                        unsafe { kaku_ta(*s, *q, i, v) }
                    }
                }
                KakuB(a, k, v, s) => {
                    let (_, q, n, _) = &self.ta[a as usize];
                    let (x, v) = (f!(k), f!(v));
                    let (_, _, w) = MIRU[s as usize];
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
                JUtsu(d, a) => j!(d) = j!(a).clone(),
                JToru(d, x, k) => {
                    let v = toru_kagi(&j!(x), &J::Num(f!(k)))?;
                    j!(d) = v
                }
                JToruN(d, x, k) => {
                    let k = f!(k);
                    let i = k as usize;
                    let v = match &j!(x) {
                        J::Arr(a) if i as f64 == k => match a.borrow().get(i) {
                            Some(J::Num(x)) => *x,
                            Some(v) => v.suu()?,
                            None => f64::NAN,
                        },
                        J::Ta(t) if i as f64 == k && i < t.n => t.get(i),
                        x => toru_kagi(x, &J::Num(k))?.suu()?,
                    };
                    s!(d, v)
                }
                JToruJ(d, x, k) => {
                    let v = toru_kagi(&j!(x), &j!(k))?;
                    j!(d) = v
                }
                JNa(d, x, k) => {
                    let J::Str(k) = &j!(k) else { unreachable!() };
                    let v = toru(&j!(x), k)?;
                    j!(d) = v
                }
                JSuu(d, a) => s!(d, j!(a).suu()?),
                JHako(d, a) => j!(d) = J::Num(f!(a)),
                JHakoB(d, a) => j!(d) = J::Bool(f!(a) != 0.0),
                JOku(x, k, v) => ireru(&j!(x), &J::Num(f!(k)), j!(v).clone())?,
                JOkuN(x, k, v) => ireru(&j!(x), &J::Num(f!(k)), J::Num(f!(v)))?,
                JOkuJ(x, k, v) => ireru(&j!(x), &j!(k), j!(v).clone())?,
                JShin(a, t) => t!(j!(a).shin(), t),
                JUso(a, t) => t!(!j!(a).shin(), t),
                JNashi(a, t) => t!(j!(a).nashi(), t),
                JNai(a, t) => t!(matches!(j!(a), J::Nai), t),
                JKeisan(d, a, b, k) => {
                    let v = keisan(EN[k as usize], &j!(a), &j!(b))?;
                    j!(d) = v
                }
                JKurabe(d, a, b, k) => s!(d, keisan(EN[k as usize], &j!(a), &j!(b))?.shin() as u8 as f64),
                JList(d, h, n) => {
                    let v = self.j[h as usize..(h + n) as usize].to_vec();
                    j!(d) = arr(v)
                }
                JMethod(d, x, k, h, n) => {
                    let J::Str(k) = &j!(k) else { unreachable!() };
                    let v = method(&j!(x), k, &self.j[h as usize..(h + n) as usize])?;
                    j!(d) = v
                }
                JYobu(d, g, h, n) => {
                    let v = yobu(&j!(g), &self.j[h as usize..(h + n) as usize])?;
                    j!(d) = v
                }
                JTsukuru(d, k, h, n) => {
                    let J::Str(k) = &j!(k) else { unreachable!() };
                    let v = tsukuru(k, &self.j[h as usize..(h + n) as usize])?;
                    j!(d) = v
                }
                JNarabe(d, a) => {
                    let v = arr(narabe(&j!(a))?);
                    j!(d) = v
                }
            }
        }
        Ok(())
    }
}
const MANE: usize = 12; // 短い くり返し は直すほうが遅いので、何回か回ってから直す
/// for を動かす。全部すませたら true。途中まで(ふつうの動かし方で)進んでいてもいい
pub fn kurikaesu(f: &Kurikaeshi, e: &mut [J], kai: usize) -> R<bool> {
    if kai != MANE || f.dame.get() >= 2 || yukkuri() {
        return Ok(false);
    }
    match naosu(e, |k| {
        k.kurikaesu(f)?;
        Ok((vec![], None))
    }) {
        Some(mut d) => {
            let r = d.ugoku();
            d.modosu(e);
            r.map_err(|x| if x.starts_with("line ") { x } else { format!("line {}: in this loop: {x}", f.ln) })?;
            Ok(true)
        }
        None => {
            f.dame.set(f.dame.get() + 1);
            Ok(false)
        }
    }
}
/// 配列の map や reduce に渡した関数を、何回も続けて呼ぶ
pub struct Yobi {
    f: J,
    n: usize,
    kai: usize,
    d: Option<(Dekita, Vec<Kt>)>,
}
impl Yobi {
    pub fn new(f: &J, n: usize) -> Yobi {
        Yobi { f: f.clone(), n, kai: 0, d: None }
    }
    fn owari(&mut self) {
        if let Some((d, _)) = self.d.take() {
            d.modosu(&mut [])
        }
    }
    fn junbi(&mut self, a: &[J]) -> bool {
        let k = |x: &J| kata(&At::K(x.clone()));
        if let Some((_, t)) = &self.d {
            if t.iter().zip(a).all(|(t, x)| *t == k(x)) {
                return true;
            }
            self.owari();
            self.kai = MANE + 1;
            return false;
        }
        self.kai += 1;
        if self.kai != MANE || yukkuri() {
            return false;
        }
        let J::Fun(f) = &self.f else { return false };
        let n = self.n.min(a.len()).min(f.d.hiki.len());
        let t: Vec<Kt> = a[..n].iter().map(k).collect();
        let ff = f.clone();
        let tt = t.clone();
        self.d = naosu(&[], |k| {
            let mut h = vec![];
            for t in &tt {
                let o = k.okiba(*t)?;
                h.push(o)
            }
            let r = k.kansuu(&ff, h.clone())?;
            Ok((h, Some(r)))
        })
        .map(|d| (d, t));
        self.d.is_some()
    }
    fn kotae<X>(&mut self, a: &[J], g: impl Fn(&Dekita, &At) -> R<X>) -> R<X> {
        let (d, _) = self.d.as_mut().unwrap();
        for (h, x) in d.hiki.iter().zip(a) {
            match h {
                At::F(i, _) => {
                    d.f[*i as usize] = match x {
                        J::Num(x) => *x,
                        x => x.suu()?,
                    }
                }
                At::J(i) => d.j[*i as usize] = x.clone(),
                _ => {}
            }
        }
        if let Err(e) = d.ugoku() {
            self.owari();
            self.kai = MANE + 1;
            return Err(e);
        }
        g(d, d.kotae.as_ref().unwrap())
    }
    pub fn yobu(&mut self, a: &[J]) -> R<J> {
        if !self.junbi(a) {
            return yobu(&self.f, a);
        }
        self.kotae(a, |d, k| Ok(d.atai(k)))
    }
    pub fn suu(&mut self, a: &[J]) -> R<f64> {
        if !self.junbi(a) {
            return yobu(&self.f, a)?.suu();
        }
        self.kotae(a, |d, k| match k {
            At::F(i, _) => Ok(d.f[*i as usize]),
            k => d.atai(k).suu(),
        })
    }
}
impl Drop for Yobi {
    fn drop(&mut self) {
        self.owari()
    }
}
