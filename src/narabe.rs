// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdough.mjs>
// Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdoughoutput.mjs>
//! 音の一覧(1行1音)をそのまま鳴らす。Strudelの答えと比べる用
use crate::{
    atai::{Atai, Ne, gyou as kagi, n, s, yomu},
    koe::*,
    minna,
    oto::*,
    ugoki::{JIKOKU, KUGIRI, tayori, tayori_hajime},
};
use std::io::{Read, Write};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};
/// 頭の小節, 長さ, つまみ
pub type Hitotsu = (f64, f64, Atai);
fn deguchi(v: &Atai) -> String {
    s(v, "orbit").unwrap_or("1".into())
}
fn aru(v: &Atai, k: &str) -> bool {
    n(v, k).is_some_and(|x| x > 0.0)
}
fn koda_aru(v: &Atai) -> bool {
    aru(v, "delay") && n(v, "delaytime").is_none_or(|x| x > 0.0) && n(v, "delayfeedback").is_none_or(|x| x > 0.0)
}
/// その音が中身を使う bus の番号 (s("bus:n") と bmod)
fn bus_ka(v: &Atai) -> Vec<String> {
    let mut o = vec![];
    if s(v, "s").is_some_and(|s| s == "bus") {
        o.push(s(v, "n").unwrap_or("0".into()))
    }
    let mut miru = |x: Option<&Ne>| {
        if let Some(Ne::Obj(l)) = x {
            for (_, x) in l {
                o.push(x.get("bus").map_or("0".into(), |b| b.str()))
            }
        }
    };
    miru(v.get("bmod"));
    if let Some(Ne::List(f)) = v.get("FX") {
        for f in f {
            miru(f.get("bmod"))
        }
    }
    o
}
const HIBIKI: [(&str, f64); 6] =
    [("roomsize", 2.0), ("roomfade", 0.1), ("roomlp", 15000.0), ("roomdim", 1000.0), ("irspeed", 1.0), ("irbegin", 0.0)];
/// 出口(orbit)ひとつの、こだま・響き・djf・duck の移り変わり。時刻は秒
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Nagare {
    koda: Vec<(f64, f64, f64)>,
    hibi: Vec<(f64, Atai)>,
    djf: Vec<(f64, f64)>,
    duck: Hikkomi,
    ch: Option<Vec<i64>>,
}
impl Nagare {
    /// 曲ぜんぶの音を頭から見て、出口ごとに決める。設定は、次に変える音が来るまで続く
    fn miru(h: &[Hitotsu], cps: f64) -> BTreeMap<String, Nagare> {
        let mut o: BTreeMap<String, Nagare> = BTreeMap::new();
        for (t, _, v) in h {
            let t = t / cps;
            let q = o.entry(deguchi(v)).or_insert_with(|| Nagare {
                ch: v.get("channels").map(|x| {
                    if let Ne::List(l) = x {
                        l.iter().map(|x| x.num().unwrap_or(1.0) as i64 - 1).collect()
                    } else {
                        vec![x.num().unwrap_or(1.0) as i64 - 1]
                    }
                }),
                ..Default::default()
            });
            if koda_aru(v) {
                let (d, f) = (
                    n(v, "delaytime").unwrap_or(n(v, "delaysync").unwrap_or(0.1875) / cps).min(1.0),
                    n(v, "delayfeedback").unwrap_or(0.5).clamp(0.0, 0.98),
                );
                if q.koda.last().is_none_or(|x| (x.1, x.2) != (d, f)) {
                    q.koda.push((t, d, f))
                }
            }
            if aru(v, "room") {
                let ima = q.hibi.last().map(|x| &x.1);
                if ima.is_none_or(|m| HIBIKI.iter().any(|(k, _)| n(v, k).is_some_and(|x| n(m, k) != Some(x))) || v.get("ir") != m.get("ir"))
                {
                    let mut m = Atai::new();
                    for (k, d) in HIBIKI {
                        m.insert(k.into(), Ne::Num(n(v, k).unwrap_or(d)));
                    }
                    if let Some(x) = v.get("ir") {
                        m.insert("ir".into(), x.clone());
                    }
                    q.hibi.push((t, m))
                }
            }
            if let Some(d) = n(v, "djf")
                && q.djf.last().is_none_or(|x| x.1 != d)
            {
                q.djf.push((t, d))
            }
        }
        for (k, e) in hikkomi(h, cps) {
            if let Some(q) = o.get_mut(&k) {
                q.duck = e
            }
        }
        o
    }
    /// 途中で変わらないなら、設定を音に書きこめばほかの出口といっしょに差分がとれる
    fn matomaru(&self) -> bool {
        self.koda.len() < 2 && self.hibi.len() < 2 && self.djf.is_empty() && self.duck.is_empty() && self.ch.is_none()
    }
    /// 出口の最後: djf, duck, 行き先
    fn shiage(&self, q: &mut Naga) {
        if !self.djf.is_empty() {
            for c in [&mut q.l, &mut q.r] {
                let (mut a, mut b, mut j) = (0f64, 0f64, 0);
                for k in (0..c.len()).step_by(128) {
                    while j + 1 < self.djf.len() && self.djf[j + 1].0 * SR as f64 <= k as f64 {
                        j += 1
                    }
                    let v = self.djf[j].1.clamp(0.0, 1.0);
                    let (hi, w) = if v > 0.51 {
                        (true, (v - 0.5) * 2.0)
                    } else if v < 0.49 {
                        (false, v * 2.0)
                    } else {
                        continue;
                    };
                    let f = (2.0 * ((w * 11.0).powi(4).clamp(0.0, SR as f64 / 2.0 - 1.0) * std::f64::consts::PI / SR as f64).sin())
                        .clamp(0.0, 1.14);
                    let g = 1.0 - 0.5f64.powf(1.8) * f;
                    let e = (k + 128).min(c.len());
                    for x in &mut c[k..e] {
                        let y = *x as f64;
                        a = g * a - f * b + f * y;
                        b = g * b + f * a;
                        *x = if hi { y - b } else { b } as f32
                    }
                }
            }
        }
        if !self.duck.is_empty() {
            let g = kubomi(&self.duck, q.l.len());
            for c in [&mut q.l, &mut q.r] {
                for (a, g) in c.iter_mut().zip(&g) {
                    *a *= g
                }
            }
        }
        if let Some(ch) = &self.ch {
            let mut o = Naga::new(q.l.len());
            for (i, c) in ch.iter().enumerate() {
                let moto = if i % 2 == 0 { &q.l } else { &q.r };
                let saki = if c.rem_euclid(2) == 0 { &mut o.l } else { &mut o.r };
                for (a, b) in saki.iter_mut().zip(moto) {
                    *a += b
                }
            }
            *q = o
        }
    }
}
type Oto = Arc<(Naga, [Option<Vec<f32>>; 2])>;
type Basho = (i64, usize, usize); // 頭のずれ、区切りの何番目か、区切りで動く部品が始まる所
/// 長さとつまみが同じ音は、1回だけ作って使い回す。時刻そのものに頼る音だけは、毎回作る
struct Onaji(HashMap<String, Nakama>);
#[derive(Default)]
struct Nakama {
    nokori: AtomicUsize,
    tayori: OnceLock<u8>,
    oto: Mutex<HashMap<Basho, Arc<OnceLock<Option<Oto>>>>>,
}
impl Onaji {
    fn kagi(d: f64, v: &Atai) -> String {
        kagi(&(0.0, d, v.clone()))
    }
    fn new(h: &[Hitotsu]) -> Self {
        let mut o = HashMap::<String, Nakama>::new();
        for (_, d, v) in h {
            *o.entry(Self::kagi(*d, v)).or_default().nokori.get_mut() += 1
        }
        o.retain(|_, x| *x.nokori.get_mut() > 1);
        Onaji(o)
    }
    fn narasu(&self, sz: &Sozai, b: f64, d: f64, v: &Atai, cps: f64) -> Option<(usize, Oto)> {
        let i0 = atama(v, b / cps);
        let tsukuru = || {
            tayori_hajime();
            narasu(sz, v, b / cps, d / cps, b, cps).map(|(_, x, oku)| Arc::new((x, oku)))
        };
        let Some(q) = self.0.get(&Self::kagi(d, v)) else { return tsukuru().map(|x| (i0, x)) };
        let mut saisho = None;
        let tayori = *q.tayori.get_or_init(|| {
            saisho = Some(tsukuru());
            tayori()
        });
        let o = if tayori & JIKOKU != 0 {
            saisho.unwrap_or_else(tsukuru)
        } else {
            let (sub, naka, hajime) = basho(v, b / cps);
            let k = if tayori & KUGIRI != 0 { (sub, naka, hajime) } else { (sub, 0, 0) };
            let x = q.oto.lock().unwrap().entry(k).or_default().clone();
            x.get_or_init(|| saisho.unwrap_or_else(tsukuru)).clone()
        };
        if q.nokori.fetch_sub(1, Relaxed) == 1 {
            q.oto.lock().unwrap().clear()
        }
        o.map(|x| (i0, x))
    }
}
pub fn narasu_zenbu(sz: &Sozai, h: &[Hitotsu], cps: f64, moto: usize, m: usize, nagare: Option<&Nagare>) -> Naga {
    let kagi = |v: &Atai| {
        let mut k = deguchi(v);
        if nagare.is_none() {
            if koda_aru(v) {
                k += &format!("|{:?} {:?}", n(v, "delaytime"), n(v, "delayfeedback"))
            }
            if aru(v, "room") {
                k += &format!("|{:?} {:?}", HIBIKI.map(|x| n(v, x.0)), s(v, "ir"))
            }
        }
        k
    };
    let mut ob: BTreeMap<String, BTreeMap<i64, Vec<&Hitotsu>>> = BTreeMap::new();
    for x in h {
        ob.entry(kagi(&x.2)).or_default().entry(x.0.floor() as i64).or_default().push(x)
    }
    let shi: Vec<(usize, i64, &Vec<&Hitotsu>)> =
        ob.values().enumerate().flat_map(|(i, b)| b.iter().map(move |(k, v)| (i, *k, v))).collect();
    let nashi = Mutex::new(BTreeMap::<String, usize>::new());
    let ks: Vec<(&String, &Atai)> = ob
        .iter()
        .map(|(k, b)| {
            (k, b.values().flatten().map(|x| &x.2).find(|v| aru(v, "room") || koda_aru(v)).unwrap_or(&b.values().next().unwrap()[0].2))
        })
        .collect();
    // 響きの設定と雑音の種が同じ出口は、まぜてから1回だけ響かせる (たたみ込みは足し算と順番を入れかえられる)
    let mut heya: BTreeMap<String, (Vec<(f64, Atai)>, u32, Mutex<Naga>)> = BTreeMap::new();
    let doko: Vec<String> = ks
        .iter()
        .map(|(k, v)| {
            let dg = k.split('|').next().unwrap();
            let tane = 7 + dg.len() as u32 * 131 + dg.as_bytes().first().copied().unwrap_or(49) as u32;
            let e: Vec<(f64, Atai)> = match nagare {
                Some(q) => q.hibi.clone(),
                None => vec![(
                    0.0,
                    v.iter().filter(|x| x.0 == "ir" || HIBIKI.iter().any(|h| h.0 == x.0)).map(|(k, v)| (k.clone(), v.clone())).collect(),
                )],
            };
            let na = format!("{tane} {e:?}");
            heya.entry(na.clone()).or_insert((e, tane, Mutex::new(Naga::new(0))));
            na
        })
        .collect();
    // 足すだけのものは、出口ごとに持たず1本にまとめる (曲の長さぶんの波は大きい)
    let soto = Mutex::new(Naga::new(0));
    let koda: Vec<Mutex<Naga>> = ks.iter().map(|_| Mutex::new(Naga::new(0))).collect();
    let tasu = |o: &mut Naga, a: usize, x: &Naga, k: f32| {
        let l = x.l.len().min(m.saturating_sub(a));
        if o.l.len() < a + l {
            o.l.resize(a + l, 0.0);
            o.r.resize(a + l, 0.0)
        }
        for i in 0..l {
            o.l[a + i] += x.l[i] * k;
            o.r[a + i] += x.r[i] * k
        }
    };
    let onaji = Onaji::new(h);
    let hitotsu = |bar: &i64, xs: &[&Hitotsu]| {
        let az = (((*bar as f64 / cps - 0.06) * SR as f64).max(0.0) as usize).max(moto);
        let mut o = [0; 3].map(Naga::new);
        for (b, d, v) in xs.iter() {
            let Some((i0, oto)) = onaji.narasu(sz, *b, *d, v, cps) else {
                *nashi.lock().unwrap().entry(s(v, "s").unwrap_or_default()).or_default() += 1;
                continue;
            };
            let (x, oku) = &*oto;
            if i0 < az {
                continue;
            }
            let a = i0 - az;
            if a + az - moto >= m {
                continue;
            }
            let dry = n(v, "dry").unwrap_or(1.0) as f32;
            if dry != 0.0 {
                tasu(&mut o[0], a, x, dry)
            }
            for (j, (k, aru, y)) in [("delay", koda_aru(v), &oku[0]), ("room", aru(v, "room"), &oku[1])].into_iter().enumerate() {
                if !aru {
                    continue;
                }
                let w = n(v, k).unwrap() as f32;
                if let Some(y) = y {
                    let mut x = Naga { l: x.l.clone(), r: x.r.clone() };
                    for c in [&mut x.l, &mut x.r] {
                        for (x, y) in c.iter_mut().zip(y) {
                            *x *= w + y
                        }
                    }
                    tasu(&mut o[j + 1], a, &x, 1.0)
                } else {
                    tasu(&mut o[j + 1], a, x, w)
                }
            }
        }
        (az - moto, o)
    };
    minna(&shi, |_, (oi, bar, xs)| {
        let (a, o) = hitotsu(bar, xs);
        for (g, o) in [&soto, &koda[*oi], &heya[&doko[*oi]].2].into_iter().zip(&o) {
            if !o.l.is_empty() {
                let mut g = g.lock().unwrap();
                if g.l.capacity() == 0 {
                    // 少しずつ伸ばすと、伸ばすたびに倍の場所がいる。使う長さは分かっているので、先に取る
                    g.l.reserve_exact(m);
                    g.r.reserve_exact(m)
                }
                tasu(&mut g, a, o, 1.0)
            }
        }
    });
    let hajime = moto as f64 / SR as f64;
    // 設定が変わらない区間ごとに
    let heya: Vec<(Vec<(f64, Atai)>, u32, Naga)> =
        heya.into_values().map(|(e, t, g)| (e, t, g.into_inner().unwrap())).filter(|x| !x.2.l.is_empty()).collect();
    let koda: Vec<Naga> = koda.into_iter().map(|g| g.into_inner().unwrap()).collect();
    let mut shi: Vec<(&Naga, usize, usize, usize, &Atai, u32)> = vec![];
    for (e, tane, g) in &heya {
        for (j, (t, v)) in e.iter().enumerate() {
            let a = if j == 0 { 0 } else { ((t - hajime).max(0.0) * SR as f64) as usize };
            let b = e.get(j + 1).map_or(m, |x| ((x.0 - hajime).max(0.0) * SR as f64) as usize).min(m);
            if a < b {
                shi.extend([0, 1].map(|c| (g, c, a, b, v, *tane)))
            }
        }
    }
    let irs = Mutex::new(HashMap::<String, Arc<OnceLock<[Vec<f32>; 2]>>>::new());
    // できた端から外へ足す。ためておくと、そのぶん場所がいる
    let tasu_soto = |c: usize, a: usize, y: &[f32]| {
        let mut o = soto.lock().unwrap();
        let o = if c == 0 { &mut o.l } else { &mut o.r };
        if o.len() < m {
            o.resize(m, 0.0)
        }
        for (x, y) in o[a..].iter_mut().zip(y) {
            *x += y
        }
    };
    minna(&shi, |_, (g, c, a, b, v, tane)| {
        let x = if *c == 0 { &g.l } else { &g.r };
        let x = &x[(*a).min(x.len())..(*b).min(x.len())];
        if x.iter().all(|x| *x == 0.0) {
            return;
        }
        let ir = irs.lock().unwrap().entry(format!("{v:?}{tane}")).or_default().clone();
        let ir = &ir.get_or_init(|| hibiki_ir(sz, v, *tane))[*c];
        let mut o = zero((x.len() + ir.len()).min(b - a));
        hibikasu(x, ir, &mut o);
        tasu_soto(*c, *a, &o)
    });
    drop(shi);
    drop(heya);
    let kods: Vec<usize> = (0..ks.len()).filter(|i| !koda[*i].l.is_empty()).collect();
    minna(&kods, |_, i| {
        let (v, g) = (ks[*i].1, &koda[*i]);
        let e: Vec<(f64, f64, f64)> = match nagare {
            Some(q) => q.koda.clone(),
            None => vec![(0.0, n(v, "delaytime").unwrap_or(0.375), n(v, "delayfeedback").unwrap_or(0.5))],
        };
        let bi = e.iter().map(|x| x.1.max(0.003) * (1.0 + 1e-5f64.ln() / x.2.max(1e-3).ln())).fold(0.0, f64::max);
        let l = (g.l.len() + (bi * SR as f64) as usize + SR / 10).min(m);
        for (c, x) in [&g.l, &g.r].into_iter().enumerate() {
            let (mut u, mut o, mut j) = (vec![0f32; l + 1], vec![0f32; l], 0);
            for i in 0..l {
                while j + 1 < e.len() && (e[j + 1].0 - hajime) * SR as f64 <= i as f64 {
                    j += 1
                }
                let p = i as f64 - (e[j].1 * SR as f64).max(128.0);
                if p >= 0.0 {
                    let q = p as usize;
                    let f = (p - q as f64) as f32;
                    o[i] = u[q] + (u[q + 1] - u[q]) * f
                }
                u[i] = x.get(i).unwrap_or(&0.0) + e[j].2 as f32 * o[i]
            }
            tasu_soto(c, 0, &o)
        }
    });
    let mut out = soto.into_inner().unwrap();
    out.l.resize(m, 0.0);
    out.r.resize(m, 0.0);
    let q = nashi.into_inner().unwrap();
    if !q.is_empty() {
        eprintln!("sounds that could not be played: {q:?}")
    }
    out
}
fn iru(d: &[Hitotsu]) -> std::collections::BTreeSet<String> {
    let mut o = std::collections::BTreeSet::new();
    for (_, _, v) in d {
        o.insert(s(v, "oto").or(s(v, "s")).unwrap_or_default());
        o.extend(s(v, "ir"));
        if let Some(Ne::List(f)) = v.get("FX") {
            o.extend(f.iter().filter_map(|f| f.get("ir").map(|x| x.str())))
        }
    }
    o
}
/// 先に作る小節の範囲。いま鳴っている所の少し先を、残りより先に新しくする。曲の終わりをこえたら頭に戻る
#[derive(Clone, Copy)]
pub struct Saki {
    pub atama: f64,
    pub nagasa: f64,
    pub zenbu: f64,
}
/// あと回しにした音の数
pub static NOKORI: AtomicUsize = AtomicUsize::new(0);
/// これより少ない直しなら、分けずに一度に作る
const SUKUNAI: usize = 24;
/// 1音を作る重さの見当。重ねる波の数と、手間のかかる効果の数で決める
fn omosa(d: f64, v: &Atai) -> f64 {
    let kasane = n(v, "unison").unwrap_or(if s(v, "s").as_deref() == Some("supersaw") { 5.0 } else { 1.0 });
    let kouka = ["phaserrate", "stretch", "vowel", "distort", "cutoff", "hcutoff"].iter().filter(|k| v.contains_key(**k)).count();
    let fx = if let Some(Ne::List(f)) = v.get("FX") { f.len() * 2 } else { 0 };
    (d + n(v, "release").unwrap_or(0.0)) * (kasane + (kouka + fx) as f64)
}
/// これより重い楽器は、波形を1本べつに取っておく。直すときに、消える音を作り直して引かなくてすむ
const OMOI: f64 = 300.0;
/// 差分だけ鳴らす。前に作った曲(出口の手前まで)と、そのときの音の一覧を取っておいて、消えた音は引き、増えた音は足す
/// 波形の読み書き。丸ごとの写しを作らず、少しずつ流す
fn nami_yomu(path: &str, m: usize) -> Option<Naga> {
    let mut f = std::fs::File::open(path).ok()?;
    if f.metadata().ok()?.len() != m as u64 * 8 {
        return None;
    }
    let (mut o, mut b) = (Naga::new(m), vec![0u8; 1 << 18]);
    for c in [&mut o.l, &mut o.r] {
        for c in c.chunks_mut(b.len() / 4) {
            let b = &mut b[..c.len() * 4];
            f.read_exact(b).ok()?;
            for (y, x) in c.iter_mut().zip(b.as_chunks::<4>().0) {
                *y = f32::from_le_bytes(*x)
            }
        }
    }
    Some(o)
}
fn nami_kaku(path: &str, o: &Naga) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    // 先に長さを決めておく。書くたびに伸びると、ブラウザの中のファイルは毎回丸ごと写し直しになる
    f.set_len(o.l.len() as u64 * 8)?;
    let mut b = Vec::with_capacity(1 << 18);
    for c in [&o.l, &o.r] {
        for c in c.chunks(1 << 16) {
            b.clear();
            b.extend(c.iter().flat_map(|x| x.to_le_bytes()));
            f.write_all(&b)?
        }
    }
    Ok(())
}
pub fn sabun(sozai: &str, h: &[Hitotsu], cps: f64, byou: f64, dir: &str, nagare: Option<&Nagare>, saki: Option<Saki>) -> (Naga, usize) {
    let m = (byou * SR as f64) as usize;
    std::fs::create_dir_all(dir).unwrap();
    let (fo, fh) = (format!("{dir}/mae.f32"), format!("{dir}/mae.haps"));
    let ato: Vec<String> = h.iter().map(kagi).collect();
    let ban = format!(
        "{:?} {m} {:?} {cps} {:?}",
        std::fs::metadata(format!("{sozai}/index.txt")).and_then(|x| x.modified()).ok(),
        std::env::current_exe().and_then(std::fs::metadata).and_then(|x| x.modified()).ok(),
        nagare.map(|q| (&q.koda, &q.hibi))
    );
    let nobasu = |o: &mut Naga| {
        o.l.resize(m, 0.0);
        o.r.resize(m, 0.0)
    };
    let mae = std::fs::read_to_string(&fh).unwrap_or_default();
    let mut ml = mae.lines();
    let onaji = ml.next() == Some(ban.as_str());
    let mut kazu = BTreeMap::<&str, i32>::new();
    let mut o = Naga::new(0);
    if onaji && let Some(x) = nami_yomu(&fo, m) {
        o = x;
        for l in ml {
            *kazu.entry(l).or_default() -= 1
        }
    }
    let mut mae: Vec<&str> = if kazu.is_empty() { vec![] } else { mae.lines().skip(1).collect() };
    for l in &ato {
        *kazu.entry(l).or_default() += 1
    }
    // 引く音と足す音を合わせて曲ぜんぶより多いなら、前の波形は捨てて、新しい音だけで作り直すほうが早い
    if !mae.is_empty() && kazu.values().filter(|c| **c != 0).count() >= ato.len() {
        mae.clear();
        kazu.clear();
        o = Naga::new(0);
        for l in &ato {
            *kazu.entry(l).or_default() += 1
        }
    }
    // 範囲の外の直しはあと回しにして、前の音のまま残す
    let ooi = kazu.values().filter(|c| **c != 0).count() > SUKUNAI;
    let soto = |l: &str| {
        let t: f64 = l.split('\t').next().and_then(|t| t.parse().ok()).unwrap_or(0.0);
        ooi && saki.is_some_and(|s| (t - s.atama).rem_euclid(s.zenbu) >= s.nagasa)
    };
    let nokori = kazu.iter().filter(|(l, c)| **c != 0 && soto(l)).count();
    NOKORI.fetch_add(nokori, Relaxed);
    let ima: Vec<&str> = if nokori == 0 {
        ato.iter().map(|x| x.as_str()).collect()
    } else {
        mae.into_iter().filter(|l| soto(l)).chain(ato.iter().map(|x| x.as_str()).filter(|l| !soto(l))).collect()
    };
    let mut d = vec![];
    for (l, c) in kazu {
        if c != 0 && !soto(l) {
            let Some(mut x) = yomu(l) else { continue };
            x.2.insert("_bai".into(), Ne::Num(n(&x.2, "_bai").unwrap_or(1.0) * c as f64));
            d.push(x)
        }
    }
    if d.is_empty() {
        nobasu(&mut o);
        return (o, 0);
    }
    d.sort_by(|a, b| a.0.total_cmp(&b.0));
    let sz = Sozai::yomu(sozai, &iru(&d));
    let a = ((d[0].0 / cps - 0.1) * SR as f64).max(0.0) as usize;
    if a >= m {
        nobasu(&mut o);
        return (o, 0);
    }
    let q = narasu_zenbu(&sz, &d, cps, a, m - a, nagare);
    drop(sz);
    for (o, q) in [(&mut o.l, q.l), (&mut o.r, q.r)] {
        if o.is_empty() && a == 0 {
            *o = q
        } else {
            o.resize(m, 0.0);
            for (o, q) in o[a..].iter_mut().zip(&q) {
                *o += q
            }
        }
    }
    nami_kaku(&fo, &o).unwrap();
    std::fs::write(&fh, ban + "\n" + &ima.join("\n") + "\n").unwrap();
    (o, d.len())
}
/// cut / scut: 同じ番号の録音が次に鳴ったら、前の音を止める。止まる時刻(秒)を音に書いておく
fn kiru(h: &mut [Hitotsu], cps: f64) {
    let (mut cut, mut scut) = (BTreeMap::<String, usize>::new(), BTreeMap::<String, (f64, Vec<usize>)>::new());
    for i in 0..h.len() {
        let v = &h[i].2;
        if !(v.contains_key("cut") || v.contains_key("scut"))
            || crate::moto::HAKEI.contains(&s(v, "s").unwrap_or_default().as_str())
            || s(v, "s").is_some_and(|s| s.starts_with("gm_"))
            || v.contains_key("_wt")
            || n(v, "speed") == Some(0.0)
        {
            continue;
        }
        let t0 = h[i].0 / cps;
        let t = t0 + n(v, "nudge").unwrap_or(0.0);
        let mut tomeru = vec![];
        let (c, sc) = (s(v, "cut"), s(v, "scut"));
        if let Some(c) = c {
            tomeru.extend(cut.insert(c, i))
        }
        if let Some(c) = sc {
            let g = scut.entry(c).or_insert((t0, vec![]));
            if g.0 != t0 {
                tomeru.append(&mut g.1);
                g.0 = t0
            }
            g.1.push(i)
        }
        for j in tomeru {
            let k = t - h[j].0 / cps;
            let k = n(&h[j].2, "_kire").map_or(k, |x| x.min(k));
            h[j].2.insert("_kire".into(), Ne::Num(k));
        }
    }
}
/// 曲ぜんぶ。bus(n) に送った音を先にまとめて、s("bus:n") がそれを楽器のように鳴らす。返り値は曲と、作り直した音の数
pub fn kyoku(sozai: &str, h: &[Hitotsu], cps: f64, byou: f64, dir: &str, han: Option<Saki>) -> Result<(Naga, usize), String> {
    let mut h = h.to_vec();
    kiru(&mut h, cps);
    let nagare = Nagare::miru(&h, cps);
    // 行き先ごとに分ける。"" は外、ほかは bus の番号
    let mut saki: BTreeMap<String, Vec<Hitotsu>> = BTreeMap::from([(String::new(), vec![])]);
    for (a, d, v) in &h {
        let mut v = v.clone();
        for k in ["duckorbit", "duckdepth", "duckonset", "duckattack", "djf", "channels", "cut", "scut", "delaysync"] {
            v.remove(k);
        }
        if n(&v, "gain").is_some_and(|g| g.abs() < 1e-4) {
            continue;
        }
        let (bus, bg) = (v.remove("bus"), n(&v, "busgain").unwrap_or(1.0));
        v.remove("busgain");
        let okuri = [koda_aru(&v), aru(&v, "room")];
        let q = &nagare[&deguchi(&v)];
        if !okuri[0] {
            for k in ["delay", "delaytime", "delayfeedback"] {
                v.remove(k);
            }
        }
        if !okuri[1] {
            for k in ["room", "ir"].into_iter().chain(HIBIKI.map(|x| x.0)) {
                v.remove(k);
            }
        }
        if let Some(b) = bus {
            let mut kawa = v.clone();
            for k in ["room", "ir", "delay", "delaytime", "delayfeedback", "orbit", "dry"].into_iter().chain(HIBIKI.map(|x| x.0)) {
                kawa.remove(k);
            }
            kawa.insert("_bai".into(), Ne::Num(bg));
            saki.entry(b.str()).or_default().push((*a, *d, kawa))
        }
        if n(&v, "dry") == Some(0.0) && okuri == [false; 2] {
            continue;
        }
        if okuri[0]
            && let Some(x) = q.koda.first()
        {
            v.insert("delaytime".into(), Ne::Num(x.1));
            v.insert("delayfeedback".into(), Ne::Num(x.2));
        }
        if okuri[1]
            && let Some(x) = q.hibi.first()
        {
            v.remove("ir");
            v.extend(x.1.clone())
        }
        saki.get_mut("").unwrap().push((*a, *d, v))
    }
    let m = (byou * SR as f64) as usize;
    let mut sz = Sozai(Default::default(), Default::default());
    let mut kazu = 0;
    let mut nokori: Vec<String> = saki.keys().rev().cloned().collect();
    loop {
        let Some(i) = nokori
            .iter()
            .position(|k| (!k.is_empty() || nokori.len() == 1) && saki[k].iter().flat_map(|x| bus_ka(&x.2)).all(|b| !nokori.contains(&b)))
        else {
            return Err("a bus feeds back into itself".into());
        };
        let k = nokori.remove(i);
        // 途中で設定が変わる出口と、djf や duck がかかる出口は、べつに取っておいて最後の仕上げを毎回かける
        let mut omosa_goto = BTreeMap::<String, f64>::new();
        for (_, d, v) in &saki[&k] {
            *omosa_goto.entry(s(v, "s").unwrap_or_default()).or_default() += omosa(d / cps, v)
        }
        let mut betsu: BTreeMap<(Option<String>, Option<String>), [Vec<Hitotsu>; 2]> = BTreeMap::new();
        for x in &saki[&k] {
            let d = deguchi(&x.2);
            let d = if k.is_empty() && !nagare[&d].matomaru() { Some(d) } else { None };
            let omoi = s(&x.2, "s").filter(|s| omosa_goto[s] > OMOI);
            betsu.entry((d, omoi)).or_default()[!bus_ka(&x.2).is_empty() as usize].push(x.clone())
        }
        let mut o = Naga::new(m);
        for ((d, omoi), [f, b]) in betsu {
            let q = d.as_ref().map(|d| &nagare[d]);
            let dir = match &d {
                Some(d) => format!("{dir}/deguchi{}", d.replace('/', "_")),
                None if k.is_empty() => dir.to_string(),
                _ => format!("{dir}/bus{}", k.replace('/', "_")),
            };
            let dir = omoi.map_or(dir.clone(), |s| format!("{dir}/omoi_{}", s.replace('/', "_")));
            let (mut x, c) = sabun(sozai, &f, cps, byou, &dir, q, han);
            kazu += c;
            if !b.is_empty() {
                let mut y = Sozai::yomu(sozai, &iru(&b));
                y.1 = std::mem::take(&mut sz.1);
                let z = narasu_zenbu(&y, &b, cps, 0, m, q);
                sz.1 = y.1;
                for (a, b) in x.l.iter_mut().zip(z.l).chain(x.r.iter_mut().zip(z.r)) {
                    *a += b
                }
            }
            if let Some(q) = q {
                q.shiage(&mut x)
            }
            if o.l.iter().all(|x| *x == 0.0) && o.r.iter().all(|x| *x == 0.0) {
                o = x
            } else {
                for (a, b) in o.l.iter_mut().zip(x.l).chain(o.r.iter_mut().zip(x.r)) {
                    *a += b
                }
            }
        }
        if k.is_empty() {
            return Ok((o, kazu));
        }
        sz.1.insert(k, o);
    }
}
/// 楽器ひとつだけ。bus へ送る音も、送る前のそのままの音で出す
pub fn stem(sozai: &str, h: &[Hitotsu], cps: f64, byou: f64, dir: &str) -> Result<(Naga, usize), String> {
    let h: Vec<Hitotsu> = h
        .iter()
        .map(|x| {
            let mut x = x.clone();
            for k in ["dry", "bus", "busgain"] {
                x.2.remove(k);
            }
            x
        })
        .collect();
    kyoku(sozai, &h, cps, byou, dir, None)
}
/// duck: ほかの出口を引っこませる予約 (時刻, 始まるまで, 戻るまで, 深さ)。その出口でまだ何も鳴っていないうちの予約は、Strudelと同じく効かない
type Hikkomi = Vec<(f64, f64, f64, f64)>;
fn hikkomi(h: &[Hitotsu], cps: f64) -> BTreeMap<String, Hikkomi> {
    let mut o: BTreeMap<String, Hikkomi> = BTreeMap::new();
    let mut aru = std::collections::BTreeSet::new();
    let retsu = |v: &Atai, k: &str, d: f64| match v.get(k) {
        Some(Ne::List(l)) => l.iter().map(|x| x.num().unwrap_or(d)).collect(),
        Some(x) => vec![x.num().unwrap_or(d)],
        None => vec![d],
    };
    for (t, _, v) in h {
        aru.insert(deguchi(v));
        let Some(d) = v.get("duckorbit") else { continue };
        let saki = if let Ne::List(l) = d { l.iter().map(|x| x.str()).collect() } else { vec![d.str()] };
        let (on, at, fu) = (retsu(v, "duckonset", 0.0), retsu(v, "duckattack", 0.1), retsu(v, "duckdepth", 1.0));
        for (i, s) in saki.into_iter().enumerate() {
            if aru.contains(&s) {
                let g = |l: &Vec<f64>| *l.get(i).unwrap_or(&l[0]);
                o.entry(s).or_default().push((t / cps, g(&on), g(&at).max(0.002), g(&fu)))
            }
        }
    }
    o
}
/// 予約どおりに下がって戻る音量の線。戻る途中で次が来たら、そこからまた下がる
fn kubomi(e: &Hikkomi, m: usize) -> Vec<f32> {
    let mut o = vec![1f32; m];
    let mut ima = 1f64;
    let kaku = |o: &mut Vec<f32>, t0: f64, t1: f64, a: f64, b: f64, owari: f64| {
        let (p, q) = ((t0 * SR as f64).ceil().max(0.0) as usize, (t1.min(owari) * SR as f64).ceil().max(0.0) as usize);
        let k = (b / a).ln() / (t1 - t0).max(1e-9);
        for i in p..q.min(m) {
            o[i] = (a * (k * (i as f64 / SR as f64 - t0)).exp()) as f32
        }
        let t = owari.min(t1);
        a * (k * (t - t0).max(0.0)).exp()
    };
    for (i, (t, on, at, fu)) in e.iter().enumerate() {
        let t0 = (t - 0.01).max(0.0);
        let owari = e.get(i + 1).map_or(f64::INFINITY, |x| (x.0 - 0.01).max(0.0));
        let soko = (1.0 - fu.sqrt()).max(0.01).min(ima);
        let v = kaku(&mut o, t0, t + on, ima, soko, owari);
        ima = if owari <= t + on {
            v
        } else {
            let v = kaku(&mut o, t + on, t + on + at, soko, 1.0, owari);
            if owari < t + on + at { v } else { 1.0 }
        }
    }
    o
}
