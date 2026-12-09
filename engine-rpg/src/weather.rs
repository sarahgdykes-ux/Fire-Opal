//! The weather: one kind for each day, worked out from the day number and the
//! season, so it needs no saving, is the same every time you load, and
//! tomorrow's can be shown as a forecast.

use crate::calendar::Season;
use crate::rng::Rng;

/// What the sky is doing all day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    Sunny,
    Cloudy,
    Rainy,
    Stormy,
    Snowy,
}

impl Weather {
    pub const ALL: [Weather; 5] = [Weather::Sunny, Weather::Cloudy, Weather::Rainy, Weather::Stormy, Weather::Snowy];

    pub fn name(self) -> &'static str {
        match self {
            Weather::Sunny => "Sunny",
            Weather::Cloudy => "Cloudy",
            Weather::Rainy => "Rain",
            Weather::Stormy => "Storm",
            Weather::Snowy => "Snow",
        }
    }

    /// Whether the sky waters the crops for you.
    pub fn waters_crops(self) -> bool {
        matches!(self, Weather::Rainy | Weather::Stormy)
    }

    /// How much the daylight dims, from 0 (none) up to about 0.4 in a storm.
    pub fn darkness(self) -> f32 {
        match self {
            Weather::Sunny => 0.0,
            Weather::Cloudy => 0.1,
            Weather::Rainy => 0.2,
            Weather::Stormy => 0.35,
            Weather::Snowy => 0.12,
        }
    }

    /// The chance of each kind in a season, adding up to 1.
    pub fn chances(season: Season) -> [(Weather, f32); 4] {
        match season {
            Season::Spring => [(Weather::Sunny, 0.45), (Weather::Cloudy, 0.2), (Weather::Rainy, 0.30), (Weather::Stormy, 0.05)],
            Season::Summer => [(Weather::Sunny, 0.60), (Weather::Cloudy, 0.15), (Weather::Rainy, 0.15), (Weather::Stormy, 0.10)],
            Season::Autumn => [(Weather::Sunny, 0.35), (Weather::Cloudy, 0.30), (Weather::Rainy, 0.30), (Weather::Stormy, 0.05)],
            Season::Winter => [(Weather::Sunny, 0.35), (Weather::Cloudy, 0.30), (Weather::Snowy, 0.35), (Weather::Snowy, 0.0)],
        }
    }

    /// The weather on `day` (0 is Spring 1, year 1) in `season`. The very
    /// first day is always sunny.
    pub fn for_day(day: u32, season: Season) -> Weather {
        if day == 0 {
            return Weather::Sunny;
        }
        let mut rng = Rng::new((day as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5EA5_0001);
        let roll = rng.next_f32();
        let mut total = 0.0;
        for (weather, chance) in Self::chances(season) {
            total += chance;
            if roll < total {
                return weather;
            }
        }
        Weather::Cloudy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn season_of(day: u32) -> Season {
        Season::ALL[((day % 112) / 28) as usize]
    }

    #[test]
    fn the_same_day_always_has_the_same_weather_and_the_first_is_sunny() {
        for day in 0..300 {
            assert_eq!(Weather::for_day(day, season_of(day)), Weather::for_day(day, season_of(day)));
        }
        assert_eq!(Weather::for_day(0, Season::Spring), Weather::Sunny);
    }

    #[test]
    fn each_season_only_has_its_own_kinds() {
        for day in 1..2000 {
            let w = Weather::for_day(day, season_of(day));
            match season_of(day) {
                Season::Winter => assert!(!matches!(w, Weather::Rainy | Weather::Stormy), "day {day}: {w:?}"),
                _ => assert_ne!(w, Weather::Snowy, "day {day}"),
            }
        }
    }

    #[test]
    fn the_chances_add_up_and_the_days_follow_them() {
        for season in Season::ALL {
            let sum: f32 = Weather::chances(season).iter().map(|(_, c)| c).sum();
            assert!((sum - 1.0).abs() < 1e-4, "{season:?}: {sum}");
        }
        // Over many days the share of each kind is close to its chance.
        let mut counts = [0u32; 5];
        let mut days = 0;
        for day in 1..20_000u32 {
            if season_of(day) == Season::Summer {
                counts[Weather::ALL.iter().position(|w| *w == Weather::for_day(day, Season::Summer)).unwrap()] += 1;
                days += 1;
            }
        }
        let share = |w: Weather| counts[Weather::ALL.iter().position(|x| *x == w).unwrap()] as f32 / days as f32;
        assert!((share(Weather::Sunny) - 0.60).abs() < 0.03, "{}", share(Weather::Sunny));
        assert!((share(Weather::Rainy) - 0.15).abs() < 0.03);
        assert!((share(Weather::Stormy) - 0.10).abs() < 0.03);
    }

    #[test]
    fn rain_and_storms_water_crops_and_the_sky_darkens_with_the_weather() {
        assert!(Weather::Rainy.waters_crops() && Weather::Stormy.waters_crops());
        assert!(!Weather::Sunny.waters_crops() && !Weather::Cloudy.waters_crops() && !Weather::Snowy.waters_crops());
        assert_eq!(Weather::Sunny.darkness(), 0.0);
        assert!(Weather::Stormy.darkness() > Weather::Rainy.darkness());
        for w in Weather::ALL {
            assert!(!w.name().is_empty() && (0.0..=0.4).contains(&w.darkness()));
        }
    }
}
