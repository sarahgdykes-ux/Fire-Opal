//! Crafting: recipes that turn ingredients in the bag into something new.
//!
//! A recipe belongs to a *station* (a workbench, an anvil, ...): the game
//! decides which stations exist and shows a station's recipes when the
//! player uses it. Crafting is all-or-nothing: if anything is missing, or
//! the result wouldn't fit in the bag, nothing is used up.

use std::fmt;

use crate::inventory::{Inventory, ItemDb};

/// Crafting could not be done (or a recipe was written badly); the message says why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftError(pub String);

impl fmt::Display for CraftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CraftError {}

/// One recipe: ingredients in, one kind of item out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub station: String,
    pub inputs: Vec<(String, u32)>,
    pub output: String,
    pub qty: u32,
}

/// What is missing for one ingredient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortfall {
    pub item: String,
    pub need: u32,
    pub have: u32,
}

fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// All recipes, checked against the item list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeDb {
    recipes: Vec<Recipe>,
}

impl RecipeDb {
    /// Checks every recipe: unique id, a named station, 1 to 6 different
    /// ingredients that exist (each 1 or more), and a real output that is
    /// not also an ingredient.
    pub fn new(items: &ItemDb, recipes: Vec<Recipe>) -> Result<RecipeDb, CraftError> {
        for (i, r) in recipes.iter().enumerate() {
            let bad = |why: String| Err(CraftError(format!("recipe '{}': {why}", r.id)));
            if !valid_name(&r.id) {
                return Err(CraftError(format!("recipe {}: the id '{}' must be lowercase letters, digits, '_' or '-'", i + 1, r.id)));
            }
            if recipes[..i].iter().any(|o| o.id == r.id) {
                return bad("two recipes share this id".into());
            }
            if r.name.trim().is_empty() {
                return bad("needs a name".into());
            }
            if !valid_name(&r.station) {
                return bad(format!("the station '{}' must be lowercase letters, digits, '_' or '-'", r.station));
            }
            if r.inputs.is_empty() || r.inputs.len() > 6 {
                return bad("needs 1 to 6 ingredients".into());
            }
            for (j, (item, qty)) in r.inputs.iter().enumerate() {
                if items.get(item).is_none() {
                    return bad(format!("unknown ingredient '{item}'"));
                }
                if *qty == 0 {
                    return bad(format!("needs at least 1 of '{item}'"));
                }
                if r.inputs[..j].iter().any(|(o, _)| o == item) {
                    return bad(format!("lists '{item}' twice"));
                }
            }
            if items.get(&r.output).is_none() {
                return bad(format!("unknown output '{}'", r.output));
            }
            if r.qty == 0 {
                return bad("must make at least 1".into());
            }
            if r.inputs.iter().any(|(item, _)| *item == r.output) {
                return bad("the output is also an ingredient".into());
            }
        }
        Ok(RecipeDb { recipes })
    }

    pub fn get(&self, id: &str) -> Option<&Recipe> {
        self.recipes.iter().find(|r| r.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Recipe> {
        self.recipes.iter()
    }

    pub fn len(&self) -> usize {
        self.recipes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.recipes.is_empty()
    }

    /// The recipes a station offers, in file order.
    pub fn for_station<'a>(&'a self, station: &'a str) -> impl Iterator<Item = &'a Recipe> + 'a {
        self.recipes.iter().filter(move |r| r.station == station)
    }

    /// Ingredients the bag is short of for `recipe` (empty if it has everything).
    pub fn shortfalls(&self, recipe: &Recipe, bag: &Inventory) -> Vec<Shortfall> {
        recipe
            .inputs
            .iter()
            .filter_map(|(item, need)| {
                let have = bag.count(item);
                (have < *need).then(|| Shortfall { item: item.clone(), need: *need, have })
            })
            .collect()
    }

    /// Crafts recipe `id`, making `extra` more of the result than it says
    /// (for a skill bonus). Returns how many were made. If anything is
    /// missing, or the bag couldn't hold the result, nothing changes.
    pub fn craft(&self, id: &str, items: &ItemDb, bag: &mut Inventory, extra: u32) -> Result<u32, CraftError> {
        let recipe = self.get(id).ok_or_else(|| CraftError(format!("there is no recipe '{id}'")))?;
        if let Some(short) = self.shortfalls(recipe, bag).first() {
            let name = items.get(&short.item).map_or(short.item.as_str(), |d| d.name.as_str());
            return Err(CraftError(format!("You need {} {name} (you have {}).", short.need, short.have)));
        }
        // Try it on a copy: the ingredients leave first, which may free the room the result needs.
        let mut trial = bag.clone();
        for (item, qty) in &recipe.inputs {
            trial.remove(item, *qty);
        }
        let made = recipe.qty + extra;
        let left = trial.add(items, &recipe.output, made).map_err(|e| CraftError(e.0))?;
        if left > 0 {
            return Err(CraftError("Your bag is full.".into()));
        }
        *bag = trial;
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::ItemDef;

    fn items() -> ItemDb {
        ItemDb::new(vec![
            ItemDef::new("berry", "Berry", ""),
            ItemDef::new("jelly", "Jelly", ""),
            ItemDef::new("potion", "Potion", "").with_max_stack(5),
            ItemDef::new("sword", "Sword", "").with_max_stack(1),
        ])
        .unwrap()
    }

    fn recipe(id: &str, inputs: &[(&str, u32)], output: &str, qty: u32) -> Recipe {
        Recipe { id: id.into(), name: id.to_uppercase(), station: "bench".into(), inputs: inputs.iter().map(|(i, q)| (i.to_string(), *q)).collect(), output: output.into(), qty }
    }

    fn db() -> RecipeDb {
        RecipeDb::new(&items(), vec![recipe("brew", &[("berry", 3), ("jelly", 1)], "potion", 2), recipe("blade", &[("berry", 1)], "sword", 1)]).unwrap()
    }

    #[test]
    fn crafting_uses_ingredients_and_makes_the_result() {
        let (items, db) = (items(), db());
        let mut bag = Inventory::new(4);
        bag.add(&items, "berry", 7).unwrap();
        bag.add(&items, "jelly", 1).unwrap();
        assert_eq!(db.craft("brew", &items, &mut bag, 0).unwrap(), 2);
        assert_eq!((bag.count("berry"), bag.count("jelly"), bag.count("potion")), (4, 0, 2));
    }

    #[test]
    fn a_skill_bonus_makes_extra() {
        let (items, db) = (items(), db());
        let mut bag = Inventory::new(4);
        bag.add(&items, "berry", 3).unwrap();
        bag.add(&items, "jelly", 1).unwrap();
        assert_eq!(db.craft("brew", &items, &mut bag, 1).unwrap(), 3);
        assert_eq!(bag.count("potion"), 3);
    }

    #[test]
    fn missing_ingredients_change_nothing_and_are_named() {
        let (items, db) = (items(), db());
        let mut bag = Inventory::new(4);
        bag.add(&items, "berry", 2).unwrap();
        let before = bag.clone();
        let e = db.craft("brew", &items, &mut bag, 0).unwrap_err().0;
        assert!(e.contains("3 Berry") && e.contains("have 2"), "{e}");
        assert_eq!(bag, before);
        let short = db.shortfalls(db.get("brew").unwrap(), &bag);
        assert_eq!(short.iter().map(|s| (s.item.as_str(), s.need, s.have)).collect::<Vec<_>>(), [("berry", 3, 2), ("jelly", 1, 0)]);
        assert!(db.craft("nothing", &items, &mut bag, 0).is_err());
    }

    #[test]
    fn a_full_bag_changes_nothing_but_freed_room_counts() {
        let (items, db) = (items(), db());
        // One slot: the ingredient stack empties and the result takes its place.
        let mut bag = Inventory::new(1);
        bag.add(&items, "berry", 1).unwrap();
        assert_eq!(db.craft("blade", &items, &mut bag, 0).unwrap(), 1);
        assert_eq!(bag.count("sword"), 1);
        // Two slots, full of other things: the berries leave one slot partly used, so the sword has no room.
        let mut full = Inventory::new(2);
        full.add(&items, "berry", 2).unwrap();
        full.add(&items, "sword", 1).unwrap();
        let before = full.clone();
        assert_eq!(db.craft("blade", &items, &mut full, 0).unwrap_err().0, "Your bag is full.");
        assert_eq!(full, before, "nothing used up");
    }

    #[test]
    fn stations_pick_their_recipes() {
        let items = items();
        let mut anvil = recipe("blade2", &[("berry", 2)], "sword", 1);
        anvil.station = "anvil".into();
        let db = RecipeDb::new(&items, vec![recipe("brew", &[("berry", 1)], "potion", 1), anvil]).unwrap();
        assert_eq!(db.for_station("bench").map(|r| r.id.as_str()).collect::<Vec<_>>(), ["brew"]);
        assert_eq!(db.for_station("anvil").map(|r| r.id.as_str()).collect::<Vec<_>>(), ["blade2"]);
        assert_eq!(db.for_station("nowhere").count(), 0);
    }

    #[test]
    fn bad_recipes_are_rejected_with_their_id() {
        let items = items();
        let bad = |r: Recipe| RecipeDb::new(&items, vec![r]).unwrap_err().0;
        assert!(bad(recipe("a", &[("ghost", 1)], "potion", 1)).contains("unknown ingredient 'ghost'"));
        assert!(bad(recipe("a", &[("berry", 1)], "ghost", 1)).contains("unknown output"));
        assert!(bad(recipe("a", &[("berry", 0)], "potion", 1)).contains("at least 1 of 'berry'"));
        assert!(bad(recipe("a", &[("berry", 1), ("berry", 1)], "potion", 1)).contains("twice"));
        assert!(bad(recipe("a", &[], "potion", 1)).contains("1 to 6"));
        assert!(bad(recipe("a", &[("berry", 1)], "potion", 0)).contains("at least 1"));
        assert!(bad(recipe("a", &[("berry", 1)], "berry", 1)).contains("also an ingredient"));
        assert!(bad(recipe("A", &[("berry", 1)], "potion", 1)).contains("lowercase"));
        let mut r = recipe("a", &[("berry", 1)], "potion", 1);
        r.station = "Bench".into();
        assert!(bad(r).contains("station"));
        let dup = RecipeDb::new(&items, vec![recipe("a", &[("berry", 1)], "potion", 1), recipe("a", &[("jelly", 1)], "potion", 1)]).unwrap_err().0;
        assert!(dup.contains("share this id"));
    }
}
