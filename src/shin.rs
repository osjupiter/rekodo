//! 譜面のスクリプト → 音の一覧
use crate::{
    atai::*,
    js::{V, hashiru},
    kansuu::{self, yobi},
    pat::{Bu, onmei, shippai_toru},
};
/// 一覧 (頭の小節, 長さ, 値), 小節数, 1秒に何小節か
pub type Kyoku = (Vec<(f64, f64, Atai)>, usize, f64);
/// 音の名前 (soundAlias, aliasBank のつけた別名を本名に)
fn na(b: Option<&str>, s: &str) -> String {
    let mut s = b.map_or(s.into(), |b| format!("{b}_{s}")).to_lowercase();
    for _ in 0..4 {
        let Some(q) = kansuu::BETSUMEI.with_borrow(|v| {
            v.iter().rev().find_map(|(k, m)| {
                if k.ends_with('_') { s.strip_prefix(k.as_str()).map(|r| format!("{m}{r}")) } else { (s == *k).then(|| m.clone()) }
            })
        }) else {
            break;
        };
        s = q
    }
    s
}
/// 曲の長さは --nagasa、const nagasa、arrange の合計の順に見る。どれもなければ16小節
pub fn script(src: &str, nagasa: Option<f64>) -> Result<Kyoku, String> {
    crate::ugoku::hajime();
    let (v, e) = hashiru(src)?;
    let p = kansuu::shimeru(v)?.ok_or("nothing to play. Put a pattern on the last line or after $:")?;
    let kazu = match e.mieru("nagasa") {
        Some(V::Num(x)) => Some(x),
        Some(V::Pat(p)) => p.kiku(Bu(0, 1), Bu(1, 1)).first().and_then(|h| h.v.num()),
        _ => None,
    };
    let owari = nagasa.or(kazu).or(kansuu::NAGASA.get()).unwrap_or(16.0).ceil().max(1.0) as usize;
    let cps = kansuu::HAYASA.get();
    let magari = kansuu::MAGARI.take();
    let mut o = vec![];
    for c in 0..owari {
        crate::mado::IMA.set(c as f64 / cps);
        let h = p.kiku(Bu(c as i128, 1), Bu(c as i128 + 1, 1));
        if let Some(e) = shippai_toru() {
            return Err(format!("bar {}: {e}", c + 1));
        }
        for h in h {
            if !h.atama() {
                continue;
            }
            let w = h.whole.unwrap();
            let V::Obj(b) = &h.v else {
                return Err(format!("bar {:.2}: {} is not a sound (use note or s)", w.0.f() + 1.0, h.v.moji()));
            };
            let mut v = atsumeru(b);
            for (k, x) in kansuu::KITEI.with_borrow(atsumeru) {
                v.entry(k).or_insert(x);
            }
            if let Some(Ne::Str(x)) = v.get("note").cloned() {
                let q = crate::js::suuji(&x).or_else(|| onmei(&x)).ok_or(format!("cannot read the note name {x}"))?;
                v.insert("note".into(), Ne::Num(q));
            }
            let bank = v.remove("bank").map(|b| b.str());
            let moto = s(&v, "s").ok_or_else(|| format!("bar {:.2}: this note has no s", w.0.f() + 1.0));
            let moto = match moto {
                Ok(m) => m,
                Err(_) => "triangle".into(),
            };
            v.insert("s".into(), Ne::Str(na(bank.as_deref(), &moto)));
            if n(&v, "gain").is_some_and(|g| g.abs() < 1e-4) && !v.contains_key("duckorbit") {
                continue;
            } // 鳴らなくても、ほかを引っこませる役はある
            let nagai = n(&v, "duration").unwrap_or((w.1 - w.0).f()) * n(&v, "clip").unwrap_or(1.0);
            v.remove("duration");
            if let Some(f) = &magari {
                for (k, d) in [
                    ("gain", 0.8),
                    ("postgain", 1.0),
                    ("velocity", 1.0),
                    ("shapevol", 1.0),
                    ("distortvol", 1.0),
                    ("tremolodepth", 1.0),
                    ("busgain", 1.0),
                    ("delay", 0.0),
                ] {
                    let y = yobi(f, n(&v, k).unwrap_or(d))?;
                    v.insert(k.into(), Ne::Num(y));
                }
                if let Some(d) = n(&v, "dry") {
                    let y = yobi(f, d)?;
                    v.insert("dry".into(), Ne::Num(y));
                }
                if let Some(Ne::List(x)) = v.get_mut("FX") {
                    for x in x {
                        if let Ne::Obj(x) = x {
                            for (k, d) in [("gain", 0.8), ("velocity", 1.0), ("shapevol", 1.0), ("distortvol", 1.0), ("tremolodepth", 1.0)]
                            {
                                let y = Ne::Num(yobi(f, x.iter().find(|x| x.0 == k).and_then(|x| x.1.num()).unwrap_or(d))?);
                                x.retain(|x| x.0 != k);
                                x.push((k.into(), y))
                            }
                        }
                    }
                }
            }
            if let Some(e) = crate::ugoki::yurasenai(&v) {
                return Err(format!("bar {:.2}: {e}", w.0.f() + 1.0));
            }
            o.push((w.0.f(), nagai, v));
        }
    }
    o.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok((o, owari, cps))
}
