//! The storage chest: your bag on the left, the chest on the right. Pick a
//! stack and move it across. The moving itself is `Inventory::transfer`.

use engine_core::{Color, Rect, Vec2};
use engine_graphics::Renderer;
use engine_rpg::{Inventory, ItemDb, ListMenu};

/// How many stacks the chest holds.
pub const CHEST_SLOTS: usize = 24;
const ROWS: usize = 8;
const TEXT: u32 = 2;
const GOLD: Color = Color { r: 1.0, g: 0.85, b: 0.3, a: 1.0 };

#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    /// Move the whole selected stack to the other side.
    pub confirm: bool,
    /// Move just one of the selected item.
    pub one: bool,
    /// Switch between the bag and the chest.
    pub switch: bool,
    pub back: bool,
    pub up: bool,
    pub down: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Bag,
    Chest,
}

pub struct ChestScreen {
    side: Side,
    bag: ListMenu,
    chest: ListMenu,
    notice: String,
    notice_is_error: bool,
}

impl ChestScreen {
    pub fn new(bag: &Inventory, chest: &Inventory) -> Self {
        Self { side: Side::Bag, bag: ListMenu::new(bag.len(), ROWS), chest: ListMenu::new(chest.len(), ROWS), notice: String::new(), notice_is_error: false }
    }

    #[cfg(test)]
    pub fn notice(&self) -> &str {
        &self.notice
    }

    #[cfg(test)]
    pub fn on_chest_side(&self) -> bool {
        self.side == Side::Chest
    }

    fn say(&mut self, text: String, error: bool) {
        self.notice = text;
        self.notice_is_error = error;
    }

    fn menu(&mut self) -> &mut ListMenu {
        match self.side {
            Side::Bag => &mut self.bag,
            Side::Chest => &mut self.chest,
        }
    }

    /// One frame of input. Returns true when the player leaves.
    pub fn update(&mut self, keys: Keys, items: &ItemDb, bag: &mut Inventory, chest: &mut Inventory) -> bool {
        if keys.back {
            return true;
        }
        if keys.switch {
            self.side = if self.side == Side::Bag { Side::Chest } else { Side::Bag };
        }
        if keys.up {
            self.menu().prev();
        }
        if keys.down {
            self.menu().next();
        }
        if keys.confirm || keys.one {
            let (from, to, to_name) = match self.side {
                Side::Bag => (&mut *bag, &mut *chest, "the chest"),
                Side::Chest => (&mut *chest, &mut *bag, "your bag"),
            };
            let selected = match self.side {
                Side::Bag => self.bag.selected(),
                Side::Chest => self.chest.selected(),
            };
            if let Some(slot) = selected.and_then(|i| from.slots().get(i)).cloned() {
                let want = if keys.one { 1 } else { slot.count };
                let name = items.get(&slot.item).map_or(slot.item.clone(), |d| d.name.clone());
                match Inventory::transfer(from, to, items, &slot.item, want) {
                    Ok(0) => self.say(format!("No room in {to_name}."), true),
                    Ok(n) if n < want => self.say(format!("Moved {n} {name} to {to_name}; the rest didn't fit."), false),
                    Ok(n) => self.say(format!("Moved {n} {name} to {to_name}."), false),
                    Err(e) => self.say(e.0, true),
                }
            }
        }
        self.bag.set_len(bag.len());
        self.chest.set_len(chest.len());
        false
    }

    pub fn draw(&self, renderer: &mut Renderer, items: &ItemDb, bag: &Inventory, chest: &Inventory) {
        let (w, h) = (renderer.width() as f32, renderer.height() as f32);
        let (pw, ph) = (560.0_f32.min(w - 20.0), 300.0_f32.min(h - 20.0));
        let rect = Rect::from_min_size(Vec2::new((w - pw) / 2.0, (h - ph) / 2.0), Vec2::new(pw, ph));
        renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
        renderer.draw_rect(rect, Color::WHITE);
        let left = (rect.min.x + 14.0) as i32;
        let right = (rect.min.x + pw / 2.0 + 6.0) as i32;
        let top = (rect.min.y + 12.0) as i32;
        for (side, x, inv, menu, title) in [(Side::Bag, left, bag, &self.bag, "Bag"), (Side::Chest, right, chest, &self.chest, "Chest")] {
            let active = self.side == side;
            renderer.draw_text(x, top, &format!("{title}  {}/{}", inv.len(), inv.capacity()), if active { GOLD } else { Color::WHITE }, TEXT);
            let mut y = top + 30;
            if inv.is_empty() {
                renderer.draw_text(x + 8, y, "(empty)", Color::new(0.6, 0.6, 0.65, 1.0), 1);
            }
            for i in menu.visible() {
                let Some(slot) = inv.slots().get(i) else { break };
                let name = items.get(&slot.item).map_or(slot.item.as_str(), |d| d.name.as_str());
                let picked = active && menu.selected() == Some(i);
                let colour = if picked { GOLD } else { Color::WHITE };
                renderer.draw_text(x, y, &format!("{} {name} x{}", if picked { ">" } else { " " }, slot.count), colour, 1);
                y += 16;
            }
        }
        if !self.notice.is_empty() {
            let colour = if self.notice_is_error { Color::new(1.0, 0.6, 0.6, 1.0) } else { Color::new(0.6, 1.0, 0.6, 1.0) };
            renderer.draw_text(left, (rect.max.y - 30.0) as i32, &self.notice, colour, 1);
        }
        renderer.draw_text(left, (rect.max.y - 14.0) as i32, "W/S: choose  A/D: bag or chest  E: move stack  F: move one  Esc: leave", Color::new(0.6, 0.6, 0.6, 1.0), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::item_db;

    struct Rig {
        items: ItemDb,
        bag: Inventory,
        chest: Inventory,
        screen: ChestScreen,
    }

    fn rig() -> Rig {
        let items = item_db();
        let mut bag = Inventory::new(4);
        bag.add(&items, "apple", 5).unwrap();
        bag.add(&items, "potion", 2).unwrap();
        let chest = Inventory::new(CHEST_SLOTS);
        let screen = ChestScreen::new(&bag, &chest);
        Rig { items, bag, chest, screen }
    }

    impl Rig {
        fn press(&mut self, keys: Keys) -> bool {
            self.screen.update(keys, &self.items, &mut self.bag, &mut self.chest)
        }
        fn key(&mut self, f: impl FnOnce(&mut Keys)) {
            let mut keys = Keys::default();
            f(&mut keys);
            self.press(keys);
        }
    }

    #[test]
    fn a_whole_stack_goes_to_the_chest_and_back() {
        let mut r = rig();
        r.key(|k| k.confirm = true);
        assert_eq!((r.bag.count("apple"), r.chest.count("apple")), (0, 5));
        assert!(r.screen.notice().contains("Moved 5 Apple to the chest"), "{}", r.screen.notice());
        r.key(|k| k.switch = true);
        assert!(r.screen.on_chest_side());
        r.key(|k| k.confirm = true);
        assert_eq!((r.bag.count("apple"), r.chest.count("apple")), (5, 0));
        assert!(r.screen.notice().contains("your bag"));
    }

    #[test]
    fn one_at_a_time_and_choosing_another_stack() {
        let mut r = rig();
        r.key(|k| k.one = true);
        assert_eq!((r.bag.count("apple"), r.chest.count("apple")), (4, 1));
        r.key(|k| k.down = true);
        r.key(|k| k.one = true);
        assert_eq!((r.bag.count("potion"), r.chest.count("potion")), (1, 1));
    }

    #[test]
    fn a_full_bag_or_chest_says_so_and_loses_nothing() {
        let mut r = rig();
        r.chest = Inventory::new(1);
        r.chest.add(&r.items, "old_key", 1).unwrap();
        r.key(|k| k.confirm = true);
        assert!(r.screen.notice().contains("No room in the chest"));
        assert_eq!(r.bag.count("apple"), 5);
        // Partly fits: a chest slot already holding apples takes only what fits in the stack.
        let mut r = rig();
        r.chest = Inventory::new(1);
        r.chest.add(&r.items, "apple", 8).unwrap(); // stacks up to 9
        r.key(|k| k.confirm = true);
        assert_eq!(r.chest.count("apple"), 9);
        assert_eq!(r.bag.count("apple"), 4);
        assert!(r.screen.notice().contains("didn't fit"), "{}", r.screen.notice());
    }

    #[test]
    fn empty_sides_and_leaving_are_fine() {
        let mut r = rig();
        r.key(|k| k.switch = true);
        r.key(|k| k.confirm = true); // nothing in the chest
        r.key(|k| k.down = true);
        r.key(|k| k.up = true);
        assert!(r.screen.notice().is_empty());
        let mut renderer = Renderer::new(800, 600);
        r.screen.draw(&mut renderer, &r.items, &r.bag, &r.chest);
        assert!(r.press(Keys { back: true, ..Keys::default() }));
    }

    #[test]
    fn drawing_covers_the_panel() {
        let mut r = rig();
        r.key(|k| k.confirm = true);
        let mut renderer = Renderer::new(800, 600);
        renderer.set_clear_color(Color::BLACK);
        renderer.clear();
        r.screen.draw(&mut renderer, &r.items, &r.bag, &r.chest);
        let lit = (0..600).flat_map(|y| (0..800).map(move |x| (x, y))).filter(|&(x, y)| renderer.framebuffer().get_pixel(x, y) != Some(Color::BLACK)).count();
        assert!(lit > 8000, "lit pixels: {lit}");
    }
}
