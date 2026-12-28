//! 譜面(.js)を鳴らしてファイルにする
//!   rekodo kyoku.js 出力.wav [--dake 音の名前,…] [--nuku …] [--stem フォルダ]
//!                                [--saki 小節:長さ]   その範囲で始まる音だけ先に作る
//!                                [--nagasa 小節数]  書かなければ const nagasa か arrange の長さ
//!   rekodo kyoku.js --strudel 出力.js     strudel.cc に貼れる1本にする
//!   rekodo kyoku.js --ichiran 出力        音の一覧を書き出す
mod atai;
mod buhin;
mod hayai;
mod js;
mod kansuu;
mod koe;
mod mado;
mod mini;
mod moto;
mod narabe;
mod onkai;
mod oto;
mod pat;
mod seiki;
mod shin;
mod shingou;
mod soto;
mod tsumami;
mod ugoki;
mod ugoku;
use std::{
    collections::BTreeSet,
    fs,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::Instant,
};
use {
    atai::{Ne, n, s},
    oto::*,
};

pub fn minna<T: Sync, R: Send>(v: &[T], f: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    if soto::WASM {
        return v.iter().enumerate().map(|(i, x)| f(i, x)).collect();
    }
    // 全部のコアで手分け
    let (i, o) = (AtomicUsize::new(0), Mutex::new((0..v.len()).map(|_| None).collect::<Vec<Option<R>>>()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| {
                hayaku();
                loop {
                    let k = i.fetch_add(1, Relaxed);
                    if k >= v.len() {
                        break;
                    }
                    let r = f(k, &v[k]);
                    o.lock().unwrap()[k] = Some(r)
                }
            });
        }
    });
    o.into_inner().unwrap().into_iter().map(Option::unwrap).collect()
}
/// ほぼ無音の計算で極端に遅くなるのを防ぐ (0に丸める)
pub fn hayaku() {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        let v: u32 = 0x9fc0;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &v)
    }
}
fn wav(path: &str, x: &Naga, a: usize, b: usize) {
    let n = b - a;
    let mut v = Vec::with_capacity(44 + n * 6);
    let mut w = |s: &[u8]| v.extend_from_slice(s);
    w(b"RIFF");
    w(&(36 + n as u32 * 6).to_le_bytes());
    w(b"WAVEfmt ");
    w(&16u32.to_le_bytes());
    w(&1u16.to_le_bytes());
    w(&2u16.to_le_bytes());
    w(&(SR as u32).to_le_bytes());
    w(&(SR as u32 * 6).to_le_bytes());
    w(&6u16.to_le_bytes());
    w(&24u16.to_le_bytes());
    w(b"data");
    w(&(n as u32 * 6).to_le_bytes());
    for i in a..b {
        for c in [x.l[i], x.r[i]] {
            w(&((c.clamp(-1.0, 1.0) * 8388607.0) as i32).to_le_bytes()[..3])
        }
    }
    fs::write(path, v).unwrap()
}
fn yameru<T>(e: String) -> T {
    eprintln!("{e}");
    std::process::exit(1)
}
/// Strudelに貼れる1本にする。'ファイル名' の所を中身のバイト列に置き換えるだけで、ほかは譜面のまま
fn strudel(t: &str, file: &[String]) -> Result<String, String> {
    let mut o = t.to_string();
    for p in file {
        let b = fs::read(p).map_err(|_| format!("audio file {p} not found"))?;
        let kata = match p.rsplit('.').next() {
            Some("wav") => "wav",
            Some("ogg") => "ogg",
            Some("flac") => "flac",
            _ => "mpeg",
        };
        let s = format!("data:audio/{kata};base64,{}", buhin::b64_kaku(&b)).into_bytes();
        let q = s.chunks(4000).map(|c| format!("'{}'", String::from_utf8_lossy(c))).collect::<Vec<_>>().join(",\n    ");
        let mae = format!("'{p}'");
        if !o.contains(&mae) {
            return Err(format!("{mae} not found in the score (write file names directly, in single quotes)"));
        }
        o = o.replace(&mae, &format!("[{q}].join('')"))
    }
    Ok(o)
}
/// サウンドフォントは、手元になければ取りに行く
fn soroeru(iru: BTreeSet<String>) {
    let nai = || -> Vec<String> {
        let t = fs::read_to_string("sozai/index.txt").unwrap_or_default();
        let a: BTreeSet<String> = t.lines().filter_map(|l| l.split(' ').next()).map(|x| x.to_lowercase()).collect();
        iru.iter().filter(|x| !a.contains(x.as_str())).cloned().collect()
    };
    let n = nai();
    if n.is_empty() {
        return;
    }
    if soto::WASM {
        n.iter().for_each(|x| soto::tanomu(&["gm", x]));
        return;
    }
    eprintln!("downloading: {}", n.join(" "));
    fs::create_dir_all("cache").unwrap();
    fs::write("cache/gm.mjs", include_str!("../gm.mjs")).unwrap();
    let _ = std::process::Command::new("python3")
        .args(["-c", include_str!("../tori.py")])
        .args(&n)
        .stderr(std::process::Stdio::null())
        .status();
    let n = nai();
    if !n.is_empty() {
        yameru::<()>(format!("unknown sound: {} (add it with samples, or check the name)", n.join(" ")))
    }
}
/// 深く入れ子になった譜面でも足りるように、広い場所で動かす
fn main() {
    if soto::WASM {
        return hontai();
    }
    if std::thread::Builder::new().stack_size(1 << 30).spawn(hontai).unwrap().join().is_err() {
        std::process::exit(101)
    }
}
fn hontai() {
    let t0 = Instant::now();
    let av: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| av.iter().position(|x| x == n).and_then(|i| av.get(i + 1)).cloned();
    let pos: Vec<&String> =
        av.iter().enumerate().filter(|(i, x)| !x.starts_with("--") && (*i == 0 || !av[i - 1].starts_with("--"))).map(|x| x.1).collect();
    let (src, dst) = (pos.first().map_or("kyoku.js", |x| x), pos.get(1).map_or("out.wav", |x| x));
    let t = fs::read_to_string(src).unwrap_or_else(|e| yameru(format!("{src}: {e}")));
    let (mut l, nbar, cps) =
        shin::script(&t, opt("--nagasa").and_then(|x| x.parse().ok())).unwrap_or_else(|e| yameru(format!("{src}: {e}")));
    hayaku();
    if let Some(d) = opt("--strudel") {
        fs::write(&d, strudel(&t, &kansuu::ROKUON.with_borrow(|r| r.file.clone())).unwrap_or_else(yameru)).unwrap();
        return eprintln!("wrote {d}. Copy all of it and paste it into strudel.cc");
    }
    if let Some(d) = opt("--ichiran") {
        return fs::write(d, l.iter().map(|x| atai::gyou(x) + "\n").collect::<String>()).unwrap();
    }
    let na = |v: &atai::Atai| s(v, "s").unwrap_or_default();
    let list = |n: &str| opt(n).map(|s| s.split(',').map(|x| x.to_lowercase()).collect::<BTreeSet<_>>());
    let (dake, nuku) = (list("--dake"), list("--nuku").unwrap_or_default());
    l.retain_mut(|x| {
        (dake.as_ref().is_none_or(|d| d.contains(&na(&x.2))) && !nuku.contains(&na(&x.2)))
            || x.2.contains_key("duckorbit") && {
                x.2.insert("gain".into(), Ne::Num(0.0));
                true
            }
    }); // 抜いた音も、ほかを引っこませる役だけは残す
    if soto::WASM {
        fs::create_dir_all("cache").unwrap();
        fs::write("cache/onpu", l.iter().map(|x| atai::gyou(x) + "\n").collect::<String>()).unwrap() // ページの絵に使う
    }
    // 名前から音へ。譜面の録音なら、いちばん近い高さのものを選んで番号にする。サウンドフォントは tori.py、ほかは strudel.cc が最初から読みこんでいる録音をさがす
    let moto = |v: &atai::Atai| {
        let s = na(v);
        if s == "bus" || moto::HAKEI.contains(&s.as_str()) || s.starts_with("z_") { None } else { Some(s) }
    };
    let temoto: BTreeSet<String> = fs::read_to_string("sozai/index.txt")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split(' ').next())
        .map(|x| x.to_lowercase())
        .collect();
    let ban = |v: &atai::Atai| (n(v, "n").unwrap_or(0.0) + 0.5).floor();
    let mut sagasu: BTreeSet<String> = l
        .iter()
        .filter_map(|(_, _, v)| moto(v).filter(|s| !s.starts_with("gm_") && !(ban(v) == 0.0 && temoto.contains(s))))
        .chain(l.iter().flat_map(|x| s(&x.2, "ir")).map(|x| x.to_lowercase()))
        .collect();
    kansuu::ROKUON.with_borrow(|r| {
        for x in &r.oto {
            sagasu.remove(&x.0);
        }
    });
    let hon = kansuu::sagashite(&sagasu).unwrap_or_else(yameru);
    let t1 = t0.elapsed();
    let rk = kansuu::ROKUON.take();
    let rk = &rk;
    let (mut iru, mut tsukau) = (BTreeSet::new(), BTreeSet::new());
    let mut ir = |v: &mut Vec<(String, Ne)>| {
        if let Some(x) = v.iter().find(|x| x.0 == "ir").map(|x| x.1.str()) {
            let i = v.iter().find(|x| x.0 == "i").and_then(|x| x.1.num()).unwrap_or(1.0);
            let x2 = x.to_lowercase();
            let x2 = hon.get(&x2).unwrap_or(&x2);
            let k: Vec<usize> = (0..rk.oto.len()).filter(|j| rk.oto[*j].0 == *x2).collect();
            if k.is_empty() {
                yameru::<()>(format!("ir: {x} is not in samples"))
            }
            let j = k[i.max(0.0) as usize % k.len()];
            tsukau.insert(j);
            v.iter_mut().find(|x| x.0 == "ir").unwrap().1 = Ne::Str(format!("#{:016x}@{}", rk.oto[j].2.kagi, rk.oto[j].1));
            v.retain(|x| x.0 != "i")
        }
    };
    for (_, _, v) in &mut l {
        if let Some(Ne::List(f)) = v.get_mut("FX") {
            for f in f {
                if let Ne::Obj(f) = f {
                    ir(f)
                }
            }
        }
        if v.contains_key("ir") {
            let mut w: Vec<(String, Ne)> = ["ir", "i"].iter().filter_map(|k| v.remove(*k).map(|x| (k.to_string(), x))).collect();
            ir(&mut w);
            v.extend(w)
        }
    }
    for (_, _, v) in &mut l {
        let Some(s) = moto(v) else { continue };
        let b = ban(v);
        if s.starts_with("gm_") {
            let q = if b == 0.0 { s } else { format!("{s}:{b}") };
            v.insert("oto".into(), Ne::Str(q.clone()));
            iru.insert(q);
            continue;
        }
        let s = hon.get(&s).cloned().unwrap_or(s);
        let m = n(v, "freq").map(|f| 12.0 * (f / 440.0).log2() + 69.0).or(n(v, "note")).unwrap_or(36.0);
        let k: Vec<usize> = (0..rk.oto.len()).filter(|i| rk.oto[*i].0 == s).collect();
        if let Some(t) = k.iter().map(|i| rk.oto[*i].1).min_by(|a, b| (a - m).abs().total_cmp(&(b - m).abs())) {
            let k: Vec<usize> = k.into_iter().filter(|i| rk.oto[*i].1 == t).collect();
            let i = k[b.rem_euclid(k.len() as f64) as usize];
            v.insert("oto".into(), Ne::Str(format!("#{:016x}@{t}", rk.oto[i].2.kagi)));
            if rk.oto[i].2.koma > 0 {
                v.insert("_wt".into(), Ne::Num(rk.oto[i].2.koma as f64));
            }
            tsukau.insert(i);
        } else {
            iru.insert(s);
        }
    }
    soroeru(iru);
    let tsukau: Vec<usize> = tsukau.into_iter().collect();
    for r in minna(&tsukau, |_, i| buhin::shiage(&rk.oto[*i].2)) {
        r.unwrap_or_else(yameru)
    }
    soto::matsu_nara();
    let t2 = t0.elapsed();
    let byou = nbar as f64 / cps + 2.0;
    // --saki 8:4 なら、8小節目から4小節の間に始まる音だけ先に直す。--saki なしでもう一度動かすと、残りだけ計算する
    let saki = opt("--saki").and_then(|x| {
        let (a, b) = x.split_once(':')?;
        Some(narabe::Saki { atama: a.parse().ok()?, nagasa: b.parse().ok()?, zenbu: nbar as f64 })
    });
    let fna = dst.rsplit('/').next().unwrap();
    if let Some(d) = opt("--stem") {
        fs::create_dir_all(&d).unwrap();
        for g in l.iter().map(|x| na(&x.2)).collect::<BTreeSet<_>>() {
            let h: Vec<_> = l.iter().filter(|x| na(&x.2) == g).cloned().collect();
            let (o, _) = narabe::stem("sozai", &h, cps, byou, &format!("cache/stem_{g}")).unwrap_or_else(yameru);
            wav(&format!("{d}/{g}.wav"), &o, 0, o.len())
        }
    }
    let (o, kawari) = narabe::kyoku("sozai", &l, cps, byou, &format!("cache/{fna}"), saki)
        .and_then(|(o, k)| Ok((mado::toosu(o)?, k)))
        .unwrap_or_else(yameru);
    let t3 = t0.elapsed();
    wav(dst, &o, 0, o.len());
    let f = |a: std::time::Duration, b: std::time::Duration| (b - a).as_secs_f32();
    let nokori = narabe::NOKORI.load(Relaxed);
    eprintln!(
        "{nbar} bars, {} notes, {} rendered{}  (score {:.2} s, samples {:.2} s, audio {:.2} s, total {:.2} s)",
        l.len(),
        kawari.min(l.len()),
        if nokori > 0 { format!(", {nokori} left") } else { String::new() },
        t1.as_secs_f32(),
        f(t1, t2),
        f(t2, t3),
        t0.elapsed().as_secs_f32()
    );
}
