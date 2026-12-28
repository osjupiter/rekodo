//! Soundfonts (gm_...). They come from the same place Strudel uses, and are kept in sound_dir/ as 48 kHz 32-bit floats, listed in index.txt
use crate::{assets, decode, dsp::SR, host, par_map};
use std::{collections::BTreeSet, fs};

/// Where the soundfonts are kept. A `sozai` folder left by an older version is used as it is
pub fn sound_dir() -> &'static str {
    if !fs::exists("sounds").unwrap_or(false) && fs::exists("sozai/index.txt").unwrap_or(false) { "sozai" } else { "sounds" }
}
/// The names in index.txt, in lower case
pub fn on_hand() -> BTreeSet<String> {
    let t = fs::read_to_string(format!("{}/index.txt", sound_dir())).unwrap_or_default();
    t.lines().filter_map(|l| l.split(' ').next()).filter(|x| !x.is_empty()).map(|x| x.to_lowercase()).collect()
}
pub fn is_here(needed: &BTreeSet<String>) -> bool {
    needed.is_subset(&on_hand())
}
/// Downloads the ones that are not here yet
pub fn ensure(needed: &BTreeSet<String>) -> Result<(), String> {
    let missing = || -> Vec<String> { needed.difference(&on_hand()).cloned().collect() };
    let n = missing();
    if n.is_empty() {
        return Ok(());
    }
    if host::WASM {
        n.iter().for_each(|x| host::want(&["font", x]));
        return Ok(());
    }
    let unknown: Vec<&str> = n.iter().filter(|x| file_of(x).is_none()).map(|x| x.as_str()).collect();
    if !unknown.is_empty() {
        return Err(format!("unknown sound: {} (add it with samples, or check the name)", unknown.join(" ")));
    }
    eprintln!("downloading: {}", n.join(" "));
    let error = |e: std::io::Error| format!("cannot write to {}: {e}", sound_dir());
    fs::create_dir_all("cache").and_then(|_| fs::create_dir_all(sound_dir())).map_err(error)?;
    // one run at a time. Another one may have got some of them by now
    let lock = fs::File::create("cache/fetch.lock").map_err(error)?;
    lock.lock().map_err(error)?;
    let n = missing();
    let mut lines = String::new();
    for l in par_map(&n, |_, x| font(x)) {
        lines += &l?
    }
    let index = format!("{}/index.txt", sound_dir());
    let old = fs::read_to_string(&index).unwrap_or_default();
    let old: String = old.lines().filter(|l| !l.trim().is_empty()).map(|l| format!("{l}\n")).collect();
    let t = assets::temp_path(&index);
    fs::write(&t, old + &lines).and_then(|_| fs::rename(t, index)).map_err(error)
}
/// The file for a name. gm_piano:3 is the third variation in the list
fn file_of(id: &str) -> Option<&'static str> {
    let (name, number) = id.split_once(':').unwrap_or((id, "0"));
    let start = format!("{name}: [");
    let t = include_str!("../gm.mjs").lines().map(|l| l.trim()).skip_while(|l| !l.starts_with(&start));
    let files: Vec<&str> = t
        .take_while({
            let mut open = true;
            move |l| std::mem::replace(&mut open, !l.starts_with(']') && !l.ends_with("],"))
        })
        .filter(|l| !l.starts_with("//"))
        .filter_map(|l| l.strip_prefix(&start).unwrap_or(l).trim().strip_prefix('\'')?.split('\'').next())
        .collect();
    files.get((number.parse::<f64>().unwrap_or(0.0) as i64).checked_rem_euclid(files.len() as i64)? as usize).copied()
}
/// Gets one soundfont. Returns its lines for index.txt: "name kind low high base loop_start loop_end channels file" (loop points in seconds)
fn font(id: &str) -> Result<String, String> {
    let file = file_of(id).ok_or(format!("unknown sound: {id}"))?;
    let t = assets::fetch_url(&format!("https://raw.githubusercontent.com/felixroos/webaudiofontdata/master/sound/{file}.js"))?;
    let t = String::from_utf8_lossy(&t);
    let bad = || format!("{id}: unknown soundfont format");
    let mut lines = String::new();
    for (i, zone) in t.split_once("zones").ok_or_else(bad)?.1.split('{').skip(1).enumerate() {
        let number = |k: &str| {
            let v = field(zone, k)?;
            v[..v.find(|c: char| !matches!(c, '0'..='9' | '.' | '-')).unwrap_or(v.len())].parse::<f64>().ok()
        };
        let get = |k: &str| number(k).ok_or_else(bad);
        let sound = field(zone, "file").and_then(|x| x.strip_prefix('\'')?.split('\'').next()).ok_or_else(bad)?;
        let a = assets::b64(sound.as_bytes()).and_then(|b| decode::read(&b)).ok_or(format!("{id}: cannot read the recording"))?;
        let ch: Vec<Vec<f32>> = a.ch.iter().map(|x| decode::resample(x, a.rate, SR as u32)).collect();
        let bytes: Vec<u8> = (0..ch[0].len()).flat_map(|i| ch.iter().flat_map(move |x| x[i].to_le_bytes())).collect();
        let name = format!("{}_{i}.f32", id.replace(':', "_"));
        fs::write(format!("{}/{name}", sound_dir()), bytes).map_err(|e| format!("cannot write to {}: {e}", sound_dir()))?;
        let (rate, start, end) = (get("sampleRate")?, get("loopStart")?, get("loopEnd")?);
        let (start, end) = if 1.0 < start && start < end { (start / rate, end / rate) } else { (0.0, 0.0) };
        let base = (get("originalPitch")? - 100.0 * get("coarseTune")? - get("fineTune")?) / 100.0;
        lines += &format!("{id} font {} {} {base} {start} {end} {} {name}\n", get("keyRangeLow")?, get("keyRangeHigh")?, ch.len())
    }
    if lines.is_empty() { Err(bad()) } else { Ok(lines) }
}
/// What comes after "key:" in a line of JavaScript
fn field<'a>(t: &'a str, key: &str) -> Option<&'a str> {
    t.match_indices(key).find_map(|(i, _)| {
        let whole = !t[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        t[i + key.len()..].trim_start().strip_prefix(':').filter(|_| whole).map(|x| x.trim_start())
    })
}
