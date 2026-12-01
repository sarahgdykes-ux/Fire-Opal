//! The game clock and calendar: a day runs from 6:00 AM until 2:00 AM the
//! next morning, then the hero must sleep. Four seasons of 28 days make a year.
//!
//! The calendar only counts time. The game decides what a new day does (grow
//! crops, restore health, ...) when it calls [`Calendar::sleep`].

use std::fmt;

use crate::save::{SaveData, SaveError};

pub const DAYS_PER_SEASON: u32 = 28;
pub const DAYS_PER_YEAR: u32 = DAYS_PER_SEASON * 4;
/// A day starts at 6:00 AM.
pub const WAKE_HOUR: u32 = 6;
/// Game minutes from waking to the forced bedtime at 2:00 AM.
pub const DAY_MINUTES: u32 = 20 * 60;
/// Real seconds that pass for one game minute (so a day is about 14 minutes).
pub const SECONDS_PER_MINUTE: f32 = 0.7;
/// Saves refuse day counts beyond this (about 3,500 years).
const MAX_DAY: u32 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub const ALL: [Season; 4] = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter];

    pub fn name(self) -> &'static str {
        match self {
            Season::Spring => "Spring",
            Season::Summer => "Summer",
            Season::Autumn => "Autumn",
            Season::Winter => "Winter",
        }
    }

    /// Reads a season from its lowercase or capitalised name.
    pub fn from_name(name: &str) -> Option<Season> {
        Season::ALL.iter().copied().find(|s| s.name().eq_ignore_ascii_case(name))
    }
}

impl fmt::Display for Season {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    pub const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Weekday::Monday => "Monday",
            Weekday::Tuesday => "Tuesday",
            Weekday::Wednesday => "Wednesday",
            Weekday::Thursday => "Thursday",
            Weekday::Friday => "Friday",
            Weekday::Saturday => "Saturday",
            Weekday::Sunday => "Sunday",
        }
    }

    /// Reads a weekday from its name in any case ("sunday", "Sunday").
    pub fn from_name(name: &str) -> Option<Weekday> {
        Weekday::ALL.iter().copied().find(|d| d.name().eq_ignore_ascii_case(name))
    }
}

/// "8:00 AM", "12:00 PM", "12:00 AM" for a time given as minutes since
/// midnight (1440 reads as midnight).
pub fn clock_label(minutes: u32) -> String {
    let h = (minutes / 60) % 24;
    let m = minutes % 60;
    let suffix = if h < 12 { "AM" } else { "PM" };
    let h12 = match h % 12 {
        0 => 12,
        other => other,
    };
    format!("{h12}:{m:02} {suffix}")
}

/// What day it is and how far through it.
#[derive(Debug, Clone, PartialEq)]
pub struct Calendar {
    /// Days since the start: 0 is Spring 1 of year 1.
    day: u32,
    /// Game minutes since 6:00 AM, from 0 up to `DAY_MINUTES`.
    minutes: f32,
}

impl Default for Calendar {
    fn default() -> Self {
        Self::new()
    }
}

impl Calendar {
    /// Spring 1, year 1, 6:00 AM.
    pub fn new() -> Self {
        Self { day: 0, minutes: 0.0 }
    }

    /// Starts on `day` (0 = Spring 1, year 1) at `minutes` after 6:00 AM.
    /// Out-of-range values are clamped.
    pub fn at(day: u32, minutes: u32) -> Self {
        Self { day: day.min(MAX_DAY), minutes: minutes.min(DAY_MINUTES) as f32 }
    }

    /// Total days since the start (Spring 1, year 1 is day 0).
    pub fn day(&self) -> u32 {
        self.day
    }

    pub fn season(&self) -> Season {
        Season::ALL[((self.day % DAYS_PER_YEAR) / DAYS_PER_SEASON) as usize]
    }

    /// 1 to 28.
    pub fn day_of_season(&self) -> u32 {
        self.day % DAYS_PER_SEASON + 1
    }

    /// Year 1 is the first.
    pub fn year(&self) -> u32 {
        self.day / DAYS_PER_YEAR + 1
    }

    pub fn weekday(&self) -> Weekday {
        Weekday::ALL[(self.day % 7) as usize]
    }

    /// Whole game minutes since waking.
    pub fn minutes_since_wake(&self) -> u32 {
        self.minutes as u32
    }

    /// Minutes since midnight (360 at the start of the day, past 1440 never happens).
    fn clock_minutes(&self) -> u32 {
        (WAKE_HOUR * 60 + self.minutes_since_wake()) % (24 * 60)
    }

    /// 0 to 23 on a 24-hour clock (0, 1 are the small hours after midnight).
    pub fn hour(&self) -> u32 {
        self.clock_minutes() / 60
    }

    pub fn minute(&self) -> u32 {
        self.clock_minutes() % 60
    }

    /// True once it is bedtime: the clock stops until the hero sleeps.
    pub fn is_bedtime(&self) -> bool {
        self.minutes >= DAY_MINUTES as f32
    }

    /// Advances by `seconds` of real time. Returns true on the tick that
    /// reaches bedtime (once; the clock then waits for [`sleep`](Self::sleep)).
    /// Negative or non-finite amounts are ignored.
    pub fn tick(&mut self, seconds: f32) -> bool {
        if !seconds.is_finite() || seconds <= 0.0 || self.is_bedtime() {
            return false;
        }
        self.minutes = (self.minutes + seconds / SECONDS_PER_MINUTE).min(DAY_MINUTES as f32);
        self.is_bedtime()
    }

    /// Jumps forward by whole game minutes, stopping at bedtime. Returns true
    /// if that reached bedtime.
    pub fn skip_minutes(&mut self, minutes: u32) -> bool {
        if self.is_bedtime() {
            return false;
        }
        self.minutes = (self.minutes + minutes as f32).min(DAY_MINUTES as f32);
        self.is_bedtime()
    }

    /// Goes to sleep: the next day begins at 6:00 AM.
    pub fn sleep(&mut self) {
        self.day = (self.day + 1).min(MAX_DAY);
        self.minutes = 0.0;
    }

    /// "6:00 AM", "12:30 PM", "1:00 AM".
    pub fn clock_text(&self) -> String {
        clock_label(self.hour() * 60 + self.minute())
    }

    /// "Spring 1, Year 1".
    pub fn date_text(&self) -> String {
        format!("{} {}, Year {}", self.season(), self.day_of_season(), self.year())
    }

    /// How bright it is, from 0.3 (night) to 1.0 (daytime): the day starts a
    /// little dim (0.7) and brightens until 7 AM, dusk darkens from 6 PM until
    /// 9 PM, and the small hours after midnight are night.
    pub fn daylight(&self) -> f32 {
        let hours = self.clock_minutes() as f32 / 60.0;
        const NIGHT: f32 = 0.3;
        if hours < 6.0 {
            NIGHT
        } else if hours < 7.0 {
            0.7 + 0.3 * (hours - 6.0) // dawn
        } else if hours < 18.0 {
            1.0
        } else if hours < 21.0 {
            1.0 - (1.0 - NIGHT) * (hours - 18.0) / 3.0 // dusk
        } else {
            NIGHT
        }
    }

    /// Writes `calendar.day` and `calendar.minutes`.
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        data.set("calendar.day", self.day)?;
        data.set("calendar.minutes", self.minutes_since_wake())
    }

    /// Reads what [`save_into`](Self::save_into) wrote, checking it is in range.
    pub fn load_from(data: &SaveData) -> Result<Calendar, SaveError> {
        let day = data.require_u32("calendar.day")?;
        let minutes = data.require_u32("calendar.minutes")?;
        if day > MAX_DAY {
            return Err(SaveError(format!("'calendar.day' of {day} is too large")));
        }
        if minutes > DAY_MINUTES {
            return Err(SaveError(format!("'calendar.minutes' of {minutes} is past bedtime ({DAY_MINUTES})")));
        }
        Ok(Calendar::at(day, minutes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u32, hour: u32, minute: u32) -> Calendar {
        // `hour` is the clock hour counted from waking, so 6 is the start of the day.
        Calendar::at(day, (hour - WAKE_HOUR) * 60 + minute)
    }

    #[test]
    fn it_starts_on_the_first_spring_morning() {
        let c = Calendar::new();
        assert_eq!((c.season(), c.day_of_season(), c.year()), (Season::Spring, 1, 1));
        assert_eq!(c.weekday(), Weekday::Monday);
        assert_eq!(c.clock_text(), "6:00 AM");
        assert_eq!(c.date_text(), "Spring 1, Year 1");
        assert!(!c.is_bedtime());
    }

    #[test]
    fn seasons_and_years_roll_over_on_schedule() {
        let day = |d| Calendar::at(d, 0);
        assert_eq!((day(27).season(), day(27).day_of_season()), (Season::Spring, 28));
        assert_eq!((day(28).season(), day(28).day_of_season()), (Season::Summer, 1));
        assert_eq!(day(56).season(), Season::Autumn);
        assert_eq!(day(84).season(), Season::Winter);
        assert_eq!((day(111).season(), day(111).day_of_season(), day(111).year()), (Season::Winter, 28, 1));
        assert_eq!((day(112).season(), day(112).day_of_season(), day(112).year()), (Season::Spring, 1, 2));
        assert_eq!(day(7).weekday(), Weekday::Monday);
        assert_eq!(day(6).weekday(), Weekday::Sunday);
    }

    #[test]
    fn the_clock_text_covers_noon_midnight_and_the_small_hours() {
        assert_eq!(at(0, 12, 0).clock_text(), "12:00 PM");
        assert_eq!(at(0, 12, 5).clock_text(), "12:05 PM");
        assert_eq!(at(0, 13, 30).clock_text(), "1:30 PM");
        assert_eq!(at(0, 23, 59).clock_text(), "11:59 PM");
        assert_eq!(at(0, 24, 0).clock_text(), "12:00 AM");
        assert_eq!(at(0, 25, 15).clock_text(), "1:15 AM");
        assert_eq!(Calendar::at(0, DAY_MINUTES).clock_text(), "2:00 AM");
        assert_eq!(at(0, 25, 15).hour(), 1);
    }

    #[test]
    fn time_passes_with_real_seconds_and_stops_at_bedtime() {
        let mut c = Calendar::new();
        assert!(!c.tick(SECONDS_PER_MINUTE * 10.0 + 0.001));
        assert_eq!(c.clock_text(), "6:10 AM");
        assert!(!c.tick(0.0) && !c.tick(-5.0) && !c.tick(f32::NAN) && !c.tick(f32::INFINITY));
        assert_eq!(c.clock_text(), "6:10 AM", "bad amounts change nothing");

        assert!(c.tick(SECONDS_PER_MINUTE * DAY_MINUTES as f32 * 2.0), "reaches bedtime");
        assert!(c.is_bedtime());
        assert_eq!(c.clock_text(), "2:00 AM", "the clock does not run past bedtime");
        assert!(!c.tick(100.0), "bedtime is only reported once");
        assert_eq!(c.day(), 0, "the day does not end by itself");
    }

    #[test]
    fn a_game_day_takes_about_fourteen_real_minutes() {
        let mut c = Calendar::new();
        let mut seconds = 0.0_f32;
        while !c.tick(1.0 / 60.0) {
            seconds += 1.0 / 60.0;
            assert!(seconds < 2000.0);
        }
        assert!((seconds - 840.0).abs() < 2.0, "{seconds}s");
    }

    #[test]
    fn sleeping_starts_the_next_morning() {
        let mut c = at(3, 20, 0);
        c.sleep();
        assert_eq!(c.day(), 4);
        assert_eq!(c.clock_text(), "6:00 AM");
        let mut bedtime = Calendar::at(27, DAY_MINUTES);
        assert!(bedtime.is_bedtime());
        bedtime.sleep();
        assert!(!bedtime.is_bedtime());
        assert_eq!((bedtime.season(), bedtime.day_of_season()), (Season::Summer, 1));
    }

    #[test]
    fn skipping_minutes_stops_at_bedtime() {
        let mut c = Calendar::new();
        assert!(!c.skip_minutes(60));
        assert_eq!(c.clock_text(), "7:00 AM");
        assert!(c.skip_minutes(10_000));
        assert!(c.is_bedtime());
        assert!(!c.skip_minutes(5));
    }

    #[test]
    fn it_gets_dark_in_the_evening_and_bright_in_the_morning() {
        let light = |h, m| at(0, h, m).daylight();
        assert_eq!(light(12, 0), 1.0);
        assert_eq!(light(18, 0), 1.0);
        assert!(light(19, 30) < 1.0 && light(19, 30) > 0.3);
        assert!(light(18, 30) > light(19, 30) && light(19, 30) > light(20, 30));
        assert_eq!(light(21, 0), 0.3);
        assert_eq!(light(24, 30), 0.3);
        assert_eq!(light(25, 59), 0.3);
        assert!((light(6, 0) - 0.7).abs() < 1e-6, "wake up in the dim");
        assert!(light(6, 30) > light(6, 0));
        assert_eq!(light(7, 0), 1.0);
    }

    #[test]
    fn season_names_parse() {
        assert_eq!(Season::from_name("spring"), Some(Season::Spring));
        assert_eq!(Season::from_name("Winter"), Some(Season::Winter));
        assert_eq!(Season::from_name("monsoon"), None);
        assert_eq!(Season::Autumn.to_string(), "Autumn");
    }

    #[test]
    fn it_saves_and_loads() {
        let c = at(45, 15, 40);
        let mut data = SaveData::new();
        c.save_into(&mut data).unwrap();
        assert_eq!(Calendar::load_from(&data).unwrap(), c);
    }

    #[test]
    fn loading_checks_the_numbers() {
        let load = |day: &str, minutes: &str| {
            let mut d = SaveData::new();
            d.set("calendar.day", day).unwrap();
            d.set("calendar.minutes", minutes).unwrap();
            Calendar::load_from(&d)
        };
        assert!(load("0", "0").is_ok());
        assert!(load("5", &DAY_MINUTES.to_string()).is_ok());
        assert!(load("5", &(DAY_MINUTES + 1).to_string()).is_err());
        assert!(load("99999999", "0").is_err());
        assert!(load("-1", "0").is_err());
        assert!(load("soon", "0").is_err());
        assert!(Calendar::load_from(&SaveData::new()).is_err(), "missing keys");
    }
}
