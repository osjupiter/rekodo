//! From the score's script to the list of notes
use crate::{
    functions::{self, call_num},
    js::{V, run_script},
    params::*,
    pattern::{Frac, note_num, take_failure},
};
/// The list (start bar, length, values), the number of bars, bars per second, and how many seconds to go on after the last bar if the score says so
pub type Song = (Vec<(f64, f64, Params)>, usize, f64, Option<f64>);
/// The longest tail of a note or of the song, in seconds. All of it is kept in memory
const LONGEST: f64 = 600.0;
/// Resolves the aliases made by soundAlias and aliasBank
fn name(b: Option<&str>, s: &str) -> String {
    let mut s = b.map_or(s.into(), |b| format!("{b}_{s}")).to_lowercase();
    for _ in 0..4 {
        let Some(q) = functions::ALIASES.with_borrow(|v| {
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
/// The length comes from --bars, then const bars, then the total of arrange, and defaults to 16 bars
pub fn script(src: &str, length: Option<f64>) -> Result<Song, String> {
    crate::interp::reset_globals();
    let (v, e) = run_script(src)?;
    let p = functions::final_pattern(v)?.ok_or("nothing to play. Put a pattern on the last line or after $:")?;
    let number = |x: Option<V>| match x {
        Some(V::Num(x)) => Some(x),
        Some(V::Pat(p)) => p.query(Frac(0, 1), Frac(1, 1)).first().and_then(|h| h.v.num()),
        _ => None,
    };
    let written = number(e.lookup("nagasa").or_else(|| e.lookup("bars")));
    let tail = number(e.lookup("tailSeconds")).map(|x| check_tail(x).map_err(|e| format!("tailSeconds is {x}: {e}"))).transpose()?;
    let bars = length.or(written).or(functions::LENGTH.get()).unwrap_or(16.0).ceil().max(1.0) as usize;
    let cps = functions::CPS.get();
    if !(cps > 0.0 && cps.is_finite()) {
        return Err(format!("the tempo has to be above 0, but it is {cps} cycles per second"));
    }
    let gain_curve = functions::GAIN_CURVE.take();
    let mut o = vec![];
    for c in 0..bars {
        crate::webaudio::NOW.set(c as f64 / cps);
        let h = p.query(Frac(c as i128, 1), Frac(c as i128 + 1, 1));
        if let Some(e) = take_failure() {
            return Err(format!("bar {}: {e}", c + 1));
        }
        for h in h {
            if !h.has_onset() {
                continue;
            }
            let w = h.whole.unwrap();
            let V::Obj(b) = &h.v else {
                return Err(format!("bar {:.2}: {} is not a sound (use note or s)", w.0.f() + 1.0, h.v.text()));
            };
            let mut v = collect_params(b);
            for (k, x) in functions::DEFAULTS.with_borrow(collect_params) {
                v.entry(k).or_insert(x);
            }
            if let Some(ParamVal::Str(x)) = v.get("note").cloned() {
                let q = crate::js::parse_num(&x).or_else(|| note_num(&x)).ok_or(format!("cannot read the note name {x}"))?;
                v.insert("note".into(), ParamVal::Num(q));
            }
            let bank = v.remove("bank").map(|b| b.str());
            let origin = s(&v, "s").ok_or_else(|| format!("bar {:.2}: this note has no s", w.0.f() + 1.0));
            let origin = match origin {
                Ok(m) => m,
                Err(_) => "triangle".into(),
            };
            v.insert("s".into(), ParamVal::Str(name(bank.as_deref(), &origin)));
            if n(&v, "gain").is_some_and(|g| g.abs() < 1e-4) && !v.contains_key("duckorbit") {
                continue;
            } // a silent note can still duck the others
            let span_len = n(&v, "duration").unwrap_or((w.1 - w.0).f()) * n(&v, "clip").unwrap_or(1.0);
            v.remove("duration");
            if let Some(f) = &gain_curve {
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
                    let y = call_num(f, n(&v, k).unwrap_or(d))?;
                    v.insert(k.into(), ParamVal::Num(y));
                }
                if let Some(d) = n(&v, "dry") {
                    let y = call_num(f, d)?;
                    v.insert("dry".into(), ParamVal::Num(y));
                }
                if let Some(ParamVal::List(x)) = v.get_mut("FX") {
                    for x in x {
                        if let ParamVal::Obj(x) = x {
                            for (k, d) in [("gain", 0.8), ("velocity", 1.0), ("shapevol", 1.0), ("distortvol", 1.0), ("tremolodepth", 1.0)]
                            {
                                let y = ParamVal::Num(call_num(f, x.iter().find(|x| x.0 == k).and_then(|x| x.1.num()).unwrap_or(d))?);
                                x.retain(|x| x.0 != k);
                                x.push((k.into(), y))
                            }
                        }
                    }
                }
            }
            for k in ["release", "FXrelease", "roomsize"] {
                if let Some(x) = n(&v, k).filter(|x| *x > LONGEST) {
                    return Err(format!("bar {:.2}: {k} is {x} seconds. The limit is {LONGEST}", w.0.f() + 1.0));
                }
            }
            if let Some(e) = crate::modulate::cannot_modulate(&v) {
                return Err(format!("bar {:.2}: {e}", w.0.f() + 1.0));
            }
            o.push((w.0.f(), span_len, v));
        }
    }
    o.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok((o, bars, cps, tail))
}
pub fn check_tail(x: f64) -> Result<f64, String> {
    if (0.0..=LONGEST).contains(&x) { Ok(x) } else { Err(format!("this has to be a number of seconds from 0 to {LONGEST}")) }
}
/// Keeps a song in cache/song, with the recordings its names stand for
pub fn save(key: u64, x: &Song) {
    // what the script did to the output of the whole song cannot be written down
    if crate::webaudio::has_master() {
        return;
    }
    let mut t = format!("{key:016x}\t{}\t{}\t{}\n", x.1, x.2.to_bits(), x.3.map_or(String::new(), |x| x.to_string()));
    functions::SAMPLE_LIB.with_borrow(|r| {
        for (name, pitch, c) in &r.sound {
            t += &format!("sound\t{name}\t{pitch}\t{:016x}\t{}\t{}\n", c.hash_key, c.frame, c.p)
        }
    });
    for x in &x.0 {
        t += &to_line(x);
        t.push('\n')
    }
    if x.0.iter().all(|x| from_line(&to_line(x)).as_ref() == Some(x)) {
        let _ = std::fs::create_dir_all("cache").and_then(|_| std::fs::write("cache/song", t));
    }
}
pub fn load(key: u64) -> Option<Song> {
    let t = std::fs::read_to_string("cache/song").ok()?;
    let mut lines = t.lines().peekable();
    let mut head = lines.next()?.split('\t');
    if head.next()? != format!("{key:016x}") {
        return None;
    }
    let (bars, cps) = (head.next()?.parse().ok()?, f64::from_bits(head.next()?.parse().ok()?));
    let tail = head.next()?.parse().ok();
    let mut sounds = vec![];
    while let Some(l) = lines.next_if(|l| l.starts_with("sound\t")) {
        let mut w = l.splitn(6, '\t').skip(1);
        let (name, pitch) = (w.next()?.to_string(), w.next()?.parse().ok()?);
        let hash_key = u64::from_str_radix(w.next()?, 16).ok()?;
        sounds.push((name, pitch, crate::assets::Clip { hash_key, frame: w.next()?.parse().ok()?, p: w.next()?.into() }))
    }
    let notes = lines.map(from_line).collect::<Option<_>>()?;
    functions::SAMPLE_LIB.with_borrow_mut(|r| r.sound = sounds);
    Some((notes, bars, cps, tail))
}
