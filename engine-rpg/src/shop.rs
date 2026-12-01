//! Gold and shops: a purse, items with a sale value, and shops that sell a
//! list of goods (some only in certain seasons) and buy whatever has a value.
//!
//! Buying and selling are all-or-nothing: if anything is wrong (not enough
//! gold, no room in the bag, not enough items) nothing at all changes.

use std::collections::HashSet;
use std::fmt;

use crate::calendar::{clock_label, Calendar, Season, Weekday};
use crate::inventory::{Inventory, ItemDb};
use crate::save::{SaveData, SaveError};

/// The most gold a purse holds.
pub const MAX_GOLD: u32 = 9_999_999;

/// A purchase or sale was refused; the message says why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopError(pub String);

impl fmt::Display for ShopError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ShopError {}

fn refuse<T>(message: impl Into<String>) -> Result<T, ShopError> {
    Err(ShopError(message.into()))
}

/// How much gold the hero has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wallet {
    gold: u32,
}

impl Wallet {
    pub fn new(gold: u32) -> Self {
        Self { gold: gold.min(MAX_GOLD) }
    }

    pub fn gold(&self) -> u32 {
        self.gold
    }

    pub fn can_afford(&self, cost: u32) -> bool {
        self.gold >= cost
    }

    /// How much more gold fits.
    pub fn room(&self) -> u32 {
        MAX_GOLD - self.gold
    }

    /// Adds gold. Refused (and nothing added) if the purse can't hold it all.
    pub fn add(&mut self, amount: u32) -> Result<(), ShopError> {
        if amount > self.room() {
            return refuse("Your purse is full.");
        }
        self.gold += amount;
        Ok(())
    }

    /// Takes gold. Refused (and nothing taken) if there isn't enough.
    pub fn spend(&mut self, amount: u32) -> Result<(), ShopError> {
        if !self.can_afford(amount) {
            return refuse("Not enough gold.");
        }
        self.gold -= amount;
        Ok(())
    }

    /// Writes `gold`.
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        data.set("gold", self.gold)
    }

    /// Reads what [`save_into`](Self::save_into) wrote.
    pub fn load_from(data: &SaveData) -> Result<Wallet, SaveError> {
        let gold = data.require_u32("gold")?;
        if gold > MAX_GOLD {
            return Err(SaveError(format!("'gold' of {gold} is more than a purse holds ({MAX_GOLD})")));
        }
        Ok(Wallet { gold })
    }
}

/// One thing a shop sells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub item: String,
    /// Gold for one.
    pub price: u32,
    /// The seasons it is stocked in (empty means all year).
    pub seasons: Vec<Season>,
}

impl Listing {
    pub fn new(item: &str, price: u32) -> Self {
        Self { item: item.into(), price, seasons: Vec::new() }
    }

    /// Only in stock in these seasons.
    pub fn in_seasons(mut self, seasons: &[Season]) -> Self {
        self.seasons = seasons.to_vec();
        self
    }

    pub fn in_stock(&self, season: Season) -> bool {
        self.seasons.is_empty() || self.seasons.contains(&season)
    }
}

/// When a shop is open: between two times of day, except on some weekdays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hours {
    open: u32,
    close: u32,
    closed_days: Vec<Weekday>,
}

impl Hours {
    /// Open from `open` until `close`, both in minutes since midnight
    /// (`close` may be 1440, midnight). `open` must come before `close`.
    pub fn new(open: u32, close: u32) -> Result<Hours, ShopError> {
        if close > 24 * 60 || open >= close {
            return refuse(format!(
                "opening hours {} to {} make no sense (open must be before close, within one day)",
                clock_label(open),
                clock_label(close)
            ));
        }
        Ok(Hours { open, close, closed_days: Vec::new() })
    }

    /// Shut all day on these weekdays.
    pub fn closed_on(mut self, days: &[Weekday]) -> Hours {
        for d in days {
            if !self.closed_days.contains(d) {
                self.closed_days.push(*d);
            }
        }
        self
    }

    /// Open at `minute` (since midnight) on `day`? Opens on the dot and
    /// shuts on the dot: 8:00 is open, 18:00 is not, if those are the hours.
    pub fn is_open(&self, day: Weekday, minute: u32) -> bool {
        !self.closed_days.contains(&day) && (self.open..self.close).contains(&minute)
    }

    /// "8:00 AM to 6:00 PM, closed Sunday".
    pub fn text(&self) -> String {
        let mut text = format!("{} to {}", clock_label(self.open), clock_label(self.close));
        if !self.closed_days.is_empty() {
            let mut days = self.closed_days.clone();
            days.sort_by_key(|d| Weekday::ALL.iter().position(|a| a == d));
            let names: Vec<&str> = days.iter().map(|d| d.name()).collect();
            text.push_str(", closed ");
            text.push_str(&names.join(" and "));
        }
        text
    }
}

/// A shop: sells its listings, buys anything that has a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shop {
    pub name: String,
    listings: Vec<Listing>,
    hours: Option<Hours>,
}

impl Shop {
    /// Every listed item must exist in `db`, be listed once, and cost at least 1.
    pub fn new(db: &ItemDb, name: &str, listings: Vec<Listing>) -> Result<Shop, ShopError> {
        let mut seen = HashSet::new();
        for l in &listings {
            if db.get(&l.item).is_none() {
                return refuse(format!("{name} lists unknown item '{}'", l.item));
            }
            if l.price == 0 {
                return refuse(format!("{name} sells '{}' for nothing", l.item));
            }
            if !seen.insert(l.item.as_str()) {
                return refuse(format!("{name} lists '{}' twice", l.item));
            }
        }
        Ok(Shop { name: name.to_string(), listings, hours: None })
    }

    /// Gives the shop opening hours (without them it is always open).
    pub fn with_hours(mut self, hours: Hours) -> Shop {
        self.hours = Some(hours);
        self
    }

    pub fn hours(&self) -> Option<&Hours> {
        self.hours.as_ref()
    }

    /// Whether the doors are open at this moment on `calendar`.
    pub fn is_open(&self, calendar: &Calendar) -> bool {
        self.hours.as_ref().map_or(true, |h| h.is_open(calendar.weekday(), calendar.hour() * 60 + calendar.minute()))
    }

    /// What a closed sign says, or `None` if the shop is open.
    pub fn closed_notice(&self, calendar: &Calendar) -> Option<String> {
        if self.is_open(calendar) {
            return None;
        }
        let hours = self.hours.as_ref()?;
        Some(format!("The {} is closed.\n\nCome back during opening hours: {}.", self.name, hours.text()))
    }

    /// What is on the shelves in `season`, in listing order.
    pub fn stock(&self, season: Season) -> Vec<&Listing> {
        self.listings.iter().filter(|l| l.in_stock(season)).collect()
    }

    /// Buys `qty` of `item` for the hero. Returns the gold it cost.
    pub fn buy(
        &self,
        db: &ItemDb,
        inventory: &mut Inventory,
        wallet: &mut Wallet,
        season: Season,
        item: &str,
        qty: u32,
    ) -> Result<u32, ShopError> {
        if qty == 0 {
            return refuse("Buy at least one.");
        }
        let Some(listing) = self.listings.iter().find(|l| l.item == item) else {
            return refuse(format!("{} doesn't sell that.", self.name));
        };
        if !listing.in_stock(season) {
            return refuse("That isn't in stock this season.");
        }
        let cost = (listing.price as u64 * qty as u64).min(u32::MAX as u64) as u32;
        if !wallet.can_afford(cost) {
            return refuse("Not enough gold.");
        }
        let room = inventory.room_for(db, item).map_err(|e| ShopError(e.to_string()))?;
        if room < qty {
            return refuse("Your bag is full.");
        }
        inventory.add(db, item, qty).map_err(|e| ShopError(e.to_string()))?;
        wallet.spend(cost)?;
        Ok(cost)
    }

    /// What the shop pays for one `item`, or `None` if it can't be sold.
    pub fn sell_price(&self, db: &ItemDb, item: &str) -> Option<u32> {
        db.get(item).map(|d| d.value).filter(|&v| v > 0)
    }

    /// Sells `qty` of `item` from the bag. Returns the gold earned.
    pub fn sell(
        &self,
        db: &ItemDb,
        inventory: &mut Inventory,
        wallet: &mut Wallet,
        item: &str,
        qty: u32,
    ) -> Result<u32, ShopError> {
        if qty == 0 {
            return refuse("Sell at least one.");
        }
        let Some(price) = self.sell_price(db, item) else {
            return refuse("That can't be sold.");
        };
        if !inventory.has(item, qty) {
            return refuse("You don't have that many.");
        }
        let earned = (price as u64 * qty as u64).min(u32::MAX as u64) as u32;
        if earned > wallet.room() {
            return refuse("Your purse is full.");
        }
        inventory.remove(item, qty);
        wallet.add(earned)?;
        Ok(earned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::ItemDef;
    use Season::*;

    fn db() -> ItemDb {
        ItemDb::new(vec![
            ItemDef::new("seed", "Seed", "A seed.").with_value(5),
            ItemDef::new("turnip", "Turnip", "A turnip.").with_value(40).with_max_stack(10),
            ItemDef::new("key", "Key", "A key."),
            ItemDef::new("potion", "Potion", "A potion.").with_value(20).with_max_stack(5),
        ])
        .unwrap()
    }

    fn shop(db: &ItemDb) -> Shop {
        Shop::new(
            db,
            "Store",
            vec![
                Listing::new("seed", 10).in_seasons(&[Spring]),
                Listing::new("potion", 50),
            ],
        )
        .unwrap()
    }

    fn setup(gold: u32) -> (ItemDb, Shop, Inventory, Wallet) {
        let db = db();
        let shop = shop(&db);
        (db, shop, Inventory::new(3), Wallet::new(gold))
    }

    // ---- wallet ----

    #[test]
    fn the_wallet_adds_and_spends_without_going_wrong() {
        let mut w = Wallet::new(10);
        w.add(5).unwrap();
        assert_eq!(w.gold(), 15);
        assert!(w.spend(16).is_err());
        assert_eq!(w.gold(), 15, "a refused spend takes nothing");
        w.spend(15).unwrap();
        assert_eq!(w.gold(), 0);
        assert!(!w.can_afford(1) && w.can_afford(0));
    }

    #[test]
    fn the_purse_has_a_limit() {
        let mut w = Wallet::new(MAX_GOLD - 5);
        assert_eq!(w.room(), 5);
        assert!(w.add(6).is_err());
        assert_eq!(w.gold(), MAX_GOLD - 5);
        w.add(5).unwrap();
        assert_eq!(Wallet::new(u32::MAX).gold(), MAX_GOLD);
    }

    #[test]
    fn gold_saves_and_loads_with_checks() {
        let mut data = SaveData::new();
        Wallet::new(123).save_into(&mut data).unwrap();
        assert_eq!(Wallet::load_from(&data).unwrap().gold(), 123);
        data.set("gold", MAX_GOLD + 1).unwrap();
        assert!(Wallet::load_from(&data).is_err());
        data.set("gold", -4).unwrap();
        assert!(Wallet::load_from(&data).is_err());
        assert!(Wallet::load_from(&SaveData::new()).is_err());
    }

    // ---- shop setup ----

    #[test]
    fn a_shop_checks_its_listings() {
        let db = db();
        assert!(Shop::new(&db, "S", vec![Listing::new("sword", 5)]).unwrap_err().0.contains("unknown item"));
        assert!(Shop::new(&db, "S", vec![Listing::new("seed", 0)]).unwrap_err().0.contains("for nothing"));
        assert!(Shop::new(&db, "S", vec![Listing::new("seed", 1), Listing::new("seed", 2)]).unwrap_err().0.contains("twice"));
        assert!(Shop::new(&db, "S", vec![]).is_ok());
    }

    #[test]
    fn stock_follows_the_season() {
        let db = db();
        let shop = shop(&db);
        let items = |season| shop.stock(season).iter().map(|l| l.item.clone()).collect::<Vec<_>>();
        assert_eq!(items(Spring), ["seed", "potion"]);
        assert_eq!(items(Summer), ["potion"]);
        assert!(Listing::new("x", 1).in_stock(Winter), "no seasons means all year");
    }

    // ---- buying ----

    #[test]
    fn buying_moves_gold_and_items_together() {
        let (db, shop, mut inv, mut wallet) = setup(100);
        assert_eq!(shop.buy(&db, &mut inv, &mut wallet, Spring, "seed", 3).unwrap(), 30);
        assert_eq!((wallet.gold(), inv.count("seed")), (70, 3));
    }

    #[test]
    fn a_refused_purchase_changes_nothing() {
        let (db, shop, mut inv, mut wallet) = setup(25);
        let attempts: [(&str, u32, Season, &str); 6] = [
            ("potion", 1, Spring, "Not enough gold."),
            ("seed", 1, Summer, "isn't in stock"),
            ("seed", 0, Spring, "at least one"),
            ("turnip", 1, Spring, "doesn't sell that"),
            ("sword", 1, Spring, "doesn't sell that"),
            ("seed", 3, Spring, "Not enough gold."),
        ];
        for (item, qty, season, why) in attempts {
            let err = shop.buy(&db, &mut inv, &mut wallet, season, item, qty).unwrap_err().0;
            assert!(err.contains(why), "{item}: {err}");
            assert_eq!(wallet.gold(), 25);
            assert!(inv.is_empty());
        }
    }

    #[test]
    fn a_full_bag_blocks_a_purchase_without_taking_gold() {
        let (db, shop, mut inv, mut wallet) = setup(2000);
        inv.add(&db, "key", 1).unwrap();
        inv.add(&db, "turnip", 1).unwrap();
        inv.add(&db, "seed", 1).unwrap(); // 3 slots, all used
        shop.buy(&db, &mut inv, &mut wallet, Spring, "seed", 98).unwrap(); // fills the seed stack (99)
        let gold = wallet.gold();
        let err = shop.buy(&db, &mut inv, &mut wallet, Spring, "seed", 1).unwrap_err();
        assert_eq!(err.0, "Your bag is full.");
        assert_eq!(wallet.gold(), gold);
        let err = shop.buy(&db, &mut inv, &mut wallet, Spring, "potion", 1).unwrap_err();
        assert_eq!(err.0, "Your bag is full.", "no slot for a new kind of item");
    }

    #[test]
    fn buying_more_than_fits_buys_nothing_at_all() {
        let (db, shop, mut inv, mut wallet) = setup(10_000);
        // The bag has 3 slots of 5 potions: room for 15, so 16 is refused outright.
        assert!(shop.buy(&db, &mut inv, &mut wallet, Spring, "potion", 16).is_err());
        assert_eq!((wallet.gold(), inv.count("potion")), (10_000, 0));
        shop.buy(&db, &mut inv, &mut wallet, Spring, "potion", 15).unwrap();
        assert_eq!(wallet.gold(), 10_000 - 750);
    }

    #[test]
    fn huge_quantities_do_not_overflow() {
        let (db, shop, mut inv, mut wallet) = setup(100);
        assert!(shop.buy(&db, &mut inv, &mut wallet, Spring, "seed", u32::MAX).is_err());
        assert_eq!(wallet.gold(), 100);
    }

    // ---- selling ----

    #[test]
    fn selling_pays_the_item_value() {
        let (db, shop, mut inv, mut wallet) = setup(0);
        inv.add(&db, "turnip", 7).unwrap();
        assert_eq!(shop.sell_price(&db, "turnip"), Some(40));
        assert_eq!(shop.sell(&db, &mut inv, &mut wallet, "turnip", 3).unwrap(), 120);
        assert_eq!((wallet.gold(), inv.count("turnip")), (120, 4));
        shop.sell(&db, &mut inv, &mut wallet, "turnip", 4).unwrap();
        assert_eq!((wallet.gold(), inv.is_empty()), (280, true), "the emptied slot is gone");
    }

    #[test]
    fn items_without_a_value_cannot_be_sold() {
        let (db, shop, mut inv, mut wallet) = setup(0);
        inv.add(&db, "key", 1).unwrap();
        assert_eq!(shop.sell_price(&db, "key"), None);
        assert_eq!(shop.sell_price(&db, "sword"), None);
        assert_eq!(shop.sell(&db, &mut inv, &mut wallet, "key", 1).unwrap_err().0, "That can't be sold.");
        assert_eq!(inv.count("key"), 1);
    }

    #[test]
    fn a_refused_sale_changes_nothing() {
        let (db, shop, mut inv, mut wallet) = setup(MAX_GOLD - 10);
        inv.add(&db, "turnip", 2).unwrap();
        assert!(shop.sell(&db, &mut inv, &mut wallet, "turnip", 3).unwrap_err().0.contains("don't have that many"));
        assert!(shop.sell(&db, &mut inv, &mut wallet, "turnip", 0).is_err());
        assert!(shop.sell(&db, &mut inv, &mut wallet, "turnip", 1).unwrap_err().0.contains("purse is full"));
        assert_eq!((wallet.gold(), inv.count("turnip")), (MAX_GOLD - 10, 2));
    }

    #[test]
    fn shops_buy_things_they_do_not_sell() {
        let (db, shop, mut inv, mut wallet) = setup(0);
        inv.add(&db, "turnip", 1).unwrap(); // the store doesn't list turnips
        assert!(shop.stock(Spring).iter().all(|l| l.item != "turnip"));
        shop.sell(&db, &mut inv, &mut wallet, "turnip", 1).unwrap();
        assert_eq!(wallet.gold(), 40);
    }

    #[test]
    fn buying_back_costs_more_than_selling_pays_for_listed_goods() {
        let (db, shop, _, _) = setup(0);
        for l in shop.stock(Spring) {
            let sell = shop.sell_price(&db, &l.item).unwrap_or(0);
            assert!(l.price > sell, "{}: buy {} vs sell {sell}", l.item, l.price);
        }
    }

    #[test]
    fn hours_open_on_the_dot_and_shut_on_the_dot() {
        let h = Hours::new(8 * 60, 18 * 60).unwrap();
        assert!(!h.is_open(Weekday::Monday, 7 * 60 + 59));
        assert!(h.is_open(Weekday::Monday, 8 * 60));
        assert!(h.is_open(Weekday::Monday, 17 * 60 + 59));
        assert!(!h.is_open(Weekday::Monday, 18 * 60));
    }

    #[test]
    fn closed_days_are_shut_all_day_and_hours_must_make_sense() {
        let h = Hours::new(8 * 60, 18 * 60).unwrap().closed_on(&[Weekday::Sunday, Weekday::Sunday]);
        assert!(!h.is_open(Weekday::Sunday, 12 * 60));
        assert!(h.is_open(Weekday::Saturday, 12 * 60));
        assert_eq!(h.text(), "8:00 AM to 6:00 PM, closed Sunday");
        assert!(Hours::new(18 * 60, 8 * 60).is_err());
        assert!(Hours::new(60, 60).is_err());
        assert!(Hours::new(0, 24 * 60 + 1).is_err());
        assert_eq!(Hours::new(0, 24 * 60).unwrap().text(), "12:00 AM to 12:00 AM");
    }

    #[test]
    fn a_shop_without_hours_is_always_open_and_one_with_hours_follows_the_clock() {
        let db = db();
        let always = shop(&db);
        assert!(always.is_open(&Calendar::at(0, 0)));
        assert_eq!(always.closed_notice(&Calendar::at(0, 0)), None);

        let timed = shop(&db).with_hours(Hours::new(8 * 60, 18 * 60).unwrap().closed_on(&[Weekday::Sunday]));
        // Day 0 is a Monday and the day starts at 6:00 AM.
        assert!(!timed.is_open(&Calendar::at(0, 0)), "6:00 AM is before opening");
        assert!(timed.is_open(&Calendar::at(0, 2 * 60)), "8:00 AM");
        assert!(!timed.is_open(&Calendar::at(0, 12 * 60)), "6:00 PM");
        assert!(!timed.is_open(&Calendar::at(6, 4 * 60)), "Sunday noon");
        let notice = timed.closed_notice(&Calendar::at(6, 4 * 60)).unwrap();
        assert!(notice.contains("Store is closed") && notice.contains("8:00 AM to 6:00 PM, closed Sunday"), "{notice}");
        assert!(timed.closed_notice(&Calendar::at(0, 4 * 60)).is_none());
    }

    #[test]
    fn clock_labels_read_naturally() {
        assert_eq!(clock_label(0), "12:00 AM");
        assert_eq!(clock_label(8 * 60), "8:00 AM");
        assert_eq!(clock_label(12 * 60 + 5), "12:05 PM");
        assert_eq!(clock_label(18 * 60 + 30), "6:30 PM");
        assert_eq!(Weekday::from_name("sunday"), Some(Weekday::Sunday));
        assert_eq!(Weekday::from_name("Someday"), None);
    }
}
