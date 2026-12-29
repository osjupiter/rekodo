//! Reads the recordings of a score. Once decoded to 48 kHz they stay in cache/decoded
use crate::host::{self, WASM};
use crate::{decode, dsp::*};
use std::{fs, sync::Arc};
#[derive(Clone)]
pub struct Clip {
    pub hash_key: u64,
    pub p: String,
    pub frame: usize,
} // frame = length of one frame for a wavetable, 0 for a plain recording
pub fn hash_key(h: u64, b: &[u8]) -> u64 {
    b.iter().fold(h, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}
/// From the place written in the score. For https:// only the name is kept, and the file is downloaded when it is needed
pub fn open(p: &str) -> Result<Clip, String> {
    if let Some(k) = p.strip_prefix("blob:") {
        Ok(Clip { hash_key: u64::from_str_radix(k, 16).map_err(|_| format!("unknown address {p}"))?, p: p.into(), frame: 0 })
    } else if let Some(d) = p.strip_prefix("data:") {
        let (h, d) = d.split_once(',').ok_or("malformed data: URI")?;
        open(&add_blob(&if h.ends_with(";base64") {
            b64(d.as_bytes()).ok_or("cannot decode the base64 in a data: URI")?
        } else {
            d.bytes().collect()
        })?)
    } else if p.starts_with("http") {
        Ok(Clip { hash_key: hash_key(0xcbf29ce484222325, p.as_bytes()), p: p.into(), frame: 0 })
    } else {
        open_local(p)
    }
}
impl Clip {
    pub fn as_wavetable(mut self, frame: usize) -> Clip {
        self.frame = frame;
        self.hash_key = hash_key(self.hash_key, format!("|{frame}").as_bytes());
        self
    }
    pub fn is_missing(&self) -> bool {
        is_clip_missing(self.hash_key)
    }
    /// The number of a sound that the score has not computed yet (see lazy.rs)
    pub fn not_computed(&self) -> Option<u64> {
        let k = u64::from_str_radix(self.p.strip_prefix("blob:")?, 16).ok()?;
        (self.is_missing() && fs::metadata(fetch_path(k)).is_err()).then_some(k)
    }
}
/// Downloads a file. Once downloaded it stays in cache/downloads
pub fn want_url(u: &str) {
    host::want(&["fetch", &fetch_path(hash_key(0xcbf29ce484222325, u.as_bytes())), u, ""])
}
/// Is it here already?
pub fn is_cached(u: &str) -> bool {
    fs::metadata(fetch_path(hash_key(0xcbf29ce484222325, u.as_bytes()))).is_ok()
}
pub fn fetch_url(u: &str) -> Result<Vec<u8>, String> {
    let q = format!("cache/downloads/{:016x}", hash_key(0xcbf29ce484222325, u.as_bytes()));
    if let Ok(b) = fs::read(&q) {
        return Ok(b);
    }
    fs::create_dir_all("cache/downloads").unwrap();
    if WASM {
        host::want(&["fetch", &q, u, ""]);
        host::wait()
    }
    let t = temp_path(&q);
    let o = std::process::Command::new("curl")
        .args(["-sfL", "--retry", "2", "-o", &t, "--", &u.replace('#', "%23").replace(' ', "%20")])
        .status()
        .map_err(|_| "curl is needed to download sounds".to_string())?;
    if !o.success() {
        return Err(format!("cannot download {u}"));
    }
    let b = fs::read(&t).map_err(|e| e.to_string())?;
    fs::rename(t, q).unwrap();
    Ok(b)
}
/// Downloads only a range ("bytes=0-99"). This is cached too
pub fn fetch_range(u: &str, range: Option<&str>) -> Result<Vec<u8>, String> {
    let Some(h) = range else { return fetch_url(u) };
    let q = fetch_path(hash_key(0xcbf29ce484222325, format!("{u} {h}").as_bytes()));
    if let Ok(b) = fs::read(&q) {
        return Ok(b);
    }
    fs::create_dir_all("cache/downloads").unwrap();
    let t = temp_path(&q);
    let r = h
        .strip_prefix("bytes=")
        .filter(|x| x.bytes().all(|c| c.is_ascii_digit() || c == b'-'))
        .ok_or(format!("cannot read the Range {h}"))?;
    if WASM {
        host::want(&["fetch", &q, u, h]);
        host::wait()
    }
    let o = std::process::Command::new("curl")
        .args(["-sfL", "--retry", "2", "-r", r, "-o", &t, "--", &u.replace('#', "%23").replace(' ', "%20")])
        .status()
        .map_err(|_| "curl is needed to download sounds".to_string())?;
    if !o.success() {
        return Err(format!("cannot download {u}"));
    }
    let b = fs::read(&t).map_err(|e| e.to_string())?;
    fs::rename(t, q).unwrap();
    Ok(b)
}
fn fetch_path(k: u64) -> String {
    format!("cache/downloads/{k:016x}")
}
/// An audio file made inside the score. Its name comes from its contents
pub fn add_blob(b: &[u8]) -> Result<String, String> {
    let k = hash_key(0xcbf29ce484222325, b);
    let q = fetch_path(k);
    if fs::metadata(&q).is_ok_and(|m| m.len() == b.len() as u64) {
        return Ok(format!("blob:{k:016x}"));
    }
    fs::create_dir_all("cache/downloads").unwrap();
    let t = temp_path(&q);
    fs::write(&t, b).and_then(|_| fs::rename(t, q)).map_err(|e| e.to_string())?;
    NEW_BLOB.set(Some(k));
    Ok(format!("blob:{k:016x}"))
}
thread_local!(pub static NEW_BLOB: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) }); // the last one that was not here before
/// Gives a file made by add_blob another name. Keeps the old one too if it was here before
pub fn rename_blob(from: u64, to: u64) -> Result<(), String> {
    let (a, b) = (fetch_path(from), fetch_path(to));
    if NEW_BLOB.take() == Some(from) { fs::rename(a, b) } else { fs::copy(a, b).map(|_| ()) }.map_err(|e| e.to_string())
}
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn b64(s: &[u8]) -> Option<Vec<u8>> {
    let mut t = [255u8; 256];
    for (i, c) in B64.iter().enumerate() {
        t[*c as usize] = i as u8
    }
    let mut o = Vec::with_capacity(s.len() / 4 * 3);
    let (mut a, mut n) = (0u32, 0);
    for c in s.iter().filter(|c| !c.is_ascii_whitespace() && **c != b'=') {
        let v = t[*c as usize];
        if v == 255 {
            return None;
        }
        a = a << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((a >> n) as u8)
        }
    }
    Some(o)
}
pub fn b64_encode(b: &[u8]) -> String {
    let mut o = String::new();
    for c in b.chunks(3) {
        let a = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            o.push(if i <= c.len() { B64[(a >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        }
    }
    o
}
/// A key from the file name, size and date. A replaced file gets a new key
pub fn open_local(p: &str) -> Result<Clip, String> {
    if WASM {
        // files in the browser's memory have no date, so the contents make the key
        let b = fs::read(p).map_err(|_| format!("audio file {p} not found"))?;
        return Ok(Clip { hash_key: hash_key(hash_key(0xcbf29ce484222325, p.as_bytes()), &b), p: p.into(), frame: 0 });
    }
    let m = fs::metadata(p).map_err(|_| format!("audio file {p} not found"))?;
    Ok(Clip {
        hash_key: hash_key(0xcbf29ce484222325, format!("{p} {} {:?}", m.len(), m.modified().ok()).as_bytes()),
        p: p.into(),
        frame: 0,
    })
}
/// Decodes an audio file to samples at sr per second. This is cached too
pub fn decode(b: &[u8], sr: usize) -> Result<Vec<Vec<f32>>, String> {
    let q = clip_path(hash_key(hash_key(0xcbf29ce484222325, b), format!("|{sr}").as_bytes()));
    let w = match fs::read(&q) {
        Ok(w) => w,
        Err(_) => {
            let p = fetch_path(u64::from_str_radix(&add_blob(b)?[5..], 16).unwrap());
            if WASM {
                host::want(&["decode", &q, &p, &sr.to_string()]);
                host::wait()
            }
            store(&p, sr, &q)?;
            fs::read(&q).map_err(|e| e.to_string())?
        }
    };
    let d: Vec<f32> = w[4..].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let n = d.len() / w[0].max(1) as usize;
    Ok(d.chunks_exact(n.max(1)).map(|c| c.to_vec()).collect())
}
/// Get a recording ready to play. `label` is what the score calls it, for error messages
pub fn prepare(x: &Clip, label: &str) -> Result<(), String> {
    let q = clip_path(x.hash_key);
    if fs::metadata(&q).is_ok() {
        return Ok(());
    }
    if WASM && x.p.starts_with("http") {
        host::want(&["decode", &q, &x.p, if x.frame > 0 { "0" } else { "48000" }, label]);
        return Ok(());
    }
    let p = &if let Some(k) = x.p.strip_prefix("blob:") {
        format!("cache/downloads/{k}")
    } else if x.p.starts_with("http") {
        fetch_url(&x.p)?;
        format!("cache/downloads/{:016x}", hash_key(0xcbf29ce484222325, x.p.as_bytes()))
    } else {
        x.p.clone()
    };
    let rate = if x.frame > 0 { 0 } else { SR }; // wavetables are read at their own rate
    if WASM {
        host::want(&["decode", &q, p, &rate.to_string(), label]);
        return Ok(());
    }
    store(p, rate, &q)
        .map_err(|e| if x.p.starts_with("blob:") { format!("cannot read the recording \"{label}\"") } else { e.replace(p, &x.p) })
}
/// Decodes the file p and stores it as q: the number of channels in 4 bytes, then each channel as 32-bit floats. A rate of 0 keeps the one in the file
fn store(p: &str, rate: usize, q: &str) -> Result<(), String> {
    let b = fs::read(p).map_err(|e| format!("cannot read audio file {p}: {e}"))?;
    let a = decode::read(&b).map_or_else(|| ffmpeg(p), Ok)?;
    let mut o = vec![a.ch.len() as u8, 0, 0, 0];
    for x in &a.ch {
        let x = if rate == 0 { x.clone() } else { decode::resample(x, a.rate, rate as u32) };
        o.extend(x.iter().flat_map(|x| x.to_le_bytes()))
    }
    fs::create_dir_all("cache/decoded").unwrap();
    let t = temp_path(q);
    fs::write(&t, o).unwrap();
    fs::rename(t, q).unwrap();
    Ok(())
}
/// Formats that rekodo doesn't read itself can still be read if ffmpeg happens to be here
fn ffmpeg(p: &str) -> Result<decode::Audio, String> {
    let o = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i", p, "-af", "aformat=sample_fmts=flt:channel_layouts=mono|stereo", "-c:a", "pcm_f32le", "-f", "wav", "-"])
        .output()
        .map_err(|_| {
            format!("cannot read audio file {p}. It is damaged, or in a format that needs ffmpeg. rekodo itself reads WAV, FLAC, MP3 and Ogg Vorbis")
        })?;
    decode::read(&o.stdout)
        .filter(|_| o.status.success())
        .ok_or_else(|| format!("cannot read audio file {p}: {}", String::from_utf8_lossy(&o.stderr).trim()))
}
/// Name for a file that is still being written. Safe when several runs overlap
pub fn temp_path(q: &str) -> String {
    if WASM { format!("{q}.part") } else { format!("{q}.{}.{:?}", std::process::id(), std::thread::current().id()) }
}
fn clip_path(k: u64) -> String {
    format!("cache/decoded/{k:016x}")
}
pub fn is_clip_missing(k: u64) -> bool {
    fs::metadata(clip_path(k)).is_err()
}
/// When this program was built. What another build has computed may sound different, so it is not used again
pub fn build_time() -> Option<std::time::SystemTime> {
    static TIME: std::sync::OnceLock<Option<std::time::SystemTime>> = std::sync::OnceLock::new();
    *TIME.get_or_init(|| std::env::current_exe().and_then(fs::metadata).and_then(|x| x.modified()).ok())
}
pub fn load_clip(k: u64) -> Option<[Arc<Vec<f32>>; 2]> {
    let b = fs::read(clip_path(k)).ok()?;
    let d: Vec<f32> = b[4..].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    if b[0] == 1 {
        let a = Arc::new(d);
        Some([a.clone(), a])
    } else {
        let r = Arc::new(d[d.len() / 2..].to_vec());
        let mut d = d;
        d.truncate(r.len());
        Some([Arc::new(d), r])
    }
}
