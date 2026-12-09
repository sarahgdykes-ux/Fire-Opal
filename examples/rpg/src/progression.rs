//! The game's skills, read from `assets/data/skills.json`: what earns
//! experience in them and what each level unlocks.
//!
//! The file sets the numbers (levels, perk steps, experience per action);
//! the game decides which actions exist, so it checks the file defines the
//! ones it uses ([`validate`]).

use engine_rpg::SkillDb;

pub const FARMING: &str = "farming";
pub const FORAGING: &str = "foraging";
pub const CRAFTING: &str = "crafting";

/// The experience actions the game looks up, per skill. `harvest_per_day`
/// is optional (it counts as 0).
const REQUIRED_ACTIONS: [(&str, &[&str]); 3] = [(FARMING, &["till", "water", "plant", "harvest"]), (FORAGING, &["forage"]), (CRAFTING, &["craft"])];

/// Checks `db` has the skills, perks and experience rewards the game uses.
pub fn validate(db: &SkillDb) -> Result<(), String> {
    for (skill, actions) in REQUIRED_ACTIONS {
        let Some(def) = db.get(skill) else {
            return Err(format!("skills.json must define the '{skill}' skill (the game uses it)"));
        };
        if def.perk.is_none() {
            return Err(format!("skills.json: '{skill}' needs a perk (the game gives its bonus)"));
        }
        for action in actions {
            if def.xp_for(action).is_none() {
                return Err(format!("skills.json: '{skill}' needs experience for '{action}' (the game awards it)"));
            }
        }
    }
    Ok(())
}

/// The skills, read from `assets/data/skills.json`.
pub fn skill_db() -> SkillDb {
    try_skill_db().unwrap_or_else(|e| panic!("{e}"))
}

/// Like [`skill_db`], but says what is wrong instead of stopping the game.
pub fn try_skill_db() -> Result<SkillDb, String> {
    let text = crate::source::text("data/skills.json", include_str!("../assets/data/skills.json"))?;
    let db = engine_rpg::parse_skills(&text).map_err(|e| e.to_string())?;
    validate(&db)?;
    Ok(db)
}

/// Experience for `action` in `skill` (0 if the file doesn't say).
pub fn xp(db: &SkillDb, skill: &str, action: &str) -> u32 {
    db.get(skill).and_then(|d| d.xp_for(action)).unwrap_or(0)
}

/// Experience for picking a crop: bigger for slower crops.
pub fn harvest_xp(db: &SkillDb, days_to_grow: u32) -> u32 {
    xp(db, FARMING, "harvest") + xp(db, FARMING, "harvest_per_day") * days_to_grow
}

/// Extra items from each harvest.
pub fn harvest_bonus(db: &SkillDb, farming_level: u32) -> u32 {
    db.get(FARMING).map_or(0, |d| d.bonus(farming_level))
}

/// Extra items from each foraged pickup (those marked `forage` in the map).
pub fn forage_bonus(db: &SkillDb, foraging_level: u32) -> u32 {
    db.get(FORAGING).map_or(0, |d| d.bonus(foraging_level))
}

/// Extra items from crafting food and potions (never gear).
pub fn craft_bonus(db: &SkillDb, crafting_level: u32) -> u32 {
    db.get(CRAFTING).map_or(0, |d| d.bonus(crafting_level))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_rpg::SkillDef;

    #[test]
    fn the_data_file_is_valid_and_matches_the_game() {
        let db = skill_db();
        assert_eq!(db.len(), 3);
        assert!(validate(&db).is_ok());
    }

    #[test]
    fn missing_pieces_are_named() {
        let no_farming = engine_rpg::SkillDb::new(vec![SkillDef::new(FORAGING, "Foraging").with_perk("x", &[3]).with_xp("forage", 2)]).unwrap();
        assert!(validate(&no_farming).unwrap_err().contains("must define the 'farming' skill"));
        let all = |perk: bool, till: bool| {
            let mut farming = SkillDef::new(FARMING, "Farming").with_xp("water", 1).with_xp("plant", 1).with_xp("harvest", 1);
            if till {
                farming = farming.with_xp("till", 1);
            }
            if perk {
                farming = farming.with_perk("harvest", &[5]);
            }
            engine_rpg::SkillDb::new(vec![farming, SkillDef::new(FORAGING, "Foraging").with_perk("x", &[3]).with_xp("forage", 2), SkillDef::new(CRAFTING, "Crafting").with_perk("x", &[4]).with_xp("craft", 3)]).unwrap()
        };
        assert!(validate(&all(true, true)).is_ok());
        assert!(validate(&all(false, true)).unwrap_err().contains("'farming' needs a perk"));
        assert!(validate(&all(true, false)).unwrap_err().contains("experience for 'till'"));
    }

    #[test]
    fn bonuses_only_ever_grow_with_level() {
        let db = skill_db();
        let mut last = (0, 0);
        for level in 1..=10 {
            let now = (harvest_bonus(&db, level), forage_bonus(&db, level));
            assert!(now.0 >= last.0 && now.1 >= last.1, "level {level}");
            last = now;
        }
        assert_eq!((harvest_bonus(&db, 1), harvest_bonus(&db, 5), harvest_bonus(&db, 10)), (0, 1, 2));
        assert_eq!((forage_bonus(&db, 1), forage_bonus(&db, 3), forage_bonus(&db, 7)), (0, 1, 2));
    }

    #[test]
    fn unlock_messages_and_perk_text_come_from_the_file() {
        let db = skill_db();
        let (farming, foraging) = (db.get(FARMING).unwrap(), db.get(FORAGING).unwrap());
        let levels = |d: &SkillDef| (2..=10).filter(|&l| d.unlock_text(l).is_some()).collect::<Vec<_>>();
        assert_eq!(levels(farming), [5, 10]);
        assert_eq!(levels(foraging), [3, 7]);
        assert_eq!(farming.unlock_text(5).unwrap(), "Now +1 per harvest!");
        assert_eq!(farming.perk_text(1), "Level 5: +1 per harvest");
        assert_eq!(farming.perk_text(5), "+1 per harvest. Level 10: +2");
        assert_eq!(farming.perk_text(10), "+2 per harvest (best)");
        assert_eq!(foraging.perk_text(3), "+1 per foraged pickup. Level 7: +2");
    }

    #[test]
    fn harvest_experience_rewards_slow_crops() {
        let db = skill_db();
        assert!(harvest_xp(&db, 8) > harvest_xp(&db, 4));
        assert_eq!(harvest_xp(&db, 4), 8);
        assert_eq!(xp(&db, FARMING, "dance"), 0, "unknown actions earn nothing");
    }
}
