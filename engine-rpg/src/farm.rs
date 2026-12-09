//! Farming: crops that are planted in tilled soil, watered, grow one day at a
//! time and are harvested when ripe.
//!
//! Plots are identified by map name and tile position. This module only knows
//! the rules; the game decides where soil can be tilled, which tool does what,
//! and how items change hands.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use crate::calendar::Season;
use crate::save::{SaveData, SaveError};

/// Growth pictures a crop goes through: seed, sprout, young plant, ripe.
pub const STAGES: u32 = 4;
const MAX_DAYS_TO_GROW: u32 = 99;

/// A farming action was refused (the message says why in plain words).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmError(pub String);

impl fmt::Display for FarmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FarmError {}

fn refuse<T>(message: impl Into<String>) -> Result<T, FarmError> {
    Err(FarmError(message.into()))
}

/// What a kind of crop needs and gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CropDef {
    pub id: String,
    pub name: String,
    /// The item that is planted.
    pub seed_item: String,
    /// The item that is harvested.
    pub harvest_item: String,
    pub harvest_qty: u32,
    /// Seasons it can grow in. When the season changes to one not listed, it withers.
    pub seasons: Vec<Season>,
    /// Watered days from planting to ripe.
    pub days_to_grow: u32,
    /// After a harvest, ripe again after this many more watered days (`None`
    /// means the plant is gone once harvested).
    pub regrow_days: Option<u32>,
}

impl CropDef {
    pub fn new(id: &str, name: &str, seed_item: &str, harvest_item: &str, days_to_grow: u32, seasons: &[Season]) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            seed_item: seed_item.into(),
            harvest_item: harvest_item.into(),
            harvest_qty: 1,
            seasons: seasons.to_vec(),
            days_to_grow,
            regrow_days: None,
        }
    }

    pub fn with_harvest_qty(mut self, qty: u32) -> Self {
        self.harvest_qty = qty;
        self
    }

    pub fn with_regrow(mut self, days: u32) -> Self {
        self.regrow_days = Some(days);
        self
    }
}

/// The game's crops.
#[derive(Debug, Clone, Default)]
pub struct CropDb {
    crops: Vec<CropDef>,
}

impl CropDb {
    /// Checks the definitions make sense: unique ids, at least one season, a
    /// positive harvest, and growth and regrow times of at least a day (and
    /// regrowing quicker than the first crop took).
    pub fn new(crops: Vec<CropDef>) -> Result<CropDb, FarmError> {
        let mut seen = HashSet::new();
        for c in &crops {
            let id = &c.id;
            if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-') {
                return refuse(format!("crop id '{id}' must be lowercase letters, digits, '_' or '-'"));
            }
            if !seen.insert(id.clone()) {
                return refuse(format!("two crops are called '{id}'"));
            }
            if c.seasons.is_empty() {
                return refuse(format!("crop '{id}' grows in no season"));
            }
            if c.days_to_grow == 0 || c.days_to_grow > MAX_DAYS_TO_GROW {
                return refuse(format!("crop '{id}' needs 1 to {MAX_DAYS_TO_GROW} days to grow"));
            }
            if c.harvest_qty == 0 {
                return refuse(format!("crop '{id}' harvests nothing"));
            }
            if let Some(r) = c.regrow_days {
                if r == 0 || r >= c.days_to_grow {
                    return refuse(format!("crop '{id}' must regrow in 1 to {} days", c.days_to_grow - 1));
                }
            }
        }
        Ok(CropDb { crops })
    }

    pub fn get(&self, id: &str) -> Option<&CropDef> {
        self.crops.iter().find(|c| c.id == id)
    }

    /// The crop that grows from `seed_item`.
    pub fn for_seed(&self, seed_item: &str) -> Option<&CropDef> {
        self.crops.iter().find(|c| c.seed_item == seed_item)
    }

    pub fn iter(&self) -> impl Iterator<Item = &CropDef> {
        self.crops.iter()
    }

    pub fn len(&self) -> usize {
        self.crops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.crops.is_empty()
    }
}

/// A plant in the ground.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crop {
    pub id: String,
    /// Watered days so far.
    pub age: u32,
}

/// One tile of tilled soil.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plot {
    pub watered: bool,
    pub crop: Option<Crop>,
}

impl Plot {
    /// Which of the `STAGES` pictures to show (0 = just planted, `STAGES - 1`
    /// = ripe), or `None` with nothing planted.
    pub fn stage(&self, db: &CropDb) -> Option<u32> {
        let crop = self.crop.as_ref()?;
        let def = db.get(&crop.id)?;
        if crop.age >= def.days_to_grow {
            return Some(STAGES - 1);
        }
        Some(crop.age * (STAGES - 1) / def.days_to_grow)
    }

    pub fn is_ripe(&self, db: &CropDb) -> bool {
        self.stage(db) == Some(STAGES - 1)
    }
}

/// What happened to the fields overnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DayReport {
    /// Crops that grew a day because they were watered.
    pub grew: u32,
    /// Crops that died because the new season doesn't suit them.
    pub withered: u32,
    /// Crops that are now ripe.
    pub ripe: u32,
}

type TileKey = (String, i32, i32);

/// All tilled soil, in every map.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Farm {
    plots: BTreeMap<TileKey, Plot>,
}

impl Farm {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(map: &str, tile: (i32, i32)) -> TileKey {
        (map.to_string(), tile.0, tile.1)
    }

    /// The soil at `tile`, if it has been tilled.
    pub fn plot(&self, map: &str, tile: (i32, i32)) -> Option<&Plot> {
        self.plots.get(&Self::key(map, tile))
    }

    /// Every tilled tile in `map`.
    pub fn plots_in<'a>(&'a self, map: &'a str) -> impl Iterator<Item = ((i32, i32), &'a Plot)> + 'a {
        self.plots.iter().filter(move |(k, _)| k.0 == map).map(|(k, p)| ((k.1, k.2), p))
    }

    pub fn len(&self) -> usize {
        self.plots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.plots.is_empty()
    }

    /// Digs the ground at `tile`.
    pub fn till(&mut self, map: &str, tile: (i32, i32)) -> Result<(), FarmError> {
        let key = Self::key(map, tile);
        if self.plots.contains_key(&key) {
            return refuse("The soil is already tilled.");
        }
        self.plots.insert(key, Plot::default());
        Ok(())
    }

    /// Waters tilled soil until the next morning.
    pub fn water(&mut self, map: &str, tile: (i32, i32)) -> Result<(), FarmError> {
        let Some(plot) = self.plots.get_mut(&Self::key(map, tile)) else {
            return refuse("There is nothing to water here.");
        };
        if plot.watered {
            return refuse("It is already watered.");
        }
        plot.watered = true;
        Ok(())
    }

    /// Waters all tilled soil that is still dry (rain does this). Returns how many plots it watered.
    pub fn water_all(&mut self) -> usize {
        let mut count = 0;
        for plot in self.plots.values_mut().filter(|p| !p.watered) {
            plot.watered = true;
            count += 1;
        }
        count
    }

    /// Plants `crop_id` at `tile` in `season`. Nothing changes if it is refused.
    pub fn plant(&mut self, db: &CropDb, map: &str, tile: (i32, i32), crop_id: &str, season: Season) -> Result<(), FarmError> {
        let Some(def) = db.get(crop_id) else {
            return refuse(format!("There is no crop called '{crop_id}'."));
        };
        let Some(plot) = self.plots.get_mut(&Self::key(map, tile)) else {
            return refuse("Seeds need tilled soil.");
        };
        if plot.crop.is_some() {
            return refuse("Something is already growing here.");
        }
        if !def.seasons.contains(&season) {
            return refuse(format!("{} won't grow in {season}.", def.name));
        }
        plot.crop = Some(Crop { id: crop_id.to_string(), age: 0 });
        Ok(())
    }

    /// What picking the crop at `tile` would give, if it is ripe.
    pub fn ripe_yield(&self, db: &CropDb, map: &str, tile: (i32, i32)) -> Option<(String, u32)> {
        let plot = self.plot(map, tile)?;
        if !plot.is_ripe(db) {
            return None;
        }
        let def = db.get(&plot.crop.as_ref()?.id)?;
        Some((def.harvest_item.clone(), def.harvest_qty))
    }

    /// Picks the ripe crop at `tile`. Plants that regrow stay in the ground
    /// (younger); the rest leave empty soil.
    pub fn harvest(&mut self, db: &CropDb, map: &str, tile: (i32, i32)) -> Result<(String, u32), FarmError> {
        let Some(plot) = self.plots.get(&Self::key(map, tile)) else {
            return refuse("There is nothing to pick here.");
        };
        let Some(crop) = &plot.crop else {
            return refuse("There is nothing to pick here.");
        };
        let Some(def) = db.get(&crop.id) else {
            return refuse("That plant is unknown.");
        };
        if !plot.is_ripe(db) {
            return refuse(format!("The {} isn't ripe yet.", def.name));
        }
        let (item, qty) = (def.harvest_item.clone(), def.harvest_qty);
        let regrow = def.regrow_days.map(|r| def.days_to_grow - r);
        if let Some(plot) = self.plots.get_mut(&Self::key(map, tile)) {
            match (regrow, plot.crop.as_mut()) {
                (Some(age), Some(crop)) => crop.age = age,
                _ => plot.crop = None,
            }
        }
        Ok((item, qty))
    }

    /// Pulls up whatever is planted at `tile` (a dead or unwanted plant).
    pub fn clear_crop(&mut self, map: &str, tile: (i32, i32)) -> Result<(), FarmError> {
        match self.plots.get_mut(&Self::key(map, tile)) {
            Some(plot) if plot.crop.is_some() => {
                plot.crop = None;
                Ok(())
            }
            _ => refuse("There is nothing planted here."),
        }
    }

    /// A night passes into a day of `season`: watered crops grow a day, crops
    /// that don't suit the season wither, and all the soil dries out.
    pub fn new_day(&mut self, db: &CropDb, season: Season) -> DayReport {
        let mut report = DayReport::default();
        for plot in self.plots.values_mut() {
            if let Some(crop) = plot.crop.as_mut() {
                match db.get(&crop.id) {
                    Some(def) if def.seasons.contains(&season) => {
                        if plot.watered && crop.age < def.days_to_grow {
                            crop.age += 1;
                            report.grew += 1;
                        }
                        if crop.age >= def.days_to_grow {
                            report.ripe += 1;
                        }
                    }
                    _ => {
                        plot.crop = None;
                        report.withered += 1;
                    }
                }
            }
            plot.watered = false;
        }
        report
    }

    /// Writes one `farm.<map>.<x>.<y>` entry per tilled tile, e.g. `wet turnip 3`
    /// or `dry`.
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        for ((map, x, y), plot) in &self.plots {
            let mut value = String::from(if plot.watered { "wet" } else { "dry" });
            if let Some(crop) = &plot.crop {
                value.push_str(&format!(" {} {}", crop.id, crop.age));
            }
            data.set(&format!("farm.{map}.{x}.{y}"), value)?;
        }
        Ok(())
    }

    /// Reads what [`save_into`](Self::save_into) wrote (no entries means an
    /// empty farm). Every entry is checked against `db`.
    pub fn load_from(data: &SaveData, db: &CropDb) -> Result<Farm, SaveError> {
        let mut farm = Farm::new();
        for key in data.keys_with_prefix("farm.") {
            let rest = &key["farm.".len()..];
            let mut parts = rest.rsplitn(3, '.');
            let (y, x, map) = match (parts.next(), parts.next(), parts.next()) {
                (Some(y), Some(x), Some(map)) if !map.is_empty() => (y, x, map),
                _ => return Err(SaveError(format!("'{key}' is not a farm tile"))),
            };
            let tile = (
                x.parse::<i32>().map_err(|_| SaveError(format!("'{key}' has a bad x position")))?,
                y.parse::<i32>().map_err(|_| SaveError(format!("'{key}' has a bad y position")))?,
            );
            let value = data.require(key)?;
            let mut words = value.split(' ');
            let watered = match words.next() {
                Some("wet") => true,
                Some("dry") => false,
                _ => return Err(SaveError(format!("'{key}' must start with 'wet' or 'dry'"))),
            };
            let crop = match (words.next(), words.next(), words.next()) {
                (None, _, _) => None,
                (Some(id), Some(age), None) => {
                    let def = db.get(id).ok_or_else(|| SaveError(format!("'{key}' grows unknown crop '{id}'")))?;
                    let age: u32 = age.parse().map_err(|_| SaveError(format!("'{key}' has a bad crop age")))?;
                    if age > def.days_to_grow {
                        return Err(SaveError(format!("'{key}': a {} cannot be {age} days old", def.name)));
                    }
                    Some(Crop { id: id.to_string(), age })
                }
                _ => return Err(SaveError(format!("'{key}' has a malformed value '{value}'"))),
            };
            farm.plots.insert(Self::key(map, tile), Plot { watered, crop });
        }
        Ok(farm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Season::*;

    fn db() -> CropDb {
        CropDb::new(vec![
            CropDef::new("turnip", "Turnip", "turnip_seed", "turnip", 4, &[Spring]),
            CropDef::new("tomato", "Tomato", "tomato_seed", "tomato", 6, &[Summer]).with_regrow(3).with_harvest_qty(2),
        ])
        .unwrap()
    }

    const T: (i32, i32) = (3, 4);

    /// A farm with turnips planted at `T`.
    fn planted() -> (Farm, CropDb) {
        let db = db();
        let mut farm = Farm::new();
        farm.till("village", T).unwrap();
        farm.plant(&db, "village", T, "turnip", Spring).unwrap();
        (farm, db)
    }

    fn water_and_sleep(farm: &mut Farm, db: &CropDb, days: u32, season: Season) {
        for _ in 0..days {
            farm.water("village", T).unwrap();
            farm.new_day(db, season);
        }
    }

    // ---- definitions ----

    #[test]
    fn crop_definitions_are_checked() {
        let ok = || CropDef::new("a", "A", "a_seed", "a", 3, &[Spring]);
        assert!(CropDb::new(vec![ok()]).is_ok());
        let bad = |f: &dyn Fn(CropDef) -> CropDef| CropDb::new(vec![f(ok())]).unwrap_err().0;
        assert!(bad(&|mut c| { c.id = "Bad Id".into(); c }).contains("lowercase"));
        assert!(bad(&|mut c| { c.id = String::new(); c }).contains("lowercase"));
        assert!(bad(&|mut c| { c.seasons.clear(); c }).contains("no season"));
        assert!(bad(&|mut c| { c.days_to_grow = 0; c }).contains("days to grow"));
        assert!(bad(&|mut c| { c.days_to_grow = 100; c }).contains("days to grow"));
        assert!(bad(&|c| c.with_harvest_qty(0)).contains("harvests nothing"));
        assert!(bad(&|c| c.with_regrow(0)).contains("regrow"));
        assert!(bad(&|c| c.with_regrow(3)).contains("regrow"), "regrow must be quicker than the first crop");
        assert!(CropDb::new(vec![ok(), ok()]).unwrap_err().0.contains("two crops"));
    }

    #[test]
    fn crops_are_found_by_id_and_by_seed() {
        let db = db();
        assert_eq!(db.len(), 2);
        assert_eq!(db.get("tomato").unwrap().name, "Tomato");
        assert_eq!(db.for_seed("turnip_seed").unwrap().id, "turnip");
        assert!(db.get("corn").is_none() && db.for_seed("corn_seed").is_none());
    }

    // ---- tilling, watering, planting ----

    #[test]
    fn only_tilled_soil_can_be_watered_or_planted() {
        let db = db();
        let mut farm = Farm::new();
        assert!(farm.water("village", T).unwrap_err().0.contains("nothing to water"));
        assert!(farm.plant(&db, "village", T, "turnip", Spring).unwrap_err().0.contains("tilled soil"));
        farm.till("village", T).unwrap();
        assert!(farm.till("village", T).unwrap_err().0.contains("already tilled"));
        farm.water("village", T).unwrap();
        assert!(farm.water("village", T).unwrap_err().0.contains("already watered"));
        assert_eq!(farm.len(), 1);
    }

    #[test]
    fn the_same_tile_in_another_map_is_a_different_plot() {
        let mut farm = Farm::new();
        farm.till("village", T).unwrap();
        assert!(farm.plot("cabin", T).is_none());
        farm.till("cabin", T).unwrap();
        assert_eq!(farm.plots_in("village").count(), 1);
        assert_eq!(farm.plots_in("cabin").count(), 1);
        assert_eq!(farm.plots_in("moon").count(), 0);
    }

    #[test]
    fn planting_checks_the_season_and_the_soil_and_changes_nothing_when_refused() {
        let db = db();
        let mut farm = Farm::new();
        farm.till("village", T).unwrap();
        let err = farm.plant(&db, "village", T, "turnip", Summer).unwrap_err().0;
        assert_eq!(err, "Turnip won't grow in Summer.");
        assert!(farm.plot("village", T).unwrap().crop.is_none());
        assert!(farm.plant(&db, "village", T, "corn", Spring).unwrap_err().0.contains("no crop called"));
        farm.plant(&db, "village", T, "turnip", Spring).unwrap();
        assert!(farm.plant(&db, "village", T, "turnip", Spring).unwrap_err().0.contains("already growing"));
    }

    // ---- growing ----

    #[test]
    fn crops_only_grow_on_days_they_were_watered() {
        let (mut farm, db) = planted();
        farm.new_day(&db, Spring); // not watered
        assert_eq!(farm.plot("village", T).unwrap().crop.as_ref().unwrap().age, 0);
        farm.water("village", T).unwrap();
        let report = farm.new_day(&db, Spring);
        assert_eq!(report, DayReport { grew: 1, withered: 0, ripe: 0 });
        assert_eq!(farm.plot("village", T).unwrap().crop.as_ref().unwrap().age, 1);
    }

    #[test]
    fn soil_dries_out_every_night() {
        let (mut farm, db) = planted();
        farm.water("village", T).unwrap();
        assert!(farm.plot("village", T).unwrap().watered);
        farm.new_day(&db, Spring);
        assert!(!farm.plot("village", T).unwrap().watered);
        farm.water("village", T).unwrap(); // can be watered again
    }

    #[test]
    fn stages_advance_with_age_and_the_last_one_is_ripe() {
        let (mut farm, db) = planted();
        let stage = |farm: &Farm| farm.plot("village", T).unwrap().stage(&db);
        assert_eq!(stage(&farm), Some(0));
        let mut seen = vec![0];
        for _ in 0..4 {
            water_and_sleep(&mut farm, &db, 1, Spring);
            seen.push(stage(&farm).unwrap());
        }
        assert_eq!(seen, [0, 0, 1, 2, 3], "4 days: ripe on the 4th");
        assert!(farm.plot("village", T).unwrap().is_ripe(&db));
        assert_eq!(farm.new_day(&db, Spring).ripe, 1);
        let mut bare = Farm::new();
        bare.till("village", T).unwrap();
        assert_eq!(bare.plot("village", T).unwrap().stage(&db), None);
    }

    #[test]
    fn a_ripe_crop_stops_growing() {
        let (mut farm, db) = planted();
        water_and_sleep(&mut farm, &db, 10, Spring);
        assert_eq!(farm.plot("village", T).unwrap().crop.as_ref().unwrap().age, 4);
    }

    #[test]
    fn a_day_report_counts_everything() {
        let db = db();
        let mut farm = Farm::new();
        for x in 0..3 {
            farm.till("village", (x, 0)).unwrap();
            farm.plant(&db, "village", (x, 0), "turnip", Spring).unwrap();
        }
        farm.water("village", (0, 0)).unwrap();
        farm.water("village", (1, 0)).unwrap();
        assert_eq!(farm.new_day(&db, Spring), DayReport { grew: 2, withered: 0, ripe: 0 });
    }

    // ---- harvesting ----

    #[test]
    fn unripe_crops_cannot_be_picked_and_stay_put() {
        let (mut farm, db) = planted();
        assert!(farm.ripe_yield(&db, "village", T).is_none());
        assert!(farm.harvest(&db, "village", T).unwrap_err().0.contains("isn't ripe"));
        assert!(farm.plot("village", T).unwrap().crop.is_some());
        assert!(farm.harvest(&db, "village", (9, 9)).unwrap_err().0.contains("nothing to pick"));
        farm.till("village", (5, 5)).unwrap();
        assert!(farm.harvest(&db, "village", (5, 5)).unwrap_err().0.contains("nothing to pick"));
    }

    #[test]
    fn a_ripe_one_time_crop_is_picked_and_leaves_bare_soil() {
        let (mut farm, db) = planted();
        water_and_sleep(&mut farm, &db, 4, Spring);
        assert_eq!(farm.ripe_yield(&db, "village", T), Some(("turnip".to_string(), 1)));
        assert_eq!(farm.harvest(&db, "village", T).unwrap(), ("turnip".to_string(), 1));
        assert!(farm.plot("village", T).unwrap().crop.is_none(), "soil stays tilled");
        assert!(farm.harvest(&db, "village", T).is_err(), "nothing left to pick twice");
        farm.plant(&db, "village", T, "turnip", Spring).unwrap(); // and can be replanted
    }

    #[test]
    fn a_regrowing_crop_ripens_again_sooner() {
        let db = db();
        let mut farm = Farm::new();
        farm.till("village", T).unwrap();
        farm.plant(&db, "village", T, "tomato", Summer).unwrap();
        water_and_sleep(&mut farm, &db, 6, Summer);
        assert_eq!(farm.harvest(&db, "village", T).unwrap(), ("tomato".to_string(), 2));
        let plot = farm.plot("village", T).unwrap();
        assert!(plot.crop.is_some() && !plot.is_ripe(&db));
        water_and_sleep(&mut farm, &db, 2, Summer);
        assert!(!farm.plot("village", T).unwrap().is_ripe(&db));
        water_and_sleep(&mut farm, &db, 1, Summer);
        assert!(farm.plot("village", T).unwrap().is_ripe(&db), "3 days after the first harvest");
        assert!(farm.harvest(&db, "village", T).is_ok());
    }

    // ---- seasons ----

    #[test]
    fn crops_wither_when_the_season_changes() {
        let (mut farm, db) = planted();
        water_and_sleep(&mut farm, &db, 2, Spring);
        farm.water("village", T).unwrap();
        let report = farm.new_day(&db, Summer);
        assert_eq!(report, DayReport { grew: 0, withered: 1, ripe: 0 });
        let plot = farm.plot("village", T).unwrap();
        assert!(plot.crop.is_none(), "the plant is gone");
        assert!(!plot.watered, "the soil is still tilled and dry");
    }

    #[test]
    fn clearing_a_crop_needs_one_to_be_there() {
        let (mut farm, _) = planted();
        farm.clear_crop("village", T).unwrap();
        assert!(farm.clear_crop("village", T).is_err());
        assert!(farm.clear_crop("village", (8, 8)).is_err());
        assert!(farm.plot("village", T).is_some());
    }

    // ---- saving ----

    fn busy_farm() -> (Farm, CropDb) {
        let (mut farm, db) = planted();
        farm.water("village", T).unwrap();
        farm.till("village", (-2, 7)).unwrap();
        farm.till("cabin", (0, 0)).unwrap();
        farm.water("cabin", (0, 0)).unwrap();
        farm.till("village", (4, 4)).unwrap();
        farm.plant(&db, "village", (4, 4), "turnip", Spring).unwrap();
        (farm, db)
    }

    #[test]
    fn a_farm_round_trips_through_a_save_file() {
        let (farm, db) = busy_farm();
        let mut data = SaveData::new();
        farm.save_into(&mut data).unwrap();
        let text = data.to_text();
        assert!(text.contains("farm.village.3.4=wet turnip 0"), "{text}");
        assert!(text.contains("farm.village.-2.7=dry"), "{text}");
        let back = Farm::load_from(&SaveData::from_text(&text).unwrap(), &db).unwrap();
        assert_eq!(back, farm);
    }

    #[test]
    fn saving_is_in_a_stable_order() {
        let (farm, _) = busy_farm();
        let (mut a, mut b) = (SaveData::new(), SaveData::new());
        farm.save_into(&mut a).unwrap();
        farm.clone().save_into(&mut b).unwrap();
        assert_eq!(a.to_text(), b.to_text());
    }

    #[test]
    fn no_farm_entries_means_an_empty_farm() {
        assert!(Farm::load_from(&SaveData::new(), &db()).unwrap().is_empty());
    }

    #[test]
    fn damaged_farm_entries_are_refused() {
        let db = db();
        for (key, value) in [
            ("farm.village.3", "dry"),
            ("farm.village.x.4", "dry"),
            ("farm.village.3.y", "dry"),
            ("farm..3.4", "dry"),
            ("farm.village.3.4", "damp"),
            ("farm.village.3.4", ""),
            ("farm.village.3.4", "dry corn 1"),
            ("farm.village.3.4", "dry turnip"),
            ("farm.village.3.4", "dry turnip x"),
            ("farm.village.3.4", "dry turnip 5"),
            ("farm.village.3.4", "dry turnip 1 2"),
        ] {
            let mut data = SaveData::new();
            data.set(key, value).unwrap();
            assert!(Farm::load_from(&data, &db).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn rain_waters_every_dry_plot_and_the_next_night_dries_them_again() {
        let db = CropDb::new(vec![CropDef::new("turnip", "Turnip", "turnip_seed", "turnip", 2, &[Season::Spring])]).unwrap();
        let mut farm = Farm::new();
        farm.till("village", (1, 1)).unwrap();
        farm.till("village", (2, 1)).unwrap();
        farm.plant(&db, "village", (1, 1), "turnip", Season::Spring).unwrap();
        farm.water("village", (2, 1)).unwrap();
        assert_eq!(farm.water_all(), 1, "only the dry plot needed it");
        assert!(farm.plot("village", (1, 1)).unwrap().watered && farm.plot("village", (2, 1)).unwrap().watered);
        assert_eq!(farm.water_all(), 0);
        farm.new_day(&db, Season::Spring);
        assert_eq!(farm.plot("village", (1, 1)).unwrap().crop.as_ref().unwrap().age, 1, "the rained-on crop grew");
        assert!(!farm.plot("village", (1, 1)).unwrap().watered);
    }
}
