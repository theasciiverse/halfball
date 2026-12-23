//! Sound: every knock is made here from damped tones and noise, mixed into
//! one stereo stream that miniaudio (audio.c) plays.

use std::sync::{Arc, Mutex};

const RATE: u32 = 44_100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Cue,
    Ball,
    Cushion,
    Pocket,
    Foul,
    Win,
}

const ALL: [Sound; 6] = [Sound::Cue, Sound::Ball, Sound::Cushion, Sound::Pocket, Sound::Foul, Sound::Win];

struct Voice {
    data: Arc<Vec<f32>>,
    at: usize,
    left: f32,
    right: f32,
}

static VOICES: Mutex<Vec<Voice>> = Mutex::new(Vec::new());

unsafe extern "C" {
    fn hb_audio_start(fill: extern "C" fn(*mut f32, u32), rate: u32) -> i32;
    fn hb_audio_stop();
}

extern "C" fn fill(out: *mut f32, frames: u32) {
    if out.is_null() {
        return;
    }
    // miniaudio hands over an interleaved stereo buffer of this many frames
    let out = unsafe { std::slice::from_raw_parts_mut(out, frames as usize * 2) };
    out.fill(0.0);
    let Ok(mut voices) = VOICES.lock() else { return };
    for v in voices.iter_mut() {
        for (o, s) in out.chunks_exact_mut(2).zip(&v.data[v.at..]) {
            o[0] += s * v.left;
            o[1] += s * v.right;
        }
        v.at = (v.at + frames as usize).min(v.data.len());
    }
    voices.retain(|v| v.at < v.data.len());
    for s in out {
        *s = s.tanh();
    }
}

/// Tones (frequency, loudness, seconds to fade to a third) and noise, struck
/// at `at` seconds.
fn strike(out: &mut Vec<f32>, at: f32, tones: &[(f32, f32, f32)], noise: (f32, f32)) {
    let longest = tones.iter().map(|t| t.2).fold(noise.1, f32::max) * 6.0;
    let (start, n) = ((at * RATE as f32) as usize, (longest * RATE as f32) as usize);
    if out.len() < start + n {
        out.resize(start + n, 0.0);
    }
    let mut seed = 0x9e37_79b9u32;
    let mut low = 0.0;
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        low += (white - low) * 0.35;
        let mut s = low * noise.0 * (-t / noise.1).exp();
        for &(f, vol, fade) in tones {
            s += (std::f32::consts::TAU * f * t).sin() * vol * (-t / fade).exp();
        }
        out[start + i] += s * (t / 0.0004).min(1.0);
    }
}

fn make(s: Sound) -> Vec<f32> {
    let mut o = Vec::new();
    match s {
        Sound::Cue => strike(&mut o, 0.0, &[(620.0, 0.5, 0.012), (1450.0, 0.3, 0.006)], (0.5, 0.004)),
        Sound::Ball => strike(&mut o, 0.0, &[(2350.0, 0.45, 0.007), (3900.0, 0.3, 0.005), (6100.0, 0.15, 0.003)], (0.4, 0.0015)),
        Sound::Cushion => strike(&mut o, 0.0, &[(95.0, 0.7, 0.035), (170.0, 0.35, 0.02)], (0.35, 0.012)),
        Sound::Pocket => {
            strike(&mut o, 0.0, &[(210.0, 0.5, 0.03), (430.0, 0.25, 0.015)], (0.5, 0.015));
            strike(&mut o, 0.11, &[(260.0, 0.35, 0.025), (900.0, 0.12, 0.01)], (0.3, 0.012));
            strike(&mut o, 0.19, &[(230.0, 0.25, 0.03), (1900.0, 0.1, 0.006)], (0.2, 0.03));
        }
        Sound::Foul => {
            strike(&mut o, 0.0, &[(233.0, 0.25, 0.09)], (0.0, 0.01));
            strike(&mut o, 0.14, &[(196.0, 0.25, 0.14)], (0.0, 0.01));
        }
        Sound::Win => {
            for (i, f) in [523.25, 659.25, 783.99, 1046.5].into_iter().enumerate() {
                strike(&mut o, i as f32 * 0.12, &[(f, 0.25, 0.16), (f * 2.0, 0.08, 0.08)], (0.0, 0.01));
            }
        }
    }
    o
}

pub struct Audio {
    on: bool,
    pub muted: bool,
    sounds: Vec<Arc<Vec<f32>>>,
}

impl Audio {
    /// No device at all, for tests and still frames.
    pub fn silent() -> Audio {
        Audio { on: false, muted: true, sounds: Vec::new() }
    }

    pub fn new(muted: bool) -> Audio {
        let on = unsafe { hb_audio_start(fill, RATE) } != 0;
        if !on {
            log::warn!("no sound device");
        }
        Audio { on, muted, sounds: ALL.iter().map(|&s| Arc::new(make(s))).collect() }
    }

    /// `vol` 0 to 1, `pan` -1 (left) to 1 (right).
    pub fn play(&self, s: Sound, vol: f64, pan: f64) {
        if !self.on || self.muted || vol < 0.004 {
            return;
        }
        let i = ALL.iter().position(|&a| a == s).unwrap();
        let (vol, pan) = (vol.min(1.0) as f32, pan.clamp(-1.0, 1.0) as f32 * 0.6);
        if let Ok(mut v) = VOICES.lock()
            && v.len() < 48
        {
            v.push(Voice { data: self.sounds[i].clone(), at: 0, left: vol * (1.0 - pan), right: vol * (1.0 + pan) });
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        if self.on {
            unsafe { hb_audio_stop() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_start_and_end_quietly() {
        for s in ALL {
            let d = make(s);
            assert!(d[0].abs() < 0.01 && d.last().unwrap().abs() < 0.02, "{s:?}");
            assert!(d.iter().any(|x| x.abs() > 0.1), "{s:?} is audible");
        }
    }
}
