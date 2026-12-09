//! The game's crafting recipes, read from `assets/data/recipes.json`.

use engine_rpg::{ItemDb, RecipeDb};

/// The crafting stations that exist, with the name shown on the screen.
pub const STATIONS: [(&str, &str); 2] = [("workbench", "Workbench"), ("anvil", "Anvil")];

/// The title for a station's crafting screen.
pub fn station_title(station: &str) -> Option<&'static str> {
    STATIONS.iter().find(|(id, _)| *id == station).map(|(_, title)| *title)
}

/// The recipes, read from `assets/data/recipes.json`. A recipe for a station the game doesn't have is a mistake.
#[cfg(test)]
pub fn recipe_db(items: &ItemDb) -> RecipeDb {
    try_recipe_db(items).unwrap_or_else(|e| panic!("{e}"))
}

/// Like [`recipe_db`], but says what is wrong instead of stopping the game.
pub fn try_recipe_db(items: &ItemDb) -> Result<RecipeDb, String> {
    let text = crate::source::text("data/recipes.json", include_str!("../assets/data/recipes.json"))?;
    let db = engine_rpg::parse_recipes(&text, items).map_err(|e| e.to_string())?;
    for r in db.iter() {
        if station_title(&r.station).is_none() {
            return Err(format!("recipes.json: recipe '{}' uses unknown station '{}'", r.id, r.station));
        }
    }
    Ok(db)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_recipes_are_valid_and_every_station_has_some() {
        let items = crate::items::item_db();
        let db = recipe_db(&items);
        for (station, _) in STATIONS {
            assert!(db.for_station(station).count() >= 3, "{station} needs a few recipes");
        }
    }

    #[test]
    fn every_ingredient_can_be_found_somewhere() {
        // An ingredient nobody sells, grows, makes, finds or drops would make a recipe impossible.
        let items = crate::items::item_db();
        let db = recipe_db(&items);
        let shops = include_str!("../assets/data/shops.json");
        let crops = include_str!("../assets/data/crops.json");
        let species = include_str!("../assets/data/species.json");
        let maps = [include_str!("../assets/village.json"), include_str!("../assets/forest.json"), include_str!("../assets/hollow.json"), include_str!("../assets/hollow2.json"), include_str!("../assets/town.json"), include_str!("../assets/cabin.json")];
        let crafted: Vec<&str> = db.iter().map(|r| r.output.as_str()).collect();
        for r in db.iter() {
            for (item, _) in &r.inputs {
                let quoted = format!("\"{item}\"");
                let found = shops.contains(&quoted) || crops.contains(&quoted) || species.contains(&quoted) || maps.iter().any(|m| m.contains(&quoted)) || crafted.contains(&item.as_str());
                assert!(found, "recipe '{}' needs '{item}', which can't be found anywhere", r.id);
            }
        }
    }
}
