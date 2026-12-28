//! Renders a score (.js) to an audio file
//!     rekodo song.js out.wav [--only NAME,…] [--mute NAME,…] [--stem DIR]
//!                                                         [--range BAR:COUNT]  update only the notes that start in this range
//!                                                         [--bars BARS]        otherwise const bars or the length of arrange
//!     rekodo song.js --strudel out.js     one file to paste into strudel.cc
//!     rekodo song.js --notes out          write the list of notes
mod assets;
mod controls;
mod dsp;
mod fastvm;
mod functions;
mod host;
mod interp;
mod js;
mod mini;
mod mixer;
mod modulate;
mod params;
mod pattern;
mod regex;
mod scales;
mod score;
mod signal;
mod source;
mod voice;
mod webaudio;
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
    dsp::*,
    params::{ParamVal, n, s},
};

pub fn par_map<T: Sync, R: Send>(v: &[T], f: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    if host::WASM {
        return v.iter().enumerate().map(|(i, x)| f(i, x)).collect();
    }
    // share the work between all cores
    let (i, o) = (AtomicUsize::new(0), Mutex::new((0..v.len()).map(|_| None).collect::<Vec<Option<R>>>()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| {
                flush_denormals();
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
/// Keeps near-silent calculations from getting extremely slow (rounds them to 0)
pub fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        let v: u32 = 0x9fc0;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &v)
    }
}
fn wav(path: &str, x: &Stereo, a: usize, b: usize) {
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
fn die<T>(e: String) -> T {
    eprintln!("{e}");
    std::process::exit(1)
}
/// Makes one file to paste into Strudel. It only replaces each 'file name' with the bytes of the file, and leaves the rest of the score alone
fn strudel(t: &str, file: &[String]) -> Result<String, String> {
    let mut o = t.to_string();
    for p in file {
        let b = fs::read(p).map_err(|_| format!("audio file {p} not found"))?;
        let kind = match p.rsplit('.').next() {
            Some("wav") => "wav",
            Some("ogg") => "ogg",
            Some("flac") => "flac",
            _ => "mpeg",
        };
        let s = format!("data:audio/{kind};base64,{}", assets::b64_encode(&b)).into_bytes();
        let q = s.chunks(4000).map(|c| format!("'{}'", String::from_utf8_lossy(c))).collect::<Vec<_>>().join(",\n    ");
        let before = format!("'{p}'");
        if !o.contains(&before) {
            return Err(format!("{before} not found in the score (write file names directly, in single quotes)"));
        }
        o = o.replace(&before, &format!("[{q}].join('')"))
    }
    Ok(o)
}
/// Downloads the soundfonts that are not here yet
fn ensure_fonts(needed: BTreeSet<String>) {
    let missing = || -> Vec<String> {
        let t = fs::read_to_string(format!("{}/index.txt", sound_dir())).unwrap_or_default();
        let a: BTreeSet<String> = t.lines().filter_map(|l| l.split(' ').next()).map(|x| x.to_lowercase()).collect();
        needed.iter().filter(|x| !a.contains(x.as_str())).cloned().collect()
    };
    let n = missing();
    if n.is_empty() {
        return;
    }
    if host::WASM {
        n.iter().for_each(|x| host::want(&["font", x]));
        return;
    }
    eprintln!("downloading: {}", n.join(" "));
    fs::create_dir_all("cache").unwrap();
    fs::write("cache/gm.mjs", include_str!("../gm.mjs")).unwrap();
    let _ = std::process::Command::new("python3")
        .args(["-c", include_str!("../fetch_sounds.py"), sound_dir()])
        .args(&n)
        .stderr(std::process::Stdio::null())
        .status();
    let n = missing();
    if !n.is_empty() {
        die::<()>(format!("unknown sound: {} (add it with samples, or check the name)", n.join(" ")))
    }
}
/// Runs with a large stack, so that deeply nested scores fit
fn main() {
    if host::WASM {
        return run_main();
    }
    if std::thread::Builder::new().stack_size(1 << 30).spawn(run_main).unwrap().join().is_err() {
        std::process::exit(101)
    }
}
/// Option names from before the rename, still accepted: (new, old)
const OLD_OPTIONS: [(&str, &str); 5] =
    [("--bars", "--nagasa"), ("--notes", "--ichiran"), ("--only", "--dake"), ("--mute", "--nuku"), ("--range", "--saki")];
/// Where soundfonts are kept. A `sozai` folder left by an older version is used as it is
fn sound_dir() -> &'static str {
    if !fs::exists("sounds").unwrap_or(false) && fs::exists("sozai/index.txt").unwrap_or(false) { "sozai" } else { "sounds" }
}
fn run_main() {
    let t0 = Instant::now();
    let av: Vec<String> = std::env::args().skip(1).collect();
    // the names in brackets are the old ones, kept so that existing scripts still run
    let opt = |n: &str| {
        let old = OLD_OPTIONS.iter().find(|x| x.0 == n).map_or(n, |x| x.1);
        av.iter().position(|x| x == n || x == old).and_then(|i| av.get(i + 1)).cloned()
    };
    let pos: Vec<&String> =
        av.iter().enumerate().filter(|(i, x)| !x.starts_with("--") && (*i == 0 || !av[i - 1].starts_with("--"))).map(|x| x.1).collect();
    let (src, dst) = (
        pos.first().map_or(if !fs::exists("song.js").unwrap_or(false) && fs::exists("kyoku.js").unwrap_or(false) { "kyoku.js" } else { "song.js" }, |x| x),
        pos.get(1).map_or("out.wav", |x| x),
    );
    let t = fs::read_to_string(src).unwrap_or_else(|e| die(format!("{src}: {e}")));
    let (mut l, nbar, cps) = score::script(&t, opt("--bars").and_then(|x| x.parse().ok())).unwrap_or_else(|e| die(format!("{src}: {e}")));
    flush_denormals();
    if let Some(d) = opt("--strudel") {
        fs::write(&d, strudel(&t, &functions::SAMPLE_LIB.with_borrow(|r| r.file.clone())).unwrap_or_else(die)).unwrap();
        return eprintln!("wrote {d}. Copy all of it and paste it into strudel.cc");
    }
    if let Some(d) = opt("--notes") {
        return fs::write(d, l.iter().map(|x| params::to_line(x) + "\n").collect::<String>()).unwrap();
    }
    let name = |v: &params::Params| s(v, "s").unwrap_or_default();
    let list = |n: &str| opt(n).map(|s| s.split(',').map(|x| x.to_lowercase()).collect::<BTreeSet<_>>());
    let (only, mute) = (list("--only"), list("--mute").unwrap_or_default());
    l.retain_mut(|x| {
        (only.as_ref().is_none_or(|d| d.contains(&name(&x.2))) && !mute.contains(&name(&x.2)))
            || x.2.contains_key("duckorbit") && {
                x.2.insert("gain".into(), ParamVal::Num(0.0));
                true
            }
    }); // a muted note still ducks the others
    if host::WASM {
        fs::create_dir_all("cache").unwrap();
        fs::write("cache/notes", l.iter().map(|x| params::to_line(x) + "\n").collect::<String>()).unwrap() // the page draws the record from this
    }
    // From name to sound. For recordings of the score, the one closest in pitch is used. Soundfonts come from fetch_sounds.py, and other names are looked up among the recordings strudel.cc loads by default
    let source_name = |v: &params::Params| {
        let s = name(v);
        if s == "bus" || source::WAVEFORMS.contains(&s.as_str()) || s.starts_with("z_") { None } else { Some(s) }
    };
    let on_hand: BTreeSet<String> = fs::read_to_string(format!("{}/index.txt", sound_dir()))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split(' ').next())
        .map(|x| x.to_lowercase())
        .collect();
    let variant = |v: &params::Params| (n(v, "n").unwrap_or(0.0) + 0.5).floor();
    let mut search: BTreeSet<String> = l
        .iter()
        .filter_map(|(_, _, v)| source_name(v).filter(|s| !s.starts_with("gm_") && !(variant(v) == 0.0 && on_hand.contains(s))))
        .chain(l.iter().flat_map(|x| s(&x.2, "ir")).map(|x| x.to_lowercase()))
        .collect();
    functions::SAMPLE_LIB.with_borrow(|r| {
        for x in &r.sound {
            search.remove(&x.0);
        }
    });
    let real_names = functions::find_sounds(&search).unwrap_or_else(die);
    let t1 = t0.elapsed();
    let library = functions::SAMPLE_LIB.take();
    let lib = &library;
    let (mut needed, mut used) = (BTreeSet::new(), BTreeSet::new());
    let mut ir = |v: &mut Vec<(String, ParamVal)>| {
        if let Some(x) = v.iter().find(|x| x.0 == "ir").map(|x| x.1.str()) {
            let i = v.iter().find(|x| x.0 == "i").and_then(|x| x.1.num()).unwrap_or(1.0);
            let x2 = x.to_lowercase();
            let x2 = real_names.get(&x2).unwrap_or(&x2);
            let k: Vec<usize> = (0..lib.sound.len()).filter(|j| lib.sound[*j].0 == *x2).collect();
            if k.is_empty() {
                die::<()>(format!("ir: {x} is not in samples"))
            }
            let j = k[i.max(0.0) as usize % k.len()];
            used.insert(j);
            v.iter_mut().find(|x| x.0 == "ir").unwrap().1 = ParamVal::Str(format!("#{:016x}@{}", lib.sound[j].2.hash_key, lib.sound[j].1));
            v.retain(|x| x.0 != "i")
        }
    };
    for (_, _, v) in &mut l {
        if let Some(ParamVal::List(f)) = v.get_mut("FX") {
            for f in f {
                if let ParamVal::Obj(f) = f {
                    ir(f)
                }
            }
        }
        if v.contains_key("ir") {
            let mut w: Vec<(String, ParamVal)> = ["ir", "i"].iter().filter_map(|k| v.remove(*k).map(|x| (k.to_string(), x))).collect();
            ir(&mut w);
            v.extend(w)
        }
    }
    for (_, _, v) in &mut l {
        let Some(s) = source_name(v) else { continue };
        let b = variant(v);
        if s.starts_with("gm_") {
            let q = if b == 0.0 { s } else { format!("{s}:{b}") };
            v.insert("_sound".into(), ParamVal::Str(q.clone()));
            needed.insert(q);
            continue;
        }
        let s = real_names.get(&s).cloned().unwrap_or(s);
        let m = n(v, "freq").map(|f| 12.0 * (f / 440.0).log2() + 69.0).or(n(v, "note")).unwrap_or(36.0);
        let k: Vec<usize> = (0..lib.sound.len()).filter(|i| lib.sound[*i].0 == s).collect();
        if let Some(t) = k.iter().map(|i| lib.sound[*i].1).min_by(|a, b| (a - m).abs().total_cmp(&(b - m).abs())) {
            let k: Vec<usize> = k.into_iter().filter(|i| lib.sound[*i].1 == t).collect();
            let i = k[b.rem_euclid(k.len() as f64) as usize];
            v.insert("_sound".into(), ParamVal::Str(format!("#{:016x}@{t}", lib.sound[i].2.hash_key)));
            if lib.sound[i].2.frame > 0 {
                v.insert("_wt".into(), ParamVal::Num(lib.sound[i].2.frame as f64));
            }
            used.insert(i);
        } else {
            needed.insert(s);
        }
    }
    ensure_fonts(needed);
    let used: Vec<usize> = used.into_iter().collect();
    for r in par_map(&used, |_, i| assets::prepare(&lib.sound[*i].2, &lib.sound[*i].0)) {
        r.unwrap_or_else(die)
    }
    host::wait_if_wanted();
    let t2 = t0.elapsed();
    let secs = nbar as f64 / cps + 2.0;
    // --range 8:4 updates only the notes that start in the four bars from bar 8. Running again without it renders just the rest
    let window = opt("--range").and_then(|x| {
        let (a, b) = x.split_once(':')?;
        Some(mixer::Window { start: a.parse().ok()?, length: b.parse().ok()?, total: nbar as f64 })
    });
    let file_name = dst.rsplit('/').next().unwrap();
    if let Some(d) = opt("--stem") {
        fs::create_dir_all(&d).unwrap();
        for g in l.iter().map(|x| name(&x.2)).collect::<BTreeSet<_>>() {
            let h: Vec<_> = l.iter().filter(|x| name(&x.2) == g).cloned().collect();
            let (o, _) = mixer::stem(sound_dir(), &h, cps, secs, &format!("cache/stem_{g}")).unwrap_or_else(die);
            wav(&format!("{d}/{g}.wav"), &o, 0, o.len())
        }
        if dst == "-" {
            return eprintln!("wrote the stems to {d}");
        }
    }
    let (o, changed) = mixer::render_song(sound_dir(), &l, cps, secs, &format!("cache/{file_name}"), window)
        .and_then(|(o, k)| Ok((webaudio::run_master(o)?, k)))
        .unwrap_or_else(die);
    let t3 = t0.elapsed();
    wav(dst, &o, 0, o.len());
    let f = |a: std::time::Duration, b: std::time::Duration| (b - a).as_secs_f32();
    let left = mixer::REMAINING.load(Relaxed);
    eprintln!(
        "{nbar} bars, {} notes, {} rendered{}  (score {:.2} s, samples {:.2} s, audio {:.2} s, total {:.2} s)",
        l.len(),
        changed.min(l.len()),
        if left > 0 { format!(", {left} left") } else { String::new() },
        t1.as_secs_f32(),
        f(t1, t2),
        f(t2, t3),
        t0.elapsed().as_secs_f32()
    );
}
