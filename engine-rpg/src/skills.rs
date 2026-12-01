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

/// A bonus that steps up at certain levels: +1 at the first level listed,
/// +2 at the second, and so on. `what` finishes the sentence "+1 per ...".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Perk {
    pub what: String,
    /// Levels (ascending, each 2 or more) at which the bonus goes up by one.
    pub levels: Vec<u32>,
}

/// One kind of skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillDef {
    pub id: String,
    pub name: String,
    pub max_level: u32,
    pub perk: Option<Perk>,
    /// Experience the game awards for each named action (the game decides
    /// which action names it looks up).
    pub xp: Vec<(String, u32)>,
}

impl SkillDef {
    pub fn new(id: &str, name: &str) -> Self {
        Self { id: id.into(), name: name.into(), max_level: DEFAULT_MAX_LEVEL, perk: None, xp: Vec::new() }
    }

    pub fn with_max_level(mut self, max_level: u32) -> Self {
        self.max_level = max_level;
        self
    }

    /// A bonus that rises by one at each of `levels`.
    pub fn with_perk(mut self, what: &str, levels: &[u32]) -> Self {
        self.perk = Some(Perk { what: what.into(), levels: levels.to_vec() });
        self
    }

    /// Experience for the action called `action`.
    pub fn with_xp(mut self, action: &str, amount: u32) -> Self {
        self.xp.push((action.into(), amount));
        self
    }

    /// Experience for `action`, or `None` if the skill doesn't define it.
    pub fn xp_for(&self, action: &str) -> Option<u32> {
        self.xp.iter().find(|(a, _)| a == action).map(|(_, n)| *n)
    }

    /// The perk's bonus at `level` (0 without a perk).
    pub fn bonus(&self, level: u32) -> u32 {
        self.perk.as_ref().map_or(0, |p| p.levels.iter().filter(|&&l| level >= l).count() as u32)
    }

    /// What the perk gives at `level` and what comes next, for the skills
    /// screen ("+1 per harvest. Level 10: +2"). Empty without a perk.
    pub fn perk_text(&self, level: u32) -> String {
        let Some(perk) = &self.perk else {
            return String::new();
        };
        let (bonus, next) = (self.bonus(level), perk.levels.iter().copied().find(|&l| l > level));
        match (bonus, next) {
            (0, Some(l)) => format!("Level {l}: +1 per {}", perk.what),
            (b, Some(l)) => format!("+{b} per {}. Level {l}: +{}", perk.what, b + 1),
            (b, None) => format!("+{b} per {} (best)", perk.what),
        }
    }

    /// A line for reaching `level`, if that raises the perk ("Now +1 per harvest!").
    pub fn unlock_text(&self, level: u32) -> Option<String> {
        let perk = self.perk.as_ref()?;
        let after = self.bonus(level);
        (level > 0 && after > self.bonus(level - 1)).then(|| format!("Now +{after} per {}!", perk.what))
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
            if let Some(perk) = &d.perk {
                if perk.what.trim().is_empty() {
                    return Err(SkillError(format!("skill '{}': the perk needs a description ('what')", d.id)));
                }
                if perk.levels.is_empty() {
                    return Err(SkillError(format!("skill '{}': the perk needs at least one level", d.id)));
                }
                if perk.levels.windows(2).any(|w| w[0] >= w[1]) {
                    return Err(SkillError(format!("skill '{}': perk levels must rise (no repeats)", d.id)));
                }
                if perk.levels.iter().any(|l| !(2..=d.max_level).contains(l)) {
                    return Err(SkillError(format!("skill '{}': perk levels must be between 2 and its maximum level {}", d.id, d.max_level)));
                }
            }
            for (j, (action, _)) in d.xp.iter().enumerate() {
                if action.is_empty() || !action.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
                    return Err(SkillError(format!("skill '{}': experience action '{action}' must be lowercase letters, digits or '_'", d.id)));
                }
                if d.xp[..j].iter().any(|(a, _)| a == action) {
                    return Err(SkillError(format!("skill '{}': experience action '{action}' is listed twice", d.id)));
                }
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

    fn farming() -> SkillDef {
        SkillDef::new("farming", "Farming").with_perk("harvest", &[5, 10]).with_xp("till", 1).with_xp("harvest", 4)
    }

    #[test]
    fn a_perk_steps_up_at_its_levels_and_says_so() {
        let f = farming();
        assert_eq!((f.bonus(1), f.bonus(4), f.bonus(5), f.bonus(9), f.bonus(10)), (0, 0, 1, 1, 2));
        assert_eq!(f.perk_text(1), "Level 5: +1 per harvest");
        assert_eq!(f.perk_text(5), "+1 per harvest. Level 10: +2");
        assert_eq!(f.perk_text(10), "+2 per harvest (best)");
        let levels: Vec<u32> = (1..=10).filter(|&l| f.unlock_text(l).is_some()).collect();
        assert_eq!(levels, [5, 10]);
        assert_eq!(f.unlock_text(5).unwrap(), "Now +1 per harvest!");
        let plain = SkillDef::new("fishing", "Fishing");
        assert_eq!((plain.bonus(9), plain.perk_text(3), plain.unlock_text(3)), (0, String::new(), None));
    }

    #[test]
    fn experience_rewards_are_looked_up_by_action() {
        let f = farming();
        assert_eq!((f.xp_for("till"), f.xp_for("harvest"), f.xp_for("dance")), (Some(1), Some(4), None));
    }

    #[test]
    fn bad_perks_and_rewards_are_refused() {
        let bad = |d: SkillDef| SkillDb::new(vec![d]).unwrap_err().0;
        let base = || SkillDef::new("a", "A");
        assert!(bad(base().with_perk("", &[3])).contains("needs a description"));
        assert!(bad(base().with_perk("x", &[])).contains("at least one level"));
        assert!(bad(base().with_perk("x", &[5, 3])).contains("must rise"));
        assert!(bad(base().with_perk("x", &[3, 3])).contains("must rise"));
        assert!(bad(base().with_perk("x", &[1])).contains("between 2 and"));
        assert!(bad(base().with_max_level(5).with_perk("x", &[6])).contains("between 2 and"));
        assert!(bad(base().with_xp("Till!", 1)).contains("must be lowercase"));
        assert!(bad(base().with_xp("till", 1).with_xp("till", 2)).contains("listed twice"));
        assert!(SkillDb::new(vec![base().with_perk("x", &[2, 10]).with_xp("till", 0)]).is_ok());
    }
}
