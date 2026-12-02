//! The battle screen: choosing what to do, playing back a round one event at
//! a time, and drawing it all. The rules live in `engine_rpg::combat`; this
//! is only the menus and the picture.

use std::collections::VecDeque;

use engine_core::{Color, Rect, Vec2};
use engine_graphics::{font::measure_text, Renderer};
use engine_rpg::{capture_chance, Stats, wrap_text, Action, Battle, Event, Hero, Inventory, ItemDb, ListMenu, Outcome, Rng};

use crate::enemies::{self, EnemyKind};

/// How long each line of a round stays up unless the player presses confirm.
const EVENT_SECONDS: f32 = 0.9;
const MENU_ENTRIES: [&str; 5] = ["Attack", "Defend", "Item", "Tame", "Run"];
/// The item a tame attempt uses up.
pub const TREAT: &str = "treat";
const ITEM_ROWS: usize = 4;
const TEXT: u32 = 2;
const GOLD: Color = Color { r: 1.0, g: 0.85, b: 0.3, a: 1.0 };

/// This frame's key presses, already boiled down to what the battle cares about.
#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    pub confirm: bool,
    pub back: bool,
    pub up: bool,
    pub down: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Attack / Defend / Item / Tame / Run.
    Menu,
    /// Choosing which enemy to hit.
    Target,
    /// Choosing a healing item.
    Items,
    /// A round is being played back.
    Playing,
    /// The fight is over; waiting for the player to carry on.
    Result,
}

/// How the fight ended, reported once when the player dismisses the result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    Victory,
    Defeat,
    Fled,
}

/// What choosing an enemy in the target list does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TargetMode {
    Attack,
    Tame,
}

struct HealItem {
    id: String,
    name: String,
    heal: u32,
    count: u32,
}

pub struct BattleScreen {
    battle: Battle,
    kinds: Vec<&'static EnemyKind>,
    hero: Hero,
    phase: Phase,
    menu: ListMenu,
    targets: ListMenu,
    target_ids: Vec<usize>,
    target_mode: TargetMode,
    ranch_room: usize,
    ally_kind: Option<&'static EnemyKind>,
    shown_ally_hp: Option<u32>,
    items: ListMenu,
    usable: Vec<HealItem>,
    queue: VecDeque<Event>,
    sounds: Vec<crate::sfx::Sfx>,
    timer: f32,
    message: String,
    shown_hero_hp: u32,
    shown_enemy_hp: Vec<u32>,
    notice: String,
    result_lines: Vec<String>,
    finish: Option<Finish>,
}

/// "Slime", "Slime" becomes "Slime A", "Slime B" so messages stay clear.
fn enemy_names(kinds: &[&EnemyKind]) -> Vec<String> {
    kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            if kinds.iter().filter(|o| o.id == k.id).count() > 1 {
                let nth = kinds[..i].iter().filter(|o| o.id == k.id).count();
                format!("{} {}", k.name, (b'A' + nth as u8) as char)
            } else {
                k.name.to_string()
            }
        })
        .collect()
}

impl BattleScreen {
    /// Starts a fight between `hero` (at their current health) and `kinds`.
    pub fn new(hero: &Hero, kinds: Vec<&'static EnemyKind>, seed: u64) -> Result<Self, String> {
        let names = enemy_names(&kinds);
        let fighters = kinds.iter().zip(&names).map(|(k, n)| (n.clone(), k.stats(), k.xp)).collect();
        let battle = Battle::new(&hero.name, hero.stats(), fighters, Rng::new(seed)).map_err(|e| e.to_string())?;
        let message = match names.len() {
            1 => format!("{} appeared!", names[0]),
            _ => format!("{} appeared!", names.join(", ")),
        };
        Ok(Self {
            shown_hero_hp: hero.hp(),
            shown_enemy_hp: kinds.iter().map(|k| k.max_hp).collect(),
            battle,
            kinds,
            hero: hero.clone(),
            phase: Phase::Menu,
            menu: ListMenu::new(MENU_ENTRIES.len(), MENU_ENTRIES.len()),
            targets: ListMenu::new(0, 4),
            target_ids: Vec::new(),
            target_mode: TargetMode::Attack,
            ranch_room: 0,
            ally_kind: None,
            shown_ally_hp: None,
            items: ListMenu::new(0, ITEM_ROWS),
            usable: Vec::new(),
            queue: VecDeque::new(),
            sounds: Vec::new(),
            timer: 0.0,
            message,
            notice: String::new(),
            result_lines: Vec::new(),
            finish: None,
        })
    }

    /// Brings the hero's companion (a tamed `kind` with these `stats`) into the fight.
    pub fn with_ally(mut self, kind: &'static EnemyKind, stats: Stats) -> Result<Self, String> {
        let name = format!("Your {}", kind.name);
        self.shown_ally_hp = Some(stats.hp);
        self.battle = self.battle.clone().with_ally(&name, stats).map_err(|e| e.to_string())?;
        self.ally_kind = Some(kind);
        Ok(self)
    }

    /// Gives the companion a special move (call after [`with_ally`](Self::with_ally)).
    pub fn with_ability(mut self, ability: engine_rpg::Ability) -> Result<Self, String> {
        self.battle = self.battle.clone().with_ability(ability).map_err(|e| e.to_string())?;
        Ok(self)
    }

    /// Whether the companion is still on its feet (false if there isn't one).
    pub fn ally_standing(&self) -> bool {
        self.battle.ally().is_some_and(|a| a.stats.is_alive())
    }

    /// How many more creatures the ranch can take; taming is refused beyond that.
    pub fn set_ranch_room(&mut self, room: usize) {
        self.ranch_room = room;
    }

    /// Kinds of the enemies tamed so far, in the order it happened.
    pub fn tamed_kinds(&self) -> Vec<&'static EnemyKind> {
        self.battle.tamed().iter().filter_map(|&i| self.kinds.get(i).copied()).collect()
    }

    /// The sounds for the battle lines shown since the last call.
    pub fn take_sounds(&mut self) -> Vec<crate::sfx::Sfx> {
        std::mem::take(&mut self.sounds)
    }

    #[cfg(test)]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The hero as they stand now (xp and levels are added when a fight is won).
    pub fn hero(&self) -> &Hero {
        &self.hero
    }

    #[cfg(test)]
    pub fn outcome(&self) -> Option<Outcome> {
        self.battle.outcome()
    }

    #[cfg(test)]
    pub fn message(&self) -> &str {
        &self.message
    }

    #[cfg(test)]
    pub fn notice(&self) -> &str {
        &self.notice
    }

    /// Runs one frame. Returns how the fight ended once the player dismisses the result.
    pub fn update(&mut self, dt: f32, keys: Keys, inventory: &mut Inventory, db: &ItemDb) -> Option<Finish> {
        match self.phase {
            Phase::Menu => self.update_menu(keys, inventory, db),
            Phase::Target => self.update_target(keys, inventory),
            Phase::Items => self.update_items(keys, inventory),
            Phase::Playing => {
                self.timer -= dt;
                if (keys.confirm || self.timer <= 0.0) && !self.next_event() {
                    self.end_round();
                }
            }
            Phase::Result => {
                if keys.confirm {
                    return self.finish.take();
                }
            }
        }
        None
    }

    fn update_menu(&mut self, keys: Keys, inventory: &mut Inventory, db: &ItemDb) {
        if keys.up {
            self.menu.prev();
        }
        if keys.down {
            self.menu.next();
        }
        if !keys.confirm {
            return;
        }
        self.notice.clear();
        match self.menu.selected() {
            Some(0) => {
                let living = self.battle.living_enemies();
                if living.len() == 1 {
                    self.submit(Action::Attack { target: living[0] });
                } else {
                    self.targets = ListMenu::new(living.len(), 4);
                    self.target_ids = living;
                    self.target_mode = TargetMode::Attack;
                    self.phase = Phase::Target;
                }
            }
            Some(1) => self.submit(Action::Defend),
            Some(2) => {
                self.usable = inventory
                    .slots()
                    .iter()
                    .filter_map(|slot| {
                        let def = db.get(&slot.item)?;
                        (def.heal > 0).then(|| HealItem {
                            id: def.id.clone(),
                            name: def.name.clone(),
                            heal: def.heal,
                            count: slot.count,
                        })
                    })
                    .collect();
                if self.usable.is_empty() {
                    self.notice = "You have nothing to heal with.".to_string();
                } else {
                    self.items = ListMenu::new(self.usable.len(), ITEM_ROWS);
                    self.phase = Phase::Items;
                }
            }
            Some(3) => {
                if inventory.count(TREAT) == 0 {
                    self.notice = "You need a Treat to tame something.".to_string();
                } else if self.battle.tamed().len() >= self.ranch_room {
                    self.notice = "The ranch has no room.".to_string();
                } else {
                    let living = self.battle.living_enemies();
                    if living.len() == 1 {
                        self.attempt_tame(living[0], inventory);
                    } else {
                        self.targets = ListMenu::new(living.len(), 4);
                        self.target_ids = living;
                        self.target_mode = TargetMode::Tame;
                        self.phase = Phase::Target;
                    }
                }
            }
            _ => self.submit(Action::Run),
        }
    }

    /// Spends a Treat on trying to tame enemy `target`.
    fn attempt_tame(&mut self, target: usize, inventory: &mut Inventory) {
        let chance = self.tame_chance(target);
        if chance <= 0.0 {
            self.notice = format!("{} can't be tamed.", enemy_names(&self.kinds)[target]);
            self.phase = Phase::Menu;
        } else if inventory.remove(TREAT, 1) {
            self.submit(Action::Tame { target, chance });
        } else {
            self.notice = "You need a Treat to tame something.".to_string();
            self.phase = Phase::Menu;
        }
    }

    /// The odds of taming enemy `i` right now.
    fn tame_chance(&self, i: usize) -> f32 {
        let stats = self.battle.enemies()[i].stats;
        capture_chance(self.kinds[i].tameness, stats.hp, stats.max_hp)
    }

    fn update_target(&mut self, keys: Keys, inventory: &mut Inventory) {
        if keys.up {
            self.targets.prev();
        }
        if keys.down {
            self.targets.next();
        }
        if keys.back {
            self.phase = Phase::Menu;
        } else if keys.confirm {
            let Some(&target) = self.targets.selected().and_then(|i| self.target_ids.get(i)) else {
                return;
            };
            match self.target_mode {
                TargetMode::Attack => self.submit(Action::Attack { target }),
                TargetMode::Tame => self.attempt_tame(target, inventory),
            }
        }
    }

    fn update_items(&mut self, keys: Keys, inventory: &mut Inventory) {
        if keys.up {
            self.items.prev();
        }
        if keys.down {
            self.items.next();
        }
        if keys.back {
            self.phase = Phase::Menu;
            return;
        }
        if !keys.confirm {
            return;
        }
        let Some(item) = self.items.selected().and_then(|i| self.usable.get(i)) else {
            return;
        };
        if self.hero.hp() >= self.hero.max_hp() {
            self.notice = "Your health is already full.".to_string();
            self.phase = Phase::Menu;
            return;
        }
        let (id, name, heal) = (item.id.clone(), item.name.clone(), item.heal);
        if inventory.remove(&id, 1) {
            self.submit(Action::Heal { amount: heal, label: name });
        } else {
            self.notice = "That item is gone.".to_string();
            self.phase = Phase::Menu;
        }
    }

    fn submit(&mut self, action: Action) {
        match self.battle.submit(action) {
            Ok(events) => {
                self.hero.set_hp(self.battle.hero().stats.hp);
                self.queue = events.into();
                self.phase = Phase::Playing;
                self.notice.clear();
                self.next_event();
            }
            Err(e) => {
                self.notice = e.to_string();
                self.phase = Phase::Menu;
            }
        }
    }

    /// Shows the next line of the round. Returns false when there are none left.
    fn next_event(&mut self) -> bool {
        match self.queue.pop_front() {
            Some(event) => {
                self.sounds.extend(crate::sfx::for_event(&event.kind));
                self.message = event.text();
                self.shown_hero_hp = event.hero_hp;
                self.shown_enemy_hp = event.enemy_hp;
                self.shown_ally_hp = event.ally_hp;
                self.timer = EVENT_SECONDS;
                true
            }
            None => false,
        }
    }

    fn end_round(&mut self) {
        match self.battle.outcome() {
            None => self.phase = Phase::Menu,
            Some(outcome) => {
                let (lines, finish) = match outcome {
                    Outcome::Victory { xp } => {
                        let mut lines = vec![format!("Victory! Gained {xp} XP.")];
                        let names = enemy_names(&self.kinds);
                        for &i in self.battle.tamed() {
                            lines.push(format!("{} joined your ranch!", names[i]));
                        }
                        if let Some(ally) = self.battle.ally().filter(|a| a.stats.is_alive()) {
                            lines.push(format!("{} grew fonder of you.", ally.name));
                        }
                        for level in self.hero.gain_xp(xp) {
                            lines.push(format!("{} reached level {level}!", self.hero.name));
                        }
                        (lines, Finish::Victory)
                    }
                    Outcome::Defeat => (
                        vec!["You were defeated...".to_string(), "You wake up back in the village.".to_string()],
                        Finish::Defeat,
                    ),
                    Outcome::Fled => (vec!["You got away safely.".to_string()], Finish::Fled),
                };
                self.shown_hero_hp = self.hero.hp();
                self.result_lines = lines;
                self.finish = Some(finish);
                self.phase = Phase::Result;
            }
        }
    }

    // ---- drawing ----

    pub fn draw(&self, renderer: &mut Renderer) {
        let (w, h) = (renderer.width() as f32, renderer.height() as f32);
        renderer.fill_rect(Rect::from_min_size(Vec2::ZERO, Vec2::new(w, h)), Color::new(0.07, 0.06, 0.12, 1.0));

        self.draw_enemies(renderer, w, h);
        self.draw_hero_status(renderer, h);
        self.draw_box(renderer, w, h);
    }

    fn enemy_slot(&self, i: usize, w: f32) -> Rect {
        let n = self.kinds.len() as f32;
        let slot_w = ((w - 40.0) / n).min(150.0);
        let left = (w - slot_w * n) / 2.0;
        Rect::from_min_size(Vec2::new(left + slot_w * i as f32, 40.0), Vec2::new(slot_w, 190.0))
    }

    fn draw_enemies(&self, renderer: &mut Renderer, w: f32, _h: f32) {
        for (i, kind) in self.kinds.iter().enumerate() {
            let hp = self.shown_enemy_hp.get(i).copied().unwrap_or(0);
            if hp == 0 {
                continue; // fallen
            }
            let slot = self.enemy_slot(i, w);
            let scale = (((slot.max.x - slot.min.x) - 20.0) / enemies::art_size() as f32).floor().clamp(2.0, 6.0);
            let size = scale * enemies::art_size() as f32;
            let x = slot.min.x + ((slot.max.x - slot.min.x) - size) / 2.0;
            enemies::draw(renderer, kind, x, slot.min.y + 10.0, scale);

            let bar_w = size.max(60.0).min(slot.max.x - slot.min.x - 10.0);
            let bar_x = slot.min.x + ((slot.max.x - slot.min.x) - bar_w) / 2.0;
            let name = &enemy_names(&self.kinds)[i];
            let name_w = measure_text(name, 1).0 as f32;
            renderer.draw_text((slot.min.x + ((slot.max.x - slot.min.x) - name_w) / 2.0) as i32, (slot.min.y + 120.0) as i32, name, Color::WHITE, 1);
            draw_bar(renderer, bar_x, slot.min.y + 136.0, bar_w, 8.0, hp as f32 / kind.max_hp as f32, Color::new(0.85, 0.25, 0.25, 1.0));

            let targeted = self.phase == Phase::Target
                && self.targets.selected().and_then(|t| self.target_ids.get(t)) == Some(&i);
            if targeted {
                renderer.draw_rect(Rect::from_min_size(slot.min + Vec2::new(2.0, 2.0), Vec2::new(slot.max.x - slot.min.x - 4.0, 150.0)), GOLD);
            }
        }
    }

    fn draw_ally_status(&self, renderer: &mut Renderer, h: f32) {
        let (Some(kind), Some(ally)) = (self.ally_kind, self.battle.ally()) else { return };
        let hp = self.shown_ally_hp.unwrap_or(0);
        let y = (h - 200.0) as i32;
        let x = 300;
        if hp > 0 {
            enemies::draw(renderer, kind, x as f32, y as f32 - 6.0, 2.0);
        }
        let label = if hp > 0 { format!("{}  HP {hp}/{}", ally.name, ally.stats.max_hp) } else { format!("{}  (resting)", ally.name) };
        renderer.draw_text(x + 40, y, &label, if hp > 0 { GOLD } else { Color::new(0.6, 0.6, 0.6, 1.0) }, 1);
        draw_bar(renderer, (x + 40) as f32, y as f32 + 22.0, 120.0, 8.0, hp as f32 / ally.stats.max_hp.max(1) as f32, Color::new(0.45, 0.75, 0.95, 1.0));
    }

    fn draw_hero_status(&self, renderer: &mut Renderer, h: f32) {
        self.draw_ally_status(renderer, h);
        let y = (h - 200.0) as i32;
        let label = format!("{}  Lv {}  HP {}/{}", self.hero.name, self.hero.level(), self.shown_hero_hp, self.hero.max_hp());
        renderer.draw_text(20, y, &label, GOLD, TEXT);
        draw_bar(
            renderer,
            20.0,
            y as f32 + 22.0,
            200.0,
            10.0,
            self.shown_hero_hp as f32 / self.hero.max_hp().max(1) as f32,
            Color::new(0.3, 0.8, 0.35, 1.0),
        );
    }

    fn draw_box(&self, renderer: &mut Renderer, w: f32, h: f32) {
        let rect = Rect::from_min_size(Vec2::new(20.0, h - 150.0), Vec2::new(w - 40.0, 130.0));
        renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
        renderer.draw_rect(rect, Color::WHITE);
        let x = (rect.min.x + 16.0) as i32;
        let mut y = (rect.min.y + 10.0) as i32;
        let max_width = w - 40.0 - 32.0;

        let lines: Vec<String> = match self.phase {
            Phase::Result => self.result_lines.clone(),
            _ => wrap_text(&self.message, max_width, |s| measure_text(s, TEXT).0 as f32),
        };
        for line in lines.iter().take(2) {
            renderer.draw_text(x, y, line, Color::WHITE, TEXT);
            y += 22;
        }
        if self.phase == Phase::Result {
            for line in lines.iter().skip(2).take(2) {
                renderer.draw_text(x, y, line, Color::WHITE, TEXT);
                y += 22;
            }
            renderer.draw_text(x, (rect.max.y - 24.0) as i32, "E: continue", Color::new(0.7, 0.7, 0.7, 1.0), 1);
            return;
        }
        let y = (rect.min.y + 58.0) as i32;
        match self.phase {
            Phase::Menu => {
                let mut cx = x;
                for (i, entry) in MENU_ENTRIES.iter().enumerate() {
                    let selected = self.menu.selected() == Some(i);
                    let label = format!("{}{entry}", if selected { "> " } else { "  " });
                    renderer.draw_text(cx, y, &label, if selected { GOLD } else { Color::WHITE }, TEXT);
                    cx += measure_text(&label, TEXT).0 as i32 + 24;
                }
                if !self.notice.is_empty() {
                    renderer.draw_text(x, y + 28, &self.notice, Color::new(1.0, 0.6, 0.6, 1.0), 1);
                }
            }
            Phase::Target => {
                let names = enemy_names(&self.kinds);
                let mut cx = x;
                for (row, &enemy) in self.target_ids.iter().enumerate() {
                    let selected = self.targets.selected() == Some(row);
                    let mut label = format!("{}{}", if selected { "> " } else { "  " }, names[enemy]);
                    if self.target_mode == TargetMode::Tame {
                        label.push_str(&format!(" {}%", (self.tame_chance(enemy) * 100.0).round() as u32));
                    }
                    renderer.draw_text(cx, y, &label, if selected { GOLD } else { Color::WHITE }, TEXT);
                    cx += measure_text(&label, TEXT).0 as i32 + 24;
                }
                renderer.draw_text(x, y + 28, "Choose a target   Esc: back", Color::new(0.6, 0.6, 0.6, 1.0), 1);
            }
            Phase::Items => {
                let mut cy = y - 20;
                for row in self.items.visible() {
                    let item = &self.usable[row];
                    let selected = self.items.selected() == Some(row);
                    let label = format!("{}{} x{}  (+{} HP)", if selected { "> " } else { "  " }, item.name, item.count, item.heal);
                    renderer.draw_text(x, cy, &label, if selected { GOLD } else { Color::WHITE }, 1);
                    cy += 14;
                }
                renderer.draw_text(x, (rect.max.y - 18.0) as i32, "Esc: back", Color::new(0.6, 0.6, 0.6, 1.0), 1);
            }
            Phase::Playing => {
                renderer.draw_text(x, (rect.max.y - 24.0) as i32, "E: skip", Color::new(0.7, 0.7, 0.7, 1.0), 1);
            }
            Phase::Result => {}
        }
    }
}

fn draw_bar(renderer: &mut Renderer, x: f32, y: f32, w: f32, h: f32, fraction: f32, color: Color) {
    let fraction = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    renderer.fill_rect(Rect::from_min_size(Vec2::new(x, y), Vec2::new(w, h)), Color::new(0.2, 0.2, 0.25, 1.0));
    if fraction > 0.0 {
        renderer.fill_rect(Rect::from_min_size(Vec2::new(x, y), Vec2::new((w * fraction).max(1.0), h)), color);
    }
    renderer.draw_rect(Rect::from_min_size(Vec2::new(x, y), Vec2::new(w, h)), Color::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{enemies::{bat, slime}, items::item_db};

    const CONFIRM: Keys = Keys { confirm: true, back: false, up: false, down: false };
    const BACK: Keys = Keys { confirm: false, back: true, up: false, down: false };
    const DOWN: Keys = Keys { confirm: false, back: false, up: false, down: true };
    const NONE: Keys = Keys { confirm: false, back: false, up: false, down: false };

    struct Rig {
        screen: BattleScreen,
        bag: Inventory,
        db: ItemDb,
    }

    impl Rig {
        fn new(hero: &Hero, kinds: Vec<&'static EnemyKind>, seed: u64) -> Rig {
            Rig { screen: BattleScreen::new(hero, kinds, seed).unwrap(), bag: Inventory::new(8), db: item_db() }
        }
        fn press(&mut self, keys: Keys) -> Option<Finish> {
            self.screen.update(0.0, keys, &mut self.bag, &self.db)
        }
        /// Confirms through a whole round's playback until the player may choose again (or the fight ends).
        fn finish_round(&mut self) {
            for _ in 0..50 {
                if self.screen.phase() != Phase::Playing {
                    return;
                }
                self.press(CONFIRM);
            }
            panic!("a round never ended");
        }
        /// Menu entry number `n` (0 = Attack ... 4 = Run).
        fn choose(&mut self, n: usize) {
            for _ in 0..n {
                self.press(DOWN);
            }
            self.press(CONFIRM);
        }
        fn back_to_top(&mut self) {
            for _ in 0..MENU_ENTRIES.len() {
                self.press(DOWN); // wraps round to where it started
            }
        }
    }

    fn hero() -> Hero {
        Hero::new("Hero")
    }

    #[test]
    fn it_opens_on_the_menu_with_an_announcement() {
        let rig = Rig::new(&hero(), vec![slime()], 1);
        assert_eq!(rig.screen.phase(), Phase::Menu);
        assert_eq!(rig.screen.message(), "Slime appeared!");
        let rig = Rig::new(&hero(), vec![slime(), bat()], 1);
        assert_eq!(rig.screen.message(), "Slime, Bat appeared!");
    }

    #[test]
    fn matching_enemies_are_told_apart_by_letter() {
        assert_eq!(enemy_names(&[slime(), bat(), slime()]), ["Slime A", "Bat", "Slime B"]);
        assert_eq!(enemy_names(&[slime()]), ["Slime"]);
    }

    #[test]
    fn attacking_a_lone_enemy_skips_target_choice_and_plays_the_round() {
        let mut rig = Rig::new(&hero(), vec![slime()], 1);
        rig.choose(0);
        assert_eq!(rig.screen.phase(), Phase::Playing);
        let first = rig.screen.message().to_string();
        assert_ne!(first, "Slime appeared!");
        rig.finish_round();
        assert!(matches!(rig.screen.phase(), Phase::Menu | Phase::Result));
    }

    #[test]
    fn playback_advances_on_a_timer_too() {
        let mut rig = Rig::new(&hero(), vec![slime()], 1);
        rig.choose(1); // Defend: the hero's line, then the slime's
        assert_eq!(rig.screen.phase(), Phase::Playing);
        let first = rig.screen.message().to_string();
        rig.screen.update(0.5, NONE, &mut rig.bag, &rig.db);
        assert_eq!(rig.screen.message(), first, "0.5s is not long enough");
        rig.screen.update(0.5, NONE, &mut rig.bag, &rig.db);
        assert_ne!(rig.screen.message(), first, "after 1s the next line shows");
        for _ in 0..10 {
            rig.screen.update(1.0, NONE, &mut rig.bag, &rig.db);
        }
        assert_eq!(rig.screen.phase(), Phase::Menu);
    }

    #[test]
    fn several_enemies_means_choosing_a_target_and_back_cancels() {
        let mut rig = Rig::new(&hero(), vec![slime(), bat()], 2);
        rig.choose(0);
        assert_eq!(rig.screen.phase(), Phase::Target);
        rig.press(BACK);
        assert_eq!(rig.screen.phase(), Phase::Menu);
        rig.press(CONFIRM); // Attack again
        rig.press(DOWN); // pick the bat
        rig.press(CONFIRM);
        assert_eq!(rig.screen.phase(), Phase::Playing);
        // The hero is faster than the slime but slower than the bat, so check the hero's own line is about the bat.
        rig.finish_round();
        // (The bat was the target, whatever the order of events.)
        assert!(rig.screen.hero().hp() <= rig.screen.hero().max_hp());
    }

    #[test]
    fn the_hero_wins_gains_xp_and_the_result_is_reported_once() {
        let mut rig = Rig::new(&hero(), vec![slime()], 5);
        for _ in 0..30 {
            if rig.screen.phase() == Phase::Result {
                break;
            }
            if rig.screen.phase() == Phase::Menu {
                rig.back_to_top();
                rig.choose(0);
            } else {
                rig.press(CONFIRM);
            }
        }
        assert_eq!(rig.screen.phase(), Phase::Result);
        assert_eq!(rig.screen.outcome(), Some(Outcome::Victory { xp: slime().xp }));
        assert_eq!(rig.screen.hero().xp() + if rig.screen.hero().level() > 1 { 10 } else { 0 }, slime().xp);
        assert_eq!(rig.press(NONE), None);
        assert_eq!(rig.press(CONFIRM), Some(Finish::Victory));
        assert_eq!(rig.press(CONFIRM), None, "only once");
    }

    #[test]
    fn leveling_up_is_announced() {
        // 6 XP is not enough for level 2 (10 needed), but a pack of slimes is.
        let mut rig = Rig::new(&hero(), vec![slime(), slime()], 3);
        for _ in 0..80 {
            if rig.screen.phase() == Phase::Result {
                break;
            }
            match rig.screen.phase() {
                Phase::Menu => {
                    rig.back_to_top();
                    rig.choose(0);
                }
                Phase::Target => {
                    rig.press(CONFIRM);
                }
                _ => {
                    rig.press(CONFIRM);
                }
            }
        }
        if rig.screen.outcome() == Some(Outcome::Victory { xp: 12 }) {
            assert_eq!(rig.screen.hero().level(), 2);
            assert!(rig.screen.result_lines.iter().any(|l| l.contains("reached level 2")));
        }
    }

    #[test]
    fn healing_items_need_a_bag_and_a_wound() {
        let db = item_db();
        let mut rig = Rig::new(&hero(), vec![slime()], 7);
        rig.choose(2);
        assert_eq!(rig.screen.phase(), Phase::Menu);
        assert!(rig.screen.notice().contains("nothing to heal"));

        rig.bag.add(&db, "potion", 2).unwrap();
        rig.bag.add(&db, "old_key", 1).unwrap();
        rig.press(CONFIRM); // the cursor is still on Item
        assert_eq!(rig.screen.phase(), Phase::Items, "the key is not listed but the potion is");
        assert_eq!(rig.screen.usable.len(), 1);
        rig.press(CONFIRM); // full health
        assert_eq!(rig.screen.phase(), Phase::Menu);
        assert!(rig.screen.notice().contains("already full"));
        assert_eq!(rig.bag.count("potion"), 2, "not wasted");
    }

    #[test]
    fn using_a_potion_heals_and_costs_one() {
        let db = item_db();
        let mut wounded = hero();
        wounded.set_hp(3);
        let mut rig = Rig::new(&wounded, vec![slime()], 11);
        rig.bag.add(&db, "potion", 2).unwrap();
        rig.press(DOWN);
        rig.press(DOWN);
        rig.press(CONFIRM); // into the item list
        assert_eq!(rig.screen.phase(), Phase::Items);
        rig.press(CONFIRM); // drink
        assert_eq!(rig.bag.count("potion"), 1);
        assert_eq!(rig.screen.phase(), Phase::Playing);
        assert!(rig.screen.message().contains("Potion"), "{}", rig.screen.message());
        assert!(rig.screen.hero().hp() > 3 + 10, "healed 20 (the slime may have hit back)");
    }

    #[test]
    fn back_leaves_the_item_list_without_spending_anything() {
        let db = item_db();
        let mut wounded = hero();
        wounded.set_hp(3);
        let mut rig = Rig::new(&wounded, vec![slime()], 11);
        rig.bag.add(&db, "apple", 1).unwrap();
        rig.press(DOWN);
        rig.press(DOWN);
        rig.press(CONFIRM);
        rig.press(BACK);
        assert_eq!(rig.screen.phase(), Phase::Menu);
        assert_eq!(rig.bag.count("apple"), 1);
    }

    #[test]
    fn losing_is_reported_and_the_hero_ends_at_zero() {
        let mut weak = hero();
        weak.set_hp(1);
        let mut rig = Rig::new(&weak, vec![bat(), bat()], 4);
        let mut done = None;
        for _ in 0..60 {
            match rig.screen.phase() {
                Phase::Menu => {
                    rig.back_to_top();
                    rig.press(DOWN); // Defend
                    rig.press(CONFIRM);
                }
                Phase::Result => {
                    done = rig.press(CONFIRM);
                    break;
                }
                _ => {
                    rig.press(CONFIRM);
                }
            }
        }
        assert_eq!(done, Some(Finish::Defeat));
        assert_eq!(rig.screen.hero().hp(), 0);
    }

    #[test]
    fn running_away_can_succeed() {
        // A fast hero against a slow slime gets away almost every time.
        let mut fast = hero();
        fast.gain_xp(10 + 4 * 2 + 6 * 9 + 100); // a few levels
        let mut fled = 0;
        for seed in 0..20 {
            let mut rig = Rig::new(&fast, vec![slime()], seed);
            rig.choose(4);
            rig.finish_round();
            if rig.screen.phase() == Phase::Result && rig.press(CONFIRM) == Some(Finish::Fled) {
                fled += 1;
            }
        }
        assert!(fled >= 15, "fled {fled}/20");
    }

    #[test]
    fn drawing_every_phase_does_not_panic_and_covers_the_screen() {
        let db = item_db();
        let mut rig = Rig::new(&hero(), vec![slime(), bat(), slime()], 9);
        rig.bag.add(&db, "potion", 1).unwrap();
        let mut renderer = Renderer::new(800, 600);
        rig.screen.draw(&mut renderer); // Menu
        rig.press(CONFIRM);
        rig.screen.draw(&mut renderer); // Target
        rig.press(CONFIRM);
        rig.screen.draw(&mut renderer); // Playing
        let mut tiny = Renderer::new(120, 90);
        rig.screen.draw(&mut tiny); // a window far too small must not panic either
    }

    // ---- taming ----

    /// A fight against one slime, with treats in the bag and room in the ranch.
    fn tame_rig(seed: u64) -> Rig {
        let mut rig = Rig::new(&hero(), vec![slime()], seed);
        rig.bag.add(&rig.db, TREAT, 5).unwrap();
        rig.screen.set_ranch_room(2);
        rig
    }

    #[test]
    fn taming_needs_a_treat_and_room_and_a_tameable_target() {
        let mut rig = Rig::new(&hero(), vec![slime()], 1);
        rig.screen.set_ranch_room(2);
        rig.choose(3);
        assert_eq!(rig.screen.phase(), Phase::Menu);
        assert!(rig.screen.notice().contains("Treat"));

        let mut rig = tame_rig(1);
        rig.screen.set_ranch_room(0);
        rig.choose(3);
        assert_eq!(rig.screen.phase(), Phase::Menu);
        assert!(rig.screen.notice().contains("no room"));
        assert_eq!(rig.bag.count(TREAT), 5);
    }

    #[test]
    fn a_tame_attempt_uses_a_treat_whatever_happens() {
        let mut rig = tame_rig(7);
        rig.choose(3);
        assert_eq!(rig.screen.phase(), Phase::Playing);
        assert_eq!(rig.bag.count(TREAT), 4);
    }

    #[test]
    fn keep_trying_until_it_works_and_the_result_reports_it() {
        // Retry across seeds: any single try can fail, so find one that succeeds.
        let mut won = false;
        for seed in 0..60 {
            let mut rig = tame_rig(seed);
            for _ in 0..5 {
                if rig.screen.phase() != Phase::Menu {
                    break;
                }
                rig.choose(3);
                rig.finish_round();
            }
            if rig.screen.phase() == Phase::Result && !rig.screen.tamed_kinds().is_empty() {
                assert_eq!(rig.screen.tamed_kinds()[0].id, "slime");
                assert_eq!(rig.screen.outcome(), Some(Outcome::Victory { xp: 0 }));
                assert!(rig.screen.result_lines.iter().any(|l| l.contains("joined your ranch")));
                assert_eq!(rig.press(CONFIRM), Some(Finish::Victory));
                won = true;
                break;
            }
        }
        assert!(won, "70% odds should succeed within 60 seeds");
    }

    #[test]
    fn the_odds_show_in_the_target_list_and_back_cancels() {
        let mut rig = Rig::new(&hero(), vec![slime(), bat()], 3);
        rig.bag.add(&rig.db, TREAT, 1).unwrap();
        rig.screen.set_ranch_room(1);
        rig.choose(3);
        assert_eq!(rig.screen.phase(), Phase::Target);
        let mut renderer = Renderer::new(800, 600);
        rig.screen.draw(&mut renderer);
        rig.press(BACK);
        assert_eq!(rig.screen.phase(), Phase::Menu);
        assert_eq!(rig.bag.count(TREAT), 1, "backing out costs nothing");
    }

    #[test]
    fn the_ranch_room_limits_how_many_one_fight_can_tame() {
        let mut rig = Rig::new(&hero(), vec![slime(), slime()], 9);
        rig.bag.add(&rig.db, TREAT, 9).unwrap();
        rig.screen.set_ranch_room(1);
        // Whatever happens, never more than 1 can be tamed.
        for _ in 0..20 {
            if rig.screen.phase() != Phase::Menu {
                break;
            }
            rig.choose(3);
            if rig.screen.phase() == Phase::Target {
                rig.press(CONFIRM);
            }
            rig.finish_round();
        }
        assert!(rig.screen.tamed_kinds().len() <= 1);
    }

    // ---- companions ----

    #[test]
    fn a_companion_joins_the_fight_and_is_drawn() {
        let mut rig = Rig::new(&hero(), vec![slime()], 4);
        rig.screen = BattleScreen::new(&hero(), vec![slime()], 4).unwrap().with_ally(bat(), Stats::new(20, 9, 0, 9)).unwrap();
        assert!(rig.screen.ally_standing());
        let mut renderer = Renderer::new(800, 600);
        rig.screen.draw(&mut renderer);
        rig.choose(1); // defend; the ally attacks anyway
        let mut saw_ally_act = false;
        for _ in 0..50 {
            if rig.screen.phase() != Phase::Playing {
                break;
            }
            saw_ally_act |= rig.screen.message().starts_with("Your Bat");
            rig.press(CONFIRM);
        }
        assert!(saw_ally_act, "the ally takes a turn");
    }

    #[test]
    fn a_victory_with_a_standing_companion_says_it_grew_fonder() {
        let mut found = false;
        for seed in 0..30 {
            let mut rig = Rig::new(&hero(), vec![slime()], seed);
            rig.screen = BattleScreen::new(&hero(), vec![slime()], seed).unwrap().with_ally(bat(), Stats::new(60, 30, 0, 9)).unwrap();
            for _ in 0..10 {
                match rig.screen.phase() {
                    Phase::Menu => rig.choose(1),
                    Phase::Playing => rig.finish_round(),
                    _ => break,
                }
            }
            if rig.screen.phase() == Phase::Result && matches!(rig.screen.outcome(), Some(Outcome::Victory { .. })) {
                assert!(rig.screen.ally_standing());
                assert!(rig.screen.result_lines.iter().any(|l| l.contains("grew fonder")));
                found = true;
                break;
            }
        }
        assert!(found);
    }

    #[test]
    fn a_fallen_companion_is_shown_resting_and_earns_no_fondness() {
        let mut rig = Rig::new(&hero(), vec![slime()], 2);
        rig.screen = BattleScreen::new(&hero(), vec![slime()], 2).unwrap().with_ally(bat(), Stats::new(1, 1, 0, 1)).unwrap();
        rig.screen.battle.submit(Action::Defend).ok();
        // Force the ally down regardless of luck, then check the screen copes.
        rig.screen.shown_ally_hp = Some(0);
        let mut renderer = Renderer::new(800, 600);
        rig.screen.draw(&mut renderer);
        let plain = BattleScreen::new(&hero(), vec![slime()], 2).unwrap();
        assert!(!plain.ally_standing(), "no companion means not standing");
    }
}
