//! The game's shops, read from `assets/data/shops.json`. Change the prices
//! there; what shops *pay* is each item's `value` in `items.json`.

use engine_rpg::{ItemDb, Shop, ShopDb};

fn shop_db(db: &ItemDb) -> ShopDb {
    engine_rpg::parse_shops(include_str!("../assets/data/shops.json"), db).unwrap_or_else(|e| panic!("{e}"))
}

/// Looks a shop up by the id used in the map's `shop` property.
pub fn shop(db: &ItemDb, id: &str) -> Option<Shop> {
    shop_db(db).get(id).cloned()
}

/// The general store (seeds for the season plus a few supplies).
#[cfg(test)]
pub fn general_store(db: &ItemDb) -> Shop {
    shop(db, "general").expect("shops.json has a 'general' shop")
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_rpg::Season;
    use crate::items::item_db;

    #[test]
    fn the_shops_are_valid_and_known() {
        let db = item_db();
        assert!(shop(&db, "general").is_some());
        assert!(shop(&db, "nowhere").is_none());
    }

    #[test]
    fn nothing_can_be_bought_and_sold_back_for_a_profit() {
        let db = item_db();
        let store = general_store(&db);
        for season in [Season::Spring, Season::Summer, Season::Autumn, Season::Winter] {
            for l in store.stock(season) {
                let sell = store.sell_price(&db, &l.item).unwrap_or(0);
                assert!(sell < l.price, "{}: buy {} sell {sell}", l.item, l.price);
            }
        }
    }

    #[test]
    fn growing_a_crop_pays() {
        let db = item_db();
        let store = general_store(&db);
        for (seed, crop) in [("turnip_seed", "turnip"), ("tomato_seed", "tomato"), ("pumpkin_seed", "pumpkin")] {
            let cost = store.stock(Season::Spring).iter().chain(store.stock(Season::Summer).iter()).chain(store.stock(Season::Autumn).iter()).find(|l| l.item == seed).unwrap().price;
            assert!(store.sell_price(&db, crop).unwrap() > cost, "{crop} should out-earn its seed");
        }
    }

    #[test]
    fn story_items_cannot_be_sold() {
        let db = item_db();
        assert_eq!(general_store(&db).sell_price(&db, "old_key"), None);
    }
}
