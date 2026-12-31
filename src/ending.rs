//! Where the audio file ends: when the last bar is over and nothing rings any more, or after the seconds the score or --tail asks for
use crate::dsp::*;
/// How long the sound may go on after the last bar if nobody says how long, in seconds. An echo with a lot of feedback takes minutes to fade
const LONGEST: usize = 60;
/// Below this nothing can be heard (-90 dB). Also well above the rounding errors that notes leave when they are taken out of a mix
const QUIET: f32 = 3.2e-5;
/// The end moves in steps of 0.1 s, so that a rounding error does not change it
const STEP: usize = SR / 10;
/// The fade if the file ends while something still sounds
const FADE: usize = SR / 4;

pub struct Ending {
    /// The length of the bars, in samples
    pub song: usize,
    /// How many samples to go on after that. None is until it is quiet
    tail: Option<usize>,
}
impl Ending {
    pub fn new(song: f64, tail: Option<f64>) -> Ending {
        let samples = |x: f64| (x * SR as f64) as usize;
        Ending { song: samples(song), tail: tail.map(samples) }
    }
    /// Nothing is rendered from this sample on. It stays the same while a short tail is changed, because the old mixes are only good for the same limit
    pub fn limit(&self) -> usize {
        self.song + self.tail.unwrap_or(0).max(LONGEST * SR)
    }
    /// Cuts off the silence at the end
    fn trim(&self, o: &mut Stereo) {
        let last = |c: &[f32]| c.iter().rposition(|x| x.abs() > QUIET).map_or(0, |i| i + 1);
        let end = last(&o.l).max(last(&o.r));
        o.resize((self.song + end.saturating_sub(self.song).next_multiple_of(STEP)).min(self.limit()))
    }
    /// Sends the song through the effects that the score put on the output (if any), and ends it. Also says if something still sounded there
    pub fn finish(&self, mut o: Stereo, effects: &crate::webaudio::Master) -> Result<(Stereo, bool), String> {
        let mut is_cut = false;
        if let Some(tail) = self.tail {
            is_cut = o.peak(self.song + tail, usize::MAX) > QUIET;
            o.resize(self.song + tail);
            o = effects.run(o)?;
            is_cut |= o.peak(o.len().saturating_sub(SR / 100), usize::MAX) > QUIET
        } else {
            self.trim(&mut o);
            if effects.is_on() {
                (o, is_cut) = self.ring(o, effects)?
            }
            self.trim(&mut o);
            is_cut |= o.len() == self.limit()
        }
        if is_cut {
            let n = FADE.min(o.len() - self.song);
            let a = o.len() - n;
            for c in [&mut o.l, &mut o.r] {
                for (i, x) in c[a..].iter_mut().enumerate() {
                    *x *= 1.0 - (i + 1) as f32 / n as f32
                }
            }
        }
        Ok((o, is_cut))
    }
    /// The effects can ring too. How long is only known for some, so listen to the end, and give it more time if it is still fading
    fn ring(&self, o: Stereo, effects: &crate::webaudio::Master) -> Result<(Stereo, bool), String> {
        let n = o.len();
        let (known, has_loop) = effects.ringing();
        let first = known + if has_loop { 8.0 } else { 2.0 };
        for extra in [(first * SR as f64) as usize, LONGEST * SR] {
            let mut x = Stereo { l: o.l.clone(), r: o.r.clone() };
            x.resize((n + extra).min(self.limit()).max(n));
            let mut y = effects.run(x)?;
            let part = ((y.len() - n) / 2).min(SR * 3 / 2);
            let (before, after) = (y.peak(n, n + part), y.peak(y.len() - part, y.len()));
            if after <= QUIET {
                return Ok((y, false));
            }
            // noise or a hum that never stops
            if after > before * 0.9 {
                y.resize(n.max(self.song + 2 * SR).min(y.len()));
                return Ok((y, true));
            }
            if !has_loop || y.len() == self.limit() {
                return Ok((y, false));
            }
        }
        unreachable!("the second try reaches the limit")
    }
}
