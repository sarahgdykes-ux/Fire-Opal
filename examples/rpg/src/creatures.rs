//! The game's tameable species. A species shares its id with the enemy kind
//! it comes from (see `enemies.rs`, which sets how easy each is to tame).

use engine_rpg::{ItemDb, SpeciesDb, SpeciesDef};

/// How many creatures the ranch holds.
pub const RANCH_CAPACITY: usize = 4;

pub fn species_db(items: &ItemDb) -> SpeciesDb {
    SpeciesDb::new(
        items,
        vec![
            SpeciesDef::new("slime", "Slime", 0.7, "apple", "slime_jelly").with_fighter(14, 4, 0, 3),
            SpeciesDef::new("bat", "Bat", 0.45, "turnip", "bat_down").with_fighter(9, 5, 0, 7),
        ],
    )
    .expect("the species definitions are valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{enemies, items::item_db};

    #[test]
    fn every_tameable_enemy_is_a_species_and_every_species_an_enemy() {
        let items = item_db();
        let db = species_db(&items);
        for kind in [&enemies::SLIME, &enemies::BAT] {
            let species = db.get(kind.id).unwrap_or_else(|| panic!("{} has no species", kind.id));
            assert!(
                (species.tameness - kind.tameness).abs() < 1e-6,
                "{}: species and enemy disagree on tameness",
                kind.id
            );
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
