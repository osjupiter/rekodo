//! 譜面の録音を読む。一度48kHzにほどいたら cache/oto に取っておく
use crate::oto::*;
use crate::soto::{self, WASM};
use std::{fs, sync::Arc};
#[derive(Clone)]
pub struct Rok {
    pub kagi: u64,
    pub p: String,
    pub koma: usize,
} // koma = 波形の表なら1こまの長さ、ふつうの録音は0
pub fn kagi(h: u64, b: &[u8]) -> u64 {
    b.iter().fold(h, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}
/// 譜面に書いてある場所から。https:// なら名前だけ覚えておいて、使うときに取ってくる
pub fn hiraku(p: &str) -> Result<Rok, String> {
    if let Some(k) = p.strip_prefix("blob:") {
        Ok(Rok { kagi: u64::from_str_radix(k, 16).map_err(|_| format!("unknown address {p}"))?, p: p.into(), koma: 0 })
    } else if let Some(d) = p.strip_prefix("data:") {
        let (h, d) = d.split_once(',').ok_or("malformed data: URI")?;
        hiraku(&oku(&if h.ends_with(";base64") {
            b64(d.as_bytes()).ok_or("cannot decode the base64 in a data: URI")?
        } else {
            d.bytes().collect()
        })?)
    } else if p.starts_with("http") {
        Ok(Rok { kagi: kagi(0xcbf29ce484222325, p.as_bytes()), p: p.into(), koma: 0 })
    } else {
        yomu(p)
    }
}
impl Rok {
    pub fn hyou(mut self, koma: usize) -> Rok {
        self.koma = koma;
        self.kagi = kagi(self.kagi, format!("|{koma}").as_bytes());
        self
    }
}
/// ネットから取ってくる。一度取ったら cache/ito に取っておく
pub fn tanomu_ito(u: &str) {
    soto::tanomu(&["ito", &ito_michi(kagi(0xcbf29ce484222325, u.as_bytes())), u, ""])
}
/// もう取ってあるか
pub fn aru(u: &str) -> bool {
    fs::metadata(ito_michi(kagi(0xcbf29ce484222325, u.as_bytes()))).is_ok()
}
pub fn ito(u: &str) -> Result<Vec<u8>, String> {
    let q = format!("cache/ito/{:016x}", kagi(0xcbf29ce484222325, u.as_bytes()));
    if let Ok(b) = fs::read(&q) {
        return Ok(b);
    }
    fs::create_dir_all("cache/ito").unwrap();
    if WASM {
        soto::tanomu(&["ito", &q, u, ""]);
        soto::matsu()
    }
    let t = kari(&q);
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
/// 決まった範囲だけ取ってくる (han = "bytes=0-99")。これも取っておく
pub fn ito_han(u: &str, han: Option<&str>) -> Result<Vec<u8>, String> {
    let Some(h) = han else { return ito(u) };
    let q = ito_michi(kagi(0xcbf29ce484222325, format!("{u} {h}").as_bytes()));
    if let Ok(b) = fs::read(&q) {
        return Ok(b);
    }
    fs::create_dir_all("cache/ito").unwrap();
    let t = kari(&q);
    let r = h
        .strip_prefix("bytes=")
        .filter(|x| x.bytes().all(|c| c.is_ascii_digit() || c == b'-'))
        .ok_or(format!("cannot read the Range {h}"))?;
    if WASM {
        soto::tanomu(&["ito", &q, u, h]);
        soto::matsu()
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
fn ito_michi(k: u64) -> String {
    format!("cache/ito/{k:016x}")
}
/// 譜面の中で作った音のファイル。中身で名前が決まる
pub fn oku(b: &[u8]) -> Result<String, String> {
    let k = kagi(0xcbf29ce484222325, b);
    let q = ito_michi(k);
    if fs::metadata(&q).is_ok_and(|m| m.len() == b.len() as u64) {
        return Ok(format!("blob:{k:016x}"));
    }
    fs::create_dir_all("cache/ito").unwrap();
    let t = kari(&q);
    fs::write(&t, b).and_then(|_| fs::rename(t, q)).map_err(|e| e.to_string())?;
    Ok(format!("blob:{k:016x}"))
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
pub fn b64_kaku(b: &[u8]) -> String {
    let mut o = String::new();
    for c in b.chunks(3) {
        let a = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            o.push(if i <= c.len() { B64[(a >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        }
    }
    o
}
/// ファイル名と中身の大きさと日付で番号をつける。差し替えたら番号も変わる
pub fn yomu(p: &str) -> Result<Rok, String> {
    if WASM {
        // ブラウザのメモリの中のファイルには日付がないので、中身で番号をつける
        let b = fs::read(p).map_err(|_| format!("audio file {p} not found"))?;
        return Ok(Rok { kagi: kagi(kagi(0xcbf29ce484222325, p.as_bytes()), &b), p: p.into(), koma: 0 });
    }
    let m = fs::metadata(p).map_err(|_| format!("audio file {p} not found"))?;
    Ok(Rok { kagi: kagi(0xcbf29ce484222325, format!("{p} {} {:?}", m.len(), m.modified().ok()).as_bytes()), p: p.into(), koma: 0 })
}
/// 音のファイルの中身を、1秒 sr こまの波形にほどく。これも取っておく
pub fn hodoku(b: &[u8], sr: usize) -> Result<Vec<Vec<f32>>, String> {
    let q = michi(kagi(kagi(0xcbf29ce484222325, b), format!("|{sr}").as_bytes()));
    let w = match fs::read(&q) {
        Ok(w) => w,
        Err(_) => {
            let p = ito_michi(u64::from_str_radix(&oku(b)?[5..], 16).unwrap());
            if WASM {
                soto::tanomu(&["oto", &q, &p, &sr.to_string()]);
                soto::matsu()
            }
            ffmpeg(&p, &format!("aresample={sr},"), &q)?;
            fs::read(&q).map_err(|e| e.to_string())?
        }
    };
    let d: Vec<f32> = w[4..].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let n = d.len() / w[0].max(1) as usize;
    Ok(d.chunks_exact(n.max(1)).map(|c| c.to_vec()).collect())
}
pub fn shiage(x: &Rok) -> Result<(), String> {
    let q = michi(x.kagi);
    if fs::metadata(&q).is_ok() {
        return Ok(());
    }
    if WASM && x.p.starts_with("http") {
        soto::tanomu(&["oto", &q, &x.p, if x.koma > 0 { "0" } else { "48000" }]);
        return Ok(());
    }
    let p = &if let Some(k) = x.p.strip_prefix("blob:") {
        format!("cache/ito/{k}")
    } else if x.p.starts_with("http") {
        ito(&x.p)?;
        format!("cache/ito/{:016x}", kagi(0xcbf29ce484222325, x.p.as_bytes()))
    } else {
        x.p.clone()
    };
    let hayasa = if x.koma > 0 { String::new() } else { format!("aresample={SR},") }; // 波形の表は速さを変えずに読む
    if WASM {
        soto::tanomu(&["oto", &q, p, if x.koma > 0 { "0" } else { "48000" }]);
        return Ok(());
    }
    ffmpeg(p, &hayasa, &q)
}
fn ffmpeg(p: &str, hayasa: &str, q: &str) -> Result<(), String> {
    let o = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-i",
            p,
            "-af",
            &format!("{hayasa}aformat=sample_fmts=flt:channel_layouts=mono|stereo"),
            "-c:a",
            "pcm_f32le",
            "-f",
            "wav",
            "-",
        ])
        .output()
        .map_err(|_| "ffmpeg is needed to read audio files".to_string())?;
    if !o.status.success() || o.stdout.len() < 44 {
        return Err(format!("cannot read audio file {p}: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    let w = o.stdout;
    let ch = w[22] as usize;
    let a = w.windows(4).position(|x| x == b"data").unwrap() + 8;
    let mut b = vec![ch as u8, 0, 0, 0];
    for c in 0..ch {
        for f in w[a..].chunks_exact(4 * ch) {
            b.extend_from_slice(&f[c * 4..c * 4 + 4])
        }
    }
    fs::create_dir_all("cache/oto").unwrap();
    let t = kari(q);
    fs::write(&t, b).unwrap();
    fs::rename(t, q).unwrap();
    Ok(())
}
/// 書きかけのファイルの名前。ほかと同時に動いてもぶつからない
pub fn kari(q: &str) -> String {
    if WASM { format!("{q}.kari") } else { format!("{q}.{}.{:?}", std::process::id(), std::thread::current().id()) }
}
fn michi(k: u64) -> String {
    format!("cache/oto/{k:016x}")
}
pub fn toru(k: u64) -> Option<[Arc<Vec<f32>>; 2]> {
    let b = fs::read(michi(k)).ok()?;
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
