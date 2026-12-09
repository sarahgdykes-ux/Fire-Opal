use std::fmt;

use crate::equipment::Equip;
use crate::save::{SaveData, SaveError};

/// Something wrong with an item definition or an inventory operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryError(pub String);

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "inventory error: {}", self.0)
    }
}

impl std::error::Error for InventoryError {}

/// What kind of thing an item is. `id` is the stable name used in map files
/// and save files (lowercase letters, digits and `_`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    pub description: String,
    /// How many fit in one slot (1 = doesn't stack).
    pub max_stack: u32,
    /// Which picture to draw; the game decides what the number means.
    pub icon: u32,
    /// HP restored when used (0 = not a healing item).
    pub heal: u32,
    /// What a shop pays for one (0 = cannot be sold).
    pub value: u32,
    /// Set for gear: the slot it is worn in and what it adds.
    pub equip: Option<Equip>,
}

impl ItemDef {
    /// A stackable-to-99 item with icon 0.
    pub fn new(id: &str, name: &str, description: &str) -> Self {
        Self { id: id.into(), name: name.into(), description: description.into(), max_stack: 99, icon: 0, heal: 0, value: 0, equip: None }
    }

    /// Makes this item gear.
    pub fn with_equip(mut self, equip: Equip) -> Self {
        self.equip = Some(equip);
        self
    }

    pub fn with_max_stack(mut self, max_stack: u32) -> Self {
        self.max_stack = max_stack;
        self
    }

    pub fn with_icon(mut self, icon: u32) -> Self {
        self.icon = icon;
        self
    }

    pub fn with_heal(mut self, heal: u32) -> Self {
        self.heal = heal;
        self
    }

    pub fn with_value(mut self, value: u32) -> Self {
        self.value = value;
        self
    }
}

/// All the items a game knows about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDb {
    items: Vec<ItemDef>,
}

impl ItemDb {
    /// Checks the definitions: ids are unique and made of `a-z`, `0-9` and
    /// `_`; names are not empty; stacks hold at least 1.
    pub fn new(items: Vec<ItemDef>) -> Result<ItemDb, InventoryError> {
        for (i, item) in items.iter().enumerate() {
            let ok_id = !item.id.is_empty()
                && item.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !ok_id {
                return Err(InventoryError(format!("item id '{}' must be lowercase letters, digits and '_'", item.id)));
            }
            if items[..i].iter().any(|o| o.id == item.id) {
                return Err(InventoryError(format!("two items are called '{}'", item.id)));
            }
            if item.name.trim().is_empty() {
                return Err(InventoryError(format!("item '{}' has no name", item.id)));
            }
            if item.max_stack == 0 {
                return Err(InventoryError(format!("item '{}' must stack to at least 1", item.id)));
            }
            if item.equip.is_some() && item.max_stack != 1 {
                return Err(InventoryError(format!("item '{}' is gear, so it can't stack (max_stack must be 1)", item.id)));
            }
        }
        Ok(ItemDb { items })
    }

    pub fn get(&self, id: &str) -> Option<&ItemDef> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ItemDef> {
        self.items.iter()
    }
}

/// A stack of one kind of item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub item: String,
    pub count: u32,
}

/// A bag with a fixed number of slots. Slots hold stacks (up to the item's
/// `max_stack`) and there are never gaps: the list is just the stacks in the
/// order they were started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    capacity: usize,
    slots: Vec<Slot>,
}

impl Inventory {
    pub fn new(capacity: usize) -> Self {
        Self { capacity, slots: Vec::new() }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of slots in use.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// Total of `item` across all stacks.
    pub fn count(&self, item: &str) -> u32 {
        self.slots.iter().filter(|s| s.item == item).map(|s| s.count).sum()
    }

    pub fn has(&self, item: &str, qty: u32) -> bool {
        self.count(item) >= qty
    }

    /// How many more of `item` would fit right now.
    pub fn room_for(&self, db: &ItemDb, item: &str) -> Result<u32, InventoryError> {
        let def = db.get(item).ok_or_else(|| InventoryError(format!("unknown item '{item}'")))?;
        let in_stacks: u32 = self.slots.iter().filter(|s| s.item == item).map(|s| def.max_stack - s.count).sum();
        let free_slots = (self.capacity - self.slots.len()) as u64;
        Ok((in_stacks as u64 + free_slots * def.max_stack as u64).min(u32::MAX as u64) as u32)
    }

    /// Adds up to `qty` of `item`, topping up existing stacks first. Returns
    /// how many did **not** fit (0 means everything was added); what fits is
    /// kept. Unknown items are an error and change nothing.
    pub fn add(&mut self, db: &ItemDb, item: &str, qty: u32) -> Result<u32, InventoryError> {
        let def = db.get(item).ok_or_else(|| InventoryError(format!("unknown item '{item}'")))?;
        let mut left = qty;
        for slot in self.slots.iter_mut().filter(|s| s.item == item) {
            let put = left.min(def.max_stack - slot.count);
            slot.count += put;
            left -= put;
        }
        while left > 0 && self.slots.len() < self.capacity {
            let put = left.min(def.max_stack);
            self.slots.push(Slot { item: item.to_string(), count: put });
            left -= put;
        }
        Ok(left)
    }

    /// Removes exactly `qty` of `item` (from the newest stacks first) or, if
    /// there isn't that much, removes nothing and returns `false`.
    pub fn remove(&mut self, item: &str, qty: u32) -> bool {
        if !self.has(item, qty) {
            return false;
        }
        let mut left = qty;
        for slot in self.slots.iter_mut().rev().filter(|s| s.item == item) {
            let take = left.min(slot.count);
            slot.count -= take;
            left -= take;
            if left == 0 {
                break;
            }
        }
        self.slots.retain(|s| s.count > 0);
        true
    }

    /// Writes the bag into `data` under keys `inv.size`, `inv.count` and
    /// `inv.0`, `inv.1`, ... (each `item_id:count`).
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        self.save_under(data, "inv")
    }

    /// Like [`save_into`](Self::save_into) but under keys starting with
    /// `prefix` (`chest.size`, `chest.0`, ...), so a game can keep more than
    /// one bag (a storage chest, say).
    pub fn save_under(&self, data: &mut SaveData, prefix: &str) -> Result<(), SaveError> {
        data.set(&format!("{prefix}.size"), self.capacity)?;
        data.set(&format!("{prefix}.count"), self.slots.len())?;
        for (i, slot) in self.slots.iter().enumerate() {
            data.set(&format!("{prefix}.{i}"), format!("{}:{}", slot.item, slot.count))?;
        }
        Ok(())
    }

    /// Moves up to `qty` of `item` from `from` into `to`. Whatever doesn't
    /// fit stays in `from`. Returns how many moved (zero if none did).
    pub fn transfer(from: &mut Inventory, to: &mut Inventory, db: &ItemDb, item: &str, qty: u32) -> Result<u32, InventoryError> {
        let want = qty.min(from.count(item));
        if want == 0 {
            return Ok(0);
        }
        let left = to.add(db, item, want)?;
        let moved = want - left;
        from.remove(item, moved);
        Ok(moved)
    }

    /// Reads a bag written by [`save_into`](Self::save_into), checking every
    /// stack against `db` (known item, count between 1 and `max_stack`, no
    /// more slots than the bag size).
    pub fn load_from(data: &SaveData, db: &ItemDb) -> Result<Inventory, SaveError> {
        Self::load_under(data, db, "inv")
    }

    /// Reads a bag written by [`save_under`](Self::save_under) with the same `prefix`.
    pub fn load_under(data: &SaveData, db: &ItemDb, prefix: &str) -> Result<Inventory, SaveError> {
        let size = data.require_u32(&format!("{prefix}.size"))? as usize;
        let count = data.require_u32(&format!("{prefix}.count"))? as usize;
        if count > size {
            return Err(SaveError(format!("the save has {count} stacks in a bag of {size}")));
        }
        let mut inv = Inventory::new(size);
        for i in 0..count {
            let key = format!("{prefix}.{i}");
            let raw = data.require(&key)?;
            let (item, qty) = raw
                .split_once(':')
                .ok_or_else(|| SaveError(format!("'{key}' should look like item:count, got '{raw}'")))?;
            let def = db.get(item).ok_or_else(|| SaveError(format!("'{key}': unknown item '{item}'")))?;
            let qty: u32 = qty.parse().map_err(|_| SaveError(format!("'{key}': bad count '{qty}'")))?;
            if qty == 0 || qty > def.max_stack {
                return Err(SaveError(format!("'{key}': {qty} {item} doesn't fit a stack of up to {}", def.max_stack)));
            }
            inv.slots.push(Slot { item: item.to_string(), count: qty });
        }
        Ok(inv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> ItemDb {
        ItemDb::new(vec![
            ItemDef::new("apple", "Apple", "Crunchy.").with_max_stack(5),
            ItemDef::new("key", "Old Key", "Opens something.").with_max_stack(1).with_icon(2),
        ])
        .unwrap()
    }

    #[test]
    fn db_rejects_bad_definitions() {
        let bad = |items: Vec<ItemDef>| ItemDb::new(items).unwrap_err().0;
        assert!(bad(vec![ItemDef::new("", "X", "")]).contains("lowercase"));
        assert!(bad(vec![ItemDef::new("Apple", "X", "")]).contains("lowercase"));
        assert!(bad(vec![ItemDef::new("a b", "X", "")]).contains("lowercase"));
        assert!(bad(vec![ItemDef::new("a", "X", ""), ItemDef::new("a", "Y", "")]).contains("'a'"));
        assert!(bad(vec![ItemDef::new("a", " ", "")]).contains("no name"));
        assert!(bad(vec![ItemDef::new("a", "A", "").with_max_stack(0)]).contains("at least 1"));
        assert!(ItemDb::new(vec![]).is_ok());
    }

    #[test]
    fn adding_fills_stacks_then_opens_new_slots() {
        let db = db();
        let mut inv = Inventory::new(3);
        assert_eq!(inv.add(&db, "apple", 3), Ok(0));
        assert_eq!(inv.add(&db, "apple", 4), Ok(0)); // tops up to 5, then 2 in a new slot
        assert_eq!(inv.slots(), [Slot { item: "apple".into(), count: 5 }, Slot { item: "apple".into(), count: 2 }]);
        assert_eq!(inv.count("apple"), 7);
        assert_eq!(inv.len(), 2);
    }

    #[test]
    fn a_full_bag_keeps_what_fits_and_reports_the_rest() {
        let db = db();
        let mut inv = Inventory::new(2);
        assert_eq!(inv.add(&db, "apple", 12), Ok(2), "2 stacks of 5 hold 10");
        assert_eq!(inv.count("apple"), 10);
        assert_eq!(inv.add(&db, "key", 1), Ok(1), "no free slot");
        assert_eq!(inv.add(&db, "apple", 1), Ok(1));
        assert_eq!(inv.room_for(&db, "apple"), Ok(0));
    }

    #[test]
    fn non_stacking_items_take_a_slot_each() {
        let db = db();
        let mut inv = Inventory::new(4);
        assert_eq!(inv.add(&db, "key", 3), Ok(0));
        assert_eq!(inv.len(), 3);
        assert_eq!(inv.room_for(&db, "key"), Ok(1));
        assert_eq!(inv.room_for(&db, "apple"), Ok(5));
    }

    #[test]
    fn unknown_items_are_an_error_and_change_nothing() {
        let db = db();
        let mut inv = Inventory::new(2);
        assert!(inv.add(&db, "sword", 1).unwrap_err().0.contains("'sword'"));
        assert!(inv.room_for(&db, "sword").is_err());
        assert!(inv.is_empty());
    }

    #[test]
    fn adding_zero_changes_nothing() {
        let db = db();
        let mut inv = Inventory::new(2);
        assert_eq!(inv.add(&db, "apple", 0), Ok(0));
        assert!(inv.is_empty());
    }

    #[test]
    fn removing_is_all_or_nothing_and_drops_empty_slots() {
        let db = db();
        let mut inv = Inventory::new(3);
        inv.add(&db, "apple", 7).unwrap(); // 5 + 2
        assert!(!inv.remove("apple", 8), "not enough");
        assert_eq!(inv.count("apple"), 7);
        assert!(inv.remove("apple", 3)); // 2 from the newest stack, 1 from the first
        assert_eq!(inv.slots(), [Slot { item: "apple".into(), count: 4 }]);
        assert!(inv.remove("apple", 4));
        assert!(inv.is_empty());
        assert!(!inv.remove("apple", 1));
        assert!(inv.remove("apple", 0), "removing nothing always works");
    }

    #[test]
    fn has_and_count() {
        let db = db();
        let mut inv = Inventory::new(3);
        inv.add(&db, "apple", 6).unwrap();
        assert!(inv.has("apple", 6) && !inv.has("apple", 7));
        assert_eq!(inv.count("key"), 0);
    }

    #[test]
    fn saves_and_loads() {
        let db = db();
        let mut inv = Inventory::new(6);
        inv.add(&db, "apple", 7).unwrap();
        inv.add(&db, "key", 1).unwrap();
        let mut data = SaveData::new();
        inv.save_into(&mut data).unwrap();
        let text = data.to_text();
        assert!(text.contains("inv.0=apple:5") && text.contains("inv.2=key:1"));
        let back = Inventory::load_from(&SaveData::from_text(&text).unwrap(), &db).unwrap();
        assert_eq!(back, inv);
    }

    #[test]
    fn loading_rejects_nonsense() {
        let db = db();
        let load = |body: &str| {
            let data = SaveData::from_text(&format!("fire-opal-save 1\n{body}")).unwrap();
            Inventory::load_from(&data, &db).unwrap_err().0
        };
        assert!(load("inv.count=0\n").contains("inv.size"));
        assert!(load("inv.size=1\ninv.count=2\ninv.0=apple:1\ninv.1=apple:1\n").contains("2 stacks in a bag of 1"));
        assert!(load("inv.size=2\ninv.count=1\n").contains("inv.0"));
        assert!(load("inv.size=2\ninv.count=1\ninv.0=apple\n").contains("item:count"));
        assert!(load("inv.size=2\ninv.count=1\ninv.0=sword:1\n").contains("unknown item"));
        assert!(load("inv.size=2\ninv.count=1\ninv.0=apple:0\n").contains("doesn't fit"));
        assert!(load("inv.size=2\ninv.count=1\ninv.0=apple:6\n").contains("doesn't fit"));
        assert!(load("inv.size=2\ninv.count=1\ninv.0=apple:x\n").contains("bad count"));
    }

    #[test]
    fn an_empty_bag_round_trips() {
        let db = db();
        let inv = Inventory::new(4);
        let mut data = SaveData::new();
        inv.save_into(&mut data).unwrap();
        assert_eq!(Inventory::load_from(&data, &db).unwrap(), inv);
    }

    #[test]
    fn transfer_moves_what_fits_and_keeps_the_rest() {
        let db = db();
        let mut from = Inventory::new(4);
        let mut to = Inventory::new(1);
        from.add(&db, "apple", 7).unwrap();
        assert_eq!(Inventory::transfer(&mut from, &mut to, &db, "apple", 3).unwrap(), 3);
        assert_eq!((from.count("apple"), to.count("apple")), (4, 3));
        // The target has one slot of up to 5: only 2 more fit.
        assert_eq!(Inventory::transfer(&mut from, &mut to, &db, "apple", 4).unwrap(), 2);
        assert_eq!((from.count("apple"), to.count("apple")), (2, 5));
        assert_eq!(Inventory::transfer(&mut from, &mut to, &db, "apple", 2).unwrap(), 0, "no room");
        assert_eq!(from.count("apple"), 2);
        assert_eq!(Inventory::transfer(&mut from, &mut to, &db, "key", 1).unwrap(), 0, "none to move");
        assert!(Inventory::transfer(&mut from, &mut to, &db, "ghost", 1).unwrap() == 0);
    }

    #[test]
    fn a_second_bag_saves_under_its_own_prefix() {
        let db = db();
        let mut chest = Inventory::new(6);
        chest.add(&db, "apple", 7).unwrap();
        chest.add(&db, "key", 1).unwrap();
        let mut bag = Inventory::new(2);
        bag.add(&db, "apple", 1).unwrap();
        let mut data = SaveData::new();
        bag.save_into(&mut data).unwrap();
        chest.save_under(&mut data, "chest").unwrap();
        assert_eq!(Inventory::load_from(&data, &db).unwrap(), bag);
        assert_eq!(Inventory::load_under(&data, &db, "chest").unwrap(), chest);
        assert!(Inventory::load_under(&data, &db, "box").is_err());
    }
}
