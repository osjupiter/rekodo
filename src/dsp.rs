// Based on Strudel, rewritten in Rust by the rekodo project in December 2026. AGPL-3.0-or-later, see NOTICE.md
// Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel/src/branch/main/packages/superdough/superdough.mjs>
//! Building blocks for computing audio, without external libraries
use std::f32::consts::PI;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
pub const SR: usize = 48000;
pub const F: f32 = SR as f32;

/// A stereo signal
#[derive(Clone, Default)]
pub struct Stereo {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}
impl Stereo {
    pub fn new(n: usize) -> Self {
        Stereo { l: vec![0.0; n], r: vec![0.0; n] }
    }
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.l.len()
    }
    /// Cuts the end off, or adds silence
    pub fn resize(&mut self, n: usize) {
        self.l.resize(n, 0.0);
        self.r.resize(n, 0.0)
    }
    /// The highest peak between two samples. Infinity if it holds something that is not a number
    pub fn peak(&self, a: usize, b: usize) -> f32 {
        [&self.l, &self.r]
            .into_iter()
            .flat_map(|c| &c[a.min(c.len())..b.min(c.len())])
            .fold(0.0, |a, x| if x.is_finite() { a.max(x.abs()) } else { f32::INFINITY })
    }
}
/// n zeros. vec![0.0; n] faults twice per page when it is added to, and with several threads the second fault stops all of them. Writing the zeros first avoids that
pub fn zero(n: usize) -> Vec<f32> {
    let mut o = Vec::with_capacity(n);
    std::hint::black_box(&mut o).resize(n, 0.0);
    o
}
pub struct Rng(pub u32);
impl Rng {
    pub fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
}

#[derive(Clone, Copy)]
pub struct Biq {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}
impl Biq {
    pub fn new(kind: &str, hz: f32, q: f32, db: f32) -> Self {
        let w = 2.0 * PI * (hz / F).min(0.49);
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let a = 10f32.powf(db / 40.0);
        let (b, d) = match kind {
            "lp" => ([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
            "hp" => ([(1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
            "bp" => ([al, 0.0, -al], [1.0 + al, -2.0 * c, 1.0 - al]),
            "hs" => {
                let k = 2.0 * a.sqrt() * al;
                (
                    [a * ((a + 1.0) + (a - 1.0) * c + k), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - k)],
                    [(a + 1.0) - (a - 1.0) * c + k, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - k],
                )
            }
            _ => ([1.0 + al * a, -2.0 * c, 1.0 - al * a], [1.0 + al / a, -2.0 * c, 1.0 - al / a]), // pk
        };
        Biq { b: b.map(|x| x / d[0]), a: [d[1] / d[0], d[2] / d[0]], z: [0.0; 2] }
    }
    #[inline]
    pub fn go(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}
pub struct Fft {
    n: usize,
    tw: Vec<(f32, f32)>,
    rev: Vec<u32>,
}
impl Fft {
    pub fn new(n: usize) -> Self {
        let mut tw = vec![];
        let mut m = 2;
        while m <= n {
            for k in 0..m / 2 {
                let (s, c) = (-2.0 * std::f64::consts::PI * k as f64 / m as f64).sin_cos();
                tw.push((c as f32, s as f32))
            }
            m *= 2
        }
        let b = n.trailing_zeros();
        Fft { n, tw, rev: (0..n as u32).map(|i| i.reverse_bits() >> (32 - b)).collect() }
    }
    pub fn go(&self, re: &mut [f32], im: &mut [f32]) {
        for i in 0..self.n {
            let j = self.rev[i] as usize;
            if i < j {
                re.swap(i, j);
                im.swap(i, j)
            }
        }
        // stages 2 and 4 are written out together
        for (a, b) in re.as_chunks_mut::<4>().0.iter_mut().zip(im.as_chunks_mut::<4>().0) {
            let (p, q, r, s) = (a[0] + a[1], a[0] - a[1], a[2] + a[3], a[2] - a[3]);
            let (t, u, v, w) = (b[0] + b[1], b[0] - b[1], b[2] + b[3], b[2] - b[3]);
            *a = [p + r, q + w, p - r, q - w];
            *b = [t + v, u - s, t - v, u + s];
        }
        // the rest two stages at a time, which halves the trips to memory
        let mut h = 4;
        while h * 4 <= self.n {
            let (t1, t2) = (&self.tw[h - 1..2 * h - 1], &self.tw[2 * h - 1..4 * h - 1]);
            let (t2, t3) = t2.split_at(h);
            for (a, b) in re.chunks_exact_mut(4 * h).zip(im.chunks_exact_mut(4 * h)) {
                let ((a0, a), (b0, b)) = (a.split_at_mut(h), b.split_at_mut(h));
                let ((a1, a), (b1, b)) = (a.split_at_mut(h), b.split_at_mut(h));
                let ((a2, a3), (b2, b3)) = (a.split_at_mut(h), b.split_at_mut(h));
                let cmul = |x: f32, y: f32, t: (f32, f32)| (x * t.0 - y * t.1, x * t.1 + y * t.0);
                for i in 0..h {
                    let (x1, y1) = cmul(a1[i], b1[i], t1[i]);
                    let (x3, y3) = cmul(a3[i], b3[i], t1[i]);
                    let (p0, q0, p1, q1) = (a0[i] + x1, b0[i] + y1, a0[i] - x1, b0[i] - y1);
                    let (p2, q2) = cmul(a2[i] + x3, b2[i] + y3, t2[i]);
                    let (p3, q3) = cmul(a2[i] - x3, b2[i] - y3, t3[i]);
                    (a0[i], b0[i], a2[i], b2[i]) = (p0 + p2, q0 + q2, p0 - p2, q0 - q2);
                    (a1[i], b1[i], a3[i], b3[i]) = (p1 + p3, q1 + q3, p1 - p3, q1 - q3);
                }
            }
            h *= 4
        }
        if h < self.n {
            let t = &self.tw[h - 1..];
            let ((a0, a1), (b0, b1)) = (re.split_at_mut(h), im.split_at_mut(h));
            for i in 0..h {
                let (x, y) = (a1[i] * t[i].0 - b1[i] * t[i].1, a1[i] * t[i].1 + b1[i] * t[i].0);
                (a1[i], b1[i]) = (a0[i] - x, b0[i] - y);
                a0[i] += x;
                b0[i] += y
            }
        }
    }
}
/// A reverb built like Strudel's room (noise that fades and gets darker)
pub fn room_ir(secs: f64, fade: f64, lp: f64, dim: f64, seed: u32) -> [Vec<f32>; 2] {
    let (lp, dim) = (lp.min(23990.0), dim.min(23990.0));
    let mut g = Rng(seed | 1);
    let m = (secs * 1.5 * SR as f64) as usize;
    let nd = secs * SR as f64;
    let mut o = [0, 1].map(|_| {
        let mut v: Vec<f32> = (0..m).map(|i| (g.f() * 2.0 - 1.0) * (0.001f64.powf(i as f64 / nd)) as f32).collect();
        let fi = (fade * SR as f64).round() as usize;
        for i in 0..fi.min(m) {
            v[i] *= i as f32 / fi as f32
        }
        if lp == 0.0 {
            return v;
        }
        let mut z = [0f32; 4];
        for (i, x) in v.iter_mut().enumerate() {
            let f = (lp + (dim - lp) * (i as f64 / nd).min(1.0)) as f32;
            let w = 2.0 * PI * f / F;
            let (s, c) = w.sin_cos();
            let al = s / 2.0;
            let a0 = 1.0 + al;
            let (b0, b1) = ((1.0 - c) / 2.0 / a0, (1.0 - c) / a0);
            let y = b0 * *x + b1 * z[0] + b0 * z[1] + 2.0 * c / a0 * z[2] - (1.0 - al) / a0 * z[3];
            z = [*x, z[0], y, z[2]];
            *x = y
        }
        v
    });
    normalize_pair(&mut o);
    o
}
/// Sets the level of a reverb by the same rule as WebAudio
fn normalize_pair(o: &mut [Vec<f32>; 2]) {
    let m = o[0].len();
    let p: f64 = o.iter().flatten().map(|x| (*x as f64).powi(2)).sum::<f64>() / (2 * m) as f64;
    let k = (1.0 / p.sqrt().max(0.000125) * 0.00125 * 44100.0 / SR as f64) as f32;
    for v in o {
        for x in v {
            *x *= k
        }
    }
}
/// Uses a recording as the impulse response. A speed below 1 plays it backwards (like Strudel's irspeed)
pub fn clip_ir(c: &[std::sync::Arc<Vec<f32>>; 2], secs: f64, speed: f64, start: f64) -> [Vec<f32>; 2] {
    let mut o = [0, 1].map(|i| {
        let v = &c[i];
        let n = v.len();
        let offset = (start.clamp(0.0, 1.0) * n as f64).floor();
        (0..n)
            .map(|i| {
                if i as f64 >= secs * SR as f64 {
                    return 0.0;
                }
                let p = (offset + i as f64 * speed.abs()) as usize % n;
                if speed < 1.0 && p > 0 { v[n - p] } else { v[p] }
            })
            .collect()
    });
    normalize_pair(&mut o);
    o
}
/// Prepares each Fft length only once
fn fft(n: usize) -> Arc<Fft> {
    static F: Mutex<BTreeMap<usize, Arc<Fft>>> = Mutex::new(BTreeMap::new());
    F.lock().unwrap().entry(n).or_insert_with(|| Arc::new(Fft::new(n))).clone()
}
/// Applies a reverb to a long signal (block convolution). What runs past o is not computed
pub fn convolve(x: &[f32], h: &[f32], o: &mut [f32]) {
    let (x, h) = (&x[..x.len().min(o.len())], &h[..h.len().min(o.len())]);
    if h.is_empty() || x.is_empty() {
        return;
    }
    let n = (h.len() + x.len()).next_power_of_two().min((h.len() * 2).next_power_of_two().max(1 << 12));
    let b = n - h.len();
    let ff = fft(n);
    let (mut hr, mut hi) = (h.to_vec(), vec![0.0; n]);
    hr.resize(n, 0.0);
    ff.go(&mut hr, &mut hi);
    let active: Vec<usize> = (0..x.len().div_ceil(b)).filter(|k| x[k * b..x.len().min((k + 1) * b)].iter().any(|y| *y != 0.0)).collect();
    // two blocks at once, one as the real part and one as the imaginary part
    for k in active.chunks(2) {
        let fetch = |k: Option<&usize>| {
            let mut v = k.map_or(vec![], |k| x[k * b..x.len().min((k + 1) * b)].to_vec());
            v.resize(n, 0.0);
            v
        };
        let (mut a, mut z) = (fetch(k.first()), fetch(k.get(1)));
        ff.go(&mut a, &mut z);
        for (((a, z), hr), hi) in a.iter_mut().zip(&mut z).zip(&hr).zip(&hi) {
            let (p, q) = (*a * hr - *z * hi, *a * hi + *z * hr);
            *a = p;
            *z = -q
        }
        ff.go(&mut a, &mut z);
        for (k, (c, f)) in k.iter().zip([(&a, 1.0 / n as f32), (&z, -1.0 / n as f32)]) {
            for (y, c) in o[(k * b).min(x.len())..].iter_mut().zip(c) {
                *y += c * f
            }
        }
    }
}
