//! Playing sound effects and music, mute and volume.

use super::*;

impl RpgGame {
    /// Queues a sound effect (played at the end of the frame).
    pub(crate) fn play(&mut self, sound: Sfx) {
        if self.sfx.len() < 32 {
            self.sfx.push(sound);
        }
    }

    /// Hands the queued sounds to the engine (which stays silent without a
    /// sound device). The sounds are generated and loaded on the first call.
    pub(crate) fn play_queued_sounds(&mut self, engine: &mut Engine) {
        if !self.sounds_loaded {
            for sound in Sfx::ALL {
                engine.load_sound(sound.name(), Sound::new(sound.wav(), 1, sfx::SAMPLE_RATE));
            }
            for track in Track::ALL {
                engine.load_sound(track.name(), Sound::new(track.wav(), 1, sfx::SAMPLE_RATE));
            }
            self.sounds_loaded = true;
        }
        let (sfx_volume, music_volume) = (self.sfx_volume(), self.music_volume());
        if std::mem::take(&mut self.volume_dirty) {
            if let Some(handle) = self.music_handle {
                engine.set_sound_volume(handle, music_volume);
            }
        }
        for sound in self.take_sounds() {
            engine.play_sound(sound.name(), SoundSettings { volume: sfx_volume, speed: 1.0, looping: false });
        }
        if let Some(next) = self.music_change() {
            if let Some(handle) = self.music_handle.take() {
                engine.stop_sound(handle);
            }
            if let Some(track) = next {
                self.music_handle = engine.play_sound(track.name(), SoundSettings { volume: music_volume, speed: 1.0, looping: true });
            }
        }
    }

    /// The tune that should be playing now: the battle tune during a fight,
    /// otherwise the map's, and none while muted.
    pub(crate) fn wanted_music(&self) -> Option<Track> {
        if self.muted {
            None
        } else if self.battle.is_some() {
            Some(Track::Battle)
        } else {
            Track::for_map(&self.area.name)
        }
    }

    /// `Some(new tune)` when the music has to change (`Some(None)` means
    /// stop), remembering it; `None` when the right tune is already playing.
    pub(crate) fn music_change(&mut self) -> Option<Option<Track>> {
        let wanted = self.wanted_music();
        if wanted == self.music_now {
            return None;
        }
        self.music_now = wanted;
        Some(wanted)
    }

    /// Turns sound on or off (the M key).
    pub(crate) fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.sfx.clear();
        self.show_toast(if self.muted { "Sound off" } else { "Sound on" }.to_string());
    }

    /// The sounds to play now: none while muted. Empties the queue either way.
    pub(crate) fn take_sounds(&mut self) -> Vec<Sfx> {
        let queued = std::mem::take(&mut self.sfx);
        if self.muted {
            Vec::new()
        } else {
            queued
        }
    }

    /// Left/right on the Volume entry of the pause menu: one step quieter
    /// (negative) or louder, with a blip to hear the new level.
    pub(crate) fn nudge_volume(&mut self, steps: i32) {
        let on_slider = self
            .pause
            .as_ref()
            .is_some_and(|p| p.screen == Screen::Main && p.main.selected() == Some(VOLUME_ENTRY));
        if on_slider && self.volume.step(steps) {
            self.volume_dirty = true;
            self.play(Sfx::Pickup);
        }
    }

    /// What sound effects and the music are played at: their tuned volume
    /// times the player's setting.
    pub(crate) fn sfx_volume(&self) -> f32 {
        (SFX_VOLUME * self.volume.gain()).min(1.0)
    }

    pub(crate) fn music_volume(&self) -> f32 {
        (MUSIC_VOLUME * self.volume.gain()).min(1.0)
    }
}
