//! Renders a score (.js) to an audio file
//!     rekodo song.js out.wav [--only NAME,…] [--mute NAME,…] [--stem DIR]
//!                                                         [--range BAR:COUNT]  update only the notes that start in this range
//!                                                         [--bars BARS]        otherwise const bars or the length of arrange
//!                                                         [--tail SECONDS]     otherwise const tailSeconds or until nothing rings any more
//!     rekodo song.js --strudel out.js     one file to paste into strudel.cc
//!     rekodo song.js --notes out          write the list of notes
mod analyze;
mod assets;
mod controls;
mod decode;
mod dsp;
mod ending;
mod fastvm;
mod fonts;
mod functions;
mod host;
mod interp;
mod js;
mod mini;
mod mixer;
mod modulate;
mod mp3;
mod params;
mod pattern;
mod regex;
mod scales;
mod score;
mod signal;
mod source;
mod voice;
mod vorbis;
mod webaudio;
use std::{
    collections::{BTreeMap, BTreeSet},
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
fn wav(path: &str, x: &Stereo) {
    let n = x.len();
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
    for i in 0..n {
        for c in [x.l[i], x.r[i]] {
            w(&((c.clamp(-1.0, 1.0) * 8388607.0) as i32).to_le_bytes()[..3])
        }
    }
    write(path, v)
}
/// Adds silence to a file made by wav()
fn lengthen(path: &str, n: usize) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom::Start, Write};
    let mut f = fs::OpenOptions::new().write(true).open(path)?;
    f.set_len(44 + n as u64 * 6)?;
    f.seek(Start(4))?;
    f.write_all(&(36 + n as u32 * 6).to_le_bytes())?;
    f.seek(Start(40))?;
    f.write_all(&(n as u32 * 6).to_le_bytes())
}
fn write(path: &str, x: impl AsRef<[u8]>) {
    fs::write(path, x).unwrap_or_else(|e| die(format!("cannot write {path}: {e}")))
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
/// Runs with a large stack, so that deeply nested scores fit
fn main() {
    if host::WASM {
        return run_main();
    }
    if std::thread::Builder::new().stack_size(1 << 30).spawn(run_main).unwrap().join().is_err() {
        std::process::exit(101)
    }
}
const HELP: &str = "\
Renders a Strudel score to a WAV file, and reuses the previous render

usage: rekodo SONG.js OUT.wav [options]

  --bars BARS           length in bars (otherwise const bars, the length of arrange, or 16)
  --tail SECONDS        how long to go on after the last bar (otherwise const tailSeconds, or until it is quiet)
  --only NAME,...       render only these sounds
  --mute NAME,...       leave these sounds out
  --stem DIR            also write one WAV file per sound to DIR
  --range BAR:COUNT     update only the notes that start in these bars
  --strudel FILE        write a score for strudel.cc, with the local audio files inside
  --notes FILE          write the list of notes instead of audio
  --analyze BARS        print loudness, peaks, balance and width as JSON instead, for all or for bars such as 9-16
  --help, --version";
/// The options that take a value, with their names from before the rename, which still work
const OPTIONS: [(&str, &str); 9] = [
    ("--analyze", "--analyze"),
    ("--bars", "--nagasa"),
    ("--notes", "--ichiran"),
    ("--only", "--dake"),
    ("--mute", "--nuku"),
    ("--range", "--saki"),
    ("--stem", "--stem"),
    ("--strudel", "--strudel"),
    ("--tail", "--tail"),
];
#[derive(Default)]
struct Args {
    files: Vec<String>,
    options: BTreeMap<&'static str, String>,
}
/// Reads the command line. Anything that is not understood is an error, because a typo that is passed over gives a wrong file
fn read_args(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut o = Args::default();
    let mut args = args.peekable();
    while let Some(x) = args.next() {
        if !x.starts_with("--") {
            o.files.push(x);
            continue;
        }
        let name = OPTIONS.iter().find(|n| n.0 == x || n.1 == x).ok_or_else(|| format!("unknown option {x} (see rekodo --help)"))?.0;
        let value = args.next_if(|x| !x.starts_with("--")).ok_or_else(|| format!("{x} needs a value (see rekodo --help)"))?;
        o.options.insert(name, value);
    }
    if let Some(x) = o.files.get(2) {
        return Err(format!("too many files: {x} (see rekodo --help)"));
    }
    Ok(o)
}
fn read_bars(x: &str) -> Result<f64, String> {
    x.parse().ok().filter(|x: &f64| *x > 0.0 && x.is_finite()).ok_or_else(|| format!("--bars {x}: this has to be a number above 0"))
}
fn read_tail(x: &str) -> Result<f64, String> {
    score::check_tail(x.parse().unwrap_or(f64::NAN)).map_err(|e| format!("--tail {x}: {e}"))
}
/// BAR:COUNT
fn read_range(x: &str) -> Result<(f64, f64), String> {
    x.split_once(':')
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .filter(|(a, b): &(f64, f64)| a.is_finite() && *b > 0.0)
        .ok_or_else(|| format!("--range {x}: this has to be BAR:COUNT, such as 8:4"))
}
fn run_main() {
    let t0 = Instant::now();
    let av: Vec<String> = std::env::args().skip(1).collect();
    if av.iter().any(|x| x == "--help" || x == "-h") {
        return println!("{HELP}");
    }
    if av.iter().any(|x| x == "--version" || x == "-V") {
        return println!("rekodo {}", env!("CARGO_PKG_VERSION"));
    }
    let Args { files, options } = read_args(av.into_iter()).unwrap_or_else(die);
    let opt = |n: &str| options.get(n).cloned();
    let (src, dst) = (
        files.first().map_or(
            if !fs::exists("song.js").unwrap_or(false) && fs::exists("kyoku.js").unwrap_or(false) { "kyoku.js" } else { "song.js" },
            |x| x,
        ),
        files.get(1).map_or("out.wav", |x| x),
    );
    let bars = opt("--bars").map(|x| read_bars(&x).unwrap_or_else(die));
    let tail = opt("--tail").map(|x| read_tail(&x).unwrap_or_else(die));
    let analyze = opt("--analyze").map(|x| analyze::read_bars(&x).unwrap_or_else(die));
    let range = opt("--range").map(|x| read_range(&x).unwrap_or_else(die));
    let t = fs::read_to_string(src).unwrap_or_else(|e| die(format!("{src}: {e}")));
    let song = assets::hash_key(0xcbf29ce484222325, format!("{bars:?} {t}").as_bytes());
    let is_eager = host::is_eager(song);
    if is_eager {
        interp::lazy::turn_off()
    }
    let run_script = || score::script(&t, bars).unwrap_or_else(|e| die(format!("{src}: {e}")));
    // The browser version runs several times for one score, so it keeps the list of notes
    let kept_as = song ^ is_eager as u64;
    let kept = if host::WASM { score::load(kept_as) } else { None };
    let has_run = kept.is_none();
    let (mut l, nbar, cps, written_tail) = kept.unwrap_or_else(|| {
        let x = run_script();
        if host::WASM {
            score::save(kept_as, &x)
        }
        x
    });
    let ending = ending::Ending::new(nbar as f64 / cps, tail.or(written_tail));
    flush_denormals();
    if let Some(d) = opt("--strudel") {
        write(&d, strudel(&t, &functions::SAMPLE_LIB.with_borrow(|r| r.file.clone())).unwrap_or_else(die));
        return eprintln!("wrote {d}. Copy all of it and paste it into strudel.cc");
    }
    if let Some(d) = opt("--notes") {
        return write(&d, l.iter().map(|x| params::to_line(x) + "\n").collect::<String>());
    }
    let name = |v: &params::Params| s(v, "s").unwrap_or_default();
    let list = |n: &str| opt(n).map(|s| s.split(',').map(|x| x.to_lowercase()).collect::<BTreeSet<_>>());
    let (mut only, mute) = (list("--only"), list("--mute").unwrap_or_default());
    let here: BTreeSet<String> = l.iter().map(|x| name(&x.2)).collect();
    if host::WASM {
        // the page draws the record from this, also the sounds that are off
        fs::create_dir_all("cache").unwrap();
        fs::write("cache/notes", l.iter().map(|x| params::to_line(x) + "\n").collect::<String>()).unwrap();
        // a sound that plays alone can be gone after an edit. If none of them is left, everything plays
        only = only.map(|x| x.intersection(&here).cloned().collect::<BTreeSet<_>>()).filter(|x| !x.is_empty())
    }
    let unknown = |d: &BTreeSet<String>| d.difference(&here).cloned().collect::<Vec<_>>().join(", ");
    let all_here = || here.iter().cloned().collect::<Vec<_>>().join(", ");
    if let Some(x) = only.as_ref().map(unknown).filter(|x| !x.is_empty()) {
        die(format!("--only: the song has no {x}. It has {}", all_here()))
    }
    if !unknown(&mute).is_empty() {
        eprintln!("--mute: the song has no {}. It has {}", unknown(&mute), all_here())
    }
    l.retain_mut(|x| {
        (only.as_ref().is_none_or(|d| d.contains(&name(&x.2))) && !mute.contains(&name(&x.2)))
            || x.2.contains_key("duckorbit") && {
                x.2.insert("gain".into(), ParamVal::Num(0.0));
                true
            }
    }); // a muted note still ducks the others
    if host::WASM {
        fs::write("cache/length", ending.song.to_string()).unwrap() // the page repeats this many samples
    }
    // From name to sound. For recordings of the score, the one closest in pitch is used. Soundfonts come from fonts.rs, and other names are looked up among the recordings strudel.cc loads by default
    let source_name = |v: &params::Params| {
        let s = name(v);
        if s == "bus" || source::WAVEFORMS.contains(&s.as_str()) || s.starts_with("z_") { None } else { Some(s) }
    };
    let on_hand = fonts::on_hand();
    let variant = |v: &params::Params| (n(v, "n").unwrap_or(0.0) + 0.5).floor();
    // --range 8:4 updates only the notes that start in the four bars from bar 8. Running again without it renders just the rest
    let window = range.map(|(start, length)| mixer::Window { start, length, total: nbar as f64 });
    // Looking up names takes nine downloads. The browser version leaves that for later if the bars to render can do without
    let hurry = window.filter(|_| host::WASM && !functions::has_sound_lists());
    let names_to_find = |hurry: Option<mixer::Window>| {
        let mut o: BTreeSet<String> = l
            .iter()
            .filter(|x| hurry.is_none_or(|w| w.has(x.0)))
            .filter_map(|(_, _, v)| source_name(v).filter(|s| !s.starts_with("gm_") && !(variant(v) == 0.0 && on_hand.contains(s))))
            .chain(l.iter().flat_map(|x| s(&x.2, "ir")).map(|x| x.to_lowercase()))
            .collect();
        functions::SAMPLE_LIB.with_borrow(|r| {
            for x in &r.sound {
                o.remove(&x.0);
            }
        });
        o
    };
    let all_names = names_to_find(None);
    let real_names = functions::find_sounds(&names_to_find(hurry)).unwrap_or_else(die);
    let t1 = t0.elapsed();
    let library = functions::SAMPLE_LIB.take();
    let lib = &library;
    let (mut needed, mut used) = (BTreeSet::new(), BTreeMap::new()); // soundfonts by name, and recordings by the name in the notes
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
            let q = format!("#{:016x}@{}", lib.sound[j].2.hash_key, lib.sound[j].1);
            used.insert(q.clone(), j);
            v.iter_mut().find(|x| x.0 == "ir").unwrap().1 = ParamVal::Str(q);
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
            let q = format!("#{:016x}@{t}", lib.sound[i].2.hash_key);
            v.insert("_sound".into(), ParamVal::Str(q.clone()));
            if lib.sound[i].2.frame > 0 {
                v.insert("_wt".into(), ParamVal::Num(lib.sound[i].2.frame as f64));
            }
            used.insert(q, i);
        } else {
            needed.insert(s);
        }
    }
    let file_name = dst.rsplit(std::path::is_separator).next().unwrap();
    let mix_dir = format!("cache/{file_name}");
    // For a few bars, get only the sounds that they need
    let new_plan = || mixer::Plan::new(fonts::sound_dir(), &l, cps, ending.limit(), &mix_dir).unwrap_or_else(die);
    let mut plan = None;
    let mut to_come = 0;
    if window.is_some() && opt("--stem").is_none() {
        // what this run needs is here by the time it renders, so these are the ones that the rest of the song needs
        let recordings: BTreeSet<&usize> = used.values().collect();
        to_come = needed.difference(&fonts::on_hand()).count() + recordings.iter().filter(|i| lib.sound[***i].2.is_missing()).count();
        let p = new_plan();
        let now = p.needed(window);
        plan = Some(p);
        needed.retain(|x| now.contains(x));
        used.retain(|x, _| now.contains(x));
        if hurry.is_some() && all_names.iter().any(|x| now.contains(x) && !real_names.contains_key(x)) {
            functions::find_sounds(&all_names).unwrap_or_else(die);
        }
    }
    // a new soundfont makes the old mixes out of date
    if !fonts::is_here(&needed) {
        fonts::ensure(&needed).unwrap_or_else(die);
        plan = None
    }
    let used: Vec<(String, assets::Clip)> =
        used.values().collect::<BTreeSet<_>>().into_iter().map(|i| (lib.sound[*i].0.clone(), lib.sound[*i].2.clone())).collect();
    let to_compute: Vec<(&str, u64)> = used.iter().filter_map(|(name, x)| Some((name.as_str(), x.not_computed()?))).collect();
    if !to_compute.is_empty() && !has_run {
        run_script();
    }
    for (i, (name, k)) in to_compute.iter().enumerate() {
        host::report(i, to_compute.len(), name);
        if let Err(e) = interp::lazy::compute(*k) {
            if is_eager {
                die(e)
            }
            host::start_over(song)
        }
    }
    host::report(0, 0, "");
    for r in par_map(&used, |_, (name, x)| assets::prepare(x, name)) {
        r.unwrap_or_else(die)
    }
    host::wait_if_wanted();
    let t2 = t0.elapsed();
    if let Some(within) = analyze {
        let set_up = format!("{cps} {} {:?}", ending.song, assets::build_time());
        let hash = |start: u64, h: &[mixer::Event]| {
            h.iter().fold(assets::hash_key(start, set_up.as_bytes()), |k, x| assets::hash_key(k, params::to_line(x).as_bytes()))
        };
        // the whole song, with what the score does to its output. The text of the score counts too, because that is where this is written
        let whole = hash(song, &l);
        let mix = analyze::recall(whole, || {
            let (o, _, _) = new_plan().render(fonts::sound_dir(), None);
            let (mut o, _) = ending.finish(o, &webaudio::Master::get()).unwrap_or_else(die);
            o.resize(ending.song);
            o
        });
        let (mut keys, began) = (vec![whole], t0.elapsed());
        let mut sounds = vec![];
        for g in l.iter().map(|x| name(&x.2)).collect::<BTreeSet<_>>() {
            let h: Vec<_> = l.iter().filter(|x| name(&x.2) == g).cloned().collect();
            let k = hash(0xcbf29ce484222325, &h);
            // In the browser a render that is asked for meanwhile has to wait, so stop now and then. The next run goes on from here
            if host::WASM && !analyze::is_known(k) && (t0.elapsed() - began).as_secs() >= 2 {
                return write("cache/analysis", "more");
            }
            let x = analyze::recall(k, || mixer::stem(fonts::sound_dir(), &h, cps, ending.song, mixer::NOT_KEPT).unwrap_or_else(die));
            keys.push(k);
            sounds.push((g, x))
        }
        analyze::tidy(&keys);
        let t = analyze::report(&mix, &sounds, nbar as usize, 1.0 / cps, within).unwrap_or_else(die);
        // the browser version cannot print
        return if host::WASM { write("cache/analysis", t) } else { println!("{t}") };
    }
    if let Some(d) = opt("--stem") {
        fs::create_dir_all(&d).unwrap_or_else(|e| die(format!("cannot create {d}: {e}")));
        let mut stems = vec![];
        for g in l.iter().map(|x| name(&x.2)).collect::<BTreeSet<_>>() {
            let h: Vec<_> = l.iter().filter(|x| name(&x.2) == g).cloned().collect();
            let o = mixer::stem(fonts::sound_dir(), &h, cps, ending.limit(), &format!("cache/stem_{g}")).unwrap_or_else(die);
            let (o, _) = ending.finish(o, &webaudio::Master::none()).unwrap_or_else(die);
            let path = format!("{d}/{g}.wav");
            wav(&path, &o);
            stems.push((path, o.len()))
        }
        // all of them as long as the longest, so that they line up at the end too
        let longest = stems.iter().map(|x| x.1).max().unwrap_or(0);
        for (path, _) in stems.iter().filter(|x| x.1 < longest) {
            lengthen(path, longest).unwrap_or_else(|e| die(format!("cannot write {path}: {e}")))
        }
        if dst == "-" {
            return eprintln!("wrote the stems to {d}");
        }
    }
    let (o, changed, left) = plan.unwrap_or_else(new_plan).render(fonts::sound_dir(), window);
    let (o, is_cut) = ending.finish(o, &webaudio::Master::get()).unwrap_or_else(die);
    let t3 = t0.elapsed();
    wav(dst, &o);
    let f = |a: std::time::Duration, b: std::time::Duration| (b - a).as_secs_f32();
    eprintln!(
        "{nbar} bars, {} notes, {} rendered{}{}, {:.1} s of tail{}  (score {:.2} s, samples {:.2} s, audio {:.2} s, total {:.2} s)",
        l.len(),
        changed.min(l.len()),
        if left > 0 { format!(", {left} left") } else { String::new() },
        if to_come > 0 { format!(", {to_come} sounds to come") } else { String::new() },
        (o.len() - ending.song) as f32 / SR as f32,
        if is_cut { ", cut while it still sounds (--tail sets the length)" } else { "" },
        t1.as_secs_f32(),
        f(t1, t2),
        f(t2, t3),
        t0.elapsed().as_secs_f32()
    );
}
