//! Skills that grow with use: each has a level and experience, and the game
//! decides what each level unlocks.
//!
//! A [`SkillDb`] lists the skills a game has; a [`Skills`] holds one hero's
//! progress in them.

use std::fmt;

use crate::save::{SaveData, SaveError};

/// The default highest level of a skill.
pub const DEFAULT_MAX_LEVEL: u32 = 10;
const MAX_LEVEL_LIMIT: u32 = 99;

/// Experience needed to go from `level` to the next one: 30, 50, 70, ...
pub fn xp_to_next(level: u32) -> u32 {
    20 * level + 10
}

/// A skill was unknown or badly defined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillError(pub String);

impl fmt::Display for SkillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SkillError {}

/// One kind of skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillDef {
    pub id: String,
    pub name: String,
    pub max_level: u32,
}

impl SkillDef {
    pub fn new(id: &str, name: &str) -> Self {
        Self { id: id.into(), name: name.into(), max_level: DEFAULT_MAX_LEVEL }
    }

    pub fn with_max_level(mut self, max_level: u32) -> Self {
        self.max_level = max_level;
        self
    }
}

/// The game's skills, in the order they are listed.
#[derive(Debug, Clone, Default)]
pub struct SkillDb {
    defs: Vec<SkillDef>,
}

impl SkillDb {
    /// Ids must be lowercase letters, digits, `_` or `-` (they appear in save
    /// keys), unique, and the maximum level 2 to 99.
    pub fn new(defs: Vec<SkillDef>) -> Result<SkillDb, SkillError> {
        for (i, d) in defs.iter().enumerate() {
            let ok = !d.id.is_empty()
                && d.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
            if !ok {
                return Err(SkillError(format!("skill id '{}' must be lowercase letters, digits, '_' or '-'", d.id)));
            }
            if defs[..i].iter().any(|o| o.id == d.id) {
                return Err(SkillError(format!("two skills are called '{}'", d.id)));
            }
            if !(2..=MAX_LEVEL_LIMIT).contains(&d.max_level) {
                return Err(SkillError(format!("skill '{}' needs a maximum level of 2 to {MAX_LEVEL_LIMIT}", d.id)));
            }
        }
        Ok(SkillDb { defs })
    }

    pub fn get(&self, id: &str) -> Option<&SkillDef> {
        self.defs.iter().find(|d| d.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &SkillDef> {
        self.defs.iter()
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    id: String,
    max_level: u32,
    level: u32,
    xp: u32,
}

/// One hero's level and experience in every skill.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Skills {
    states: Vec<State>,
}

impl Skills {
    /// Every skill in `db` at level 1 with no experience.
    pub fn new(db: &SkillDb) -> Skills {
        Skills {
            states: db
                .iter()
                .map(|d| State { id: d.id.clone(), max_level: d.max_level, level: 1, xp: 0 })
                .collect(),
        }
    }

    fn state(&self, id: &str) -> Option<&State> {
        self.states.iter().find(|s| s.id == id)
    }

    /// The skill's level, or 0 if there is no such skill.
    pub fn level(&self, id: &str) -> u32 {
        self.state(id).map_or(0, |s| s.level)
    }

    /// Experience towards the next level (0 at the maximum level).
    pub fn xp(&self, id: &str) -> u32 {
        self.state(id).map_or(0, |s| s.xp)
    }

    pub fn is_max(&self, id: &str) -> bool {
        self.state(id).is_some_and(|s| s.level >= s.max_level)
    }

    /// `(experience, needed for the next level)`, or `None` at the maximum
    /// level or for an unknown skill.
    pub fn progress(&self, id: &str) -> Option<(u32, u32)> {
        let s = self.state(id)?;
        (s.level < s.max_level).then(|| (s.xp, xp_to_next(s.level)))
    }

    /// Adds experience and returns each level reached, in order (empty if
    /// none). Experience stops counting at the maximum level.
    pub fn gain(&mut self, id: &str, amount: u32) -> Result<Vec<u32>, SkillError> {
        let Some(s) = self.states.iter_mut().find(|s| s.id == id) else {
            return Err(SkillError(format!("there is no skill called '{id}'")));
        };
        let mut reached = Vec::new();
        let mut left = amount;
        while left > 0 && s.level < s.max_level {
            let need = xp_to_next(s.level) - s.xp;
            if left >= need {
                left -= need;
                s.level += 1;
                s.xp = 0;
                reached.push(s.level);
            } else {
                s.xp += left;
                left = 0;
            }
        }
        Ok(reached)
    }

    /// Writes `skill.<id>.level` and `skill.<id>.xp` for every skill.
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        for s in &self.states {
            data.set(&format!("skill.{}.level", s.id), s.level)?;
            data.set(&format!("skill.{}.xp", s.id), s.xp)?;
        }
        Ok(())
    }

    /// Reads what [`save_into`](Self::save_into) wrote. Skills missing from the
    /// file (older saves, or skills added since) start at level 1; anything
    /// in the file that doesn't make sense is an error.
    pub fn load_from(data: &SaveData, db: &SkillDb) -> Result<Skills, SaveError> {
        for key in data.keys_with_prefix("skill.") {
            let rest = &key["skill.".len()..];
            let known = rest.rsplit_once('.').is_some_and(|(id, field)| {
                db.get(id).is_some() && (field == "level" || field == "xp")
            });
            if !known {
                return Err(SaveError(format!("'{key}' is not a skill entry")));
            }
        }
        let mut skills = Skills::new(db);
        for s in &mut skills.states {
            let (level_key, xp_key) = (format!("skill.{}.level", s.id), format!("skill.{}.xp", s.id));
            if data.get(&level_key).is_none() && data.get(&xp_key).is_none() {
                continue;
            }
            let level = data.require_u32(&level_key)?;
            let xp = data.require_u32(&xp_key)?;
            if !(1..=s.max_level).contains(&level) {
                return Err(SaveError(format!("'{level_key}' must be 1 to {}, got {level}", s.max_level)));
            }
            let limit = if level >= s.max_level { 0 } else { xp_to_next(level) - 1 };
            if xp > limit {
                return Err(SaveError(format!("'{xp_key}' of {xp} is not possible at level {level}")));
            }
            s.level = level;
            s.xp = xp;
        }
        Ok(skills)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> SkillDb {
        SkillDb::new(vec![SkillDef::new("farming", "Farming"), SkillDef::new("foraging", "Foraging").with_max_level(3)]).unwrap()
    }

    #[test]
    fn skill_definitions_are_checked() {
        assert!(SkillDb::new(vec![SkillDef::new("Bad Id", "x")]).is_err());
        assert!(SkillDb::new(vec![SkillDef::new("", "x")]).is_err());
        assert!(SkillDb::new(vec![SkillDef::new("a", "A"), SkillDef::new("a", "B")]).unwrap_err().0.contains("two skills"));
        assert!(SkillDb::new(vec![SkillDef::new("a", "A").with_max_level(1)]).is_err());
        assert!(SkillDb::new(vec![SkillDef::new("a", "A").with_max_level(100)]).is_err());
        assert!(SkillDb::new(vec![SkillDef::new("a", "A").with_max_level(99)]).is_ok());
        assert_eq!(db().len(), 2);
        assert_eq!(db().get("farming").unwrap().name, "Farming");
        assert!(db().get("fishing").is_none());
    }

    #[test]
    fn everything_starts_at_level_one() {
        let s = Skills::new(&db());
        assert_eq!((s.level("farming"), s.xp("farming")), (1, 0));
        assert_eq!(s.level("fishing"), 0, "no such skill");
        assert_eq!(s.progress("farming"), Some((0, 30)));
        assert_eq!(s.progress("fishing"), None);
    }

    #[test]
    fn experience_builds_up_and_levels_reset_it() {
        let mut s = Skills::new(&db());
        assert!(s.gain("farming", 29).unwrap().is_empty());
        assert_eq!((s.level("farming"), s.xp("farming")), (1, 29));
        assert_eq!(s.gain("farming", 1).unwrap(), [2]);
        assert_eq!((s.level("farming"), s.xp("farming")), (2, 0));
        assert_eq!(s.progress("farming"), Some((0, 50)));
        assert!(s.gain("farming", 0).unwrap().is_empty());
    }

    #[test]
    fn a_big_gain_can_skip_several_levels() {
        let mut s = Skills::new(&db());
        // 30 + 50 + 70 = 150 gets to level 4, with 5 left over.
        assert_eq!(s.gain("farming", 155).unwrap(), [2, 3, 4]);
        assert_eq!((s.level("farming"), s.xp("farming")), (4, 5));
    }

    #[test]
    fn skills_stop_at_their_maximum_level() {
        let mut s = Skills::new(&db());
        assert_eq!(s.gain("foraging", 1_000_000).unwrap(), [2, 3]);
        assert_eq!((s.level("foraging"), s.xp("foraging")), (3, 0), "experience stops counting");
        assert!(s.is_max("foraging") && !s.is_max("farming"));
        assert_eq!(s.progress("foraging"), None);
        assert!(s.gain("foraging", 50).unwrap().is_empty());
        // A default skill takes 30+50+...+190 = 990 to reach level 10.
        assert_eq!(s.gain("farming", 990).unwrap().last(), Some(&10));
        assert!(s.is_max("farming"));
    }

    #[test]
    fn unknown_skills_are_an_error() {
        let mut s = Skills::new(&db());
        assert!(s.gain("fishing", 5).unwrap_err().0.contains("no skill called 'fishing'"));
    }

    #[test]
    fn it_round_trips_through_a_save_file() {
        let mut s = Skills::new(&db());
        s.gain("farming", 100).unwrap();
        s.gain("foraging", 1000).unwrap();
        let mut data = SaveData::new();
        s.save_into(&mut data).unwrap();
        let text = data.to_text();
        assert!(text.contains("skill.farming.level=3"), "{text}");
        let back = Skills::load_from(&SaveData::from_text(&text).unwrap(), &db()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn missing_skills_start_fresh() {
        let s = Skills::load_from(&SaveData::new(), &db()).unwrap();
        assert_eq!(s, Skills::new(&db()));
        let mut data = SaveData::new();
        data.set("skill.farming.level", 2).unwrap();
        data.set("skill.farming.xp", 4).unwrap();
        let s = Skills::load_from(&data, &db()).unwrap();
        assert_eq!((s.level("farming"), s.xp("farming"), s.level("foraging")), (2, 4, 1));
    }

    #[test]
    fn damaged_skill_data_is_refused() {
        let cases: [&[(&str, &str)]; 8] = [
            &[("skill.farming.level", "0"), ("skill.farming.xp", "0")],
            &[("skill.farming.level", "11"), ("skill.farming.xp", "0")],
            &[("skill.farming.level", "1"), ("skill.farming.xp", "30")],
            &[("skill.farming.level", "10"), ("skill.farming.xp", "1")],
            &[("skill.farming.level", "2")],
            &[("skill.farming.level", "x"), ("skill.farming.xp", "0")],
            &[("skill.fishing.level", "2"), ("skill.fishing.xp", "0")],
            &[("skill.farming.depth", "2")],
        ];
        for case in cases {
            let mut data = SaveData::new();
            for (k, v) in case {
                data.set(k, v).unwrap();
            }
            assert!(Skills::load_from(&data, &db()).is_err(), "{case:?}");
        }
        let mut ok = SaveData::new();
        ok.set("skill.farming.level", 10).unwrap();
        ok.set("skill.farming.xp", 0).unwrap();
        assert!(Skills::load_from(&ok, &db()).is_ok());
    }
}
