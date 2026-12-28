//! Reads MP3 files (MPEG-1, 2 and 2.5 Layer III)
//! Rewritten in Rust from minimp3 <https://github.com/lieff/minimp3>, which its authors released into the public domain under CC0 1.0
#![allow(clippy::excessive_precision)] // the constants as minimp3 has them
use crate::decode::Audio;
use std::{f32::consts::SQRT_2, sync::OnceLock};

type Header = [u8; 4];
fn mpeg1(h: &Header) -> bool {
    h[1] & 8 != 0
}
fn mono(h: &Header) -> bool {
    h[3] & 0xc0 == 0xc0
}
fn channels(h: &Header) -> usize {
    if mono(h) { 1 } else { 2 }
}
fn intensity_stereo(h: &Header) -> bool {
    h[3] & 0x10 != 0
}
fn mid_side(h: &Header) -> bool {
    h[3] & 0x20 != 0
}
/// Only mid/side, without intensity stereo
fn plain_mid_side(h: &Header) -> bool {
    h[3] & 0xe0 == 0x60
}
fn free_format(h: &Header) -> bool {
    h[2] & 0xf0 == 0
}
fn header(b: &[u8], i: usize) -> Option<Header> {
    let h: Header = b.get(i..i + 4)?.try_into().ok()?;
    // sync bits, a known version, layer III, a real bit rate and a real sample rate
    (h[0] == 0xff && (h[1] & 0xf0 == 0xf0 || h[1] & 0xfe == 0xe2) && h[1] & 6 == 2 && h[2] >> 4 != 15 && h[2] >> 2 & 3 != 3).then_some(h)
}
fn same_stream(a: &Header, b: &Header) -> bool {
    (a[1] ^ b[1]) & 0xfe == 0 && (a[2] ^ b[2]) & 0x0c == 0 && free_format(a) == free_format(b)
}
fn sample_rate(h: &Header) -> u32 {
    [44100, 48000, 32000][(h[2] >> 2 & 3) as usize] >> (!mpeg1(h)) as u32 >> (h[1] & 0x10 == 0) as u32
}
fn frame_samples(h: &Header) -> usize {
    if mpeg1(h) { 1152 } else { 576 }
}
fn padding(h: &Header) -> usize {
    (h[2] >> 1 & 1) as usize
}
/// Length of a frame in bytes, without padding. Free-format frames don't carry it, so it is passed in
fn frame_bytes(h: &Header, free: usize) -> usize {
    const HALF_RATE: [[usize; 15]; 2] =
        [[0, 4, 8, 12, 16, 20, 24, 28, 32, 40, 48, 56, 64, 72, 80], [0, 16, 20, 24, 28, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160]];
    let n = frame_samples(h) * 2 * HALF_RATE[mpeg1(h) as usize][(h[2] >> 4) as usize] * 125 / sample_rate(h) as usize;
    if n == 0 { free } else { n }
}

/// Bits, most significant first. Past the end they read as 0
#[derive(Clone, Copy)]
struct Bits<'a> {
    b: &'a [u8],
    pos: usize,
}
impl Bits<'_> {
    /// The next bits at the top of the number. At least 57 of them are real
    fn peek(&self) -> u64 {
        let i = self.pos >> 3;
        let w = match self.b.get(i..i + 8) {
            Some(x) => u64::from_be_bytes(x.try_into().unwrap()),
            None => (0..8).fold(0, |w, k| w << 8 | self.b.get(i + k).copied().unwrap_or(0) as u64),
        };
        w << (self.pos & 7)
    }
    fn get(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        let v = self.peek() >> (64 - n);
        self.pos += n;
        v as usize
    }
    fn end(&self) -> usize {
        self.b.len() * 8
    }
}

/// One channel of a granule (half a frame)
#[derive(Clone, Copy, Default)]
struct Granule {
    bands: &'static [u8],
    bits: usize,
    big_values: usize,
    scale_code: usize,
    gain: i32,
    block_type: usize,
    mixed: bool,
    long_bands: usize,
    short_bands: usize,
    tables: [usize; 3],
    regions: [usize; 3],
    subblock_gain: [usize; 3],
    preflag: bool,
    scale_shift: usize,
    count1_table: bool,
    reuse_scale: i32,
}
const SHORT: usize = 2;
const STOP: usize = 3;

/// Returns the granules and how many bytes back in earlier frames their data starts
fn side_info(bs: &mut Bits, h: &Header) -> Option<([Granule; 4], usize)> {
    let rate = (h[2] >> 2 & 3) as usize + ((h[1] >> 3 & 1) + (h[1] >> 4 & 1)) as usize * 3;
    let rate = rate - (rate != 0) as usize;
    let mut count = channels(h);
    let (back, mut reuse);
    if mpeg1(h) {
        count *= 2;
        back = bs.get(9);
        reuse = bs.get(7 + count)
    } else {
        back = bs.get(8 + count) >> count;
        reuse = 0
    }
    let (mut o, mut total) = ([Granule::default(); 4], 0);
    for g in &mut o[..count] {
        if mono(h) {
            reuse <<= 4
        }
        g.bits = bs.get(12);
        total += g.bits;
        g.big_values = bs.get(9);
        if g.big_values > 288 {
            return None;
        }
        g.gain = bs.get(8) as i32;
        g.scale_code = bs.get(if mpeg1(h) { 4 } else { 9 });
        (g.bands, g.long_bands, g.short_bands) = (&SFB_LONG[rate], 22, 0);
        let tables;
        if bs.get(1) == 1 {
            g.block_type = bs.get(2);
            if g.block_type == 0 {
                return None;
            }
            g.mixed = bs.get(1) == 1;
            g.regions = [7, 255, 0];
            if g.block_type == SHORT {
                reuse &= 0x0f0f;
                if g.mixed {
                    (g.bands, g.long_bands, g.short_bands) = (&SFB_MIXED[rate], if mpeg1(h) { 8 } else { 6 }, 30)
                } else {
                    g.regions[0] = 8;
                    (g.bands, g.long_bands, g.short_bands) = (&SFB_SHORT[rate], 0, 39)
                }
            }
            tables = bs.get(10) << 5;
            g.subblock_gain = [bs.get(3), bs.get(3), bs.get(3)]
        } else {
            tables = bs.get(15);
            g.regions = [bs.get(4), bs.get(3), 255]
        }
        g.tables = [tables >> 10, tables >> 5 & 31, tables & 31];
        g.preflag = if mpeg1(h) { bs.get(1) == 1 } else { g.scale_code >= 500 };
        g.scale_shift = bs.get(1) + 1;
        g.count1_table = bs.get(1) == 1;
        g.reuse_scale = (reuse >> 12 & 15) as i32;
        reuse <<= 4
    }
    (total + bs.pos <= bs.end() + back * 8).then_some((o, back))
}

/// How loud each band is
fn scale_factors(h: &Header, kept: &mut [u8; 40], bs: &mut Bits, g: &Granule, ch: usize) -> [f32; 40] {
    const MPEG1_SIZES: [usize; 16] = [0, 1, 2, 3, 12, 5, 6, 7, 9, 10, 11, 13, 14, 15, 18, 19];
    const MPEG2_MOD: [usize; 24] = [5, 5, 4, 4, 5, 5, 4, 1, 4, 3, 1, 1, 5, 6, 6, 1, 4, 4, 4, 1, 4, 3, 1, 1];
    const PREAMP: [i32; 10] = [1, 1, 1, 1, 2, 2, 3, 3, 3, 2];
    let mut parts = &SCF_PARTITIONS[(g.short_bands != 0) as usize + (g.long_bands == 0) as usize][..];
    let (mut size, mut reuse) = ([0; 4], g.reuse_scale);
    if mpeg1(h) {
        let p = MPEG1_SIZES[g.scale_code];
        size = [p >> 2, p >> 2, p & 3, p & 3]
    } else {
        let right = (intensity_stereo(h) && ch == 1) as usize;
        let (mut left, mut k) = ((g.scale_code >> right) as i32, right * 12);
        while left >= 0 {
            let mut m = 1;
            for i in (0..4).rev() {
                size[i] = left as usize / m % MPEG2_MOD[k + i];
                m *= MPEG2_MOD[k + i]
            }
            left -= m as i32;
            k += 4
        }
        parts = &parts[k..];
        reuse = -16
    }
    let (mut v, mut at) = ([0i32; 40], 0);
    for i in 0..4 {
        let n = parts[i] as usize;
        if n == 0 {
            break;
        }
        for k in at..at + n {
            if reuse & 8 == 0 {
                let s = bs.get(size[i]);
                // in MPEG-2 the largest value means "no intensity stereo here"
                kept[k] = if reuse < 0 && size[i] > 0 && s == (1 << size[i]) - 1 { 255 } else { s as u8 };
                v[k] = s as i32
            } else {
                v[k] = kept[k] as i32
            }
        }
        at += n;
        reuse *= 2
    }
    v[at..].fill(0);
    if g.short_bands > 0 {
        for i in 0..g.short_bands {
            v[g.long_bands + i] += (g.subblock_gain[i % 3] << (3 - g.scale_shift)) as i32
        }
    } else if g.preflag {
        for i in 0..10 {
            v[11 + i] += PREAMP[i]
        }
    }
    let gain = g.gain - 214 - if plain_mid_side(h) { 2 } else { 0 };
    std::array::from_fn(|i| quarter_power(gain - (v[i] << g.scale_shift)))
}
/// 2^(x/4)
fn quarter_power(x: i32) -> f32 {
    const ROOT: [f64; 4] = [1.0, 1.189207115002721, std::f64::consts::SQRT_2, 1.681792830507429];
    (ROOT[(x & 3) as usize] * f64::powi(2.0, x >> 2)) as f32
}
/// x^(4/3)
fn powers() -> &'static [f32] {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| (0..15 + (1 << 13)).map(|x| (x as f64).powf(4.0 / 3.0) as f32).collect())
}
fn spectrum(out: &mut [f32], bs: &mut Bits, g: &Granule, scale: &[f32; 40], limit: usize) {
    let power = powers();
    let (mut band, mut at) = (0, 0);
    let mut left = g.big_values as i32; // in pairs
    for r in 0..3 {
        if left <= 0 {
            break;
        }
        let (book, linbits) = (&HUFFMAN[HUFFMAN_START[g.tables[r]] as usize..], LINBITS[g.tables[r]] as usize);
        for _ in 0..=g.regions[r] {
            let n = g.bands[band] as i32 / 2;
            if n == 0 {
                return;
            }
            let one = scale[band];
            band += 1;
            for _ in 0..n.min(left) {
                if bs.pos > limit {
                    return;
                }
                let (mut w, mut size) = (bs.peek(), 5);
                let mut skip = |w: &mut u64, n: usize| {
                    *w <<= n;
                    bs.pos += n
                };
                let mut leaf = book[(w >> 59) as usize] as i32;
                while leaf < 0 {
                    skip(&mut w, size);
                    size = (leaf & 7) as usize;
                    leaf = book[((w >> (64 - size)) as i32 - (leaf >> 3)) as usize] as i32
                }
                skip(&mut w, (leaf >> 8) as usize);
                for x in &mut out[at..at + 2] {
                    let mut v = (leaf & 15) as usize;
                    leaf >>= 4;
                    if v == 15 && linbits > 0 {
                        v += (w >> (64 - linbits)) as usize;
                        skip(&mut w, linbits)
                    }
                    if v > 0 {
                        *x = if w >> 63 == 1 { -power[v] } else { power[v] } * one;
                        skip(&mut w, 1)
                    }
                }
                at += 2
            }
            left -= n;
            if left <= 0 {
                break;
            }
        }
    }
    // the rest is only 0, 1 and -1, in groups of four
    let (codes, mut left, mut one) = (if g.count1_table { &COUNT1_B[..] } else { &COUNT1_A[..] }, -left, scale[band.max(1) - 1]);
    while at + 4 <= out.len() {
        let w = bs.peek();
        let mut leaf = codes[(w >> 60) as usize];
        if leaf & 8 == 0 {
            leaf = codes[(leaf >> 3) as usize + (w << 4 >> (64 - (leaf & 3))) as usize]
        }
        bs.pos += (leaf & 7) as usize;
        if bs.pos > limit {
            return;
        }
        for k in 0..4 {
            if k & 1 == 0 {
                if left == 0 {
                    left = g.bands[band] as i32 / 2;
                    if left == 0 {
                        return;
                    }
                    one = scale[band];
                    band += 1
                }
                left -= 1
            }
            if leaf & 128 >> k != 0 {
                out[at + k] = if bs.get(1) == 1 { -one } else { one }
            }
        }
        at += 4
    }
}

fn to_left_right(l: &mut [f32], r: &mut [f32]) {
    for (l, r) in l.iter_mut().zip(r) {
        (*l, *r) = (*l + *r, *l - *r)
    }
}
fn intensity(l: &mut [f32], r: &mut [f32], place: &mut [u8; 40], g: &Granule, right: &Granule, h: &Header) {
    const PAN: [f32; 7] = [0.0, 0.211_324_87, 0.366_025_4, 0.5, 0.633_974_6, 0.788_675_13, 1.0];
    let n = g.long_bands + g.short_bands;
    // the highest band where the right channel has sound of its own, for each of the three short blocks
    let (mut top, mut at) = ([-1i32; 3], 0);
    for i in 0..n {
        let w = g.bands[i] as usize;
        if r[at..at + w].iter().any(|x| *x != 0.0) {
            top[i % 3] = i as i32
        }
        at += w
    }
    if g.long_bands > 0 {
        top = [*top.iter().max().unwrap(); 3]
    }
    let blocks = if g.short_bands > 0 { 3 } else { 1 };
    for i in 0..blocks {
        let last = n - blocks + i;
        let before = last - blocks;
        place[last] = if top[i] >= before as i32 { if mpeg1(h) { 3 } else { 0 } } else { place[before] }
    }
    let mut at = 0;
    for i in 0..n {
        let (w, p) = (g.bands[i] as usize, place[i] as usize);
        let (l, r) = (&mut l[at..at + w], &mut r[at..at + w]);
        at += w;
        if i as i32 > top[i % 3] && p < if mpeg1(h) { 7 } else { 64 } {
            let (kl, kr) = if mpeg1(h) {
                (PAN[p], PAN[6 - p])
            } else {
                let k = quarter_power(-(((p as i32 + 1) >> 1) << (right.scale_code & 1)));
                if p & 1 == 1 { (k, 1.0) } else { (1.0, k) }
            };
            let s = if mid_side(h) { SQRT_2 } else { 1.0 };
            for (l, r) in l.iter_mut().zip(r) {
                (*l, *r) = (*l * (kl * s), *l * (kr * s))
            }
        } else if mid_side(h) {
            to_left_right(l, r)
        }
    }
}
/// Short blocks are stored one after the other. This interleaves the three of them
fn reorder(x: &mut [f32], bands: &[u8]) {
    let (mut o, mut at) = ([0.0; 576], 0);
    for b in bands.as_chunks::<3>().0 {
        let n = b[0] as usize;
        if n == 0 {
            break;
        }
        for i in 0..n * 3 {
            o[at + i] = x[at + i % 3 * n + i / 3]
        }
        at += n * 3
    }
    x[..at].copy_from_slice(&o[..at])
}
fn antialias(x: &mut [f32], bands: usize) {
    const A: [f32; 8] = [0.857_492_9, 0.881_742, 0.949_628_65, 0.983_314_6, 0.995_517_8, 0.999_160_55, 0.999_899_2, 0.999_993_15];
    const B: [f32; 8] = [0.514_495_76, 0.471_731_97, 0.313_377_45, 0.181_913_2, 0.094_574_19, 0.040_965_58, 0.014_198_56, 0.003_699_97];
    for b in 1..=bands {
        for i in 0..8 {
            let (u, d) = (x[b * 18 + i], x[b * 18 - 1 - i]);
            x[b * 18 + i] = u * A[i] - d * B[i];
            x[b * 18 - 1 - i] = u * B[i] + d * A[i]
        }
    }
}
const HALF_SQRT_3: f32 = 0.866_025_4;
fn dct9(y: &mut [f32; 9]) {
    let [s0, s1, s2, s3, s4, s5, s6, s7, s8] = *y;
    let t0 = s0 + s6 * 0.5;
    let s0 = s0 - s6;
    let t4 = (s4 + s2) * 0.939_692_6;
    let t2 = (s8 + s2) * 0.766_044_44;
    let s6 = (s4 - s8) * 0.173_648_18;
    let s4 = s4 + s8 - s2;
    let s2 = s0 - s4 * 0.5;
    let middle = s4 + s0;
    let s8 = t0 - t2 + s6;
    let s0 = t0 - t4 + t2;
    let s4 = t0 + t4 - s6;
    let s3 = s3 * HALF_SQRT_3;
    let t0 = (s5 + s1) * 0.984_807_75;
    let t4 = (s5 - s7) * 0.342_020_14;
    let t2 = (s1 + s7) * 0.642_787_6;
    let s1 = (s1 - s5 - s7) * HALF_SQRT_3;
    let s5 = t0 - s3 - t2;
    let s7 = t4 - s3 - t0;
    let s3 = t4 + s3 - t2;
    *y = [s4 - s7, s2 + s1, s0 - s3, s8 + s5, middle, s8 - s5, s0 + s3, s2 - s1, s4 + s7]
}
fn imdct36(x: &mut [f32], overlap: &mut [f32], window: &[f32; 18]) {
    const TWIDDLE: [f32; 18] = [
        0.737_277_3,
        0.793_353_34,
        0.843_391_44,
        0.887_010_8,
        0.923_879_5,
        0.953_716_93,
        0.976_296,
        0.991_444_9,
        0.999_048_2,
        0.675_590_2,
        0.608_761_43,
        0.537_299_6,
        0.461_748_6,
        0.382_683_43,
        0.300_705_8,
        0.216_439_61,
        0.130_526_19,
        0.043_619_38,
    ];
    for (x, overlap) in x.as_chunks_mut::<18>().0.iter_mut().zip(overlap.as_chunks_mut::<9>().0.iter_mut()) {
        let (mut co, mut si) = ([0.0; 9], [0.0; 9]);
        co[0] = -x[0];
        si[0] = x[17];
        for i in 0..4 {
            si[8 - 2 * i] = x[4 * i + 1] - x[4 * i + 2];
            co[1 + 2 * i] = x[4 * i + 1] + x[4 * i + 2];
            si[7 - 2 * i] = x[4 * i + 4] - x[4 * i + 3];
            co[2 + 2 * i] = -(x[4 * i + 3] + x[4 * i + 4])
        }
        dct9(&mut co);
        dct9(&mut si);
        for i in [1, 3, 5, 7] {
            si[i] = -si[i]
        }
        for i in 0..9 {
            let (o, sum) = (overlap[i], co[i] * TWIDDLE[9 + i] + si[i] * TWIDDLE[i]);
            overlap[i] = co[i] * TWIDDLE[i] - si[i] * TWIDDLE[9 + i];
            x[i] = o * window[i] - sum * window[9 + i];
            x[17 - i] = o * window[9 + i] + sum * window[i]
        }
    }
}
fn dct3(x0: f32, x1: f32, x2: f32) -> [f32; 3] {
    let (m, a) = (x1 * HALF_SQRT_3, x0 - x2 * 0.5);
    [a + m, x0 + x2, a - m]
}
/// One of the three short blocks in x. Returns six samples and leaves three for later
fn imdct12(x: &[f32], overlap: &mut [f32]) -> [f32; 6] {
    const TWIDDLE: [f32; 6] = [0.793_353_34, 0.923_879_5, 0.991_444_9, 0.608_761_43, 0.382_683_43, 0.130_526_19];
    let co = dct3(-x[0], x[6] + x[3], x[12] + x[9]);
    let mut si = dct3(x[15], x[12] - x[9], x[6] - x[3]);
    si[1] = -si[1];
    let mut out = [0.0; 6];
    for i in 0..3 {
        let (o, sum) = (overlap[i], co[i] * TWIDDLE[3 + i] + si[i] * TWIDDLE[i]);
        overlap[i] = co[i] * TWIDDLE[i] - si[i] * TWIDDLE[3 + i];
        out[i] = o * TWIDDLE[2 - i] - sum * TWIDDLE[5 - i];
        out[5 - i] = o * TWIDDLE[5 - i] + sum * TWIDDLE[2 - i]
    }
    out
}
fn imdct(x: &mut [f32], overlap: &mut [f32], block_type: usize, long_bands: usize) {
    const LONG: [f32; 18] = [
        0.999_048_2,
        0.991_444_9,
        0.976_296,
        0.953_716_93,
        0.923_879_5,
        0.887_010_8,
        0.843_391_44,
        0.793_353_34,
        0.737_277_3,
        0.043_619_38,
        0.130_526_19,
        0.216_439_61,
        0.300_705_8,
        0.382_683_43,
        0.461_748_6,
        0.537_299_6,
        0.608_761_43,
        0.675_590_2,
    ];
    const AFTER_SHORT: [f32; 18] = [
        1.0,
        1.0,
        1.0,
        1.0,
        1.0,
        1.0,
        0.991_444_9,
        0.923_879_5,
        0.793_353_34,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.130_526_19,
        0.382_683_43,
        0.608_761_43,
    ];
    let (a, x) = x.split_at_mut(long_bands * 18);
    let (b, overlap) = overlap.split_at_mut(long_bands * 9);
    imdct36(a, b, &LONG);
    if block_type != SHORT {
        return imdct36(x, overlap, if block_type == STOP { &AFTER_SHORT } else { &LONG });
    }
    for (x, overlap) in x.as_chunks_mut::<18>().0.iter_mut().zip(overlap.as_chunks_mut::<9>().0.iter_mut()) {
        let t = *x;
        x[..6].copy_from_slice(&overlap[..6]);
        x[6..12].copy_from_slice(&imdct12(&t, &mut overlap[6..]));
        x[12..].copy_from_slice(&imdct12(&t[1..], &mut overlap[6..]));
        let last = imdct12(&t[2..], &mut overlap[6..]);
        overlap[..6].copy_from_slice(&last)
    }
}

/// Turns 32 frequency bands into 32 values for the synthesis window, for each of the 18 steps
fn dct32(x: &mut [f32]) {
    const SEC: [[f32; 3]; 8] = [
        [10.190_008, 0.500_603, 0.502_419_3],
        [3.407_608_5, 0.505_470_93, 0.522_498_6],
        [2.057_781, 0.515_447_3, 0.566_944_06],
        [1.484_164_6, 0.531_042_6, 0.646_821_8],
        [1.169_439_9, 0.553_103_9, 0.788_154_6],
        [0.972_568_2, 0.582_935, 1.060_677_6],
        [0.839_349_6, 0.622_504_1, 1.722_447_2],
        [0.744_536_3, 0.674_808_3, 5.101_148_6],
    ];
    for k in 0..18 {
        let mut t = [[0.0f32; 8]; 4];
        for i in 0..8 {
            let (x0, x1, x2, x3) = (x[i * 18 + k], x[(15 - i) * 18 + k], x[(16 + i) * 18 + k], x[(31 - i) * 18 + k]);
            let (t0, t1) = (x0 + x3, x1 + x2);
            let (t2, t3) = ((x1 - x2) * SEC[i][0], (x0 - x3) * SEC[i][1]);
            t[0][i] = t0 + t1;
            t[1][i] = (t0 - t1) * SEC[i][2];
            t[2][i] = t3 + t2;
            t[3][i] = (t3 - t2) * SEC[i][2]
        }
        for x in &mut t {
            const R: f32 = std::f32::consts::FRAC_1_SQRT_2;
            let [x0, x1, x2, x3, x4, x5, x6, x7] = *x;
            let (a0, a7, a1, a6) = (x0 + x7, x0 - x7, x1 + x6, x1 - x6);
            let (a2, a5, a3, a4) = (x2 + x5, x2 - x5, x3 + x4, x3 - x4);
            let (b0, b4, b1, b3) = (a0 + a3, a0 - a3, a1 + a2, a1 - a2);
            let b3 = (b3 + b4) * R;
            let (c5, c6, c7) = (a4 + a5, (a5 + a6) * R, a6 + a7);
            let c5 = c5 - c7 * 0.198_912_37; // rotate by PI/8
            let c7 = c7 + c5 * 0.382_683_43;
            let c5 = c5 - c7 * 0.198_912_37;
            let (d0, d1) = (a7 - c6, a7 + c6);
            *x = [
                b0 + b1,
                (d1 + c7) * 0.509_795_6,
                (b4 + b3) * 0.541_196_1,
                (d0 - c5) * 0.601_344_9,
                (b0 - b1) * R,
                (d0 + c5) * 0.899_976_2,
                (b4 - b3) * 1.306_563,
                (d1 - c7) * 2.562_915_6,
            ]
        }
        for i in 0..8 {
            let next = |v: &[f32; 8]| v.get(i + 1).copied().unwrap_or(0.0);
            let s = t[3][i] + next(&t[3]);
            x[(4 * i) * 18 + k] = t[0][i];
            x[(4 * i + 1) * 18 + k] = t[2][i] + s;
            x[(4 * i + 2) * 18 + k] = t[1][i] + next(&t[1]);
            x[(4 * i + 3) * 18 + k] = next(&t[2]) + s
        }
    }
}
/// The synthesis window works on 16 lines of 32 values: the new one and 15 from the steps before
const HISTORY: usize = 15 * 32;
/// Makes 64 samples from two steps of one channel. `v` starts with the 15 older lines
fn synthesize(x: &[f32], step: usize, v: &mut [f32], out: &mut [f32]) {
    let at = |line: usize, i: usize| line * 32 + i * 2;
    v[at(15, 15)] = x[18 * 16 + step];
    v[at(15, 15) + 1] = x[step];
    v[at(16, 15)] = x[18 * 16 + step + 1];
    v[at(16, 15) + 1] = x[step + 1];
    for s in 0..2 {
        let g = |k: usize| v[at(k + s, 15)];
        out[s * 32] = (g(14) - g(0)) * 29.0
            + (g(1) + g(13)) * 213.0
            + (g(12) - g(2)) * 459.0
            + (g(3) + g(11)) * 2037.0
            + (g(10) - g(4)) * 5153.0
            + (g(5) + g(9)) * 6574.0
            + (g(8) - g(6)) * 37489.0
            + g(7) * 75038.0;
        let g = |k: usize| v[at(k + s, 15) + 1];
        out[s * 32 + 16] =
            g(14) * 104.0 + g(12) * 1567.0 + g(10) * 9727.0 + g(8) * 64019.0 - g(6) * 9975.0 - g(4) * 45.0 + g(2) * 146.0 - g(0) * 5.0
    }
    for i in (0..15).rev() {
        v[at(15, i)] = x[18 * (31 - i) + step];
        v[at(15, i) + 1] = x[18 * (31 - i) + step + 1];
        v[at(16, i)] = x[18 * (1 + i) + step + 1];
        v[at(14, i) + 1] = x[18 * (1 + i) + step];
        let (mut a, mut b, mut sign) = ([0.0; 2], [0.0; 2], 1.0);
        for (k, w) in SYNTH_WINDOW[14 - i].as_chunks::<2>().0.iter().enumerate() {
            for s in 0..2 {
                let (new, old) = (v[at(15 - k, i) + s], v[at(k, i) + s]);
                a[s] += (new * w[0] - old * w[1]) * sign;
                b[s] += new * w[1] + old * w[0]
            }
            sign = -sign
        }
        for s in 0..2 {
            out[s * 32 + 15 - i] = a[s];
            out[s * 32 + 17 + i] = b[s]
        }
    }
    for x in out {
        *x *= 1.0 / 32768.0
    }
}

/// What is carried over from frame to frame
struct Decoder {
    overlap: [[f32; 288]; 2],
    history: [[f32; HISTORY]; 2],
    earlier: Vec<u8>,
}
impl Decoder {
    /// Adds the samples of one frame to `out`. A frame that cannot be read is silent
    fn frame(&mut self, h: &Header, b: &[u8], out: &mut [Vec<f32>]) {
        let mut bs = Bits { b, pos: 32 + if h[1] & 1 == 0 { 16 } else { 0 } };
        let start = out[0].len();
        if let Some((granules, back)) = side_info(&mut bs, h)
            && bs.pos <= bs.end()
        {
            let new = &b[bs.pos.div_ceil(8)..];
            let enough = self.earlier.len() >= back;
            let mut data = self.earlier[self.earlier.len() - back.min(self.earlier.len())..].to_vec();
            data.extend_from_slice(new);
            let mut used = 0;
            if enough {
                let mut bs = Bits { b: &data, pos: 0 };
                let mut kept = [[0; 40]; 2];
                for g in granules[..channels(h) * if mpeg1(h) { 2 } else { 1 }].chunks(channels(h)) {
                    self.granule(h, g, &mut bs, &mut kept, out)
                }
                used = bs.pos.div_ceil(8)
            }
            self.earlier = data.split_off(used.max(data.len().saturating_sub(511)).min(data.len()))
        } else {
            self.earlier.clear()
        }
        out.iter_mut().for_each(|x| x.resize(start + frame_samples(h), 0.0))
    }
    fn granule(&mut self, h: &Header, g: &[Granule], bs: &mut Bits, kept: &mut [[u8; 40]; 2], out: &mut [Vec<f32>]) {
        let mut x = [[0.0f32; 576]; 2];
        for (ch, g) in g.iter().enumerate() {
            let limit = bs.pos + g.bits;
            let scale = scale_factors(h, &mut kept[ch], bs, g, ch);
            spectrum(&mut x[ch], bs, g, &scale, limit);
            bs.pos = limit
        }
        let [l, r] = &mut x;
        if g.len() == 2 {
            if intensity_stereo(h) {
                intensity(l, r, &mut kept[1], &g[0], &g[1], h)
            } else if mid_side(h) {
                to_left_right(l, r)
            }
        }
        for (ch, g) in g.iter().enumerate() {
            let x = &mut x[ch];
            // MPEG-2.5 at 8 kHz has wider bands
            let wide = (h[2] >> 2 & 3) + ((h[1] >> 3 & 1) + (h[1] >> 4 & 1)) * 3 == 2;
            let long_bands = if g.mixed { if wide { 4 } else { 2 } } else { 0 };
            if g.short_bands > 0 {
                reorder(&mut x[long_bands * 18..], &g.bands[g.long_bands..]);
                antialias(x, long_bands.max(1) - 1)
            } else {
                antialias(x, 31)
            }
            imdct(x, &mut self.overlap[ch], g.block_type, long_bands);
            for b in x.as_chunks_mut::<36>().0.iter_mut() {
                for i in (19..36).step_by(2) {
                    b[i] = -b[i]
                }
            }
            dct32(x);
            let mut lines = [0.0; HISTORY + 18 * 32];
            lines[..HISTORY].copy_from_slice(&self.history[ch]);
            let mut pcm = [0.0; 576];
            for (i, o) in pcm.as_chunks_mut::<64>().0.iter_mut().enumerate() {
                synthesize(x, i * 2, &mut lines[i * 64..], o)
            }
            self.history[ch].copy_from_slice(&lines[18 * 32..]);
            out[ch].extend_from_slice(&pcm)
        }
    }
}

/// Finds the next frame: a header that is followed by more of the same kind. Returns where it starts and how long it is
fn find_frame(b: &[u8], from: usize, free: &mut usize) -> Option<(usize, usize)> {
    for i in from..b.len().saturating_sub(4) {
        let Some(h) = header(b, i) else { continue };
        let mut n = frame_bytes(&h, *free);
        if n == 0 {
            // free format: the length is the distance to the next header
            let next = (4..2304).find(|k| {
                header(b, i + k).is_some_and(|x| {
                    same_stream(&h, &x)
                        && *k > padding(&h)
                        && header(b, i + 2 * k - padding(&h) + padding(&x)).is_some_and(|x| same_stream(&h, &x))
                })
            });
            let Some(k) = next else { continue };
            n = k - padding(&h);
            *free = n
        }
        let n = n + padding(&h);
        let (mut at, mut matches) = (i + n, 0);
        while matches < 10 {
            match header(b, at) {
                Some(x) if same_stream(&h, &x) => {
                    at += frame_bytes(&x, *free) + padding(&x);
                    matches += 1
                }
                // the end of the file, padding or a tag after the last frame
                _ if at + 4 > b.len() || b[at..at + 4] == [0; 4] || b[at..].starts_with(b"TAG") || b[at..].starts_with(b"APETAGEX") => {
                    break;
                }
                _ => {
                    matches = -1;
                    break;
                }
            }
        }
        if matches > 0 || matches == 0 && i + n <= b.len() && i == from {
            return Some((i, n));
        }
        *free = 0
    }
    None
}
/// The first frame can be a note about the file instead of sound: how many frames there are, and how many samples the encoder added at both ends
struct Tag {
    frames: Option<usize>,
    added: Option<(usize, usize)>,
}
fn tag(h: &Header, b: &[u8]) -> Option<Tag> {
    let word = |i: usize| b.get(i..i + 4).map(|x| u32::from_be_bytes(x.try_into().unwrap()));
    if b.get(36..40) == Some(b"VBRI") {
        return Some(Tag { frames: None, added: None });
    }
    let at = 4 + match (mpeg1(h), mono(h)) {
        (true, false) => 32,
        (true, true) | (false, false) => 17,
        (false, true) => 9,
    };
    if !matches!(b.get(at..at + 4)?, b"Xing" | b"Info") {
        return None;
    }
    let has = word(at + 4)?;
    let mut i = at + 8;
    let frames = if has & 1 != 0 { word(i).map(|x| x as usize) } else { None };
    if has & 3 == 0 {
        return None;
    }
    i += (has & 1) as usize * 4 + (has >> 1 & 1) as usize * 4 + (has >> 2 & 1) as usize * 100 + (has >> 3 & 1) as usize * 4;
    let encoder = b.get(i..i + 4);
    let v = word(i + 20).filter(|_| matches!(encoder, Some(b"LAME" | b"Lavf" | b"Lavc")));
    Some(Tag { frames, added: v.map(|v| ((v >> 12 & 4095) as usize, (v & 4095) as usize)) })
}
pub fn read(b: &[u8]) -> Option<Audio> {
    // skip an ID3 tag at the front
    let mut at = 0;
    while b.get(at..at + 3) == Some(b"ID3") && b.len() > at + 10 {
        at += 10 + b[at + 6..at + 10].iter().fold(0, |a, x| a << 7 | (x & 127) as usize) + if b[at + 5] & 16 != 0 { 10 } else { 0 }
    }
    let (mut at, mut free) = (at.min(b.len()), 0);
    let mut d = Decoder { overlap: [[0.0; 288]; 2], history: [[0.0; HISTORY]; 2], earlier: vec![] };
    let (mut o, mut rate, mut kind): (Vec<Vec<f32>>, u32, Option<Header>) = (vec![], 0, None);
    let mut added = (0, 0);
    loop {
        // the next frame is normally right here. The last one can be cut short
        let next = header(b, at).filter(|h| kind.is_some_and(|k| same_stream(&k, h))).map(|h| (at, frame_bytes(&h, free) + padding(&h)));
        let Some((i, n)) = next.filter(|x| x.1 > 4 && at + x.1 / 2 <= b.len()).or_else(|| find_frame(b, at, &mut free)) else { break };
        let (h, mut f) = (header(b, i)?, b[i..(i + n).min(b.len())].to_vec());
        f.resize(n, 0);
        let f = &f;
        at = i + n;
        if o.is_empty() {
            (rate, o) = (sample_rate(&h), vec![vec![]; channels(&h)]);
            kind = Some(h);
            if let Some(t) = tag(&h, f) {
                if let Some((a, b)) = t.added {
                    // 529 is the delay of every decoder
                    added = (a + 529, t.frames.map_or(0, |f| (f * frame_samples(&h) + 529).saturating_sub(b)))
                }
                continue;
            }
        }
        if o[0].len() > crate::decode::LONGEST || sample_rate(&h) != rate {
            break;
        }
        // a stream that switches between mono and stereo keeps the channels it started with
        if channels(&h) == o.len() {
            d.frame(&h, f, &mut o)
        } else {
            let mut t = vec![vec![]; channels(&h)];
            d.frame(&h, f, &mut t);
            o.iter_mut().enumerate().for_each(|(c, x)| x.extend_from_slice(&t[c.min(t.len() - 1)]))
        }
    }
    if o.first()?.is_empty() {
        return None;
    }
    let n = o[0].len();
    let end = if added.1 > 0 { added.1.min(n) } else { n };
    Some(Audio { rate, ch: o.into_iter().map(|x| x[added.0.min(end)..end].to_vec()).collect() })
}

static SFB_LONG: [[u8; 23]; 8] = [
    [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 38, 46, 52, 60, 68, 58, 54, 0],
    [12, 12, 12, 12, 12, 12, 16, 20, 24, 28, 32, 40, 48, 56, 64, 76, 90, 2, 2, 2, 2, 2, 0],
    [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 38, 46, 52, 60, 68, 58, 54, 0],
    [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 18, 22, 26, 32, 38, 46, 54, 62, 70, 76, 36, 0],
    [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 38, 46, 52, 60, 68, 58, 54, 0],
    [4, 4, 4, 4, 4, 4, 6, 6, 8, 8, 10, 12, 16, 20, 24, 28, 34, 42, 50, 54, 76, 158, 0],
    [4, 4, 4, 4, 4, 4, 6, 6, 6, 8, 10, 12, 16, 18, 22, 28, 34, 40, 46, 54, 54, 192, 0],
    [4, 4, 4, 4, 4, 4, 6, 6, 8, 10, 12, 16, 20, 24, 30, 38, 46, 56, 68, 84, 102, 26, 0],
];
static SFB_SHORT: [[u8; 40]; 8] = [
    [
        4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 6, 6, 8, 8, 8, 10, 10, 10, 12, 12, 12, 14, 14, 14, 18, 18, 18, 24, 24, 24, 30, 30, 30, 40, 40, 40,
        18, 18, 18, 0,
    ],
    [
        8, 8, 8, 8, 8, 8, 8, 8, 8, 12, 12, 12, 16, 16, 16, 20, 20, 20, 24, 24, 24, 28, 28, 28, 36, 36, 36, 2, 2, 2, 2, 2, 2, 2, 2, 2, 26,
        26, 26, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 6, 6, 6, 6, 6, 8, 8, 8, 10, 10, 10, 14, 14, 14, 18, 18, 18, 26, 26, 26, 32, 32, 32, 42, 42, 42, 18,
        18, 18, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 6, 6, 8, 8, 8, 10, 10, 10, 12, 12, 12, 14, 14, 14, 18, 18, 18, 24, 24, 24, 32, 32, 32, 44, 44, 44,
        12, 12, 12, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 6, 6, 8, 8, 8, 10, 10, 10, 12, 12, 12, 14, 14, 14, 18, 18, 18, 24, 24, 24, 30, 30, 30, 40, 40, 40,
        18, 18, 18, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 6, 6, 8, 8, 8, 10, 10, 10, 12, 12, 12, 14, 14, 14, 18, 18, 18, 22, 22, 22, 30, 30, 30, 56,
        56, 56, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 6, 6, 6, 6, 6, 10, 10, 10, 12, 12, 12, 14, 14, 14, 16, 16, 16, 20, 20, 20, 26, 26, 26, 66,
        66, 66, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 6, 6, 8, 8, 8, 12, 12, 12, 16, 16, 16, 20, 20, 20, 26, 26, 26, 34, 34, 34, 42, 42, 42, 12,
        12, 12, 0,
    ],
];
static SFB_MIXED: [[u8; 40]; 8] = [
    [
        6, 6, 6, 6, 6, 6, 6, 6, 6, 8, 8, 8, 10, 10, 10, 12, 12, 12, 14, 14, 14, 18, 18, 18, 24, 24, 24, 30, 30, 30, 40, 40, 40, 18, 18, 18,
        0, 0, 0, 0,
    ],
    [
        12, 12, 12, 12, 12, 12, 12, 12, 12, 16, 16, 16, 20, 20, 20, 24, 24, 24, 28, 28, 28, 36, 36, 36, 2, 2, 2, 2, 2, 2, 2, 2, 2, 26, 26,
        26, 0, 0, 0, 0,
    ],
    [
        6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 8, 8, 8, 10, 10, 10, 14, 14, 14, 18, 18, 18, 26, 26, 26, 32, 32, 32, 42, 42, 42, 18, 18, 18, 0,
        0, 0, 0,
    ],
    [
        6, 6, 6, 6, 6, 6, 6, 6, 6, 8, 8, 8, 10, 10, 10, 12, 12, 12, 14, 14, 14, 18, 18, 18, 24, 24, 24, 32, 32, 32, 44, 44, 44, 12, 12, 12,
        0, 0, 0, 0,
    ],
    [
        6, 6, 6, 6, 6, 6, 6, 6, 6, 8, 8, 8, 10, 10, 10, 12, 12, 12, 14, 14, 14, 18, 18, 18, 24, 24, 24, 30, 30, 30, 40, 40, 40, 18, 18, 18,
        0, 0, 0, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 6, 6, 4, 4, 4, 6, 6, 6, 8, 8, 8, 10, 10, 10, 12, 12, 12, 14, 14, 14, 18, 18, 18, 22, 22, 22, 30, 30, 30, 56, 56,
        56, 0, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 6, 6, 4, 4, 4, 6, 6, 6, 6, 6, 6, 10, 10, 10, 12, 12, 12, 14, 14, 14, 16, 16, 16, 20, 20, 20, 26, 26, 26, 66, 66,
        66, 0, 0,
    ],
    [
        4, 4, 4, 4, 4, 4, 6, 6, 4, 4, 4, 6, 6, 6, 8, 8, 8, 12, 12, 12, 16, 16, 16, 20, 20, 20, 26, 26, 26, 34, 34, 34, 42, 42, 42, 12, 12,
        12, 0, 0,
    ],
];
static SCF_PARTITIONS: [[u8; 28]; 3] = [
    [6, 5, 5, 5, 6, 5, 5, 5, 6, 5, 7, 3, 11, 10, 0, 0, 7, 7, 7, 0, 6, 6, 6, 3, 8, 8, 5, 0],
    [8, 9, 6, 12, 6, 9, 9, 9, 6, 9, 12, 6, 15, 18, 0, 0, 6, 15, 12, 0, 6, 12, 9, 6, 6, 18, 9, 0],
    [9, 9, 6, 12, 9, 9, 9, 9, 9, 9, 12, 6, 18, 18, 0, 0, 12, 12, 12, 0, 12, 9, 9, 6, 15, 12, 9, 0],
];
static HUFFMAN: [i16; 2164] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 785, 785, 785, 785, 784, 784, 784, 784,
    513, 513, 513, 513, 513, 513, 513, 513, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, -255, 1313,
    1298, 1282, 785, 785, 785, 785, 784, 784, 784, 784, 769, 769, 769, 769, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256,
    256, 256, 256, 256, 290, 288, -255, 1313, 1298, 1282, 769, 769, 769, 769, 529, 529, 529, 529, 529, 529, 529, 529, 528, 528, 528, 528,
    528, 528, 528, 528, 512, 512, 512, 512, 512, 512, 512, 512, 290, 288, -253, -318, -351, -367, 785, 785, 785, 785, 784, 784, 784, 784,
    769, 769, 769, 769, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 819, 818, 547, 547, 275, 275, 275,
    275, 561, 560, 515, 546, 289, 274, 288, 258, -254, -287, 1329, 1299, 1314, 1312, 1057, 1057, 1042, 1042, 1026, 1026, 784, 784, 784,
    784, 529, 529, 529, 529, 529, 529, 529, 529, 769, 769, 769, 769, 768, 768, 768, 768, 563, 560, 306, 306, 291, 259, -252, -413, -477,
    -542, 1298, -575, 1041, 1041, 784, 784, 784, 784, 769, 769, 769, 769, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256,
    256, 256, 256, -383, -399, 1107, 1092, 1106, 1061, 849, 849, 789, 789, 1104, 1091, 773, 773, 1076, 1075, 341, 340, 325, 309, 834, 804,
    577, 577, 532, 532, 516, 516, 832, 818, 803, 816, 561, 561, 531, 531, 515, 546, 289, 289, 288, 258, -252, -429, -493, -559, 1057, 1057,
    1042, 1042, 529, 529, 529, 529, 529, 529, 529, 529, 784, 784, 784, 784, 769, 769, 769, 769, 512, 512, 512, 512, 512, 512, 512, 512,
    -382, 1077, -415, 1106, 1061, 1104, 849, 849, 789, 789, 1091, 1076, 1029, 1075, 834, 834, 597, 581, 340, 340, 339, 324, 804, 833, 532,
    532, 832, 772, 818, 803, 817, 787, 816, 771, 290, 290, 290, 290, 288, 258, -253, -349, -414, -447, -463, 1329, 1299, -479, 1314, 1312,
    1057, 1057, 1042, 1042, 1026, 1026, 785, 785, 785, 785, 784, 784, 784, 784, 769, 769, 769, 769, 768, 768, 768, 768, -319, 851, 821,
    -335, 836, 850, 805, 849, 341, 340, 325, 336, 533, 533, 579, 579, 564, 564, 773, 832, 578, 548, 563, 516, 321, 276, 306, 291, 304, 259,
    -251, -572, -733, -830, -863, -879, 1041, 1041, 784, 784, 784, 784, 769, 769, 769, 769, 256, 256, 256, 256, 256, 256, 256, 256, 256,
    256, 256, 256, 256, 256, 256, 256, -511, -527, -543, 1396, 1351, 1381, 1366, 1395, 1335, 1380, -559, 1334, 1138, 1138, 1063, 1063,
    1350, 1392, 1031, 1031, 1062, 1062, 1364, 1363, 1120, 1120, 1333, 1348, 881, 881, 881, 881, 375, 374, 359, 373, 343, 358, 341, 325,
    791, 791, 1123, 1122, -703, 1105, 1045, -719, 865, 865, 790, 790, 774, 774, 1104, 1029, 338, 293, 323, 308, -799, -815, 833, 788, 772,
    818, 803, 816, 322, 292, 307, 320, 561, 531, 515, 546, 289, 274, 288, 258, -251, -525, -605, -685, -765, -831, -846, 1298, 1057, 1057,
    1312, 1282, 785, 785, 785, 785, 784, 784, 784, 784, 769, 769, 769, 769, 512, 512, 512, 512, 512, 512, 512, 512, 1399, 1398, 1383, 1367,
    1382, 1396, 1351, -511, 1381, 1366, 1139, 1139, 1079, 1079, 1124, 1124, 1364, 1349, 1363, 1333, 882, 882, 882, 882, 807, 807, 807, 807,
    1094, 1094, 1136, 1136, 373, 341, 535, 535, 881, 775, 867, 822, 774, -591, 324, 338, -671, 849, 550, 550, 866, 864, 609, 609, 293, 336,
    534, 534, 789, 835, 773, -751, 834, 804, 308, 307, 833, 788, 832, 772, 562, 562, 547, 547, 305, 275, 560, 515, 290, 290, -252, -397,
    -477, -557, -622, -653, -719, -735, -750, 1329, 1299, 1314, 1057, 1057, 1042, 1042, 1312, 1282, 1024, 1024, 785, 785, 785, 785, 784,
    784, 784, 784, 769, 769, 769, 769, -383, 1127, 1141, 1111, 1126, 1140, 1095, 1110, 869, 869, 883, 883, 1079, 1109, 882, 882, 375, 374,
    807, 868, 838, 881, 791, -463, 867, 822, 368, 263, 852, 837, 836, -543, 610, 610, 550, 550, 352, 336, 534, 534, 865, 774, 851, 821,
    850, 805, 593, 533, 579, 564, 773, 832, 578, 578, 548, 548, 577, 577, 307, 276, 306, 291, 516, 560, 259, 259, -250, -2107, -2507,
    -2764, -2909, -2974, -3007, -3023, 1041, 1041, 1040, 1040, 769, 769, 769, 769, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256,
    256, 256, 256, 256, 256, -767, -1052, -1213, -1277, -1358, -1405, -1469, -1535, -1550, -1582, -1614, -1647, -1662, -1694, -1726, -1759,
    -1774, -1807, -1822, -1854, -1886, 1565, -1919, -1935, -1951, -1967, 1731, 1730, 1580, 1717, -1983, 1729, 1564, -1999, 1548, -2015,
    -2031, 1715, 1595, -2047, 1714, -2063, 1610, -2079, 1609, -2095, 1323, 1323, 1457, 1457, 1307, 1307, 1712, 1547, 1641, 1700, 1699,
    1594, 1685, 1625, 1442, 1442, 1322, 1322, -780, -973, -910, 1279, 1278, 1277, 1262, 1276, 1261, 1275, 1215, 1260, 1229, -959, 974, 974,
    989, 989, -943, 735, 478, 478, 495, 463, 506, 414, -1039, 1003, 958, 1017, 927, 942, 987, 957, 431, 476, 1272, 1167, 1228, -1183, 1256,
    -1199, 895, 895, 941, 941, 1242, 1227, 1212, 1135, 1014, 1014, 490, 489, 503, 487, 910, 1013, 985, 925, 863, 894, 970, 955, 1012, 847,
    -1343, 831, 755, 755, 984, 909, 428, 366, 754, 559, -1391, 752, 486, 457, 924, 997, 698, 698, 983, 893, 740, 740, 908, 877, 739, 739,
    667, 667, 953, 938, 497, 287, 271, 271, 683, 606, 590, 712, 726, 574, 302, 302, 738, 736, 481, 286, 526, 725, 605, 711, 636, 724, 696,
    651, 589, 681, 666, 710, 364, 467, 573, 695, 466, 466, 301, 465, 379, 379, 709, 604, 665, 679, 316, 316, 634, 633, 436, 436, 464, 269,
    424, 394, 452, 332, 438, 363, 347, 408, 393, 448, 331, 422, 362, 407, 392, 421, 346, 406, 391, 376, 375, 359, 1441, 1306, -2367, 1290,
    -2383, 1337, -2399, -2415, 1426, 1321, -2431, 1411, 1336, -2447, -2463, -2479, 1169, 1169, 1049, 1049, 1424, 1289, 1412, 1352, 1319,
    -2495, 1154, 1154, 1064, 1064, 1153, 1153, 416, 390, 360, 404, 403, 389, 344, 374, 373, 343, 358, 372, 327, 357, 342, 311, 356, 326,
    1395, 1394, 1137, 1137, 1047, 1047, 1365, 1392, 1287, 1379, 1334, 1364, 1349, 1378, 1318, 1363, 792, 792, 792, 792, 1152, 1152, 1032,
    1032, 1121, 1121, 1046, 1046, 1120, 1120, 1030, 1030, -2895, 1106, 1061, 1104, 849, 849, 789, 789, 1091, 1076, 1029, 1090, 1060, 1075,
    833, 833, 309, 324, 532, 532, 832, 772, 818, 803, 561, 561, 531, 560, 515, 546, 289, 274, 288, 258, -250, -1179, -1579, -1836, -1996,
    -2124, -2253, -2333, -2413, -2477, -2542, -2574, -2607, -2622, -2655, 1314, 1313, 1298, 1312, 1282, 785, 785, 785, 785, 1040, 1040,
    1025, 1025, 768, 768, 768, 768, -766, -798, -830, -862, -895, -911, -927, -943, -959, -975, -991, -1007, -1023, -1039, -1055, -1070,
    1724, 1647, -1103, -1119, 1631, 1767, 1662, 1738, 1708, 1723, -1135, 1780, 1615, 1779, 1599, 1677, 1646, 1778, 1583, -1151, 1777, 1567,
    1737, 1692, 1765, 1722, 1707, 1630, 1751, 1661, 1764, 1614, 1736, 1676, 1763, 1750, 1645, 1598, 1721, 1691, 1762, 1706, 1582, 1761,
    1566, -1167, 1749, 1629, 767, 766, 751, 765, 494, 494, 735, 764, 719, 749, 734, 763, 447, 447, 748, 718, 477, 506, 431, 491, 446, 476,
    461, 505, 415, 430, 475, 445, 504, 399, 460, 489, 414, 503, 383, 474, 429, 459, 502, 502, 746, 752, 488, 398, 501, 473, 413, 472, 486,
    271, 480, 270, -1439, -1455, 1357, -1471, -1487, -1503, 1341, 1325, -1519, 1489, 1463, 1403, 1309, -1535, 1372, 1448, 1418, 1476, 1356,
    1462, 1387, -1551, 1475, 1340, 1447, 1402, 1386, -1567, 1068, 1068, 1474, 1461, 455, 380, 468, 440, 395, 425, 410, 454, 364, 467, 466,
    464, 453, 269, 409, 448, 268, 432, 1371, 1473, 1432, 1417, 1308, 1460, 1355, 1446, 1459, 1431, 1083, 1083, 1401, 1416, 1458, 1445,
    1067, 1067, 1370, 1457, 1051, 1051, 1291, 1430, 1385, 1444, 1354, 1415, 1400, 1443, 1082, 1082, 1173, 1113, 1186, 1066, 1185, 1050,
    -1967, 1158, 1128, 1172, 1097, 1171, 1081, -1983, 1157, 1112, 416, 266, 375, 400, 1170, 1142, 1127, 1065, 793, 793, 1169, 1033, 1156,
    1096, 1141, 1111, 1155, 1080, 1126, 1140, 898, 898, 808, 808, 897, 897, 792, 792, 1095, 1152, 1032, 1125, 1110, 1139, 1079, 1124, 882,
    807, 838, 881, 853, 791, -2319, 867, 368, 263, 822, 852, 837, 866, 806, 865, -2399, 851, 352, 262, 534, 534, 821, 836, 594, 594, 549,
    549, 593, 593, 533, 533, 848, 773, 579, 579, 564, 578, 548, 563, 276, 276, 577, 576, 306, 291, 516, 560, 305, 305, 275, 259, -251,
    -892, -2058, -2620, -2828, -2957, -3023, -3039, 1041, 1041, 1040, 1040, 769, 769, 769, 769, 256, 256, 256, 256, 256, 256, 256, 256,
    256, 256, 256, 256, 256, 256, 256, 256, -511, -527, -543, -559, 1530, -575, -591, 1528, 1527, 1407, 1526, 1391, 1023, 1023, 1023, 1023,
    1525, 1375, 1268, 1268, 1103, 1103, 1087, 1087, 1039, 1039, 1523, -604, 815, 815, 815, 815, 510, 495, 509, 479, 508, 463, 507, 447,
    431, 505, 415, 399, -734, -782, 1262, -815, 1259, 1244, -831, 1258, 1228, -847, -863, 1196, -879, 1253, 987, 987, 748, -767, 493, 493,
    462, 477, 414, 414, 686, 669, 478, 446, 461, 445, 474, 429, 487, 458, 412, 471, 1266, 1264, 1009, 1009, 799, 799, -1019, -1276, -1452,
    -1581, -1677, -1757, -1821, -1886, -1933, -1997, 1257, 1257, 1483, 1468, 1512, 1422, 1497, 1406, 1467, 1496, 1421, 1510, 1134, 1134,
    1225, 1225, 1466, 1451, 1374, 1405, 1252, 1252, 1358, 1480, 1164, 1164, 1251, 1251, 1238, 1238, 1389, 1465, -1407, 1054, 1101, -1423,
    1207, -1439, 830, 830, 1248, 1038, 1237, 1117, 1223, 1148, 1236, 1208, 411, 426, 395, 410, 379, 269, 1193, 1222, 1132, 1235, 1221,
    1116, 976, 976, 1192, 1162, 1177, 1220, 1131, 1191, 963, 963, -1647, 961, 780, -1663, 558, 558, 994, 993, 437, 408, 393, 407, 829, 978,
    813, 797, 947, -1743, 721, 721, 377, 392, 844, 950, 828, 890, 706, 706, 812, 859, 796, 960, 948, 843, 934, 874, 571, 571, -1919, 690,
    555, 689, 421, 346, 539, 539, 944, 779, 918, 873, 932, 842, 903, 888, 570, 570, 931, 917, 674, 674, -2575, 1562, -2591, 1609, -2607,
    1654, 1322, 1322, 1441, 1441, 1696, 1546, 1683, 1593, 1669, 1624, 1426, 1426, 1321, 1321, 1639, 1680, 1425, 1425, 1305, 1305, 1545,
    1668, 1608, 1623, 1667, 1592, 1638, 1666, 1320, 1320, 1652, 1607, 1409, 1409, 1304, 1304, 1288, 1288, 1664, 1637, 1395, 1395, 1335,
    1335, 1622, 1636, 1394, 1394, 1319, 1319, 1606, 1621, 1392, 1392, 1137, 1137, 1137, 1137, 345, 390, 360, 375, 404, 373, 1047, -2751,
    -2767, -2783, 1062, 1121, 1046, -2799, 1077, -2815, 1106, 1061, 789, 789, 1105, 1104, 263, 355, 310, 340, 325, 354, 352, 262, 339, 324,
    1091, 1076, 1029, 1090, 1060, 1075, 833, 833, 788, 788, 1088, 1028, 818, 818, 803, 803, 561, 561, 531, 531, 816, 771, 546, 546, 289,
    274, 288, 258, -253, -317, -381, -446, -478, -509, 1279, 1279, -811, -1179, -1451, -1756, -1900, -2028, -2189, -2253, -2333, -2414,
    -2445, -2511, -2526, 1313, 1298, -2559, 1041, 1041, 1040, 1040, 1025, 1025, 1024, 1024, 1022, 1007, 1021, 991, 1020, 975, 1019, 959,
    687, 687, 1018, 1017, 671, 671, 655, 655, 1016, 1015, 639, 639, 758, 758, 623, 623, 757, 607, 756, 591, 755, 575, 754, 559, 543, 543,
    1009, 783, -575, -621, -685, -749, 496, -590, 750, 749, 734, 748, 974, 989, 1003, 958, 988, 973, 1002, 942, 987, 957, 972, 1001, 926,
    986, 941, 971, 956, 1000, 910, 985, 925, 999, 894, 970, -1071, -1087, -1102, 1390, -1135, 1436, 1509, 1451, 1374, -1151, 1405, 1358,
    1480, 1420, -1167, 1507, 1494, 1389, 1342, 1465, 1435, 1450, 1326, 1505, 1310, 1493, 1373, 1479, 1404, 1492, 1464, 1419, 428, 443, 472,
    397, 736, 526, 464, 464, 486, 457, 442, 471, 484, 482, 1357, 1449, 1434, 1478, 1388, 1491, 1341, 1490, 1325, 1489, 1463, 1403, 1309,
    1477, 1372, 1448, 1418, 1433, 1476, 1356, 1462, 1387, -1439, 1475, 1340, 1447, 1402, 1474, 1324, 1461, 1371, 1473, 269, 448, 1432,
    1417, 1308, 1460, -1711, 1459, -1727, 1441, 1099, 1099, 1446, 1386, 1431, 1401, -1743, 1289, 1083, 1083, 1160, 1160, 1458, 1445, 1067,
    1067, 1370, 1457, 1307, 1430, 1129, 1129, 1098, 1098, 268, 432, 267, 416, 266, 400, -1887, 1144, 1187, 1082, 1173, 1113, 1186, 1066,
    1050, 1158, 1128, 1143, 1172, 1097, 1171, 1081, 420, 391, 1157, 1112, 1170, 1142, 1127, 1065, 1169, 1049, 1156, 1096, 1141, 1111, 1155,
    1080, 1126, 1154, 1064, 1153, 1140, 1095, 1048, -2159, 1125, 1110, 1137, -2175, 823, 823, 1139, 1138, 807, 807, 384, 264, 368, 263,
    868, 838, 853, 791, 867, 822, 852, 837, 866, 806, 865, 790, -2319, 851, 821, 836, 352, 262, 850, 805, 849, -2399, 533, 533, 835, 820,
    336, 261, 578, 548, 563, 577, 532, 532, 832, 772, 562, 562, 547, 547, 305, 275, 560, 515, 290, 290, 288, 258,
];
static HUFFMAN_START: [u16; 32] = [
    0, 32, 64, 98, 0, 132, 180, 218, 292, 364, 426, 538, 648, 746, 0, 1126, 1460, 1460, 1460, 1460, 1460, 1460, 1460, 1460, 1842, 1842,
    1842, 1842, 1842, 1842, 1842, 1842,
];
static LINBITS: [u8; 32] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 6, 8, 10, 13, 4, 5, 6, 7, 8, 9, 11, 13];
static COUNT1_A: [u8; 28] =
    [130, 162, 193, 209, 44, 28, 76, 140, 9, 9, 9, 9, 9, 9, 9, 9, 190, 254, 222, 238, 126, 94, 157, 157, 109, 61, 173, 205];
static COUNT1_B: [u8; 16] = [252, 236, 220, 204, 188, 172, 156, 140, 124, 108, 92, 76, 60, 44, 28, 12];
static SYNTH_WINDOW: [[f32; 16]; 15] = [
    [-1.0, 26.0, -31.0, 208.0, 218.0, 401.0, -519.0, 2063.0, 2000.0, 4788.0, -5517.0, 7134.0, 5959.0, 35640.0, -39336.0, 74992.0],
    [-1.0, 24.0, -35.0, 202.0, 222.0, 347.0, -581.0, 2080.0, 1952.0, 4425.0, -5879.0, 7640.0, 5288.0, 33791.0, -41176.0, 74856.0],
    [-1.0, 21.0, -38.0, 196.0, 225.0, 294.0, -645.0, 2087.0, 1893.0, 4063.0, -6237.0, 8092.0, 4561.0, 31947.0, -43006.0, 74630.0],
    [-1.0, 19.0, -41.0, 190.0, 227.0, 244.0, -711.0, 2085.0, 1822.0, 3705.0, -6589.0, 8492.0, 3776.0, 30112.0, -44821.0, 74313.0],
    [-1.0, 17.0, -45.0, 183.0, 228.0, 197.0, -779.0, 2075.0, 1739.0, 3351.0, -6935.0, 8840.0, 2935.0, 28289.0, -46617.0, 73908.0],
    [-1.0, 16.0, -49.0, 176.0, 228.0, 153.0, -848.0, 2057.0, 1644.0, 3004.0, -7271.0, 9139.0, 2037.0, 26482.0, -48390.0, 73415.0],
    [-2.0, 14.0, -53.0, 169.0, 227.0, 111.0, -919.0, 2032.0, 1535.0, 2663.0, -7597.0, 9389.0, 1082.0, 24694.0, -50137.0, 72835.0],
    [-2.0, 13.0, -58.0, 161.0, 224.0, 72.0, -991.0, 2001.0, 1414.0, 2330.0, -7910.0, 9592.0, 70.0, 22929.0, -51853.0, 72169.0],
    [-2.0, 11.0, -63.0, 154.0, 221.0, 36.0, -1064.0, 1962.0, 1280.0, 2006.0, -8209.0, 9750.0, -998.0, 21189.0, -53534.0, 71420.0],
    [-2.0, 10.0, -68.0, 147.0, 215.0, 2.0, -1137.0, 1919.0, 1131.0, 1692.0, -8491.0, 9863.0, -2122.0, 19478.0, -55178.0, 70590.0],
    [-3.0, 9.0, -73.0, 139.0, 208.0, -29.0, -1210.0, 1870.0, 970.0, 1388.0, -8755.0, 9935.0, -3300.0, 17799.0, -56778.0, 69679.0],
    [-3.0, 8.0, -79.0, 132.0, 200.0, -57.0, -1283.0, 1817.0, 794.0, 1095.0, -8998.0, 9966.0, -4533.0, 16155.0, -58333.0, 68692.0],
    [-4.0, 7.0, -85.0, 125.0, 189.0, -83.0, -1356.0, 1759.0, 605.0, 814.0, -9219.0, 9959.0, -5818.0, 14548.0, -59838.0, 67629.0],
    [-4.0, 7.0, -91.0, 117.0, 177.0, -106.0, -1428.0, 1698.0, 402.0, 545.0, -9416.0, 9916.0, -7154.0, 12980.0, -61289.0, 66494.0],
    [-5.0, 6.0, -97.0, 111.0, 163.0, -127.0, -1498.0, 1634.0, 185.0, 288.0, -9585.0, 9838.0, -8540.0, 11455.0, -62684.0, 65290.0],
];
