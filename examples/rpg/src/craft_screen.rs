//! The crafting screen: the recipes a station offers, what each needs and
//! what it makes. The rules are `engine_rpg::RecipeDb`.

use engine_core::{Color, Rect, Vec2};
use engine_graphics::Renderer;
use engine_rpg::{Inventory, ItemDb, ListMenu, Recipe, RecipeDb};

const ROWS: usize = 6;
const TEXT: u32 = 2;
const GOLD: Color = Color { r: 1.0, g: 0.85, b: 0.3, a: 1.0 };

#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    pub confirm: bool,
    pub back: bool,
    pub up: bool,
    pub down: bool,
}

/// What one frame of the screen did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub leave: bool,
    /// The recipe id and how many were made, if the player crafted.
    pub crafted: Option<(String, u32)>,
}

pub struct CraftScreen {
    title: String,
    station: String,
    list: ListMenu,
    notice: String,
    notice_is_error: bool,
}

impl CraftScreen {
    pub fn new(title: &str, station: &str, recipes: &RecipeDb) -> Self {
        Self { title: title.to_string(), station: station.to_string(), list: ListMenu::new(recipes.for_station(station).count(), ROWS), notice: String::new(), notice_is_error: false }
    }

    #[cfg(test)]
    pub fn notice(&self) -> &str {
        &self.notice
    }

    fn say(&mut self, text: String, error: bool) {
        self.notice = text;
        self.notice_is_error = error;
    }

    /// One frame of input. `extra_for` says how many bonus items a recipe makes (a skill perk).
    pub fn update(&mut self, keys: Keys, recipes: &RecipeDb, items: &ItemDb, bag: &mut Inventory, extra_for: &dyn Fn(&Recipe) -> u32) -> Frame {
        let mut frame = Frame::default();
        if keys.back {
            frame.leave = true;
            return frame;
        }
        if keys.up {
            self.list.prev();
        }
        if keys.down {
            self.list.next();
        }
        if keys.confirm {
            let station = self.station.clone();
            let chosen = self.list.selected().and_then(|i| recipes.for_station(&station).nth(i));
            if let Some(recipe) = chosen {
                match recipes.craft(&recipe.id, items, bag, extra_for(recipe)) {
                    Ok(made) => {
                        let name = items.get(&recipe.output).map_or(recipe.output.as_str(), |d| d.name.as_str());
                        self.say(format!("Made {made} {name}."), false);
                        frame.crafted = Some((recipe.id.clone(), made));
                    }
                    Err(e) => self.say(e.0, true),
                }
            }
        }
        frame
    }

    pub fn draw(&self, renderer: &mut Renderer, recipes: &RecipeDb, items: &ItemDb, bag: &Inventory) {
        let (w, h) = (renderer.width() as f32, renderer.height() as f32);
        let (pw, ph) = (560.0_f32.min(w - 20.0), 360.0_f32.min(h - 20.0));
        let rect = Rect::from_min_size(Vec2::new((w - pw) / 2.0, (h - ph) / 2.0), Vec2::new(pw, ph));
        renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
        renderer.draw_rect(rect, Color::WHITE);
        let x = (rect.min.x + 14.0) as i32;
        let mut y = (rect.min.y + 12.0) as i32;
        renderer.draw_text(x, y, &self.title, GOLD, TEXT);
        renderer.draw_text(x + 300, y + 4, &format!("Bag {}/{}", bag.len(), bag.capacity()), Color::new(0.7, 0.7, 0.75, 1.0), 1);
        y += 32;
        let list: Vec<&Recipe> = recipes.for_station(&self.station).collect();
        if list.is_empty() {
            renderer.draw_text(x + 8, y, "(nothing to make here)", Color::WHITE, 1);
        }
        let name_of = |id: &str| items.get(id).map_or(id.to_string(), |d| d.name.clone());
        for i in self.list.visible() {
            let Some(recipe) = list.get(i) else { break };
            let can = recipes.shortfalls(recipe, bag).is_empty();
            let selected = self.list.selected() == Some(i);
            let colour = if selected { GOLD } else if can { Color::WHITE } else { Color::new(0.6, 0.6, 0.65, 1.0) };
            renderer.draw_text(x + 8, y, &format!("{} {}", if selected { ">" } else { " " }, recipe.name), colour, TEXT);
            if can {
                renderer.draw_text(x + 250, y + 3, "ready", Color::new(0.6, 1.0, 0.6, 1.0), 1);
            }
            y += 22;
        }
        // Details of the chosen recipe, under the list.
        let detail_y = rect.min.y as i32 + 32 + ROWS as i32 * 22 + 14;
        if let Some(recipe) = self.list.selected().and_then(|i| list.get(i)) {
            let made = format!("Makes {} x{}", name_of(&recipe.output), recipe.qty);
            renderer.draw_text(x, detail_y, &made, Color::new(0.8, 0.9, 1.0, 1.0), 1);
            // One ingredient per line, so long names never run into each other.
            renderer.draw_text(x, detail_y + 18, "Needs:", Color::new(0.7, 0.7, 0.75, 1.0), 1);
            let mut line_y = detail_y + 32;
            for (item, need) in &recipe.inputs {
                let have = bag.count(item);
                let colour = if have >= *need { Color::new(0.6, 1.0, 0.6, 1.0) } else { Color::new(1.0, 0.6, 0.6, 1.0) };
                renderer.draw_text(x + 8, line_y, &format!("{}  {have}/{need}", name_of(item)), colour, 1);
                line_y += 14;
            }
        }
        if !self.notice.is_empty() {
            let colour = if self.notice_is_error { Color::new(1.0, 0.6, 0.6, 1.0) } else { Color::new(0.6, 1.0, 0.6, 1.0) };
            renderer.draw_text(x, (rect.max.y - 30.0) as i32, &self.notice, colour, 1);
        }
        renderer.draw_text(x, (rect.max.y - 14.0) as i32, "W/S: choose  E: craft  Esc: leave", Color::new(0.6, 0.6, 0.6, 1.0), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::item_db;

    fn rig() -> (ItemDb, RecipeDb, Inventory, CraftScreen) {
        let items = item_db();
        let recipes = crate::recipes::recipe_db(&items);
        let bag = Inventory::new(8);
        let screen = CraftScreen::new("Workbench", "workbench", &recipes);
        (items, recipes, bag, screen)
    }

    fn press(screen: &mut CraftScreen, recipes: &RecipeDb, items: &ItemDb, bag: &mut Inventory, f: impl FnOnce(&mut Keys)) -> Frame {
        let mut keys = Keys::default();
        f(&mut keys);
        screen.update(keys, recipes, items, bag, &|_| 0)
    }

    #[test]
    fn crafting_the_chosen_recipe_uses_the_bag() {
        let (items, recipes, mut bag, mut screen) = rig();
        let first = recipes.for_station("workbench").next().unwrap().clone();
        let f = press(&mut screen, &recipes, &items, &mut bag, |k| k.confirm = true);
        assert!(f.crafted.is_none());
        assert!(screen.notice().starts_with("You need"), "{}", screen.notice());
        for (item, qty) in &first.inputs {
            bag.add(&items, item, *qty).unwrap();
        }
        let f = press(&mut screen, &recipes, &items, &mut bag, |k| k.confirm = true);
        assert_eq!(f.crafted, Some((first.id.clone(), first.qty)));
        assert_eq!(bag.count(&first.output), first.qty);
        assert!(screen.notice().starts_with("Made"));
    }

    #[test]
    fn the_perk_bonus_is_passed_through() {
        let (items, recipes, mut bag, mut screen) = rig();
        let first = recipes.for_station("workbench").next().unwrap().clone();
        for (item, qty) in &first.inputs {
            bag.add(&items, item, *qty).unwrap();
        }
        let f = screen.update(Keys { confirm: true, ..Keys::default() }, &recipes, &items, &mut bag, &|_| 2);
        assert_eq!(f.crafted, Some((first.id, first.qty + 2)));
    }

    #[test]
    fn choosing_another_recipe_and_leaving() {
        let (items, recipes, mut bag, mut screen) = rig();
        press(&mut screen, &recipes, &items, &mut bag, |k| k.down = true);
        press(&mut screen, &recipes, &items, &mut bag, |k| k.up = true);
        assert!(press(&mut screen, &recipes, &items, &mut bag, |k| k.back = true).leave);
    }

    #[test]
    fn an_empty_station_and_drawing_are_fine() {
        let (items, recipes, mut bag, _) = rig();
        let mut empty = CraftScreen::new("Nothing", "nowhere", &recipes);
        assert!(empty.update(Keys { confirm: true, ..Keys::default() }, &recipes, &items, &mut bag, &|_| 0).crafted.is_none());
        let mut renderer = Renderer::new(800, 600);
        empty.draw(&mut renderer, &recipes, &items, &bag);
        let screen = CraftScreen::new("Workbench", "workbench", &recipes);
        renderer.set_clear_color(Color::BLACK);
        renderer.clear();
        screen.draw(&mut renderer, &recipes, &items, &bag);
        let lit = (0..600).flat_map(|y| (0..800).map(move |x| (x, y))).filter(|&(x, y)| renderer.framebuffer().get_pixel(x, y) != Some(Color::BLACK)).count();
        assert!(lit > 8000, "lit pixels: {lit}");
    }
}
