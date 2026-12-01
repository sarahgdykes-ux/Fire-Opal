//! Taming and ranching: species, how likely a wild creature is to be tamed,
//! and a ranch where tamed creatures are fed daily, grow fond of you and
//! produce goods.
//!
//! A creature that isn't fed simply loses a little affection; nothing ever
//! runs away or dies.

use std::collections::HashSet;
use std::fmt;

use crate::combat::{Ability, Stats};
use crate::inventory::{Inventory, ItemDb};
use crate::save::{SaveData, SaveError};

/// Affection runs from 0 to this.
pub const MAX_BOND: u32 = 100;
/// Goods a creature can have waiting at once.
pub const MAX_PRODUCTS: u32 = 9;
/// Affection gained from a meal of its favourite food.
pub const FEED_BOND: u32 = 8;
/// Affection lost when a day passes without a meal.
pub const NEGLECT_BOND: u32 = 3;
/// Affection gained when a companion helps win a fight.
pub const COMPANION_BOND: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RanchError(pub String);

impl fmt::Display for RanchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RanchError {}

fn refuse<T>(message: impl Into<String>) -> Result<T, RanchError> {
    Err(RanchError(message.into()))
}

/// A kind of creature.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeciesDef {
    pub id: String,
    pub name: String,
    /// How easy it is to win over, 0.0 (never) to 1.0 (very easy).
    pub tameness: f32,
    /// The item that makes it happy.
    pub favorite: String,
    /// The item it produces each day when it has been fed.
    pub product: String,
    /// Battle stats at no affection `(hp, attack, defense, speed)`; `None`
    /// means it can't fight as a companion.
    pub fighter: Option<(u32, u32, u32, u32)>,
    /// The special move it uses in battle as a companion, if it has one.
    pub ability: Option<Ability>,
}

impl SpeciesDef {
    pub fn new(id: &str, name: &str, tameness: f32, favorite: &str, product: &str) -> Self {
        Self { id: id.into(), name: name.into(), tameness, favorite: favorite.into(), product: product.into(), fighter: None, ability: None }
    }

    /// Gives it a special move to use in battle as a companion.
    pub fn with_ability(mut self, ability: Ability) -> Self {
        self.ability = Some(ability);
        self
    }

    /// Lets it fight as a companion, with these stats at no affection.
    pub fn with_fighter(mut self, hp: u32, attack: u32, defense: u32, speed: u32) -> Self {
        self.fighter = Some((hp, attack, defense, speed));
        self
    }
}

/// Every species in the game.
#[derive(Debug, Clone)]
pub struct SpeciesDb {
    species: Vec<SpeciesDef>,
}

impl SpeciesDb {
    /// Checks the definitions: unique ids, a tameness in 0..=1, and a
    /// favourite food and product that exist in `items`.
    pub fn new(items: &ItemDb, species: Vec<SpeciesDef>) -> Result<SpeciesDb, RanchError> {
        let mut seen = HashSet::new();
        for s in &species {
            if !seen.insert(s.id.as_str()) {
                return refuse(format!("species '{}' is defined twice", s.id));
            }
            if !(0.0..=1.0).contains(&s.tameness) {
                return refuse(format!("species '{}' has a tameness outside 0 to 1", s.id));
            }
            if s.ability.is_some() && s.fighter.is_none() {
                return refuse(format!("species '{}' has an ability but cannot fight", s.id));
            }
            for item in [&s.favorite, &s.product] {
                if items.get(item).is_none() {
                    return refuse(format!("species '{}' uses unknown item '{item}'", s.id));
                }
            }
        }
        Ok(SpeciesDb { species })
    }

    pub fn get(&self, id: &str) -> Option<&SpeciesDef> {
        self.species.iter().find(|s| s.id == id)
    }
}

/// The chance that a tame attempt works: easier species and weaker (more
/// worn-down) creatures are won over more often. Always between 5% and 95%
/// unless the species can't be tamed at all (0).
pub fn capture_chance(tameness: f32, hp: u32, max_hp: u32) -> f32 {
    if tameness <= 0.0 {
        return 0.0;
    }
    let hurt = 1.0 - (hp.min(max_hp) as f32 / max_hp.max(1) as f32);
    (tameness * (0.5 + hurt)).clamp(0.05, 0.95)
}

/// One tamed creature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Creature {
    pub species: String,
    bond: u32,
    fed: bool,
    products: u32,
}

impl Creature {
    pub fn new(species: &str) -> Self {
        Self { species: species.into(), bond: 0, fed: false, products: 0 }
    }

    pub fn bond(&self) -> u32 {
        self.bond
    }

    /// Whether it has had its meal today.
    pub fn fed(&self) -> bool {
        self.fed
    }

    /// Goods waiting to be collected.
    pub fn products(&self) -> u32 {
        self.products
    }

    /// Its stats as a companion: affection makes it tougher and stronger.
    /// `None` if the species can't fight.
    pub fn battle_stats(&self, def: &SpeciesDef) -> Option<Stats> {
        let (hp, attack, defense, speed) = def.fighter?;
        Some(Stats::new(hp + self.bond / 5, attack + self.bond / 20, defense + self.bond / 40, speed))
    }

    /// Its special move as a companion: stronger, and ready sooner, the
    /// fonder it is (see [`Ability::at_bond`]). `None` if its species has none.
    pub fn battle_ability(&self, def: &SpeciesDef) -> Option<Ability> {
        def.ability.as_ref().map(|a| a.at_bond(self.bond))
    }

    /// How many goods it makes in a day, by how fond it is of you.
    pub fn daily_yield(&self) -> u32 {
        1 + (self.bond >= 40) as u32 + (self.bond >= 80) as u32
    }
}

/// What happened overnight.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RanchReport {
    /// Goods made in total.
    pub produced: u32,
    /// Names of creatures that went hungry.
    pub hungry: Vec<String>,
}

/// The creatures you keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranch {
    capacity: usize,
    creatures: Vec<Creature>,
    companion: Option<usize>,
}

impl Ranch {
    pub fn new(capacity: usize) -> Self {
        Self { capacity, creatures: Vec::new(), companion: None }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.creatures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.creatures.is_empty()
    }

    pub fn is_full(&self) -> bool {
        self.creatures.len() >= self.capacity
    }

    pub fn creatures(&self) -> &[Creature] {
        &self.creatures
    }

    /// Takes in a newly tamed creature.
    pub fn add(&mut self, db: &SpeciesDb, species: &str) -> Result<(), RanchError> {
        if db.get(species).is_none() {
            return refuse(format!("no such species '{species}'"));
        }
        if self.is_full() {
            return refuse("The ranch is full.");
        }
        self.creatures.push(Creature::new(species));
        Ok(())
    }

    /// Lets creature `index` go free. Returns its species.
    pub fn release(&mut self, index: usize) -> Result<String, RanchError> {
        if index >= self.creatures.len() {
            return refuse("There is no such creature.");
        }
        // Keep the companion pointing at the same creature (or none if it was the one let go).
        self.companion = match self.companion {
            Some(c) if c == index => None,
            Some(c) if c > index => Some(c - 1),
            other => other,
        };
        Ok(self.creatures.remove(index).species)
    }

    /// Chooses which creature fights beside the hero (`None` for nobody).
    /// Only creatures whose species can fight are accepted.
    pub fn set_companion(&mut self, db: &SpeciesDb, index: Option<usize>) -> Result<(), RanchError> {
        if let Some(i) = index {
            let Some(c) = self.creatures.get(i) else {
                return refuse("There is no such creature.");
            };
            let def = db.get(&c.species).ok_or_else(|| RanchError(format!("no such species '{}'", c.species)))?;
            if def.fighter.is_none() {
                return refuse(format!("{} can't fight.", def.name));
            }
        }
        self.companion = index;
        Ok(())
    }

    /// The companion's index in [`creatures`](Self::creatures), if there is one.
    pub fn companion(&self) -> Option<usize> {
        self.companion
    }

    /// The companion's species and battle stats, if it can fight.
    pub fn companion_fighter<'a>(&self, db: &'a SpeciesDb) -> Option<(&'a SpeciesDef, Stats)> {
        let c = self.creatures.get(self.companion?)?;
        let def = db.get(&c.species)?;
        Some((def, c.battle_stats(def)?))
    }

    /// The companion's special move at its current affection, if it has one.
    pub fn companion_ability(&self, db: &SpeciesDb) -> Option<Ability> {
        let c = self.creatures.get(self.companion?)?;
        c.battle_ability(db.get(&c.species)?)
    }

    /// The companion helped win a fight: it grows fonder. Returns whether it did.
    pub fn companion_won(&mut self) -> bool {
        let Some(c) = self.companion.and_then(|i| self.creatures.get_mut(i)) else {
            return false;
        };
        c.bond = (c.bond + COMPANION_BOND).min(MAX_BOND);
        true
    }

    /// Feeds creature `index` its favourite food from the bag. One meal a day.
    pub fn feed(&mut self, db: &SpeciesDb, items: &ItemDb, inventory: &mut Inventory, index: usize) -> Result<(), RanchError> {
        let Some(creature) = self.creatures.get_mut(index) else {
            return refuse("There is no such creature.");
        };
        let def = db.get(&creature.species).ok_or_else(|| RanchError(format!("no such species '{}'", creature.species)))?;
        if creature.fed {
            return refuse(format!("{} isn't hungry.", def.name));
        }
        if !inventory.remove(&def.favorite, 1) {
            let food = items.get(&def.favorite).map_or(def.favorite.as_str(), |d| d.name.as_str());
            return refuse(format!("{} wants {food}, and you have none.", def.name));
        }
        creature.fed = true;
        creature.bond = (creature.bond + FEED_BOND).min(MAX_BOND);
        Ok(())
    }

    /// A night passes: fed creatures make goods, the rest lose some affection.
    pub fn begin_day(&mut self, db: &SpeciesDb) -> RanchReport {
        let mut report = RanchReport::default();
        for c in &mut self.creatures {
            if c.fed {
                let room = MAX_PRODUCTS - c.products;
                let made = c.daily_yield().min(room);
                c.products += made;
                report.produced += made;
            } else {
                c.bond = c.bond.saturating_sub(NEGLECT_BOND);
                report.hungry.push(db.get(&c.species).map_or(c.species.clone(), |d| d.name.clone()));
            }
            c.fed = false;
        }
        report
    }

    /// Moves waiting goods into the bag, as many as fit. Returns how many.
    pub fn collect(&mut self, db: &SpeciesDb, items: &ItemDb, inventory: &mut Inventory) -> u32 {
        let mut total = 0;
        for c in &mut self.creatures {
            let Some(def) = db.get(&c.species) else { continue };
            if c.products == 0 {
                continue;
            }
            let room = inventory.room_for(items, &def.product).unwrap_or(0);
            let take = c.products.min(room);
            if take > 0 && inventory.add(items, &def.product, take).is_ok() {
                c.products -= take;
                total += take;
            }
        }
        total
    }

    /// Goods waiting across the whole ranch.
    pub fn waiting(&self) -> u32 {
        self.creatures.iter().map(|c| c.products).sum()
    }

    /// Writes `ranch.count` and `ranch.<i>.species/bond/fed/products`.
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        data.set("ranch.count", self.creatures.len())?;
        if let Some(c) = self.companion {
            data.set("ranch.companion", c)?;
        }
        for (i, c) in self.creatures.iter().enumerate() {
            data.set(&format!("ranch.{i}.species"), &c.species)?;
            data.set(&format!("ranch.{i}.bond"), c.bond)?;
            data.set(&format!("ranch.{i}.fed"), c.fed)?;
            data.set(&format!("ranch.{i}.products"), c.products)?;
        }
        Ok(())
    }

    /// Reads what [`save_into`](Self::save_into) wrote; a save with no
    /// `ranch.count` gives an empty ranch. Everything is checked.
    pub fn load_from(data: &SaveData, db: &SpeciesDb, capacity: usize) -> Result<Ranch, SaveError> {
        let mut ranch = Ranch::new(capacity);
        if data.get("ranch.count").is_none() {
            return Ok(ranch);
        }
        let count = data.require_u32("ranch.count")? as usize;
        if count > capacity {
            return Err(SaveError(format!("'ranch.count' of {count} is more than the ranch holds ({capacity})")));
        }
        for i in 0..count {
            let species = data.require(&format!("ranch.{i}.species"))?.to_string();
            if db.get(&species).is_none() {
                return Err(SaveError(format!("'ranch.{i}.species' is unknown: '{species}'")));
            }
            let bond = data.require_u32(&format!("ranch.{i}.bond"))?;
            let products = data.require_u32(&format!("ranch.{i}.products"))?;
            if bond > MAX_BOND || products > MAX_PRODUCTS {
                return Err(SaveError(format!("'ranch.{i}' has an out-of-range bond or products")));
            }
            let fed = data.require_bool(&format!("ranch.{i}.fed"))?;
            ranch.creatures.push(Creature { species, bond, fed, products });
        }
        if data.get("ranch.companion").is_some() {
            let c = data.require_u32("ranch.companion")? as usize;
            let def = ranch.creatures.get(c).and_then(|cr| db.get(&cr.species));
            if def.map_or(true, |d| d.fighter.is_none()) {
                return Err(SaveError(format!("'ranch.companion' of {c} is not a creature that can fight")));
            }
            ranch.companion = Some(c);
        }
        Ok(ranch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::AbilityKind;
    use crate::inventory::ItemDef;

    fn items() -> ItemDb {
        ItemDb::new(vec![
            ItemDef::new("apple", "Apple", "x"),
            ItemDef::new("jelly", "Jelly", "x"),
            ItemDef::new("down", "Down", "x"),
            ItemDef::new("turnip", "Turnip", "x"),
        ])
        .unwrap()
    }

    fn species(items: &ItemDb) -> SpeciesDb {
        SpeciesDb::new(
            items,
            vec![
                SpeciesDef::new("slime", "Slime", 0.7, "apple", "jelly").with_fighter(10, 4, 0, 3),
                SpeciesDef::new("bat", "Bat", 0.4, "turnip", "down"),
            ],
        )
        .unwrap()
    }

    fn setup() -> (ItemDb, SpeciesDb, Ranch, Inventory) {
        let items = items();
        let db = species(&items);
        (items, db, Ranch::new(2), Inventory::new(4))
    }

    #[test]
    fn species_are_checked() {
        let items = items();
        let bad = |s: SpeciesDef| SpeciesDb::new(&items, vec![s]).unwrap_err().0;
        assert!(bad(SpeciesDef::new("a", "A", 1.5, "apple", "jelly")).contains("tameness"));
        assert!(bad(SpeciesDef::new("a", "A", 0.5, "sword", "jelly")).contains("unknown item"));
        assert!(bad(SpeciesDef::new("a", "A", 0.5, "apple", "gold")).contains("unknown item"));
        let twice = vec![SpeciesDef::new("a", "A", 0.5, "apple", "jelly"), SpeciesDef::new("a", "B", 0.5, "apple", "jelly")];
        assert!(SpeciesDb::new(&items, twice).unwrap_err().0.contains("twice"));
    }

    #[test]
    fn capture_chance_grows_as_the_creature_is_worn_down() {
        let healthy = capture_chance(0.6, 10, 10);
        let hurt = capture_chance(0.6, 3, 10);
        let nearly_dead = capture_chance(0.6, 1, 10);
        assert!(healthy < hurt && hurt < nearly_dead);
        assert!((healthy - 0.3).abs() < 1e-5);
        assert!(nearly_dead <= 0.95);
        assert_eq!(capture_chance(0.0, 1, 10), 0.0, "untameable stays untameable");
        assert!(capture_chance(0.01, 10, 10) >= 0.05, "never hopeless");
        assert!(capture_chance(1.0, 1, 10) <= 0.95, "never certain");
        assert!(capture_chance(0.9, 5, 0).is_finite(), "zero max hp does not divide by zero");
    }

    #[test]
    fn the_ranch_has_limited_room() {
        let (_, db, mut ranch, _) = setup();
        ranch.add(&db, "slime").unwrap();
        ranch.add(&db, "bat").unwrap();
        assert!(ranch.is_full());
        assert_eq!(ranch.add(&db, "slime").unwrap_err().0, "The ranch is full.");
        assert!(ranch.add(&db, "dragon").is_err());
        assert_eq!(ranch.release(0).unwrap(), "slime");
        assert_eq!(ranch.len(), 1);
        assert!(ranch.release(5).is_err());
        ranch.add(&db, "slime").unwrap();
    }

    #[test]
    fn feeding_uses_the_favourite_food_once_a_day() {
        let (items, db, mut ranch, mut inv) = setup();
        ranch.add(&db, "slime").unwrap();
        assert!(ranch.feed(&db, &items, &mut inv, 0).unwrap_err().0.contains("wants Apple"));
        inv.add(&items, "apple", 2).unwrap();
        inv.add(&items, "turnip", 1).unwrap();
        ranch.feed(&db, &items, &mut inv, 0).unwrap();
        assert_eq!((inv.count("apple"), ranch.creatures()[0].bond(), ranch.creatures()[0].fed()), (1, FEED_BOND, true));
        assert!(ranch.feed(&db, &items, &mut inv, 0).unwrap_err().0.contains("isn't hungry"));
        assert_eq!(inv.count("apple"), 1, "a refused meal costs nothing");
        assert!(ranch.feed(&db, &items, &mut inv, 9).is_err());
    }

    #[test]
    fn a_night_brings_goods_to_the_fed_and_sadness_to_the_hungry() {
        let (items, db, mut ranch, mut inv) = setup();
        ranch.add(&db, "slime").unwrap();
        ranch.add(&db, "bat").unwrap();
        inv.add(&items, "apple", 1).unwrap();
        ranch.feed(&db, &items, &mut inv, 0).unwrap();
        ranch.creatures[1].bond = 10;
        let report = ranch.begin_day(&db);
        assert_eq!(report, RanchReport { produced: 1, hungry: vec!["Bat".into()] });
        assert_eq!((ranch.creatures()[0].products(), ranch.creatures()[0].fed()), (1, false));
        assert_eq!(ranch.creatures()[1].bond(), 10 - NEGLECT_BOND);
        // A second night with nobody fed makes nothing more.
        assert_eq!(ranch.begin_day(&db).produced, 0);
        assert_eq!(ranch.waiting(), 1);
    }

    #[test]
    fn affection_never_goes_below_zero_or_above_the_cap() {
        let (items, db, mut ranch, mut inv) = setup();
        ranch.add(&db, "slime").unwrap();
        ranch.begin_day(&db);
        assert_eq!(ranch.creatures()[0].bond(), 0);
        ranch.creatures[0].bond = MAX_BOND - 1;
        inv.add(&items, "apple", 1).unwrap();
        ranch.feed(&db, &items, &mut inv, 0).unwrap();
        assert_eq!(ranch.creatures()[0].bond(), MAX_BOND);
    }

    #[test]
    fn fonder_creatures_make_more() {
        let mut c = Creature::new("slime");
        assert_eq!(c.daily_yield(), 1);
        c.bond = 40;
        assert_eq!(c.daily_yield(), 2);
        c.bond = 80;
        assert_eq!(c.daily_yield(), 3);
    }

    #[test]
    fn goods_stop_piling_up_at_the_cap() {
        let (items, db, mut ranch, mut inv) = setup();
        ranch.add(&db, "slime").unwrap();
        ranch.creatures[0].bond = MAX_BOND;
        for _ in 0..5 {
            inv.add(&items, "apple", 1).unwrap();
            ranch.feed(&db, &items, &mut inv, 0).unwrap();
            ranch.begin_day(&db);
        }
        assert_eq!(ranch.creatures()[0].products(), MAX_PRODUCTS);
    }

    #[test]
    fn collecting_fills_the_bag_as_far_as_it_can() {
        let (items, db, mut ranch, _) = setup();
        let mut inv = Inventory::new(1); // one slot: room for exactly 99 of one thing
        ranch.add(&db, "slime").unwrap();
        ranch.creatures[0].products = 5;
        assert_eq!(ranch.collect(&db, &items, &mut inv), 5);
        assert_eq!((inv.count("jelly"), ranch.waiting()), (5, 0));

        // A bag full of something else takes nothing and loses nothing.
        let mut full = Inventory::new(1);
        full.add(&items, "apple", 1).unwrap();
        ranch.creatures[0].products = 3;
        assert_eq!(ranch.collect(&db, &items, &mut full), 0);
        assert_eq!(ranch.waiting(), 3);
    }

    #[test]
    fn the_ranch_saves_and_loads_with_checks() {
        let (items, db, mut ranch, mut inv) = setup();
        ranch.add(&db, "slime").unwrap();
        ranch.add(&db, "bat").unwrap();
        inv.add(&items, "apple", 1).unwrap();
        ranch.feed(&db, &items, &mut inv, 0).unwrap();
        ranch.creatures[1].products = 4;
        let mut data = SaveData::new();
        ranch.save_into(&mut data).unwrap();
        assert_eq!(Ranch::load_from(&data, &db, 2).unwrap(), ranch);

        // Too small a ranch, unknown species and wild numbers are refused.
        assert!(Ranch::load_from(&data, &db, 1).is_err());
        for (key, value) in [("ranch.0.species", "dragon"), ("ranch.0.bond", "101"), ("ranch.1.products", "10"), ("ranch.0.fed", "maybe")] {
            let mut bad = data.clone();
            bad.set(key, value).unwrap();
            assert!(Ranch::load_from(&bad, &db, 2).is_err(), "{key}={value}");
        }
        // Older saves have no ranch at all.
        assert!(Ranch::load_from(&SaveData::new(), &db, 2).unwrap().is_empty());
    }

    // ---- companions ----

    #[test]
    fn only_fighting_species_can_be_companions() {
        let (_, db, mut ranch, _) = setup();
        ranch.add(&db, "slime").unwrap();
        ranch.add(&db, "bat").unwrap();
        ranch.set_companion(&db, Some(0)).unwrap();
        assert_eq!(ranch.companion(), Some(0));
        assert_eq!(ranch.set_companion(&db, Some(1)).unwrap_err().0, "Bat can't fight.");
        assert!(ranch.set_companion(&db, Some(9)).is_err());
        assert_eq!(ranch.companion(), Some(0), "a refused choice changes nothing");
        ranch.set_companion(&db, None).unwrap();
        assert_eq!(ranch.companion(), None);
    }

    #[test]
    fn affection_makes_a_companion_stronger() {
        let (_, db, mut ranch, _) = setup();
        ranch.add(&db, "slime").unwrap();
        ranch.set_companion(&db, Some(0)).unwrap();
        let (def, fresh) = ranch.companion_fighter(&db).unwrap();
        assert_eq!(def.id, "slime");
        assert_eq!((fresh.max_hp, fresh.attack, fresh.defense, fresh.speed), (10, 4, 0, 3));
        ranch.creatures[0].bond = MAX_BOND;
        let (_, devoted) = ranch.companion_fighter(&db).unwrap();
        assert_eq!((devoted.max_hp, devoted.attack, devoted.defense), (30, 9, 2));
        assert_eq!(devoted.hp, devoted.max_hp, "starts every fight healthy");
        assert_eq!(devoted.speed, fresh.speed);
    }

    #[test]
    fn winning_together_builds_affection_up_to_the_cap() {
        let (_, db, mut ranch, _) = setup();
        assert!(!ranch.companion_won(), "no companion, nothing happens");
        ranch.add(&db, "slime").unwrap();
        ranch.set_companion(&db, Some(0)).unwrap();
        assert!(ranch.companion_won());
        assert_eq!(ranch.creatures()[0].bond(), COMPANION_BOND);
        ranch.creatures[0].bond = MAX_BOND - 1;
        ranch.companion_won();
        assert_eq!(ranch.creatures()[0].bond(), MAX_BOND);
    }

    #[test]
    fn releasing_keeps_the_companion_pointing_at_the_right_creature() {
        let (_, db, _, _) = setup();
        let mut ranch = Ranch::new(4);
        for sp in ["bat", "slime", "slime"] {
            ranch.add(&db, sp).unwrap();
        }
        ranch.set_companion(&db, Some(2)).unwrap();
        ranch.release(0).unwrap();
        assert_eq!(ranch.companion(), Some(1), "shifted down with the list");
        ranch.release(0).unwrap();
        assert_eq!(ranch.companion(), Some(0));
        ranch.release(0).unwrap();
        assert_eq!(ranch.companion(), None, "letting the companion go clears it");
    }

    #[test]
    fn the_companion_is_saved_and_checked() {
        let (_, db, mut ranch, _) = setup();
        ranch.add(&db, "bat").unwrap();
        ranch.add(&db, "slime").unwrap();
        ranch.set_companion(&db, Some(1)).unwrap();
        let mut data = SaveData::new();
        ranch.save_into(&mut data).unwrap();
        assert_eq!(Ranch::load_from(&data, &db, 2).unwrap(), ranch);
        for bad in ["0", "5", "x"] {
            let mut d = data.clone();
            d.set("ranch.companion", bad).unwrap();
            assert!(Ranch::load_from(&d, &db, 2).is_err(), "companion {bad}");
        }
        // Saves without a companion line have none.
        ranch.set_companion(&db, None).unwrap();
        let mut plain = SaveData::new();
        ranch.save_into(&mut plain).unwrap();
        assert_eq!(Ranch::load_from(&plain, &db, 2).unwrap().companion(), None);
    }

    #[test]
    fn a_companions_special_move_follows_its_affection() {
        let items = items();
        let db = SpeciesDb::new(
            &items,
            vec![
                SpeciesDef::new("slime", "Slime", 0.7, "apple", "jelly")
                    .with_fighter(14, 4, 0, 3)
                    .with_ability(Ability::new("Soothe", AbilityKind::Heal { amount: 10 }, 3).unwrap()),
                SpeciesDef::new("pup", "Pup", 0.7, "apple", "jelly").with_fighter(10, 3, 0, 5),
            ],
        )
        .unwrap();
        let mut ranch = Ranch::new(4);
        ranch.add(&db, "slime").unwrap();
        ranch.add(&db, "pup").unwrap();
        assert_eq!(ranch.companion_ability(&db), None, "no companion yet");
        ranch.set_companion(&db, Some(0)).unwrap();
        assert_eq!(ranch.companion_ability(&db).unwrap().kind, AbilityKind::Heal { amount: 10 });
        ranch.creatures[0].bond = MAX_BOND;
        let strong = ranch.companion_ability(&db).unwrap();
        assert_eq!((strong.kind, strong.cooldown), (AbilityKind::Heal { amount: 15 }, 2));
        ranch.set_companion(&db, Some(1)).unwrap();
        assert_eq!(ranch.companion_ability(&db), None, "a species without a move has none");
    }
}
