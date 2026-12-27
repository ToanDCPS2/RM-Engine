//! A small spectrum analyser for the A-Bot speaker's visualizer, modelled on
//! `funkin.vis.dsp.SpectralAnalyzer` as `ABotVis` configures it: 7 log-spaced bars
//! up to 22 kHz. Tuned by ear and by `vis_levels` over the Weekend 1 songs: a
//! 2048-point FFT (so the low bars each get their own bins), bars from 50 Hz,
//! a pink-noise tilt, and levels mapped from -48..3 dB, so the bass bars peak
//! only on the loud hits instead of sitting at the top.

use crate::audio::Pcm;

const FFT_N: usize = 2048;
const MIN_DB: f32 = -48.0;
const MAX_DB: f32 = 3.0;
const MIN_FREQ: f32 = 50.0;
const MAX_FREQ: f32 = 22000.0;
/// Treble boost, dB per octave.
const TILT_DB: f32 = 5.0;
/// Largest change of a bar level per update (`maxDelta`).
const MAX_DELTA: f32 = 0.1;

pub struct Analyzer<const BARS: usize> {
    pub levels: [f32; BARS],
}

impl<const BARS: usize> Default for Analyzer<BARS> {
    fn default() -> Self {
        Self { levels: [0.0; BARS] }
    }
}

/// In-place radix-2 FFT.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (ang * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * c - im[b] * s;
                let ti = re[b] * s + im[b] * c;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

impl<const BARS: usize> Analyzer<BARS> {
    /// Analyse the audio playing at `pos_ms` and move the bars toward it.
    pub fn update(&mut self, pcm: &Pcm, pos_ms: f64) {
        let mut re = [0.0f32; FFT_N];
        let mut im = [0.0f32; FFT_N];
        let frames = pcm.frames();
        let start = (pos_ms / 1000.0 * pcm.rate as f64) as i64;
        if pos_ms >= 0.0 && (start as usize) < frames {
            for (i, r) in re.iter_mut().enumerate() {
                let f = start as usize + i;
                if f >= frames {
                    break;
                }
                let mono = (pcm.samples[f * 2] + pcm.samples[f * 2 + 1]) * 0.5;
                // Hann window.
                let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FFT_N - 1) as f32).cos();
                *r = mono * w;
            }
        }
        fft(&mut re, &mut im);
        let bin_hz = pcm.rate as f32 / FFT_N as f32;
        let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt() * 4.0 / FFT_N as f32;
        for (bar, level) in self.levels.iter_mut().enumerate() {
            let ratio = MAX_FREQ / MIN_FREQ;
            let lo = MIN_FREQ * ratio.powf(bar as f32 / BARS as f32);
            let hi = MIN_FREQ * ratio.powf((bar + 1) as f32 / BARS as f32);
            let k0 = ((lo / bin_hz).floor() as usize).clamp(1, FFT_N / 2 - 1);
            let k1 = ((hi / bin_hz).ceil() as usize).clamp(k0, FFT_N / 2 - 1);
            let peak = (k0..=k1).map(mag).fold(0.0f32, f32::max);
            // Music has far more energy low down: a pink-noise tilt (dB per
            // octave above the lowest bar's) keeps every bar moving.
            let octaves = ((lo * hi).sqrt() / MIN_FREQ).log2();
            let db = 20.0 * peak.max(1e-9).log10() + TILT_DB * octaves;
            let target = ((db - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0);
            *level += (target - *level).clamp(-MAX_DELTA, MAX_DELTA);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often each bar sits at each of its 7 heights over a whole song
    /// (`RM_VIS_SONG=path/to/Inst.ogg cargo test vis_levels -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn vis_levels() {
        let path = std::env::var("RM_VIS_SONG").expect("RM_VIS_SONG");
        let pcm = Pcm::load_ogg(std::path::Path::new(&path)).unwrap();
        let mut a = Analyzer::<7>::default();
        let mut hist = [[0u32; 7]; 7];
        let len_ms = pcm.frames() as f64 / pcm.rate as f64 * 1000.0;
        let mut t = 0.0;
        while t < len_ms {
            a.update(&pcm, t);
            for (b, l) in a.levels.iter().enumerate() {
                hist[b][((l * 6.0).round() as usize).min(6)] += 1;
            }
            t += 1000.0 / 60.0;
        }
        for (b, h) in hist.iter().enumerate() {
            let n: u32 = h.iter().sum();
            let pct: Vec<String> = h.iter().map(|c| format!("{:3}", c * 100 / n)).collect();
            println!("bar {b}: {}", pct.join(" "));
        }
    }
}
