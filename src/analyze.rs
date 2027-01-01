//! --analyze: what a song sounds like in numbers, for those who cannot hear it. Loudness as ears weigh it (ITU-R BS.1770), peaks, the balance of low, mid and high,
//! and how wide it is. Everything is measured once in steps of 0.1 s and kept, so that other bars, or a song with one sound changed, take only a moment
use crate::dsp::*;

const STEP: usize = SR / 10;
const DIR: &str = "cache/measure";
/// Where low ends and where high begins, in Hz
const SPLIT: [f64; 2] = [250.0, 4000.0];
/// The two filters of BS.1770 at 48 kHz: what the head does to sound, and less weight for the bass
const WEIGHT: [[f64; 5]; 2] = [
    [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585],
    [1.0, -2.0, 1.0, -1.99004745483398, 0.99007225036621],
];

/// A filter in double precision, because 38 Hz at 48 kHz is too fine for single
#[derive(Clone, Copy)]
struct Filter([f64; 5], [f64; 2]);
impl Filter {
    fn pass(hz: f64, is_high: bool) -> Filter {
        let w = 2.0 * std::f64::consts::PI * hz / SR as f64;
        let (a, c) = (w.sin() * std::f64::consts::FRAC_1_SQRT_2, w.cos());
        let (n, b) = (1.0 + a, if is_high { 1.0 + c } else { 1.0 - c });
        Filter([b / 2.0 / n, if is_high { -b } else { b } / n, b / 2.0 / n, -2.0 * c / n, (1.0 - a) / n], [0.0; 2])
    }
    #[inline]
    fn go(&mut self, x: f64) -> f64 {
        let Filter(k, z) = self;
        let y = k[0] * x + z[0];
        z[0] = k[1] * x - k[3] * y + z[1];
        z[1] = k[2] * x - k[4] * y;
        y
    }
    fn is_still(&self) -> bool {
        self.1.iter().all(|x| x.abs() < 1e-9)
    }
}
/// The sums of one step: power as heard, the part of it that differs between the sides, the parts below and above SPLIT, and the peak
#[derive(Clone, Copy, Default)]
struct Step([f64; 5]);
#[derive(Clone)]
pub struct Steps(Vec<Step>);

/// Between two samples the sound can be louder than both, and that is what clips later, for example in an MP3. So look at four points for each sample
const TAPS: usize = 12;
fn between() -> [[f64; TAPS]; 3] {
    std::array::from_fn(|k| {
        std::array::from_fn(|i| {
            let pi = std::f64::consts::PI;
            let t = i as f64 - (TAPS / 2) as f64 + 1.0 - (k + 1) as f64 / 4.0;
            (pi * t).sin() / (pi * t) * (0.5 + 0.5 * (pi * t / (TAPS as f64 / 2.0 + 0.5)).cos())
        })
    })
}
pub fn measure(o: &Stereo) -> Steps {
    let points = between();
    let new = || {
        let p = |hz, high| Filter::pass(hz, high);
        [
            Filter(WEIGHT[0], [0.0; 2]),
            Filter(WEIGHT[1], [0.0; 2]),
            p(SPLIT[0], false),
            p(SPLIT[0], false),
            p(SPLIT[1], true),
            p(SPLIT[1], true),
        ]
    };
    let mut filters = [new(), new()];
    let sides = [&o.l, &o.r];
    let steps = (0..o.len().div_ceil(STEP)).map(|i| {
        let (a, z) = (i * STEP, ((i + 1) * STEP).min(o.len()));
        if sides.iter().all(|c| c[a..z].iter().all(|x| *x == 0.0)) && filters.iter().flatten().all(Filter::is_still) {
            return Step::default();
        }
        let mut s = [0.0; 5];
        for j in a..z {
            let mut heard = [0.0; 2];
            for ((f, c), heard) in filters.iter_mut().zip(sides).zip(&mut heard) {
                let y = f[0].go(c[j] as f64);
                let y = f[1].go(y);
                let low = f[2].go(y);
                let low = f[3].go(low);
                let high = f[4].go(y);
                let high = f[5].go(high);
                s[2] += low * low;
                s[3] += high * high;
                *heard = y
            }
            let d = heard[0] - heard[1];
            s[0] += heard[0] * heard[0] + heard[1] * heard[1];
            s[1] += d * d / 2.0
        }
        for c in sides {
            for j in a..z {
                let p = c[j].abs() as f64;
                s[4] = s[4].max(p);
                if p > 0.5 {
                    for h in &points {
                        let v: f64 = h
                            .iter()
                            .enumerate()
                            .map(|(k, h)| h * (j + k + 1).checked_sub(TAPS / 2).and_then(|i| c.get(i)).map_or(0.0, |x| *x as f64))
                            .sum();
                        s[4] = s[4].max(v.abs())
                    }
                }
            }
        }
        Step(s)
    });
    Steps(steps.collect())
}
fn round(x: f64, digits: usize) -> String {
    let t = format!("{x:.digits$}");
    if t.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') {
        "0".into()
    } else {
        t.strip_suffix(".0").map_or(t.clone(), |x| x.into())
    }
}
fn level(power: f64, add: f64) -> String {
    if power > 1e-10 { round(10.0 * power.log10() + add, 1) } else { "null".into() }
}
impl Steps {
    /// The numbers for the steps that lie between two times in seconds, as the inside of a JSON object, and the loudness to sort by. Silence has no loudness
    fn sum_up(&self, from: f64, to: f64) -> (String, Option<f64>) {
        let (a, z) = ((from * 10.0 - 0.01).ceil() as usize, ((to * 10.0 + 0.01) as usize).min(self.0.len()));
        let v = &self.0[a.min(z)..z];
        let sum = |k: usize| v.iter().map(|x| x.0[k]).sum::<f64>();
        let peak = v.iter().fold(0.0, |a: f64, x| a.max(x.0[4]));
        // Blocks of 0.4 s, one every 0.1 s. Parts that are silent, or much quieter than the rest, do not pull the number down
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let blocks = v.windows(4).map(|x| x.iter().map(|x| x.0[0]).sum::<f64>() / (4 * STEP) as f64);
        let loud: Vec<f64> = blocks.filter(|x| *x > 10f64.powf((-70.0 + 0.691) / 10.0)).collect();
        let limit = if loud.is_empty() { 0.0 } else { mean(&loud) / 10.0 };
        let heard: Vec<f64> = loud.into_iter().filter(|x| *x > limit).collect();
        if heard.is_empty() {
            return (format!("\"lufs\":null,\"peak\":{}", level(peak * peak, 0.0)), None);
        }
        let (all, loudness) = (sum(0), mean(&heard));
        let (low, high) = ((sum(2) / all).clamp(0.0, 1.0), (sum(3) / all).clamp(0.0, 1.0));
        let percent = |x: f64| (x.clamp(0.0, 1.0) * 100.0).round();
        let text = format!(
            "\"lufs\":{},\"peak\":{},\"low\":{},\"mid\":{},\"high\":{},\"width\":{}",
            level(loudness, -0.691),
            level(peak * peak, 0.0),
            percent(low),
            percent(1.0 - low - high),
            percent(high),
            round(sum(1) / all, 2)
        );
        (text, Some(loudness))
    }
    fn load(key: u64) -> Option<Steps> {
        let b = std::fs::read(path(key)).ok()?;
        let v: Vec<f64> = b.as_chunks::<4>().0.iter().map(|x| f32::from_le_bytes(*x) as f64).collect();
        Some(Steps(v.as_chunks::<5>().0.iter().map(|x| Step(*x)).collect()))
    }
    fn save(&self, key: u64) {
        let b: Vec<u8> = self.0.iter().flat_map(|x| x.0).flat_map(|x| (x as f32).to_le_bytes()).collect();
        let part = crate::assets::temp_path(&path(key));
        let _ = std::fs::create_dir_all(DIR).and_then(|_| std::fs::write(&part, b)).and_then(|_| std::fs::rename(part, path(key)));
    }
}
fn path(key: u64) -> String {
    format!("{DIR}/{key:016x}")
}
pub fn is_known(key: u64) -> bool {
    std::fs::exists(path(key)).unwrap_or(false)
}
/// What was measured under this key before, or else a new measurement
pub fn recall(key: u64, render: impl FnOnce() -> Stereo) -> Steps {
    Steps::load(key).unwrap_or_else(|| {
        let o = measure(&render());
        o.save(key);
        o
    })
}
/// Forgets measurements of sounds and songs that are gone
pub fn tidy(used: &[u64]) {
    let used: Vec<String> = used.iter().map(|x| format!("{x:016x}")).collect();
    for x in std::fs::read_dir(DIR).into_iter().flatten().flatten() {
        if !used.iter().any(|u| *u == *x.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(x.path());
        }
    }
}
/// "all", or FIRST-LAST, counted from 1
pub fn read_bars(x: &str) -> Result<Option<(usize, usize)>, String> {
    if x == "all" {
        return Ok(None);
    }
    x.split_once('-')
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .filter(|(a, b)| *a > 0 && a <= b)
        .map(Some)
        .ok_or_else(|| format!("--analyze {x}: this has to be all, or the first and the last bar, such as 9-16"))
}
/// The JSON. `second` is how long a bar is
pub fn report(
    song: &Steps,
    sounds: &[(String, Steps)],
    bars: usize,
    second: f64,
    within: Option<(usize, usize)>,
) -> Result<String, String> {
    let (a, z) = within.unwrap_or((1, bars));
    if z > bars {
        return Err(format!("The song has {bars} bar{}", if bars == 1 { "" } else { "s" }));
    }
    let over = |x: &Steps, a: usize, z: usize| x.sum_up((a - 1) as f64 * second, z as f64 * second);
    let parts = (a..=z).step_by(if z - a < 32 { 4 } else { 8 });
    let size = if z - a < 32 { 4 } else { 8 };
    let parts: Vec<String> =
        parts.map(|b| (b, (b + size - 1).min(z))).map(|(b, e)| format!("  {{\"bars\":[{b},{e}],{}}}", over(song, b, e).0)).collect();
    let mut rows: Vec<(f64, String)> = sounds
        .iter()
        .filter_map(|(name, x)| Some((over(x, a, z), name)))
        .filter_map(|((t, l), name)| Some((l?, format!("  {{\"sound\":{name:?},{t}}}"))))
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let rows: Vec<String> = rows.into_iter().map(|x| x.1).collect();
    Ok(format!(
        "{{\"bars\":[{a},{z}],\"total\":{{{}}},\n\"parts\":[\n{}],\n\"sounds\":[\n{}]}}",
        over(song, a, z).0,
        parts.join(",\n"),
        rows.join(",\n")
    ))
}
