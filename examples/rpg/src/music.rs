//! Background music, made in code: each tune is a melody and a bass line
//! written as note names, with optional drums, rendered to one loop of WAV
//! data. The engine repeats the loop for as long as the map is on screen.
//!
//! Like the sound effects, all of this is plain data and maths, so it is
//! tested without a sound device.

use crate::sfx::{wav_bytes, SAMPLE_RATE};

/// Which tune is playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Track {
    Village,
    Cabin,
    Forest,
    Town,
    Hollow,
    Battle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Wave {
    Sine,
    Square,
    Triangle,
}

/// One note: a frequency in Hz (0 for a rest) held for some beats.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Note {
    freq: f32,
    beats: f32,
}

/// The frequency of a note name like "C5", "F#4" or "Bb2".
fn frequency(name: &str) -> Option<f32> {
    let mut chars = name.chars();
    let letter = chars.next()?;
    let base = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest: String = chars.collect();
    let (shift, octave) = match rest.chars().next()? {
        '#' => (1, &rest[1..]),
        'b' => (-1, &rest[1..]),
        _ => (0, &rest[..]),
    };
    let octave: i32 = octave.parse().ok().filter(|o| (0..=8).contains(o))?;
    let midi = 12 * (octave + 1) + base + shift;
    Some(440.0 * 2f32.powf((midi - 69) as f32 / 12.0))
}

/// Notes from text like "E5/1 G5/0.5 R/1" (name/beats; R is a rest).
fn notes(text: &str) -> Vec<Note> {
    text.split_whitespace()
        .map(|word| {
            let (name, beats) = word.split_once('/').unwrap_or_else(|| panic!("note '{word}' needs /beats"));
            let beats: f32 = beats.parse().unwrap_or_else(|_| panic!("note '{word}' has bad beats"));
            assert!(beats > 0.0, "note '{word}' must last some time");
            let freq = if name == "R" { 0.0 } else { frequency(name).unwrap_or_else(|| panic!("unknown note '{name}'")) };
            Note { freq, beats }
        })
        .collect()
}

struct Tune {
    bpm: f32,
    melody: Vec<Note>,
    melody_wave: Wave,
    melody_volume: f32,
    bass: Vec<Note>,
    bass_wave: Wave,
    bass_volume: f32,
    drums: bool,
}

impl Tune {
    fn beats(&self) -> f32 {
        self.melody.iter().map(|n| n.beats).sum()
    }
}

impl Track {
    pub const ALL: [Track; 6] = [Track::Village, Track::Cabin, Track::Forest, Track::Town, Track::Hollow, Track::Battle];

    /// The name the tune is registered under with the engine.
    pub fn name(self) -> &'static str {
        match self {
            Track::Village => "music_village",
            Track::Cabin => "music_cabin",
            Track::Forest => "music_forest",
            Track::Town => "music_town",
            Track::Hollow => "music_hollow",
            Track::Battle => "music_battle",
        }
    }

    /// The tune for a map (by its name), if it has one.
    pub fn for_map(map: &str) -> Option<Track> {
        match map {
            "village" => Some(Track::Village),
            "cabin" => Some(Track::Cabin),
            "forest" => Some(Track::Forest),
            "town" => Some(Track::Town),
            "hollow" | "hollow2" => Some(Track::Hollow),
            _ => None,
        }
    }

    fn tune(self) -> Tune {
        match self {
            // Bright and bouncy, in C major.
            Track::Village => Tune {
                bpm: 96.0,
                melody: notes(
                    "E5/1 G5/1 C6/2  B5/1 G5/1 E5/2  F5/1 A5/1 C6/2  B5/1 A5/1 G5/2 \
                     E5/1 G5/1 C6/1 E6/1  D6/1 B5/1 G5/2  A5/1 F5/1 D5/1 G5/1  C5/3 R/1",
                ),
                melody_wave: Wave::Square,
                melody_volume: 0.35,
                bass: notes(
                    "C3/2 G3/2  C3/2 G3/2  F3/2 C4/2  G3/2 D4/2  C3/2 G3/2  G3/2 D4/2  F3/2 G3/2  C3/4",
                ),
                bass_wave: Wave::Triangle,
                bass_volume: 0.6,
                drums: false,
            },
            // Slow and soft, in A minor.
            Track::Cabin => Tune {
                bpm: 66.0,
                melody: notes("A4/2 C5/2  E5/3 R/1  D5/2 F5/2  E5/3 R/1  C5/2 E5/2  D5/2 B4/2  C5/2 B4/2  A4/4"),
                melody_wave: Wave::Sine,
                melody_volume: 0.5,
                bass: notes("A2/4  A2/4  F2/4  E2/4  C3/4  G2/4  F2/2 E2/2  A2/4"),
                bass_wave: Wave::Sine,
                bass_volume: 0.5,
                drums: false,
            },
            // Sparse and a little mysterious, in D minor.
            Track::Forest => Tune {
                bpm: 84.0,
                melody: notes(
                    "D5/1 R/1 F5/1 A5/1  G5/2 F5/1 D5/1  C5/1 R/1 D5/1 F5/1  E5/3 R/1 \
                     D5/1 F5/1 A5/1 C6/1  A5/2 G5/2  F5/1 E5/1 D5/2  D5/4",
                ),
                melody_wave: Wave::Sine,
                melody_volume: 0.5,
                bass: notes("D3/4  D3/4  Bb2/4  A2/4  D3/4  G2/4  A2/2 C3/2  D3/4"),
                bass_wave: Wave::Triangle,
                bass_volume: 0.55,
                drums: false,
            },
            // Steady and cheerful, in G major: a market-day march.
            Track::Town => Tune {
                bpm: 108.0,
                melody: notes(
                    "G5/1 B5/1 D6/2  C6/1 A5/1 F#5/2  G5/1 B5/1 D6/1 G6/1  F#6/2 D6/2 \
                     E6/1 C6/1 A5/2  B5/1 G5/1 D5/2  C6/1 B5/1 A5/1 F#5/1  G5/3 R/1",
                ),
                melody_wave: Wave::Square,
                melody_volume: 0.3,
                bass: notes("G3/2 D4/2  G3/2 D4/2  C3/2 G3/2  D3/2 A3/2  G3/2 D4/2  D3/2 A3/2  C3/2 D3/2  G3/4"),
                bass_wave: Wave::Triangle,
                bass_volume: 0.6,
                drums: true,
            },
            // Slow, low and dripping with echo, in D minor.
            Track::Hollow => Tune {
                bpm: 60.0,
                melody: notes("D4/2 F4/2  A4/3 R/1  Bb4/2 A4/2  F4/3 R/1  D4/2 F4/2  A4/2 C5/2  E5/2 D5/2  A4/3 R/1"),
                melody_wave: Wave::Sine,
                melody_volume: 0.45,
                bass: notes("D2/4  D2/4  Bb2/4  F2/4  D2/4  F2/4  A2/4  D2/4"),
                bass_wave: Wave::Sine,
                bass_volume: 0.6,
                drums: false,
            },
            // Fast and driving, in E minor, with drums.
            Track::Battle => Tune {
                bpm: 152.0,
                melody: notes(
                    "E5/0.5 E5/0.5 G5/0.5 B5/0.5 A5/1 G5/1  E5/0.5 E5/0.5 G5/0.5 B5/0.5 D6/1 B5/1 \
                     C6/0.5 B5/0.5 A5/0.5 G5/0.5 E5/2  F#5/0.5 A5/0.5 D6/0.5 A5/0.5 F#5/2 \
                     E5/0.5 E5/0.5 G5/0.5 B5/0.5 A5/1 G5/1  B5/0.5 B5/0.5 D6/0.5 B5/0.5 G5/1 E5/1 \
                     C6/1 B5/1 A5/1 G5/1  B5/2 R/0.5 E5/0.5 E5/1",
                ),
                melody_wave: Wave::Square,
                melody_volume: 0.28,
                bass: notes(&format!(
                    "{}{}{}{}{}{}{}{}",
                    "E2/0.5 ".repeat(8),
                    "E2/0.5 ".repeat(8),
                    "C3/0.5 ".repeat(8),
                    "D3/0.5 ".repeat(8),
                    "E2/0.5 ".repeat(8),
                    "E2/0.5 ".repeat(8),
                    format!("{}{}", "C3/0.5 ".repeat(4), "D3/0.5 ".repeat(4)),
                    "E2/0.5 ".repeat(8),
                )),
                bass_wave: Wave::Triangle,
                bass_volume: 0.6,
                drums: true,
            },
        }
    }

    /// One loop of the tune as 16-bit mono samples at [`SAMPLE_RATE`].
    pub fn samples(self) -> Vec<i16> {
        let tune = self.tune();
        let seconds_per_beat = 60.0 / tune.bpm;
        let total = (tune.beats() * seconds_per_beat * SAMPLE_RATE as f32).round() as usize;
        let mut mix = vec![0.0_f32; total];
        render_voice(&mut mix, &tune.melody, tune.melody_wave, tune.melody_volume, seconds_per_beat);
        render_voice(&mut mix, &tune.bass, tune.bass_wave, tune.bass_volume, seconds_per_beat);
        if tune.drums {
            render_drums(&mut mix, tune.beats() as usize, seconds_per_beat);
        }
        mix.iter().map(|v| (v * 0.5 * i16::MAX as f32).clamp(-32_000.0, 32_000.0) as i16).collect()
    }

    /// One loop as a complete WAV file.
    pub fn wav(self) -> Vec<u8> {
        wav_bytes(&self.samples())
    }

    /// How long one loop lasts, in seconds.
    #[cfg(test)]
    pub fn seconds(self) -> f32 {
        let tune = self.tune();
        tune.beats() * 60.0 / tune.bpm
    }
}

fn oscillator(wave: Wave, phase: f32) -> f32 {
    match wave {
        Wave::Sine => (phase * std::f32::consts::TAU).sin(),
        Wave::Square => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        Wave::Triangle => 4.0 * (phase - 0.5).abs() - 1.0,
    }
}

/// Adds a line of notes into `mix`, each plucked: a soft start, then a fade to silence.
fn render_voice(mix: &mut [f32], line: &[Note], wave: Wave, volume: f32, seconds_per_beat: f32) {
    let mut start = 0.0_f32; // in beats
    for note in line {
        let from = (start * seconds_per_beat * SAMPLE_RATE as f32).round() as usize;
        let to = (((start + note.beats) * seconds_per_beat * SAMPLE_RATE as f32).round() as usize).min(mix.len());
        start += note.beats;
        if note.freq <= 0.0 || to <= from {
            continue;
        }
        let len = (to - from) as f32;
        let mut phase = 0.0_f32;
        for (i, slot) in mix[from..to].iter_mut().enumerate() {
            phase = (phase + note.freq / SAMPLE_RATE as f32).fract();
            let frac = i as f32 / len;
            let attack = (i as f32 / (0.006 * SAMPLE_RATE as f32)).min(1.0);
            let envelope = attack * (1.0 - frac).powf(0.6);
            *slot += oscillator(wave, phase) * volume * envelope;
        }
    }
}

/// A kick on every beat and a snare on the second and fourth beat of each bar.
fn render_drums(mix: &mut [f32], beats: usize, seconds_per_beat: f32) {
    let mut noise = 0x1234_5678_u32;
    for beat in 0..beats {
        let at = (beat as f32 * seconds_per_beat * SAMPLE_RATE as f32).round() as usize;
        let kick_len = (0.09 * SAMPLE_RATE as f32) as usize;
        let mut phase = 0.0_f32;
        for i in 0..kick_len.min(mix.len().saturating_sub(at)) {
            let frac = i as f32 / kick_len as f32;
            phase = (phase + (130.0 - 80.0 * frac) / SAMPLE_RATE as f32).fract();
            mix[at + i] += oscillator(Wave::Sine, phase) * 0.7 * (1.0 - frac);
        }
        if beat % 4 == 1 || beat % 4 == 3 {
            let snare_len = (0.07 * SAMPLE_RATE as f32) as usize;
            for i in 0..snare_len.min(mix.len().saturating_sub(at)) {
                let frac = i as f32 / snare_len as f32;
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let n = (noise as f32 / u32::MAX as f32) * 2.0 - 1.0;
                mix[at + i] += n * 0.35 * (1.0 - frac);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn note_names_become_frequencies() {
        let close = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(close(frequency("A4").unwrap(), 440.0));
        assert!(close(frequency("A5").unwrap(), 880.0));
        assert!(close(frequency("C4").unwrap(), 261.63));
        assert!(close(frequency("F#4").unwrap(), frequency("Gb4").unwrap()));
        assert!(frequency("H4").is_none());
        assert!(frequency("C").is_none());
        assert!(frequency("C9").is_none());
        assert!(frequency("").is_none());
    }

    #[test]
    fn note_text_is_parsed_with_rests() {
        let n = notes("E5/1 R/0.5 G5/2");
        assert_eq!(n.len(), 3);
        assert_eq!((n[1].freq, n[1].beats), (0.0, 0.5));
        assert_eq!(n[2].beats, 2.0);
    }

    #[test]
    fn every_track_has_a_unique_name_and_maps_cleanly() {
        let names: HashSet<_> = Track::ALL.iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), Track::ALL.len());
        assert_eq!(Track::for_map("village"), Some(Track::Village));
        assert_eq!(Track::for_map("cabin"), Some(Track::Cabin));
        assert_eq!(Track::for_map("forest"), Some(Track::Forest));
        assert_eq!(Track::for_map("town"), Some(Track::Town));
        assert_eq!(Track::for_map("hollow"), Some(Track::Hollow));
        assert_eq!(Track::for_map("hollow2"), Some(Track::Hollow));
        assert_eq!(Track::for_map("nowhere"), None);
    }

    #[test]
    fn melody_and_bass_fill_whole_bars_of_the_same_length() {
        for track in Track::ALL {
            let tune = track.tune();
            let melody: f32 = tune.melody.iter().map(|n| n.beats).sum();
            let bass: f32 = tune.bass.iter().map(|n| n.beats).sum();
            assert_eq!(melody, bass, "{track:?}: the bass must be as long as the melody or the loop drifts");
            assert_eq!(melody % 4.0, 0.0, "{track:?}: whole 4-beat bars");
            assert_eq!(melody, 32.0, "{track:?}: eight bars");
        }
    }

    #[test]
    fn loops_are_a_sensible_length_not_silent_not_clipped_and_seamless() {
        for track in Track::ALL {
            let samples = track.samples();
            let seconds = samples.len() as f32 / SAMPLE_RATE as f32;
            assert!((track.seconds() - seconds).abs() < 0.01, "{track:?}");
            assert!((8.0..=40.0).contains(&seconds), "{track:?} loops every {seconds} s");
            let peak = samples.iter().map(|s| (*s as i32).abs()).max().unwrap();
            assert!(peak > 3_000, "{track:?} is nearly silent (peak {peak})");
            assert!(peak < 32_000, "{track:?} clips (peak {peak})");
            // A loop that starts and ends near silence has no click at the seam.
            assert!((samples[0] as i32).abs() < 1_500, "{track:?} starts with a jump");
            assert!((samples[samples.len() - 1] as i32).abs() < 1_500, "{track:?} ends with a jump");
            let tail = &samples[samples.len() - 200..];
            assert!(tail.iter().all(|s| (*s as i32).abs() < 3_000), "{track:?} should fade out before looping");
        }
    }

    #[test]
    fn tracks_are_deterministic_and_different_from_each_other() {
        for track in Track::ALL {
            assert_eq!(track.samples(), track.samples(), "{track:?}");
        }
        let lengths: HashSet<usize> = Track::ALL.iter().map(|t| t.samples().len()).collect();
        assert_eq!(lengths.len(), Track::ALL.len(), "two tunes have exactly the same length");
    }

    #[test]
    fn tunes_are_about_equally_loud_and_differ_in_tempo() {
        let rms = |t: Track| {
            let s = t.samples();
            (s.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
        };
        let levels: Vec<f64> = Track::ALL.iter().map(|t| rms(*t)).collect();
        let (low, high) = (levels.iter().cloned().fold(f64::MAX, f64::min), levels.iter().cloned().fold(0.0, f64::max));
        assert!(high < low * 1.3, "switching tunes shouldn't jump in volume: {levels:?}");
        assert!(Track::Battle.seconds() < Track::Village.seconds(), "battle tempo is quicker");
        assert!(Track::Cabin.seconds() > Track::Village.seconds(), "the cabin is slower");
    }

    #[test]
    fn the_wav_matches_the_samples() {
        let wav = Track::Cabin.wav();
        let samples = Track::Cabin.samples();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize, samples.len() * 2);
        assert_eq!(wav.len(), 44 + samples.len() * 2);
    }
}
