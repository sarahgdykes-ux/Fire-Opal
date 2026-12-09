//! The pause menu: its pages, drawing, and what its entries do.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Screen {
    Main,
    Items,
    Gear,
    Skills,
    Quests,
}

/// The pause menu: a short main list, and the item list under "Items".
pub(crate) struct Pause {
    pub(crate) screen: Screen,
    pub(crate) main: ListMenu,
    pub(crate) items: ListMenu,
    pub(crate) gear: ListMenu,
    pub(crate) quests: ListMenu,
    pub(crate) notice: String, // result of the last Save / Load, shown at the bottom
}

impl Pause {
    pub(crate) fn new(inventory: &Inventory, active_quests: usize) -> Self {
        Self {
            screen: Screen::Main,
            main: ListMenu::new(PAUSE_ENTRIES.len(), PAUSE_ENTRIES.len()),
            items: ListMenu::new(inventory.len(), ITEM_ROWS),
            gear: ListMenu::new(EquipSlot::ALL.len(), EquipSlot::ALL.len()),
            quests: ListMenu::new(active_quests, QUEST_ROWS),
            notice: String::new(),
        }
    }
}

/// What a keypress in the pause menu asks the game to do (decided while the
/// menu is borrowed, done afterwards).
pub(crate) enum PauseAction {
    Nothing,
    Close,
    Save,
    Load,
    /// Back to the title screen.
    Title,
    /// Open the controls screen.
    Controls,
    /// Use the item in this bag slot.
    Use(usize),
    /// Take off the gear in this slot.
    TakeOff(EquipSlot),
}

pub(crate) fn draw_pause(
    renderer: &mut Renderer,
    pause: &Pause,
    inventory: &Inventory,
    db: &ItemDb,
    hero: &Hero,
    calendar: &Calendar,
    skills: &Skills,
    skill_db: &SkillDb,
    volume: Volume,
    muted: bool,
    quests: (&QuestDb, &QuestLog, &SpeciesDb),
    equipment: &Equipment,
) {
    let (w, h) = (renderer.width() as f32, renderer.height() as f32);
    let (pw, ph) = (440.0_f32.min(w - 20.0), 320.0_f32.min(h - 20.0));
    let rect = Rect::from_min_size(Vec2::new((w - pw) / 2.0, (h - ph) / 2.0), Vec2::new(pw, ph));
    renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
    renderer.draw_rect(rect, Color::WHITE);

    let gold = Color::new(1.0, 0.85, 0.3, 1.0);
    let x = (rect.min.x + BOX_PADDING) as i32;
    let mut y = (rect.min.y + 12.0) as i32;
    match pause.screen {
        Screen::Main => {
            renderer.draw_text(x, y, "Menu", gold, TEXT_SCALE);
            y += 36;
            for (i, entry) in PAUSE_ENTRIES.iter().enumerate() {
                let selected = pause.main.selected() == Some(i);
                let label = format!("{} {entry}", if selected { ">" } else { " " });
                renderer.draw_text(x + 8, y, &label, if selected { gold } else { Color::WHITE }, TEXT_SCALE);
                if i == VOLUME_ENTRY {
                    let bar = Rect::from_min_size(Vec2::new((x + 140) as f32, (y + 4) as f32), Vec2::new(150.0, 10.0));
                    renderer.fill_rect(bar, Color::new(0.2, 0.2, 0.25, 1.0));
                    let fraction = f32::from(volume.level()) / f32::from(Volume::MAX);
                    if fraction > 0.0 {
                        let fill = if muted { Color::new(0.5, 0.5, 0.5, 1.0) } else { Color::new(0.4, 0.7, 1.0, 1.0) };
                        renderer.fill_rect(Rect::from_min_size(bar.min, Vec2::new(bar.size().x * fraction, 10.0)), fill);
                    }
                    renderer.draw_rect(bar, Color::WHITE);
                    let words = if muted { format!("{}% (muted)", volume.percent()) } else { format!("{}%", volume.percent()) };
                    renderer.draw_text(x + 300, y + 3, &words, Color::new(0.8, 0.8, 0.8, 1.0), 1);
                }
                y += LINE_HEIGHT + 4;
            }
            let status = format!(
                "{}  Lv {}  HP {}/{}  XP {}/{}",
                hero.name,
                hero.level(),
                hero.hp(),
                hero.max_hp(),
                hero.xp(),
                hero.xp_to_next()
            );
            renderer.draw_text(x, y + 12, &status, Color::new(0.8, 0.9, 1.0, 1.0), 1);
            let when = format!("{}  {}", calendar.date_text(), calendar.clock_text());
            renderer.draw_text(x, y + 28, &when, Color::new(0.8, 0.9, 1.0, 1.0), 1);
        }
        Screen::Gear => {
            renderer.draw_text(x, y, "Equipment", gold, TEXT_SCALE);
            y += 32;
            let bonus = hero.bonus();
            let stat = |label: &str, total: u32, extra: u32| if extra > 0 { format!("{label} {total} (+{extra})") } else { format!("{label} {total}") };
            let line = format!(
                "{}   {}   {}   {}",
                stat("HP", hero.max_hp(), bonus.max_hp),
                stat("ATK", hero.attack(), bonus.attack),
                stat("DEF", hero.defense(), bonus.defense),
                stat("SPD", hero.speed(), bonus.speed)
            );
            renderer.draw_text(x + 8, y, &line, Color::new(0.8, 0.8, 0.8, 1.0), 1);
            y += 24;
            for (i, slot) in EquipSlot::ALL.iter().enumerate() {
                let selected = pause.gear.selected() == Some(i);
                let item = equipment.get(*slot).and_then(|id| db.get(id));
                let label = match item {
                    Some(d) => format!("{} {}: {}", if selected { ">" } else { " " }, slot.label(), d.name),
                    None => format!("{} {}: (nothing)", if selected { ">" } else { " " }, slot.label()),
                };
                let color = if selected { gold } else if item.is_some() { Color::WHITE } else { Color::new(0.6, 0.6, 0.65, 1.0) };
                renderer.draw_text(x + 8, y, &label, color, TEXT_SCALE);
                y += LINE_HEIGHT;
            }
            if let Some(d) = pause.gear.selected().and_then(|i| EquipSlot::ALL.get(i)).and_then(|s| equipment.get(*s)).and_then(|id| db.get(id)) {
                let mut dy = (rect.max.y - 56.0) as i32;
                if let Some(e) = d.equip {
                    renderer.draw_text(x, dy, &e.bonus.text(), gold, 1);
                    dy += 14;
                }
                renderer.draw_text(x, dy, &d.description, Color::new(0.8, 0.8, 0.8, 1.0), 1);
            }
        }
        Screen::Skills => {
            renderer.draw_text(x, y, "Skills", gold, TEXT_SCALE);
            y += 36;
            for def in skill_db.iter() {
                let level = skills.level(&def.id);
                renderer.draw_text(x + 8, y, &format!("{}  Lv {level}", def.name), Color::WHITE, TEXT_SCALE);
                let (xp_line, fraction) = match skills.progress(&def.id) {
                    Some((xp, need)) => (format!("{xp}/{need} XP"), xp as f32 / need as f32),
                    None => ("MAX".to_string(), 1.0),
                };
                let bar = Rect::from_min_size(Vec2::new((x + 8) as f32, (y + 22) as f32), Vec2::new(160.0, 8.0));
                renderer.fill_rect(bar, Color::new(0.2, 0.2, 0.25, 1.0));
                renderer.fill_rect(
                    Rect::from_min_size(bar.min, Vec2::new((bar.size().x * fraction).max(1.0), 8.0)),
                    Color::new(0.4, 0.8, 0.45, 1.0),
                );
                renderer.draw_rect(bar, Color::WHITE);
                renderer.draw_text(x + 176, y + 21, &xp_line, Color::new(0.8, 0.8, 0.8, 1.0), 1);
                renderer.draw_text(x + 8, y + 36, &def.perk_text(level), Color::new(0.8, 0.9, 1.0, 1.0), 1);
                y += 64;
            }
        }
        Screen::Quests => {
            let (qdb, log, species) = quests;
            let active = log.active();
            renderer.draw_text(x, y, &format!("Quests   {} active, {} done", active.len(), log.done_count()), gold, TEXT_SCALE);
            y += 32;
            if active.is_empty() {
                renderer.draw_text(x + 8, y, "(none yet - talk to people)", Color::WHITE, TEXT_SCALE);
            }
            for i in pause.quests.visible() {
                let name = qdb.get(active[i]).map_or(active[i], |q| q.name.as_str());
                let selected = pause.quests.selected() == Some(i);
                let label = format!("{} {name}", if selected { ">" } else { " " });
                renderer.draw_text(x + 8, y, &label, if selected { gold } else { Color::WHITE }, TEXT_SCALE);
                y += LINE_HEIGHT;
            }
            if let Some(def) = pause.quests.selected().and_then(|i| active.get(i)).and_then(|id| qdb.get(id)) {
                let mut dy = (rect.min.y + 12.0) as i32 + 32 + QUEST_ROWS as i32 * LINE_HEIGHT + 8;
                let max_width = pw - 2.0 * BOX_PADDING;
                for line in wrap_text(&def.description, max_width, |t| measure_text(t, 1).0 as f32) {
                    renderer.draw_text(x, dy, &line, Color::new(0.8, 0.8, 0.8, 1.0), 1);
                    dy += 12;
                }
                dy += 4;
                let progress = log.progress(qdb, &def.id, |item| inventory.count(item));
                for (o, (have, need)) in def.objectives.iter().zip(progress) {
                    let color = if have >= need { Color::new(0.5, 1.0, 0.5, 1.0) } else { Color::WHITE };
                    let line = quests::objective_line(o.kind, &o.target, have, need, db, species);
                    renderer.draw_text(x + 8, dy, &line, color, 1);
                    dy += 14;
                }
                renderer.draw_text(x, dy + 4, &format!("Reward: {}", quests::reward_text(def, db)), gold, 1);
            }
        }
        Screen::Items => {
            let title = format!("Items {}/{}   HP {}/{}", inventory.len(), inventory.capacity(), hero.hp(), hero.max_hp());
            renderer.draw_text(x, y, &title, gold, TEXT_SCALE);
            y += 32;
            if inventory.is_empty() {
                renderer.draw_text(x + 8, y, "(empty)", Color::WHITE, TEXT_SCALE);
            }
            if pause.items.more_above() {
                renderer.draw_text(rect.max.x as i32 - 40, y - 4, "^", Color::WHITE, TEXT_SCALE);
            }
            for i in pause.items.visible() {
                let slot = &inventory.slots()[i];
                let name = db.get(&slot.item).map_or(slot.item.as_str(), |d| d.name.as_str());
                let selected = pause.items.selected() == Some(i);
                let label = format!("{} {name} x{}", if selected { ">" } else { " " }, slot.count);
                renderer.draw_text(x + 8, y, &label, if selected { gold } else { Color::WHITE }, TEXT_SCALE);
                y += LINE_HEIGHT;
            }
            if pause.items.more_below() {
                renderer.draw_text(rect.max.x as i32 - 40, rect.min.y as i32 + 32 + (ITEM_ROWS as i32 - 1) * LINE_HEIGHT, "v", Color::WHITE, TEXT_SCALE);
            }
            if let Some(slot) = pause.items.selected().and_then(|i| inventory.slots().get(i)) {
                if let Some(def) = db.get(&slot.item) {
                    let max_width = pw - 2.0 * BOX_PADDING;
                    let mut dy = (rect.max.y - 56.0) as i32;
                    if let Some(e) = def.equip {
                        renderer.draw_text(x, dy - 14, &format!("{}: {}", e.slot.label(), e.bonus.text()), gold, 1);
                    }
                    for line in wrap_text(&def.description, max_width, |t| measure_text(t, 1).0 as f32) {
                        renderer.draw_text(x, dy, &line, Color::new(0.8, 0.8, 0.8, 1.0), 1);
                        dy += 12;
                    }
                }
            }
        }
    }
    if !pause.notice.is_empty() {
        renderer.draw_text(x, (rect.max.y - 28.0) as i32, &pause.notice, Color::new(0.6, 1.0, 0.6, 1.0), 1);
    }
    let hint = match pause.screen {
        Screen::Main => "W/S: choose   E: select   A/D: volume   Tab: close",
        Screen::Items => "W/S: choose   E: use or wear   Tab: back",
        Screen::Skills => "Tab: back",
        Screen::Gear => "W/S: choose   E: take off   Tab: back",
        Screen::Quests => "W/S: choose   Tab: back",
    };
    renderer.draw_text(x, (rect.max.y - 14.0) as i32, hint, Color::new(0.6, 0.6, 0.6, 1.0), 1);
}

impl RpgGame {
    pub(crate) fn open_pause(&mut self) {
        self.pause = Some(Pause::new(&self.inventory, self.quests.active().len()));
    }

    /// One frame of the pause menu. `back` closes the menu (or leaves the item list).
    pub(crate) fn update_pause(&mut self, confirm: bool, back: bool, up: bool, down: bool) {
        let inventory_len = self.inventory.len();
        let active_quests = self.quests.active().len();
        let action = {
            let Some(pause) = self.pause.as_mut() else {
                return;
            };
            match pause.screen {
                Screen::Main => {
                    if up {
                        pause.main.prev();
                    }
                    if down {
                        pause.main.next();
                    }
                    if back {
                        PauseAction::Close
                    } else if confirm {
                        pause.notice.clear();
                        match pause.main.selected() {
                            Some(0) => {
                                pause.screen = Screen::Items;
                                pause.items.set_len(inventory_len);
                                PauseAction::Nothing
                            }
                            Some(1) => {
                                pause.screen = Screen::Gear;
                                PauseAction::Nothing
                            }
                            Some(2) => {
                                pause.screen = Screen::Skills;
                                PauseAction::Nothing
                            }
                            Some(3) => {
                                pause.screen = Screen::Quests;
                                pause.quests.set_len(active_quests);
                                PauseAction::Nothing
                            }
                            Some(4) => PauseAction::Save,
                            Some(5) => PauseAction::Load,
                            Some(VOLUME_ENTRY) => PauseAction::Nothing,
                            Some(CONTROLS_ENTRY) => PauseAction::Controls,
                            Some(TITLE_ENTRY) => PauseAction::Title,
                            _ => PauseAction::Close,
                        }
                    } else {
                        PauseAction::Nothing
                    }
                }
                Screen::Skills => {
                    if back {
                        pause.screen = Screen::Main;
                    }
                    PauseAction::Nothing
                }
                Screen::Gear => {
                    if up {
                        pause.gear.prev();
                    }
                    if down {
                        pause.gear.next();
                    }
                    if back {
                        pause.screen = Screen::Main;
                        PauseAction::Nothing
                    } else if confirm {
                        pause.notice.clear();
                        pause.gear.selected().and_then(|i| EquipSlot::ALL.get(i)).map_or(PauseAction::Nothing, |s| PauseAction::TakeOff(*s))
                    } else {
                        PauseAction::Nothing
                    }
                }
                Screen::Quests => {
                    if up {
                        pause.quests.prev();
                    }
                    if down {
                        pause.quests.next();
                    }
                    if back {
                        pause.screen = Screen::Main;
                    }
                    PauseAction::Nothing
                }
                Screen::Items => {
                    if up {
                        pause.items.prev();
                    }
                    if down {
                        pause.items.next();
                    }
                    if back {
                        pause.screen = Screen::Main;
                        PauseAction::Nothing
                    } else if confirm {
                        pause.notice.clear();
                        pause.items.selected().map_or(PauseAction::Nothing, PauseAction::Use)
                    } else {
                        PauseAction::Nothing
                    }
                }
            }
        };
        match action {
            PauseAction::Nothing => {}
            PauseAction::Close => self.pause = None,
            PauseAction::Use(slot) => self.use_item(slot),
            PauseAction::TakeOff(slot) => self.take_off(slot),
            PauseAction::Controls => self.controls_screen = Some(ControlsScreen::new()),
            PauseAction::Title => {
                self.pause = None;
                self.show_title();
            }
            PauseAction::Save => {
                let notice = match self.save_game(&self.save_path.clone()) {
                    Ok(()) => "Game saved.".to_string(),
                    Err(e) => e.to_string(),
                };
                if let Some(pause) = self.pause.as_mut() {
                    pause.notice = notice;
                }
            }
            PauseAction::Load => match self.load_game(&self.save_path.clone()) {
                Ok(()) => self.show_toast("Game loaded".to_string()), // loading closes the menu
                Err(e) => {
                    if let Some(pause) = self.pause.as_mut() {
                        pause.notice = e.to_string();
                    }
                }
            },
        }
    }

    /// Uses the item in bag slot `slot` from the menu. Only healing items do
    /// anything, and only when there is health to restore.
    pub(crate) fn use_item(&mut self, slot: usize) {
        let Some(id) = self.inventory.slots().get(slot).map(|s| s.item.clone()) else {
            return;
        };
        let notice = match self.assets.db.get(&id) {
            Some(def) if def.heal > 0 => {
                if self.hero.hp() >= self.hero.max_hp() {
                    "Your health is already full.".to_string()
                } else {
                    self.inventory.remove(&id, 1);
                    let restored = self.hero.heal(def.heal);
                    format!("{} restored {restored} HP.", def.name)
                }
            }
            Some(def) if def.equip.is_some() => {
                let name = def.name.clone();
                match self.equipment.equip(&mut self.inventory, &self.assets.db, &id) {
                    Ok((_, replaced)) => {
                        self.refresh_gear();
                        self.play(Sfx::Pickup);
                        match replaced.and_then(|r| self.assets.db.get(&r).map(|d| d.name.clone())) {
                            Some(old) => format!("Wearing {name}. {old} went back in the bag."),
                            None => format!("Wearing {name}."),
                        }
                    }
                    Err(e) => e.to_string(),
                }
            }
            _ => "That can't be used here.".to_string(),
        };
        let bag_len = self.inventory.len();
        if let Some(pause) = self.pause.as_mut() {
            pause.items.set_len(bag_len);
            pause.notice = notice;
        }
    }

    /// Works out what the worn gear adds and gives it to the hero.
    pub(crate) fn refresh_gear(&mut self) {
        self.hero.set_bonus(self.equipment.bonus(&self.assets.db));
    }

    /// Takes off the gear in `slot` (from the Equipment page).
    pub(crate) fn take_off(&mut self, slot: EquipSlot) {
        let notice = match self.equipment.unequip(&mut self.inventory, &self.assets.db, slot) {
            Ok(item) => {
                self.refresh_gear();
                self.play(Sfx::Pickup);
                let name = self.assets.db.get(&item).map_or(item.as_str(), |d| d.name.as_str());
                format!("Took off {name}.")
            }
            Err(e) => e.to_string(),
        };
        let bag_len = self.inventory.len();
        if let Some(pause) = self.pause.as_mut() {
            pause.items.set_len(bag_len);
            pause.notice = notice;
        }
    }
}
