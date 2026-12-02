//! Sound effects, made in code: each one is a few short tones (sine, square
//! or noise) with a quick fade, turned into a WAV file in memory.
//!
//! Everything here is plain data and maths, so it is tested without a sound
//! device. The game queues [`Sfx`] values and plays them through the engine.

use engine_rpg::EventKind;

/// Samples per second of every generated sound (mono, 16-bit).
pub const SAMPLE_RATE: u32 = 22_050;

/// Quietest and loudest the whole set is scaled to (1.0 would reach the limit).
const MASTER: f32 = 0.6;
const ATTACK_SECONDS: f32 = 0.004;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sfx {
    Pickup,
    Till,
    Plant,
    Water,
    Harvest,
    LevelUp,
    Coin,
    Hit,
    Crit,
    Miss,
    Heal,
    Tame,
    Victory,
    Defeat,
    Door,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Wave {
    Sine,
    Square,
    Noise,
}

/// A steady or sliding pitch (`from` to `to` Hz, ignored for noise) for `ms`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tone {
    wave: Wave,
    from: f32,
    to: f32,
    ms: u32,
    volume: f32,
}

const fn tone(wave: Wave, from: f32, to: f32, ms: u32, volume: f32) -> Tone {
    Tone { wave, from, to, ms, volume }
}

impl Sfx {
    pub const ALL: [Sfx; 16] = [
        Sfx::Pickup,
        Sfx::Till,
        Sfx::Plant,
        Sfx::Water,
        Sfx::Harvest,
        Sfx::LevelUp,
        Sfx::Coin,
        Sfx::Hit,
        Sfx::Crit,
        Sfx::Miss,
        Sfx::Heal,
        Sfx::Tame,
        Sfx::Victory,
        Sfx::Defeat,
        Sfx::Door,
        Sfx::Deny,
    ];

    /// The name the sound is registered under with the engine.
    pub fn name(self) -> &'static str {
        match self {
            Sfx::Pickup => "pickup",
            Sfx::Till => "till",
            Sfx::Plant => "plant",
            Sfx::Water => "water",
            Sfx::Harvest => "harvest",
            Sfx::LevelUp => "level_up",
            Sfx::Coin => "coin",
            Sfx::Hit => "hit",
            Sfx::Crit => "crit",
            Sfx::Miss => "miss",
            Sfx::Heal => "heal",
            Sfx::Tame => "tame",
            Sfx::Victory => "victory",
            Sfx::Defeat => "defeat",
            Sfx::Door => "door",
            Sfx::Deny => "deny",
        }
    }

    fn tones(self) -> Vec<Tone> {
        use Wave::*;
        match self {
            Sfx::Pickup => vec![tone(Square, 660.0, 880.0, 80, 0.5)],
            Sfx::Till => vec![tone(Noise, 0.0, 0.0, 70, 0.6), tone(Sine, 110.0, 70.0, 90, 0.7)],
            Sfx::Plant => vec![tone(Sine, 300.0, 420.0, 80, 0.6)],
            Sfx::Water => vec![tone(Noise, 0.0, 0.0, 220, 0.25)],
            Sfx::Harvest => vec![tone(Sine, 523.0, 523.0, 70, 0.6), tone(Sine, 659.0, 659.0, 70, 0.6), tone(Sine, 784.0, 784.0, 120, 0.6)],
            Sfx::LevelUp => vec![
                tone(Square, 523.0, 523.0, 100, 0.45),
                tone(Square, 659.0, 659.0, 100, 0.45),
                tone(Square, 784.0, 784.0, 100, 0.45),
                tone(Square, 1047.0, 1047.0, 240, 0.45),
            ],
            Sfx::Coin => vec![tone(Square, 988.0, 988.0, 60, 0.4), tone(Square, 1319.0, 1319.0, 170, 0.4)],
            Sfx::Hit => vec![tone(Noise, 0.0, 0.0, 70, 0.7), tone(Square, 180.0, 90.0, 90, 0.5)],
            Sfx::Crit => vec![tone(Noise, 0.0, 0.0, 100, 0.8), tone(Square, 320.0, 60.0, 180, 0.6)],
            Sfx::Miss => vec![tone(Sine, 400.0, 200.0, 150, 0.35)],
            Sfx::Heal => vec![tone(Sine, 440.0, 880.0, 240, 0.55)],
            Sfx::Tame => vec![
                tone(Sine, 523.0, 523.0, 90, 0.55),
                tone(Sine, 659.0, 659.0, 90, 0.55),
                tone(Sine, 784.0, 784.0, 90, 0.55),
                tone(Sine, 659.0, 659.0, 90, 0.55),
                tone(Sine, 1047.0, 1047.0, 220, 0.55),
            ],
            Sfx::Victory => vec![
                tone(Square, 523.0, 523.0, 120, 0.45),
                tone(Square, 523.0, 523.0, 120, 0.45),
                tone(Square, 523.0, 523.0, 120, 0.45),
                tone(Square, 784.0, 784.0, 380, 0.45),
            ],
            Sfx::Defeat => vec![tone(Square, 392.0, 392.0, 200, 0.4), tone(Square, 330.0, 330.0, 200, 0.4), tone(Square, 262.0, 262.0, 420, 0.4)],
            Sfx::Door => vec![tone(Sine, 220.0, 330.0, 140, 0.45)],
            Sfx::Deny => vec![tone(Square, 150.0, 150.0, 110, 0.4), tone(Square, 120.0, 120.0, 150, 0.4)],
        }
    }

    /// How long the sound lasts, in milliseconds.
    #[cfg(test)]
    pub fn duration_ms(self) -> u32 {
        self.tones().iter().map(|t| t.ms).sum()
    }

    /// The sound as 16-bit mono samples at [`SAMPLE_RATE`].
    pub fn samples(self) -> Vec<i16> {
        let mut out = Vec::new();
        let mut noise = 0x2545_F491_u32 ^ (self as u32).wrapping_mul(0x9E37_79B1);
        for t in self.tones() {
            let n = (SAMPLE_RATE as u64 * t.ms as u64 / 1000) as usize;
            let mut phase = 0.0_f32;
            for i in 0..n {
                let frac = i as f32 / n as f32;
                let seconds = i as f32 / SAMPLE_RATE as f32;
                let freq = t.from + (t.to - t.from) * frac;
                phase = (phase + freq / SAMPLE_RATE as f32).fract();
                let raw = match t.wave {
                    Wave::Sine => (phase * std::f32::consts::TAU).sin(),
                    Wave::Square => {
                        if phase < 0.5 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    Wave::Noise => {
                        noise ^= noise << 13;
                        noise ^= noise >> 17;
                        noise ^= noise << 5;
                        (noise as f32 / u32::MAX as f32) * 2.0 - 1.0
                    }
                };
                // A quick fade in (no click) and a fade out to silence.
                let envelope = (seconds / ATTACK_SECONDS).min(1.0) * (1.0 - frac).powf(0.8);
                out.push((raw * t.volume * envelope * MASTER * i16::MAX as f32) as i16);
            }
        }
        out
    }

    /// The sound as a complete WAV file (what the audio player loads).
    pub fn wav(self) -> Vec<u8> {
        wav_bytes(&self.samples())
    }
}

/// A WAV file holding `samples` (16-bit, mono, [`SAMPLE_RATE`]).
pub fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes()); // size of the fmt chunk
    out.extend_from_slice(&1_u16.to_le_bytes()); // plain PCM
    out.extend_from_slice(&1_u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // bytes per second
    out.extend_from_slice(&2_u16.to_le_bytes()); // bytes per frame
    out.extend_from_slice(&16_u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// The sound for one battle event, if it has one.
pub fn for_event(kind: &EventKind) -> Option<Sfx> {
    match kind {
        EventKind::Attack { crit: true, .. } => Some(Sfx::Crit),
        EventKind::Attack { .. } => Some(Sfx::Hit),
        EventKind::Miss { .. } => Some(Sfx::Miss),
        EventKind::Heal { .. } | EventKind::Healed { .. } => Some(Sfx::Heal),
        EventKind::Tamed { .. } => Some(Sfx::Tame),
        EventKind::TameFailed { .. } | EventKind::RunFailed { .. } => Some(Sfx::Deny),
        EventKind::Victory { .. } => Some(Sfx::Victory),
        EventKind::Defeat => Some(Sfx::Defeat),
        EventKind::Defend { .. } | EventKind::Ability { .. } | EventKind::Fled { .. } | EventKind::Fell { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_sound_has_a_unique_name_and_is_listed_once() {
        let names: HashSet<_> = Sfx::ALL.iter().map(|s| s.name()).collect();
        assert_eq!(names.len(), Sfx::ALL.len());
        let kinds: HashSet<_> = Sfx::ALL.iter().collect();
        assert_eq!(kinds.len(), Sfx::ALL.len());
        assert!(names.iter().all(|n| n.chars().all(|c| c.is_ascii_lowercase() || c == '_')));
    }

    #[test]
    fn sounds_have_sensible_lengths_and_are_not_silent_or_clipped() {
        for sfx in Sfx::ALL {
            let samples = sfx.samples();
            let expected: usize = sfx.tones().iter().map(|t| (SAMPLE_RATE as u64 * t.ms as u64 / 1000) as usize).sum();
            assert_eq!(samples.len(), expected, "{sfx:?}");
            assert!((40..=1200).contains(&sfx.duration_ms()), "{sfx:?} lasts {} ms", sfx.duration_ms());
            let peak = samples.iter().map(|s| (*s as i32).abs()).max().unwrap();
            assert!(peak > 2_000, "{sfx:?} is nearly silent (peak {peak})");
            assert!(peak < 25_000, "{sfx:?} is too loud (peak {peak})");
            assert!((samples[samples.len() - 1] as i32).abs() < 600, "{sfx:?} should fade out, not cut off");
            assert!((samples[0] as i32).abs() < 3_000, "{sfx:?} should start softly");
        }
    }

    #[test]
    fn sounds_are_the_same_every_time_and_differ_from_each_other() {
        for sfx in Sfx::ALL {
            assert_eq!(sfx.samples(), sfx.samples(), "{sfx:?}");
        }
        let all: HashSet<Vec<i16>> = Sfx::ALL.iter().map(|s| s.samples()).collect();
        assert_eq!(all.len(), Sfx::ALL.len(), "two sounds came out identical");
    }

    #[test]
    fn the_wav_file_has_a_valid_header_matching_its_data() {
        for sfx in Sfx::ALL {
            let wav = sfx.wav();
            let samples = sfx.samples();
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..16], b"WAVEfmt ");
            assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, wav.len() - 8, "{sfx:?}");
            assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1, "PCM");
            assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1, "mono");
            assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), SAMPLE_RATE);
            assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16, "16-bit");
            assert_eq!(&wav[36..40], b"data");
            let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
            assert_eq!(data_len, samples.len() * 2);
            assert_eq!(wav.len(), 44 + data_len);
            let first = i16::from_le_bytes(wav[44..46].try_into().unwrap());
            assert_eq!(first, samples[0]);
        }
    }

    #[test]
    fn battle_events_map_to_sounds() {
        let attack = |crit| EventKind::Attack { attacker: "A".into(), target: "B".into(), damage: 3, crit };
        assert_eq!(for_event(&attack(false)), Some(Sfx::Hit));
        assert_eq!(for_event(&attack(true)), Some(Sfx::Crit));
        assert_eq!(for_event(&EventKind::Miss { attacker: "A".into(), target: "B".into() }), Some(Sfx::Miss));
        assert_eq!(for_event(&EventKind::Healed { name: "A".into(), amount: 3 }), Some(Sfx::Heal));
        assert_eq!(for_event(&EventKind::Tamed { name: "A".into() }), Some(Sfx::Tame));
        assert_eq!(for_event(&EventKind::TameFailed { name: "A".into() }), Some(Sfx::Deny));
        assert_eq!(for_event(&EventKind::Victory { xp: 3 }), Some(Sfx::Victory));
        assert_eq!(for_event(&EventKind::Defeat), Some(Sfx::Defeat));
        assert_eq!(for_event(&EventKind::Defend { name: "A".into() }), None);
        assert_eq!(for_event(&EventKind::Fell { name: "A".into() }), None);
    }
}
