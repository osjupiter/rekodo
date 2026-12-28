//! Reads audio files: WAV and FLAC here, MP3 in mp3.rs and Ogg Vorbis in vorbis.rs. Also converts the sample rate
use std::f64::consts::PI;

pub struct Audio {
    pub rate: u32,
    pub ch: Vec<Vec<f32>>,
}
/// Longer than this (about six hours) is taken for a damaged file
pub const LONGEST: usize = 1 << 30;

/// None if the file is damaged or in a format that is not read here
pub fn read(b: &[u8]) -> Option<Audio> {
    let a = match b {
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => wav(b),
        [b'f', b'L', b'a', b'C', ..] => flac(b),
        [b'O', b'g', b'g', b'S', ..] => crate::vorbis::read(b),
        [0, 0, 0, _, b'f', b't', b'y', b'p', ..] => None, // MP4, which can hold bytes that look like MP3
        _ => crate::mp3::read(b),
    }?;
    ((1..=768000).contains(&a.rate) && a.ch.first().is_some_and(|x| !x.is_empty())).then(|| to_stereo(a))
}

/// More than two channels are mixed down to two: the middle and the ones at the back go to both sides, or to their own side, 3 dB softer
fn to_stereo(a: Audio) -> Audio {
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    // the usual order: front left and right, center, low, then back and side pairs
    let k: &[[f32; 2]] = match a.ch.len() {
        0..=2 => return a,
        3 => &[[1.0, 0.0], [0.0, 1.0], [H, H]],
        4 => &[[1.0, 0.0], [0.0, 1.0], [H, 0.0], [0.0, H]],
        5 => &[[1.0, 0.0], [0.0, 1.0], [H, H], [H, 0.0], [0.0, H]],
        6 => &[[1.0, 0.0], [0.0, 1.0], [H, H], [0.0, 0.0], [H, 0.0], [0.0, H]],
        7 => &[[1.0, 0.0], [0.0, 1.0], [H, H], [0.0, 0.0], [0.5, 0.5], [H, 0.0], [0.0, H]],
        _ => &[[1.0, 0.0], [0.0, 1.0], [H, H], [0.0, 0.0], [H, 0.0], [0.0, H], [H, 0.0], [0.0, H]],
    };
    let mut o = vec![vec![0.0; a.ch[0].len()]; 2];
    for (x, k) in a.ch.iter().zip(k) {
        for (o, k) in o.iter_mut().zip(k) {
            o.iter_mut().zip(x).for_each(|(o, x)| *o += x * k)
        }
    }
    Audio { rate: a.rate, ch: o }
}

fn le(b: &[u8], i: usize, n: usize) -> Option<usize> {
    Some(b.get(i..i + n)?.iter().rev().fold(0, |a, x| a << 8 | *x as usize))
}
fn wav(b: &[u8]) -> Option<Audio> {
    let (mut i, mut format) = (12, None);
    loop {
        let (id, size) = (b.get(i..i + 4)?, le(b, i + 4, 4)?);
        i += 8;
        if id == b"fmt " {
            let mut kind = le(b, i, 2)?;
            if kind == 0xfffe && size >= 26 {
                kind = le(b, i + 24, 2)? // the extended header holds the real kind
            }
            format = Some((kind, le(b, i + 2, 2)?, le(b, i + 4, 4)?, le(b, i + 12, 2)?, le(b, i + 14, 2)?))
        } else if id == b"data" {
            let (kind, ch, rate, block, bits) = format?;
            // files written to a pipe don't know their size, so take what is there
            let d = &b[i..if size == 0 { b.len() } else { b.len().min(i.saturating_add(size)) }];
            if kind == 0x55 {
                return crate::mp3::read(d);
            }
            let bytes = bits.div_ceil(8);
            if ch == 0 || block != ch * bytes {
                return None;
            }
            let get: fn(&[u8]) -> f32 = match (kind, bytes) {
                (1, 1) => |x| (x[0] as f32 - 128.0) / 128.0,
                (1, 2) => |x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.0,
                (1, 3) => |x| i32::from_le_bytes([0, x[0], x[1], x[2]]) as f32 / 2147483648.0,
                (1, 4) => |x| i32::from_le_bytes([x[0], x[1], x[2], x[3]]) as f32 / 2147483648.0,
                (3, 4) => |x| f32::from_le_bytes([x[0], x[1], x[2], x[3]]),
                (3, 8) => |x| f64::from_le_bytes(x.try_into().unwrap()) as f32,
                (6, 1) => |x| a_law(x[0]) as f32 / 32768.0,
                (7, 1) => |x| mu_law(x[0]) as f32 / 32768.0,
                _ => return None,
            };
            let clean = |x: f32| if x.is_finite() { x } else { 0.0 };
            let ch = (0..ch).map(|c| d.chunks_exact(block).map(|f| clean(get(&f[c * bytes..(c + 1) * bytes]))).collect()).collect();
            return Some(Audio { rate: rate as u32, ch });
        }
        i = i.checked_add(size + (size & 1))?
    }
}
fn a_law(x: u8) -> i32 {
    let x = x ^ 0x55;
    let (e, m) = ((x >> 4 & 7) as i32, (x & 15) as i32);
    let v = if e == 0 { m << 4 | 8 } else { (m << 4 | 0x108) << (e - 1) };
    if x & 128 != 0 { v } else { -v }
}
fn mu_law(x: u8) -> i32 {
    let x = !x;
    let v = (((x & 15) as i32) << 3 | 0x84) << (x >> 4 & 7);
    if x & 128 != 0 { 0x84 - v } else { v - 0x84 }
}

/// Bits, most significant first
struct Bits<'a> {
    b: &'a [u8],
    pos: usize,
}
impl Bits<'_> {
    /// The next bits at the top of the number, 57 or more. 0 past the end
    fn peek(&self) -> u64 {
        let i = self.pos >> 3;
        let w = match self.b.get(i..i + 8) {
            Some(x) => u64::from_be_bytes(x.try_into().unwrap()),
            None => (0..8).fold(0, |w, k| w << 8 | self.b.get(i + k).copied().unwrap_or(0) as u64),
        };
        w << (self.pos & 7)
    }
    fn get(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        let v = self.peek() >> (64 - n);
        self.pos += n as usize;
        (self.pos <= self.b.len() * 8).then_some(v as u32)
    }
    fn signed(&mut self, n: u32) -> Option<i64> {
        if n == 0 {
            return Some(0);
        }
        // 33 bits in the side channel of 32-bit files
        let v = (self.peek() as i64) >> (64 - n);
        self.pos += n as usize;
        (self.pos <= self.b.len() * 8).then_some(v)
    }
    /// Counts zeros up to the next one
    fn unary(&mut self) -> Option<u32> {
        let mut n = 0;
        loop {
            let z = self.peek().leading_zeros().min(56);
            n += z;
            self.pos += z as usize;
            if z < 56 {
                self.pos += 1;
                return (self.pos <= self.b.len() * 8).then_some(n);
            }
            if self.pos >= self.b.len() * 8 {
                return None;
            }
        }
    }
}
/// FLAC, as in RFC 9639
fn flac(b: &[u8]) -> Option<Audio> {
    let mut i = 4;
    let info = b.get(8..8 + 18)?;
    let rate = u32::from_be_bytes([0, info[10], info[11], info[12]]) >> 4;
    let (channels, bits) = ((info[12] >> 1 & 7) as usize + 1, ((info[12] & 1) << 4 | info[13] >> 4) as u32 + 1);
    loop {
        let h = b.get(i..i + 4)?;
        i += 4 + u32::from_be_bytes([0, h[1], h[2], h[3]]) as usize;
        if h[0] & 128 != 0 {
            break;
        }
    }
    let mut bs = Bits { b, pos: i * 8 };
    let mut o: Vec<Vec<f32>> = vec![vec![]; channels];
    // a damaged frame ends the file there. What came before it is kept
    while o[0].len() < LONGEST
        && let Some(x) = flac_frame(&mut bs, channels, bits)
    {
        let k = 1.0 / (1u64 << (x.1 - 1)) as f32;
        o.iter_mut().zip(x.0).for_each(|(o, x)| o.extend(x.iter().map(|x| *x as f32 * k)))
    }
    Some(Audio { rate, ch: o })
}
fn flac_frame(bs: &mut Bits, channels: usize, file_bits: u32) -> Option<(Vec<Vec<i64>>, u32)> {
    if bs.get(15)? != 0x7ffc {
        return None;
    }
    bs.get(1)?;
    let (size, rate, kind, bits) = (bs.get(4)?, bs.get(4)?, bs.get(4)? as usize, bs.get(3)?);
    bs.get(1)?;
    // the frame number, written like a UTF-8 character
    let extra = (bs.get(8)? as u8).leading_ones();
    bs.pos += extra.saturating_sub(1) as usize * 8;
    let n = match size {
        1 => 192,
        2..=5 => 144 << size,
        6 => bs.get(8)? + 1,
        7 => bs.get(16)? + 1,
        8.. => 1 << size,
        _ => return None,
    } as usize;
    bs.get(match rate {
        12 => 8,
        13 | 14 => 16,
        _ => 0,
    })?;
    bs.get(8)?;
    let bits = [file_bits, 8, 12, file_bits, 16, 20, 24, 32][bits as usize];
    if kind > 10 || channels != if kind < 8 { kind + 1 } else { 2 } {
        return None;
    }
    let mut x = vec![];
    for c in 0..channels {
        // the difference between left and right needs one more bit
        x.push(flac_channel(bs, n, bits + matches!((kind, c), (8 | 10, 1) | (9, 0)) as u32)?)
    }
    if kind >= 8 {
        let [l, r] = &mut x[..] else { return None };
        for (l, r) in l.iter_mut().zip(r) {
            (*l, *r) = match kind {
                8 => (*l, *l - *r),
                9 => (*l + *r, *r),
                _ => {
                    let m = *l << 1 | (*r & 1);
                    ((m + *r) >> 1, (m - *r) >> 1)
                }
            }
        }
    }
    bs.pos = bs.pos.next_multiple_of(8);
    bs.get(16)?;
    Some((x, bits))
}
fn flac_channel(bs: &mut Bits, n: usize, bits: u32) -> Option<Vec<i64>> {
    bs.get(1)?;
    let kind = bs.get(6)? as usize;
    let unused = if bs.get(1)? == 1 { bs.unary()? + 1 } else { 0 };
    let bits = bits.checked_sub(unused).filter(|x| *x > 0)?;
    let mut x = Vec::with_capacity(n);
    match kind {
        0 => x.resize(n, bs.signed(bits)?),
        1 => {
            for _ in 0..n {
                x.push(bs.signed(bits)?)
            }
        }
        8..=12 | 32.. => {
            let order = if kind < 32 { kind - 8 } else { kind - 31 };
            if order > n {
                return None;
            }
            for _ in 0..order {
                x.push(bs.signed(bits)?)
            }
            let (mut k, mut shift) = (vec![], 0);
            if kind < 32 {
                // fixed prediction from the last few samples
                k = [&[][..], &[1], &[2, -1], &[3, -3, 1], &[4, -6, 4, -1]][order].to_vec()
            } else {
                let size = bs.get(4)? + 1;
                shift = bs.signed(5)?;
                if size == 16 || shift < 0 {
                    return None;
                }
                for _ in 0..order {
                    k.push(bs.signed(size)?)
                }
            }
            let (wide, parts) = (bs.get(2)?, bs.get(4)?);
            if wide > 1 || n >> parts << parts != n || n >> parts < order {
                return None;
            }
            let wide = 4 + wide;
            for part in 0..1 << parts {
                let rice = bs.get(wide)?;
                let escaped = if rice == (1 << wide) - 1 { Some(bs.get(5)?) } else { None };
                for _ in if part == 0 { order } else { 0 }..n >> parts {
                    let e = match escaped {
                        Some(w) => bs.signed(w)?,
                        None => {
                            let high = bs.unary()? as i64;
                            let v = high << rice | bs.get(rice)? as i64;
                            v >> 1 ^ -(v & 1)
                        }
                    };
                    let p: i64 = k.iter().zip(x.iter().rev()).fold(0, |a: i64, (k, x)| a.wrapping_add(k.wrapping_mul(*x)));
                    x.push(e.wrapping_add(p >> shift))
                }
            }
        }
        _ => return None,
    }
    if unused > 0 {
        x.iter_mut().for_each(|x| *x <<= unused)
    }
    // damaged data can grow without end, so stay inside the range
    x.iter().all(|x| x.unsigned_abs() < 1 << 34).then_some(x)
}

/// Bessel function I0, for the Kaiser window
fn i0(x: f64) -> f64 {
    let (mut s, mut t, mut k) = (1.0, 1.0, 1.0);
    while t > s * 1e-17 {
        t *= (x / (2.0 * k)) * (x / (2.0 * k));
        s += t;
        k += 1.0
    }
    s
}
/// Converts the sample rate with a windowed sinc: 32 points (more when going down), Kaiser window with beta 9.
/// These are the settings ffmpeg uses by default, so a recording sounds the same as when ffmpeg converted it
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || x.is_empty() {
        return x.to_vec();
    }
    let gcd = |mut a: u32, mut b: u32| {
        while b > 0 {
            (a, b) = (b, a % b)
        }
        a
    };
    let g = gcd(from, to);
    let (step, phases) = ((from / g) as usize, (to / g) as usize);
    let cutoff = (to as f64 * 0.97 / from as f64).min(1.0);
    let points = ((32.0 / cutoff).ceil() as usize).next_multiple_of(2);
    let center = (points - 1) / 2;
    // odd rates would need a table for every position in between, so those are blended from 1024
    let table_size = if phases <= 1024 { phases } else { 1024 };
    let row = |p: usize| -> Vec<f64> {
        let at = p as f64 / table_size as f64;
        (0..points)
            .map(|i| {
                let t = (i as f64 - center as f64 - at) * PI * cutoff;
                let w = 2.0 * t / (cutoff * points as f64 * PI);
                (if t == 0.0 { 1.0 } else { t.sin() / t }) * i0(9.0 * (1.0 - w * w).max(0.0).sqrt())
            })
            .collect()
    };
    let norm = 1.0 / row(0).iter().sum::<f64>();
    let table: Vec<f32> = (0..=table_size).flat_map(|p| row(p).into_iter().map(|x| (x * norm) as f32)).collect();
    // both ends are continued by a mirror image
    let mut d: Vec<f32> = (0..center).rev().map(|i| x.get(i + 1).copied().unwrap_or(0.0)).collect();
    d.extend_from_slice(x);
    d.extend(x.iter().rev().chain(std::iter::repeat(&0.0)).take(points));
    let sum = |a: &[f32], p: usize| {
        let mut s = [0.0f32; 8];
        let (a, k) = (a.as_chunks::<8>(), table[p * points..(p + 1) * points].as_chunks::<8>());
        for (a, k) in a.0.iter().zip(k.0) {
            for i in 0..8 {
                s[i] += a[i] * k[i]
            }
        }
        s.iter().sum::<f32>() + a.1.iter().zip(k.1).map(|(a, k)| a * k).sum::<f32>()
    };
    let n = (x.len() as u64 * phases as u64).div_ceil(step as u64) as usize;
    (0..n)
        .map(|i| {
            let t = i as u64 * step as u64;
            let (at, p) = ((t / phases as u64) as usize, (t % phases as u64) as usize);
            let a = &d[at..at + points];
            if table_size == phases {
                sum(a, p)
            } else {
                let p = p as f32 * table_size as f32 / phases as f32;
                let (q, f) = (p as usize, p.fract());
                sum(a, q) * (1.0 - f) + sum(a, q + 1) * f
            }
        })
        .collect()
}

/// Compares with ffmpeg, and tries damaged files. Run by tests/decode.sh, which makes the files
#[cfg(test)]
mod tests {
    use super::*;
    fn files() -> Vec<(String, Vec<u8>)> {
        let Ok(d) = std::env::var("REKODO_AUDIO") else { return vec![] };
        let mut o: Vec<_> = std::fs::read_dir(d).unwrap().map(|x| x.unwrap().path().to_str().unwrap().to_string()).collect();
        o.sort();
        o.into_iter().filter(|p| !p.ends_with(".f32")).map(|p| (p.clone(), std::fs::read(p).unwrap())).collect()
    }
    /// The .f32 file next to each one is what ffmpeg makes of it at 48 kHz, as a WAV file
    #[test]
    fn same_as_ffmpeg() {
        let mut bad = 0;
        for (p, b) in files() {
            let name = p.rsplit('/').next().unwrap();
            let Some(want) = std::fs::read(p.clone() + ".f32").ok().and_then(|b| wav(&b)).map(|a| a.ch).filter(|x| !x[0].is_empty()) else {
                println!("{name:<28} ffmpeg cannot read this. {} samples here", read(&b).map_or(0, |a| a.ch[0].len()));
                continue;
            };
            let Some(a) = read(&b) else {
                println!("{name:<28} FAIL: not read");
                bad += 1;
                continue;
            };
            let x: Vec<Vec<f32>> = a.ch.iter().map(|x| resample(x, a.rate, 48000)).collect();
            let (n, m) = (x[0].len(), want[0].len());
            let (mut top, mut sum, mut place) = (0.0f64, 0.0f64, 0);
            for i in 0..n.min(m) {
                for c in 0..x.len() {
                    let d = (x[c][i] - want[c][i]) as f64;
                    if d.abs() > top {
                        (top, place) = (d.abs(), i)
                    }
                    sum += d * d
                }
            }
            let db = |x: f64| 20.0 * x.max(1e-10).log10();
            let ok = n.abs_diff(m) <= 1 && db(top) < -80.0;
            bad += !ok as usize;
            println!(
                "{name:<28} {} Hz, {} ch, {n} samples (ffmpeg {:+}), largest difference {:.1} dB at {place}, average {:.1} dB  {}",
                a.rate,
                a.ch.len(),
                m as i64 - n as i64,
                db(top),
                db((sum / (n.min(m).max(1) * x.len()) as f64).sqrt()),
                if ok { "pass" } else { "FAIL" }
            )
        }
        assert_eq!(bad, 0)
    }
    /// Damaged files may give wrong sound or none, but never a crash
    #[test]
    fn damaged_files() {
        let rounds = std::env::var("REKODO_ROUNDS").ok().and_then(|x| x.parse().ok()).unwrap_or(40);
        let files = files();
        let n: usize = crate::par_map(&files, |k, (_, b)| {
            let mut seed = k as u64 + 1;
            let mut random = |n: usize| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed % n.max(1) as u64) as usize
            };
            for round in 0..rounds {
                let mut x = b[..b.len().min(60000)].to_vec();
                match round % 4 {
                    0 => x.truncate(random(b.len().min(60000))),
                    1 => drop(x.drain(random(b.len().min(3000))..).take(random(3000))),
                    _ => {
                        // mostly near the start, where the headers are
                        for _ in 0..=random(12) {
                            let i = if random(3) > 0 { random(x.len().min(6000)) } else { random(x.len()) };
                            x[i] = random(256) as u8
                        }
                    }
                }
                if let Some(a) = read(&x) {
                    resample(&a.ch[0][..a.ch[0].len().min(2000)], a.rate, 48000);
                }
            }
            rounds
        })
        .iter()
        .sum();
        println!("{n} damaged files, no crash: pass")
    }
}
