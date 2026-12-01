//! The barn screen: see your tamed creatures, feed them, collect what they
//! made, or (carefully) let one go. The rules live in `engine_rpg::creature`.

use engine_core::{Color, Rect, Vec2};
use engine_graphics::Renderer;
use engine_rpg::{Inventory, ItemDb, ListMenu, Ranch, SpeciesDb, MAX_BOND};

const ROWS: usize = 4;
const TEXT: u32 = 2;
const GOLD: Color = Color { r: 1.0, g: 0.85, b: 0.3, a: 1.0 };

#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    /// Feed the selected creature.
    pub confirm: bool,
    /// Collect everything the creatures made.
    pub collect: bool,
    /// Let the selected creature go (press twice to be sure).
    pub release: bool,
    /// Make the selected creature your companion (or send it back to rest).
    pub companion: bool,
    pub back: bool,
    pub up: bool,
    pub down: bool,
}

pub struct RanchScreen {
    list: ListMenu,
    notice: String,
    notice_is_error: bool,
    /// The creature we are about to release, waiting for a second press.
    release_pending: Option<usize>,
}

impl RanchScreen {
    pub fn new(ranch: &Ranch) -> Self {
        Self { list: ListMenu::new(ranch.len(), ROWS), notice: String::new(), notice_is_error: false, release_pending: None }
    }

    #[cfg(test)]
    pub fn notice(&self) -> &str {
        &self.notice
    }

    fn say(&mut self, text: String, error: bool) {
        self.notice = text;
        self.notice_is_error = error;
    }

    /// One frame of input. Returns true when the player leaves.
    pub fn update(&mut self, keys: Keys, species: &SpeciesDb, items: &ItemDb, ranch: &mut Ranch, inventory: &mut Inventory) -> bool {
        if keys.back {
            return true;
        }
        if keys.up {
            self.list.prev();
        }
        if keys.down {
            self.list.next();
        }
        let selected = self.list.selected();
        let name_of = |ranch: &Ranch, i: usize| {
            ranch.creatures().get(i).and_then(|c| species.get(&c.species)).map_or("it".to_string(), |d| d.name.clone())
        };
        if keys.release {
            match (selected, self.release_pending) {
                (Some(i), Some(p)) if i == p => {
                    let name = name_of(ranch, i);
                    match ranch.release(i) {
                        Ok(_) => self.say(format!("{name} wandered off into the wild."), false),
                        Err(e) => self.say(e.0, true),
                    }
                    self.release_pending = None;
                }
                (Some(i), _) => {
                    self.release_pending = Some(i);
                    let name = name_of(ranch, i);
                    self.say(format!("Press R again to release {name}."), true);
                }
                (None, _) => {}
            }
        } else if keys.confirm || keys.collect || keys.companion || keys.up || keys.down {
            self.release_pending = None; // any other action cancels it
        }
        if keys.companion {
            if let Some(i) = selected {
                let name = name_of(ranch, i);
                if ranch.companion() == Some(i) {
                    let _ = ranch.set_companion(species, None);
                    self.say(format!("{name} will rest at the ranch."), false);
                } else {
                    match ranch.set_companion(species, Some(i)) {
                        Ok(()) => self.say(format!("{name} will fight beside you."), false),
                        Err(e) => self.say(e.0, true),
                    }
                }
            }
        }
        if keys.confirm {
            if let Some(i) = selected {
                let name = name_of(ranch, i);
                match ranch.feed(species, items, inventory, i) {
                    Ok(()) => self.say(format!("{name} enjoyed the meal."), false),
                    Err(e) => self.say(e.0, true),
                }
            }
        }
        if keys.collect {
            if ranch.waiting() == 0 {
                self.say("Nothing to collect yet.".into(), true);
            } else {
                let got = ranch.collect(species, items, inventory);
                if got == 0 {
                    self.say("Your bag is full.".into(), true);
                } else if ranch.waiting() > 0 {
                    self.say(format!("Collected {got}. Your bag couldn't take the rest."), false);
                } else {
                    self.say(format!("Collected {got}."), false);
                }
            }
        }
        self.list.set_len(ranch.len());
        false
    }

    pub fn draw(&self, renderer: &mut Renderer, species: &SpeciesDb, items: &ItemDb, ranch: &Ranch) {
        let (w, h) = (renderer.width() as f32, renderer.height() as f32);
        let (pw, ph) = (500.0_f32.min(w - 20.0), 330.0_f32.min(h - 20.0));
        let rect = Rect::from_min_size(Vec2::new((w - pw) / 2.0, (h - ph) / 2.0), Vec2::new(pw, ph));
        renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
        renderer.draw_rect(rect, Color::WHITE);
        let x = (rect.min.x + 14.0) as i32;
        let mut y = (rect.min.y + 12.0) as i32;

        let title = format!("Ranch  {}/{}", ranch.len(), ranch.capacity());
        renderer.draw_text(x, y, &title, GOLD, TEXT);
        if ranch.waiting() > 0 {
            renderer.draw_text(x + 220, y + 4, &format!("{} goods waiting", ranch.waiting()), Color::new(0.6, 1.0, 0.6, 1.0), 1);
        }
        y += 34;
        if ranch.is_empty() {
            renderer.draw_text(x + 8, y, "(no creatures yet - tame some!)", Color::WHITE, 1);
        }
        for i in self.list.visible() {
            let Some(c) = ranch.creatures().get(i) else { break };
            let Some(def) = species.get(&c.species) else { continue };
            let selected = self.list.selected() == Some(i);
            let colour = if selected { GOLD } else { Color::WHITE };
            let tag = if ranch.companion() == Some(i) { "*" } else { "" };
            renderer.draw_text(x + 8, y, &format!("{} {}{tag}", if selected { ">" } else { " " }, def.name), colour, TEXT);
            let status = if c.fed() { "Fed" } else { "Hungry" };
            renderer.draw_text(x + 150, y + 3, status, if c.fed() { Color::new(0.6, 1.0, 0.6, 1.0) } else { Color::new(1.0, 0.7, 0.5, 1.0) }, 1);
            let bar = Rect::from_min_size(Vec2::new((x + 210) as f32, (y + 3) as f32), Vec2::new(110.0, 10.0));
            renderer.fill_rect(bar, Color::new(0.2, 0.2, 0.25, 1.0));
            let fraction = c.bond() as f32 / MAX_BOND as f32;
            if fraction > 0.0 {
                renderer.fill_rect(Rect::from_min_size(bar.min, Vec2::new((bar.size().x * fraction).max(1.0), 10.0)), Color::new(0.9, 0.45, 0.6, 1.0));
            }
            renderer.draw_rect(bar, Color::WHITE);
            let goods = items.get(&def.product).map_or(def.product.as_str(), |d| d.name.as_str());
            renderer.draw_text(x + 330, y + 3, &format!("{goods} x{}", c.products()), Color::new(0.8, 0.9, 1.0, 1.0), 1);
            let food = items.get(&def.favorite).map_or(def.favorite.as_str(), |d| d.name.as_str());
            let fights = c.battle_stats(def).map_or("can't fight".to_string(), |st| format!("fights: HP {} ATK {}", st.max_hp, st.attack));
            renderer.draw_text(x + 24, y + 20, &format!("likes {food}   makes {}/day   {fights}", c.daily_yield()), Color::new(0.65, 0.65, 0.7, 1.0), 1);
            if let Some(ability) = c.battle_ability(def) {
                renderer.draw_text(x + 24, y + 32, &format!("move: {} ({})", ability.name, ability.summary()), Color::new(0.9, 0.8, 0.5, 1.0), 1);
            }
            y += 46;
        }
        if !self.notice.is_empty() {
            let colour = if self.notice_is_error { Color::new(1.0, 0.6, 0.6, 1.0) } else { Color::new(0.6, 1.0, 0.6, 1.0) };
            renderer.draw_text(x, (rect.max.y - 30.0) as i32, &self.notice, colour, 1);
        }
        renderer.draw_text(x, (rect.max.y - 14.0) as i32, "W/S: choose  E: feed  F: collect  C: companion (*)  R: release  Esc: leave", Color::new(0.6, 0.6, 0.6, 1.0), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::species_db;
    use crate::items::item_db;

    struct Rig {
        items: ItemDb,
        species: SpeciesDb,
        ranch: Ranch,
        bag: Inventory,
        screen: RanchScreen,
    }

    fn rig(creatures: &[&str]) -> Rig {
        let items = item_db();
        let species = species_db(&items);
        let mut ranch = Ranch::new(4);
        for c in creatures {
            ranch.add(&species, c).unwrap();
        }
        let screen = RanchScreen::new(&ranch);
        Rig { items, species, ranch, bag: Inventory::new(8), screen }
    }

    impl Rig {
        fn press(&mut self, keys: Keys) -> bool {
            self.screen.update(keys, &self.species, &self.items, &mut self.ranch, &mut self.bag)
        }
        fn feed(&mut self) {
            self.press(Keys { confirm: true, ..Keys::default() });
        }
        fn collect(&mut self) {
            self.press(Keys { collect: true, ..Keys::default() });
        }
        fn release(&mut self) {
            self.press(Keys { release: true, ..Keys::default() });
        }
        fn companion(&mut self) {
            self.press(Keys { companion: true, ..Keys::default() });
        }
        fn down(&mut self) {
            self.press(Keys { down: true, ..Keys::default() });
        }
    }

    #[test]
    fn feeding_uses_the_right_food_and_says_so() {
        let mut r = rig(&["slime"]);
        r.feed();
        assert!(r.screen.notice().contains("wants Apple"), "{}", r.screen.notice());
        r.bag.add(&r.items, "apple", 2).unwrap();
        r.feed();
        assert_eq!(r.bag.count("apple"), 1);
        assert!(r.ranch.creatures()[0].fed());
        r.feed();
        assert!(r.screen.notice().contains("isn't hungry"));
        assert_eq!(r.bag.count("apple"), 1);
    }

    #[test]
    fn collecting_moves_goods_to_the_bag() {
        let mut r = rig(&["slime"]);
        r.collect();
        assert_eq!(r.screen.notice(), "Nothing to collect yet.");
        r.bag.add(&r.items, "apple", 1).unwrap();
        r.feed();
        r.ranch.begin_day(&r.species);
        r.collect();
        assert_eq!(r.bag.count("slime_jelly"), 1);
        assert_eq!(r.screen.notice(), "Collected 1.");
    }

    #[test]
    fn releasing_needs_a_second_press_on_the_same_creature() {
        let mut r = rig(&["slime", "bat"]);
        r.release();
        assert!(r.screen.notice().contains("again"));
        assert_eq!(r.ranch.len(), 2);
        r.down(); // moving away cancels it
        r.release(); // now asks about the bat, not the slime
        assert_eq!(r.ranch.len(), 2);
        r.release();
        assert_eq!(r.ranch.len(), 1);
        assert_eq!(r.ranch.creatures()[0].species, "slime");
        assert!(r.screen.notice().contains("wandered off"));
        r.release(); // cursor is valid on the one left; first press only asks
        assert_eq!(r.ranch.len(), 1);
    }

    #[test]
    fn feeding_in_between_cancels_a_release() {
        let mut r = rig(&["slime"]);
        r.release();
        r.feed();
        r.release();
        assert_eq!(r.ranch.len(), 1, "the second press must start over");
    }

    #[test]
    fn an_empty_ranch_and_leaving_are_fine() {
        let mut r = rig(&[]);
        r.feed();
        r.collect();
        r.release();
        r.down();
        let mut renderer = Renderer::new(800, 600);
        r.screen.draw(&mut renderer, &r.species, &r.items, &r.ranch);
        assert!(r.press(Keys { back: true, ..Keys::default() }));
    }

    #[test]
    fn drawing_a_busy_ranch_covers_the_panel() {
        let mut r = rig(&["slime", "bat", "slime"]);
        r.bag.add(&r.items, "apple", 1).unwrap();
        r.feed();
        r.ranch.begin_day(&r.species);
        let mut renderer = Renderer::new(800, 600);
        renderer.set_clear_color(Color::BLACK);
        renderer.clear();
        r.screen.draw(&mut renderer, &r.species, &r.items, &r.ranch);
        let lit = (0..600).flat_map(|y| (0..800).map(move |x| (x, y))).filter(|&(x, y)| renderer.framebuffer().get_pixel(x, y) != Some(Color::BLACK)).count();
        assert!(lit > 8000, "lit pixels: {lit}");
    }

    #[test]
    fn choosing_and_dismissing_a_companion() {
        let mut r = rig(&["slime", "bat"]);
        r.companion();
        assert_eq!(r.ranch.companion(), Some(0));
        assert!(r.screen.notice().contains("fight beside you"));
        r.companion();
        assert_eq!(r.ranch.companion(), None);
        assert!(r.screen.notice().contains("rest at the ranch"));
        r.down();
        r.companion();
        assert_eq!(r.ranch.companion(), Some(1), "bats fight too");
    }

    #[test]
    fn the_ranch_draws_with_a_companion_marked() {
        let mut r = rig(&["slime"]);
        r.companion();
        let mut renderer = Renderer::new(800, 600);
        r.screen.draw(&mut renderer, &r.species, &r.items, &r.ranch);
    }
}
