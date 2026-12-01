//! The game's tameable species. A species shares its id with the enemy kind
//! it comes from (see `enemies.rs`, which sets how easy each is to tame).

use engine_rpg::{ItemDb, SpeciesDb};

/// How many creatures the ranch holds.
pub const RANCH_CAPACITY: usize = 4;

/// The species, read from `assets/data/species.json`.
pub fn species_db(items: &ItemDb) -> SpeciesDb {
    engine_rpg::parse_species(include_str!("../assets/data/species.json"), items).unwrap_or_else(|e| panic!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{enemies, items::item_db};

    #[test]
    fn every_species_is_an_enemy_and_its_tameness_carries_over() {
        let items = item_db();
        let db = species_db(&items);
        for kind in enemies::all() {
            match db.get(kind.id) {
                Some(species) => assert!((species.tameness - kind.tameness).abs() < 1e-6, "{}: tameness differs", kind.id),
                None => assert_eq!(kind.tameness, 0.0, "{} has no species, so it can't be tamed", kind.id),
            }
        }
        for id in ["slime", "bat"] {
            assert!(enemies::kind(id).is_some(), "species '{id}' needs an enemy to be tamed from");
        }
    }

    #[test]
    fn what_creatures_make_can_be_sold_for_more_than_their_food_is_worth() {
        let items = item_db();
        let db = species_db(&items);
        for id in ["slime", "bat"] {
            let s = db.get(id).unwrap();
            let food = items.get(&s.favorite).unwrap().value;
            let product = items.get(&s.product).unwrap().value;
            assert!(product > 0, "{id}'s goods can be sold");
            assert!(product >= food, "{id}: goods worth {product} vs food worth {food}");
        }
    }
}
