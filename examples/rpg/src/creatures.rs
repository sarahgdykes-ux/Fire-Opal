//! The game's tameable species. A species shares its id with the enemy kind
//! it comes from (see `enemies.rs`, which sets how easy each is to tame).

use engine_rpg::{ItemDb, SpeciesDb};

/// How many creatures the ranch holds.
pub const RANCH_CAPACITY: usize = 4;

/// The species, read from `assets/data/species.json`.
pub fn species_db(items: &ItemDb) -> SpeciesDb {
    try_species_db(items).unwrap_or_else(|e| panic!("{e}"))
}

/// Like [`species_db`], but says what is wrong instead of stopping the game.
pub fn try_species_db(items: &ItemDb) -> Result<SpeciesDb, String> {
    let text = crate::source::text("data/species.json", include_str!("../assets/data/species.json"))?;
    engine_rpg::parse_species(&text, items).map_err(|e| e.to_string())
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
    fn every_fighting_species_has_a_special_move_that_shows_up_in_battle() {
        use engine_rpg::{Action, Battle, EventKind, Rng, Stats};
        let items = item_db();
        let db = species_db(&items);
        for id in ["slime", "bat", "shroomling", "fox"] {
            let species = db.get(id).unwrap();
            let ability = species.ability.clone().unwrap_or_else(|| panic!("{id} should have an ability"));
            let (hp, attack, defense, speed) = species.fighter.unwrap();
            // A long fight against a sturdy enemy; the hero is hurt so a heal is wanted.
            let mut battle = Battle::new("Hero", Stats { max_hp: 40, hp: 12, attack: 3, defense: 0, speed: 1 }, vec![("Dummy".into(), Stats::new(900, 5, 0, 1), 1)], Rng::new(4))
                .unwrap()
                .with_ally("Pal", Stats::new(hp, attack, defense, speed))
                .unwrap()
                .with_ability(ability.clone())
                .unwrap();
            let mut used = false;
            for _ in 0..12 {
                if battle.outcome().is_some() {
                    break;
                }
                let events = battle.submit(Action::Defend).unwrap();
                used |= events.iter().any(|e| matches!(&e.kind, EventKind::Ability { ability: a, .. } if *a == ability.name));
            }
            assert!(used, "{id}: '{}' was never used", ability.name);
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
