use crate::combat::Stats;
use crate::equipment::Bonus;
use crate::save::{SaveData, SaveError};

/// The highest level a hero can reach.
pub const MAX_LEVEL: u32 = 30;

/// The player character's growth: level, experience and current health.
/// Stats are worked out from the level, so a save only needs level, xp and hp.
///
/// Level 1 is 20 HP, 6 attack, 2 defense, 5 speed; each level adds 6 HP,
/// 2 attack, 1 defense and 1 speed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hero {
    pub name: String,
    level: u32,
    xp: u32,
    hp: u32,
    /// What worn gear adds. Not saved: the game works it out from the gear.
    bonus: Bonus,
}

impl Hero {
    /// A level 1 hero at full health.
    pub fn new(name: &str) -> Self {
        let mut hero = Self { name: name.to_string(), level: 1, xp: 0, hp: 0, bonus: Bonus::default() };
        hero.hp = hero.max_hp();
        hero
    }

    pub fn level(&self) -> u32 {
        self.level
    }

    pub fn xp(&self) -> u32 {
        self.xp
    }

    pub fn hp(&self) -> u32 {
        self.hp
    }

    pub fn max_hp(&self) -> u32 {
        20 + 6 * (self.level - 1) + self.bonus.max_hp
    }

    pub fn attack(&self) -> u32 {
        6 + 2 * (self.level - 1) + self.bonus.attack
    }

    pub fn defense(&self) -> u32 {
        2 + (self.level - 1) + self.bonus.defense
    }

    pub fn speed(&self) -> u32 {
        5 + (self.level - 1) + self.bonus.speed
    }

    /// Experience needed to go from the current level to the next.
    pub fn xp_to_next(&self) -> u32 {
        self.level * self.level * 6 + 4
    }

    /// The hero as a fighter, at their current health.
    pub fn stats(&self) -> Stats {
        let mut stats = Stats::new(self.max_hp(), self.attack(), self.defense(), self.speed());
        stats.hp = self.hp;
        stats
    }

    /// The extra stats gear gives right now.
    pub fn bonus(&self) -> Bonus {
        self.bonus
    }

    /// Sets what worn gear adds. Health never goes above the new maximum,
    /// but raising the maximum doesn't heal.
    pub fn set_bonus(&mut self, bonus: Bonus) {
        self.bonus = bonus;
        self.hp = self.hp.min(self.max_hp());
    }

    /// Records how much health the hero has after a fight.
    pub fn set_hp(&mut self, hp: u32) {
        self.hp = hp.min(self.max_hp());
    }

    /// Heals by up to `amount`; returns how much was actually restored.
    pub fn heal(&mut self, amount: u32) -> u32 {
        let before = self.hp;
        self.hp = self.hp.saturating_add(amount).min(self.max_hp());
        self.hp - before
    }

    pub fn restore_full(&mut self) {
        self.hp = self.max_hp();
    }

    /// Adds experience and returns each level reached, in order (empty if
    /// none). Each level-up also restores the extra health that level adds.
    /// At [`MAX_LEVEL`] experience stops counting.
    pub fn gain_xp(&mut self, amount: u32) -> Vec<u32> {
        let mut reached = Vec::new();
        let mut left = amount;
        while left > 0 && self.level < MAX_LEVEL {
            let need = self.xp_to_next() - self.xp;
            if left < need {
                self.xp += left;
                left = 0;
            } else {
                left -= need;
                let old_max = self.max_hp();
                self.level += 1;
                self.xp = 0;
                self.hp += self.max_hp() - old_max;
                reached.push(self.level);
            }
        }
        if self.level >= MAX_LEVEL {
            self.xp = 0;
        }
        reached
    }

    /// Writes `hero.level`, `hero.xp` and `hero.hp`.
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        data.set("hero.level", self.level)?;
        data.set("hero.xp", self.xp)?;
        data.set("hero.hp", self.hp)
    }

    /// Reads what [`save_into`](Self::save_into) wrote, checking it makes
    /// sense (level in range, xp below the next level, hp within max).
    pub fn load_from(data: &SaveData, name: &str) -> Result<Hero, SaveError> {
        Self::load_from_with(data, name, Bonus::default())
    }

    /// Like [`load_from`](Self::load_from), for a hero wearing gear that
    /// adds `bonus` (health may be up to the maximum with the gear on).
    pub fn load_from_with(data: &SaveData, name: &str, bonus: Bonus) -> Result<Hero, SaveError> {
        let level = data.require_u32("hero.level")?;
        if !(1..=MAX_LEVEL).contains(&level) {
            return Err(SaveError(format!("'hero.level' must be 1 to {MAX_LEVEL}, got {level}")));
        }
        let mut hero = Hero::new(name);
        hero.bonus = bonus;
        hero.level = level;
        let xp = data.require_u32("hero.xp")?;
        if xp >= hero.xp_to_next() && level < MAX_LEVEL || level == MAX_LEVEL && xp != 0 {
            return Err(SaveError(format!("'hero.xp' of {xp} is not possible at level {level}")));
        }
        hero.xp = xp;
        let hp = data.require_u32("hero.hp")?;
        if hp > hero.max_hp() {
            return Err(SaveError(format!("'hero.hp' of {hp} is above the maximum of {}", hero.max_hp())));
        }
        hero.hp = hp;
        Ok(hero)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_hero_is_level_one_at_full_health() {
        let h = Hero::new("Sarah");
        assert_eq!((h.level(), h.xp(), h.hp(), h.max_hp()), (1, 0, 20, 20));
        assert_eq!((h.attack(), h.defense(), h.speed()), (6, 2, 5));
        assert_eq!(h.stats().hp, 20);
    }

    #[test]
    fn stats_grow_with_level() {
        let mut h = Hero::new("H");
        h.gain_xp(1000);
        assert!(h.level() > 3);
        let l = h.level();
        assert_eq!(h.max_hp(), 20 + 6 * (l - 1));
        assert_eq!(h.attack(), 6 + 2 * (l - 1));
    }

    #[test]
    fn xp_levels_up_exactly_at_the_threshold_and_carries_over() {
        let mut h = Hero::new("H");
        assert_eq!(h.xp_to_next(), 10);
        assert!(h.gain_xp(9).is_empty());
        assert_eq!((h.level(), h.xp()), (1, 9));
        assert_eq!(h.gain_xp(1), [2]);
        assert_eq!((h.level(), h.xp()), (2, 0));
        assert_eq!(h.gain_xp(h.xp_to_next() + 3), [3], "extra xp carries into the next level");
        assert_eq!(h.xp(), 3);
    }

    #[test]
    fn a_big_reward_can_give_several_levels() {
        let mut h = Hero::new("H");
        assert_eq!(h.gain_xp(10 + 28 + 58), [2, 3, 4]);
        assert_eq!(h.xp(), 0);
    }

    #[test]
    fn leveling_up_restores_only_the_new_health() {
        let mut h = Hero::new("H");
        h.set_hp(5);
        h.gain_xp(10);
        assert_eq!(h.max_hp(), 26);
        assert_eq!(h.hp(), 11, "5 + the 6 extra max hp");
    }

    #[test]
    fn the_level_cap_holds_and_huge_rewards_do_not_overflow() {
        let mut h = Hero::new("H");
        let reached = h.gain_xp(u32::MAX);
        assert_eq!(h.level(), MAX_LEVEL);
        assert_eq!(reached.len() as u32, MAX_LEVEL - 1);
        assert_eq!(h.xp(), 0);
        assert!(h.gain_xp(500).is_empty());
        assert_eq!(h.level(), MAX_LEVEL);
    }

    #[test]
    fn healing_is_capped_and_reports_what_it_did() {
        let mut h = Hero::new("H");
        h.set_hp(12);
        assert_eq!(h.heal(5), 5);
        assert_eq!(h.heal(100), 3);
        assert_eq!(h.hp(), 20);
        assert_eq!(h.heal(u32::MAX), 0);
        h.set_hp(999);
        assert_eq!(h.hp(), 20);
        h.set_hp(0);
        h.restore_full();
        assert_eq!(h.hp(), 20);
    }

    #[test]
    fn saves_and_loads() {
        let mut h = Hero::new("Sarah");
        h.gain_xp(40);
        h.set_hp(9);
        let mut data = SaveData::new();
        h.save_into(&mut data).unwrap();
        assert_eq!(Hero::load_from(&data, "Sarah").unwrap(), h);
    }

    #[test]
    fn impossible_saved_values_are_refused() {
        let load = |level: &str, xp: &str, hp: &str| {
            let text = format!("fire-opal-save 1\nhero.level={level}\nhero.xp={xp}\nhero.hp={hp}\n");
            Hero::load_from(&SaveData::from_text(&text).unwrap(), "H")
        };
        assert!(load("1", "0", "20").is_ok());
        assert!(load("0", "0", "1").is_err());
        assert!(load("31", "0", "1").is_err());
        assert!(load("1", "10", "5").is_err(), "10 xp would already be level 2");
        assert!(load("1", "0", "21").is_err());
        assert!(load("30", "5", "1").is_err());
        assert!(load("x", "0", "1").is_err());
        assert!(Hero::load_from(&SaveData::new(), "H").is_err());
    }

    #[test]
    fn gear_adds_to_every_stat() {
        let mut h = Hero::new("H");
        h.set_bonus(Bonus { max_hp: 10, attack: 3, defense: 2, speed: 1 });
        assert_eq!((h.max_hp(), h.attack(), h.defense(), h.speed()), (30, 9, 4, 6));
        assert_eq!(h.stats().max_hp, 30);
        assert_eq!(h.hp(), 20, "a higher maximum doesn't heal");
        h.restore_full();
        assert_eq!(h.hp(), 30);
        h.set_bonus(Bonus::default());
        assert_eq!(h.hp(), 20, "taking gear off lowers health to the new maximum");
    }

    #[test]
    fn a_hero_wearing_health_gear_can_save_and_load_above_base_health() {
        let mut h = Hero::new("H");
        h.set_bonus(Bonus { max_hp: 10, ..Bonus::default() });
        h.restore_full();
        let mut data = SaveData::new();
        h.save_into(&mut data).unwrap();
        assert!(Hero::load_from(&data, "H").is_err(), "without the gear that health is too much");
        let back = Hero::load_from_with(&data, "H", Bonus { max_hp: 10, ..Bonus::default() }).unwrap();
        assert_eq!(back.hp(), 30);
    }
}
