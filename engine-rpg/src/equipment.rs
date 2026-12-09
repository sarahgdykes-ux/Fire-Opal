//! Equipment: gear the hero wears in three slots, and the stat bonuses it
//! gives. Gear is ordinary items with an `equip` part (see [`Equip`]); wearing
//! one takes it out of the bag, and taking it off puts it back.

use std::fmt;

use crate::inventory::{Inventory, ItemDb};
use crate::save::{SaveData, SaveError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Weapon,
    Armor,
    Charm,
}

impl Slot {
    pub const ALL: [Slot; 3] = [Slot::Weapon, Slot::Armor, Slot::Charm];

    /// The lowercase name used in data files and saves.
    pub fn name(self) -> &'static str {
        match self {
            Slot::Weapon => "weapon",
            Slot::Armor => "armor",
            Slot::Charm => "charm",
        }
    }

    /// The name for menus.
    pub fn label(self) -> &'static str {
        match self {
            Slot::Weapon => "Weapon",
            Slot::Armor => "Armor",
            Slot::Charm => "Charm",
        }
    }

    pub fn from_name(name: &str) -> Option<Slot> {
        Slot::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// Extra stats from gear (all additions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bonus {
    pub max_hp: u32,
    pub attack: u32,
    pub defense: u32,
    pub speed: u32,
}

impl Bonus {
    pub fn is_zero(&self) -> bool {
        *self == Bonus::default()
    }

    pub fn plus(self, other: Bonus) -> Bonus {
        Bonus {
            max_hp: self.max_hp.saturating_add(other.max_hp),
            attack: self.attack.saturating_add(other.attack),
            defense: self.defense.saturating_add(other.defense),
            speed: self.speed.saturating_add(other.speed),
        }
    }

    /// e.g. "+3 ATK, +10 HP" (nothing for a zero bonus).
    pub fn text(&self) -> String {
        let parts = [(self.attack, "ATK"), (self.defense, "DEF"), (self.speed, "SPD"), (self.max_hp, "HP")];
        parts.iter().filter(|(n, _)| *n > 0).map(|(n, label)| format!("+{n} {label}")).collect::<Vec<_>>().join(", ")
    }
}

/// The equipment part of an item: which slot it goes in and what it adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Equip {
    pub slot: Slot,
    pub bonus: Bonus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipError(pub String);

impl fmt::Display for EquipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EquipError {}

/// What the hero is wearing, by item id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Equipment {
    weapon: Option<String>,
    armor: Option<String>,
    charm: Option<String>,
}

impl Equipment {
    pub fn new() -> Self {
        Self::default()
    }

    fn cell(&mut self, slot: Slot) -> &mut Option<String> {
        match slot {
            Slot::Weapon => &mut self.weapon,
            Slot::Armor => &mut self.armor,
            Slot::Charm => &mut self.charm,
        }
    }

    /// The item id worn in `slot`.
    pub fn get(&self, slot: Slot) -> Option<&str> {
        match slot {
            Slot::Weapon => self.weapon.as_deref(),
            Slot::Armor => self.armor.as_deref(),
            Slot::Charm => self.charm.as_deref(),
        }
    }

    /// Wears the gear `item` from the bag. Anything already in that slot goes
    /// back to the bag. Returns the slot used and what it replaced.
    pub fn equip(&mut self, inventory: &mut Inventory, db: &ItemDb, item: &str) -> Result<(Slot, Option<String>), EquipError> {
        let def = db.get(item).ok_or_else(|| EquipError(format!("unknown item '{item}'")))?;
        let Some(equip) = def.equip else {
            return Err(EquipError(format!("{} can't be worn.", def.name)));
        };
        if !inventory.remove(item, 1) {
            return Err(EquipError(format!("You don't have {}.", def.name)));
        }
        let previous = self.cell(equip.slot).take();
        if let Some(prev) = &previous {
            // The slot the new gear left behind is free, so this always fits
            // unless something odd (a stack of gear) got in the way.
            if inventory.add(db, prev, 1) != Ok(0) {
                *self.cell(equip.slot) = previous;
                let _ = inventory.add(db, item, 1);
                return Err(EquipError("Your bag is full.".to_string()));
            }
        }
        *self.cell(equip.slot) = Some(item.to_string());
        Ok((equip.slot, previous))
    }

    /// Takes off what is worn in `slot` and returns it to the bag. Fails (and
    /// changes nothing) if the bag is full or the slot is empty.
    pub fn unequip(&mut self, inventory: &mut Inventory, db: &ItemDb, slot: Slot) -> Result<String, EquipError> {
        let Some(item) = self.get(slot).map(str::to_string) else {
            return Err(EquipError(format!("Nothing is worn as {}.", slot.label().to_lowercase())));
        };
        if inventory.add(db, &item, 1) != Ok(0) {
            return Err(EquipError("Your bag is full.".to_string()));
        }
        *self.cell(slot) = None;
        Ok(item)
    }

    /// Everything the worn gear adds. Unknown items add nothing.
    pub fn bonus(&self, db: &ItemDb) -> Bonus {
        Slot::ALL
            .iter()
            .filter_map(|s| self.get(*s))
            .filter_map(|id| db.get(id)?.equip)
            .fold(Bonus::default(), |sum, e| sum.plus(e.bonus))
    }

    /// Writes `equip.<slot>` for each slot in use.
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        for slot in Slot::ALL {
            if let Some(item) = self.get(slot) {
                data.set(&format!("equip.{}", slot.name()), item)?;
            }
        }
        Ok(())
    }

    /// Reads what [`save_into`](Self::save_into) wrote. Saves from before
    /// equipment have none (nothing worn). An unknown slot, an unknown item,
    /// or gear in the wrong slot is an error.
    pub fn load_from(data: &SaveData, db: &ItemDb) -> Result<Equipment, SaveError> {
        let mut equipment = Equipment::new();
        for key in data.keys_with_prefix("equip.") {
            let name = &key["equip.".len()..];
            let Some(slot) = Slot::from_name(name) else {
                return Err(SaveError(format!("'{key}' is not an equipment slot")));
            };
            let item = data.get(&key).unwrap_or_default();
            match db.get(item).and_then(|d| d.equip) {
                Some(e) if e.slot == slot => *equipment.cell(slot) = Some(item.to_string()),
                Some(e) => return Err(SaveError(format!("'{key}' holds '{item}', which is worn as {}", e.slot.name()))),
                None => return Err(SaveError(format!("'{key}' holds '{item}', which isn't gear in this game"))),
            }
        }
        Ok(equipment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::ItemDef;

    fn gear(slot: Slot, attack: u32, defense: u32, speed: u32, max_hp: u32) -> Equip {
        Equip { slot, bonus: Bonus { max_hp, attack, defense, speed } }
    }

    fn db() -> ItemDb {
        ItemDb::new(vec![
            ItemDef::new("stick", "Stick", "").with_max_stack(1).with_equip(gear(Slot::Weapon, 2, 0, 0, 0)),
            ItemDef::new("sword", "Sword", "").with_max_stack(1).with_equip(gear(Slot::Weapon, 5, 0, 1, 0)),
            ItemDef::new("vest", "Vest", "").with_max_stack(1).with_equip(gear(Slot::Armor, 0, 3, 0, 10)),
            ItemDef::new("apple", "Apple", ""),
        ])
        .unwrap()
    }

    fn bag(db: &ItemDb, items: &[&str], capacity: usize) -> Inventory {
        let mut inv = Inventory::new(capacity);
        for i in items {
            inv.add(db, i, 1).unwrap();
        }
        inv
    }

    #[test]
    fn wearing_gear_takes_it_from_the_bag() {
        let (db, mut eq) = (db(), Equipment::new());
        let mut inv = bag(&db, &["stick", "apple"], 4);
        let (slot, prev) = eq.equip(&mut inv, &db, "stick").unwrap();
        assert_eq!((slot, prev), (Slot::Weapon, None));
        assert_eq!(eq.get(Slot::Weapon), Some("stick"));
        assert_eq!(inv.count("stick"), 0);
        assert_eq!(inv.count("apple"), 1);
    }

    #[test]
    fn swapping_returns_the_old_gear_even_with_a_full_bag() {
        let (db, mut eq) = (db(), Equipment::new());
        let mut inv = bag(&db, &["stick"], 1);
        eq.equip(&mut inv, &db, "stick").unwrap();
        inv.add(&db, "sword", 1).unwrap(); // the bag's only slot
        let (_, prev) = eq.equip(&mut inv, &db, "sword").unwrap();
        assert_eq!(prev.as_deref(), Some("stick"));
        assert_eq!(eq.get(Slot::Weapon), Some("sword"));
        assert_eq!(inv.count("stick"), 1);
        assert_eq!(inv.count("sword"), 0);
    }

    #[test]
    fn things_that_are_not_gear_or_not_owned_are_refused() {
        let (db, mut eq) = (db(), Equipment::new());
        let mut inv = bag(&db, &["apple"], 4);
        assert!(eq.equip(&mut inv, &db, "apple").is_err());
        assert!(eq.equip(&mut inv, &db, "sword").is_err(), "not in the bag");
        assert!(eq.equip(&mut inv, &db, "ghost").is_err());
        assert_eq!(eq, Equipment::new());
        assert_eq!(inv.count("apple"), 1);
    }

    #[test]
    fn taking_gear_off_needs_room_and_changes_nothing_without_it() {
        let (db, mut eq) = (db(), Equipment::new());
        let mut inv = bag(&db, &["stick"], 1);
        eq.equip(&mut inv, &db, "stick").unwrap();
        inv.add(&db, "apple", 1).unwrap();
        let err = eq.unequip(&mut inv, &db, Slot::Weapon).unwrap_err();
        assert!(err.0.contains("full"));
        assert_eq!(eq.get(Slot::Weapon), Some("stick"));
        inv.remove("apple", 1);
        assert_eq!(eq.unequip(&mut inv, &db, Slot::Weapon).unwrap(), "stick");
        assert_eq!(eq.get(Slot::Weapon), None);
        assert_eq!(inv.count("stick"), 1);
        assert!(eq.unequip(&mut inv, &db, Slot::Weapon).is_err(), "nothing left to take off");
    }

    #[test]
    fn bonuses_add_up_across_slots() {
        let (db, mut eq) = (db(), Equipment::new());
        assert!(eq.bonus(&db).is_zero());
        let mut inv = bag(&db, &["sword", "vest"], 4);
        eq.equip(&mut inv, &db, "sword").unwrap();
        eq.equip(&mut inv, &db, "vest").unwrap();
        assert_eq!(eq.bonus(&db), Bonus { max_hp: 10, attack: 5, defense: 3, speed: 1 });
        assert_eq!(eq.bonus(&db).text(), "+5 ATK, +3 DEF, +1 SPD, +10 HP");
        assert_eq!(Bonus::default().text(), "");
    }

    #[test]
    fn it_round_trips_through_a_save() {
        let (db, mut eq) = (db(), Equipment::new());
        let mut inv = bag(&db, &["sword", "vest"], 4);
        eq.equip(&mut inv, &db, "sword").unwrap();
        eq.equip(&mut inv, &db, "vest").unwrap();
        let mut data = SaveData::new();
        eq.save_into(&mut data).unwrap();
        let back = SaveData::from_text(&data.to_text()).unwrap();
        assert_eq!(Equipment::load_from(&back, &db).unwrap(), eq);
        assert_eq!(Equipment::load_from(&SaveData::new(), &db).unwrap(), Equipment::new(), "old saves wear nothing");
    }

    #[test]
    fn damaged_equipment_saves_are_refused() {
        let db = db();
        for (key, value) in [
            ("equip.hat", "sword"),
            ("equip.weapon", "ghost"),
            ("equip.weapon", "apple"),
            ("equip.weapon", "vest"),
        ] {
            let mut data = SaveData::new();
            data.set(key, value).unwrap();
            assert!(Equipment::load_from(&data, &db).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn slots_have_names() {
        for s in Slot::ALL {
            assert_eq!(Slot::from_name(s.name()), Some(s));
        }
        assert_eq!(Slot::from_name("boots"), None);
    }
}
