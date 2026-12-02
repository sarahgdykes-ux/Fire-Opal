//! The player's volume setting: a level from 0 (silent) to [`Volume::MAX`],
//! changed one step at a time and saved with the game.

use crate::save::{SaveData, SaveError};

/// A volume level. [`Volume::DEFAULT`] plays sounds at the loudness the game
/// was tuned for; higher levels are louder and 0 is silent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    level: u8,
}

impl Volume {
    pub const MAX: u8 = 10;
    pub const DEFAULT: u8 = 5;

    /// A volume at `level`, limited to [`MAX`](Self::MAX).
    pub fn new(level: u8) -> Self {
        Self { level: level.min(Self::MAX) }
    }

    pub fn level(&self) -> u8 {
        self.level
    }

    pub fn is_silent(&self) -> bool {
        self.level == 0
    }

    /// One step louder (stops at the top).
    pub fn louder(&mut self) {
        self.level = (self.level + 1).min(Self::MAX);
    }

    /// One step quieter (stops at silent).
    pub fn quieter(&mut self) {
        self.level = self.level.saturating_sub(1);
    }

    /// Moves `steps` levels (negative is quieter); returns whether it changed.
    pub fn step(&mut self, steps: i32) -> bool {
        let before = self.level;
        self.level = (i32::from(self.level) + steps).clamp(0, i32::from(Self::MAX)) as u8;
        self.level != before
    }

    /// What to multiply a sound's tuned volume by: 1.0 at the default level,
    /// 0.0 when silent, 2.0 at the top.
    pub fn gain(&self) -> f32 {
        f32::from(self.level) / f32::from(Self::DEFAULT)
    }

    /// The level as a percentage of the top, e.g. 50.
    pub fn percent(&self) -> u32 {
        u32::from(self.level) * 100 / u32::from(Self::MAX)
    }

    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        data.set("volume", self.level)
    }

    /// Reads what [`save_into`](Self::save_into) wrote. Saves from before the
    /// slider have none (`Ok(None)`: keep the current setting); a damaged
    /// value is an error.
    pub fn load_from(data: &SaveData) -> Result<Option<Volume>, SaveError> {
        if data.get("volume").is_none() {
            return Ok(None);
        }
        let level = data.require_u32("volume")?;
        if level > u32::from(Self::MAX) {
            return Err(SaveError(format!("'volume' of {level} is more than the top level ({})", Self::MAX)));
        }
        Ok(Some(Volume::new(level as u8)))
    }
}

impl Default for Volume {
    fn default() -> Self {
        Self::new(Self::DEFAULT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_plays_at_the_tuned_loudness() {
        assert_eq!(Volume::default().gain(), 1.0);
        assert_eq!(Volume::default().percent(), 50);
    }

    #[test]
    fn it_stops_at_both_ends() {
        let mut v = Volume::default();
        for _ in 0..20 {
            v.louder();
        }
        assert_eq!(v.level(), Volume::MAX);
        assert_eq!(v.gain(), 2.0);
        for _ in 0..20 {
            v.quieter();
        }
        assert!(v.is_silent());
        assert_eq!(v.gain(), 0.0);
    }

    #[test]
    fn step_reports_whether_anything_changed() {
        let mut v = Volume::new(Volume::MAX);
        assert!(!v.step(1));
        assert!(v.step(-3));
        assert_eq!(v.level(), 7);
        assert!(v.step(-100));
        assert!(!v.step(-1));
    }

    #[test]
    fn new_limits_the_level() {
        assert_eq!(Volume::new(200).level(), Volume::MAX);
    }

    #[test]
    fn it_round_trips_through_a_save() {
        let mut data = SaveData::new();
        Volume::new(8).save_into(&mut data).unwrap();
        assert_eq!(Volume::load_from(&data).unwrap(), Some(Volume::new(8)));
        let text = data.to_text();
        let back = SaveData::from_text(&text).unwrap();
        assert_eq!(Volume::load_from(&back).unwrap(), Some(Volume::new(8)));
    }

    #[test]
    fn old_saves_without_volume_keep_the_current_setting() {
        assert_eq!(Volume::load_from(&SaveData::new()).unwrap(), None);
    }

    #[test]
    fn damaged_values_are_refused() {
        for bad in ["11", "loud", "-1", "2.5"] {
            let mut data = SaveData::new();
            data.set("volume", bad).unwrap();
            assert!(Volume::load_from(&data).is_err(), "{bad}");
        }
    }
}
