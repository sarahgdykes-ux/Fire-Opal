//! The game's skills, what earns experience in them, and what each level unlocks.

use engine_rpg::{SkillDb, SkillDef};

pub const FARMING: &str = "farming";
pub const FORAGING: &str = "foraging";

pub const XP_TILL: u32 = 1;
pub const XP_WATER_CROP: u32 = 1;
pub const XP_PLANT: u32 = 2;
pub const XP_FORAGE: u32 = 2;

/// Experience for picking a crop: bigger for slower crops.
pub fn harvest_xp(days_to_grow: u32) -> u32 {
    4 + days_to_grow
}

pub fn skill_db() -> SkillDb {
    SkillDb::new(vec![SkillDef::new(FARMING, "Farming"), SkillDef::new(FORAGING, "Foraging")])
        .expect("the skill definitions are valid")
}

/// Extra items from each harvest.
pub fn harvest_bonus(farming_level: u32) -> u32 {
    match farming_level {
        0..=4 => 0,
        5..=9 => 1,
        _ => 2,
    }
}

/// Extra items from each foraged pickup (those marked `forage` in the map).
pub fn forage_bonus(foraging_level: u32) -> u32 {
    match foraging_level {
        0..=2 => 0,
        3..=6 => 1,
        _ => 2,
    }
}

/// What the skill gives at `level`, for the skills screen.
pub fn perk_text(skill: &str, level: u32) -> String {
    let (bonus, next) = match skill {
        FARMING => (harvest_bonus(level), [5, 10].into_iter().find(|&l| l > level)),
        FORAGING => (forage_bonus(level), [3, 7].into_iter().find(|&l| l > level)),
        _ => return String::new(),
    };
    let what = if skill == FARMING { "harvest" } else { "foraged pickup" };
    match (bonus, next) {
        (0, Some(l)) => format!("Level {l}: +1 per {what}"),
        (b, Some(l)) => format!("+{b} per {what}. Level {l}: +{}", b + 1),
        (b, None) => format!("+{b} per {what} (best)"),
    }
}

/// A line to show when `level` of `skill` is reached and it unlocks something.
pub fn unlock_text(skill: &str, level: u32) -> Option<String> {
    let (before, after) = match skill {
        FARMING => (harvest_bonus(level - 1), harvest_bonus(level)),
        FORAGING => (forage_bonus(level - 1), forage_bonus(level)),
        _ => return None,
    };
    let what = if skill == FARMING { "harvest" } else { "foraged pickup" };
    (after > before).then(|| format!("Now +{after} per {what}!"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bonuses_only_ever_grow_with_level() {
        let mut last = (0, 0);
        for level in 1..=10 {
            let now = (harvest_bonus(level), forage_bonus(level));
            assert!(now.0 >= last.0 && now.1 >= last.1, "level {level}");
            last = now;
        }
        assert_eq!((harvest_bonus(1), harvest_bonus(5), harvest_bonus(10)), (0, 1, 2));
        assert_eq!((forage_bonus(1), forage_bonus(3), forage_bonus(7)), (0, 1, 2));
    }

    #[test]
    fn unlock_messages_appear_exactly_when_a_bonus_rises() {
        let levels = |skill| (2..=10).filter(|&l| unlock_text(skill, l).is_some()).collect::<Vec<_>>();
        assert_eq!(levels(FARMING), [5, 10]);
        assert_eq!(levels(FORAGING), [3, 7]);
        assert_eq!(unlock_text(FARMING, 5).unwrap(), "Now +1 per harvest!");
        assert_eq!(unlock_text("fishing", 5), None);
    }

    #[test]
    fn perk_text_points_at_the_next_goal() {
        assert_eq!(perk_text(FARMING, 1), "Level 5: +1 per harvest");
        assert_eq!(perk_text(FARMING, 5), "+1 per harvest. Level 10: +2");
        assert_eq!(perk_text(FARMING, 10), "+2 per harvest (best)");
        assert_eq!(perk_text(FORAGING, 3), "+1 per foraged pickup. Level 7: +2");
        assert_eq!(perk_text("fishing", 3), "");
    }

    #[test]
    fn harvest_experience_rewards_slow_crops() {
        assert!(harvest_xp(8) > harvest_xp(4));
        assert_eq!(harvest_xp(4), 8);
    }
}
