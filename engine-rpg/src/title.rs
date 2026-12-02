//! The title screen: a few save slots, each empty, in use or damaged, and the
//! little menu that picks between starting, continuing and erasing. Pure
//! logic: it knows nothing about drawing, keys or where saves live.

use crate::menu::ListMenu;
use crate::save::SaveData;
use std::path::Path;

/// What a used slot shows, read from its save without loading the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotInfo {
    pub level: u32,
    /// The in-game day, counting from 1.
    pub day: u32,
    pub gold: u32,
    pub map: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotState {
    Empty,
    Used(SlotInfo),
    /// A save file is there but can't be read.
    Damaged,
}

impl SlotState {
    /// Summarises save data. Saves from before levels, the calendar or gold
    /// existed still count as used.
    pub fn from_save(data: &SaveData) -> SlotState {
        fn number(data: &SaveData, key: &str, default: u32) -> Option<u32> {
            match data.get(key) {
                None => Some(default),
                Some(_) => data.require_u32(key).ok(),
            }
        }
        let (Some(map), Some(level), Some(day), Some(gold)) = (
            data.get("map").filter(|m| !m.is_empty()),
            number(data, "hero.level", 1),
            number(data, "calendar.day", 0),
            number(data, "gold", 0),
        ) else {
            return SlotState::Damaged;
        };
        SlotState::Used(SlotInfo { level, day: day.saturating_add(1), gold, map: map.to_string() })
    }

    /// Looks at the save file at `path`: no file is an empty slot.
    pub fn from_file(path: impl AsRef<Path>) -> SlotState {
        let path = path.as_ref();
        if !path.exists() {
            return SlotState::Empty;
        }
        match SaveData::load_from_file(path) {
            Ok(data) => SlotState::from_save(&data),
            Err(_) => SlotState::Damaged,
        }
    }

    /// One line for the slot list.
    pub fn summary(&self) -> String {
        match self {
            SlotState::Empty => "Empty".to_string(),
            SlotState::Damaged => "Damaged save".to_string(),
            SlotState::Used(i) => {
                let mut map = i.map.clone();
                if let Some(first) = map.get(0..1) {
                    map = first.to_uppercase() + &map[1..];
                }
                format!("Lv {}  Day {}  {} gold  {map}", i.level, i.day, i.gold)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleMode {
    /// Choosing a slot.
    Slots,
    /// Choosing what to do with a slot that is in use.
    Actions,
    /// "Really erase?"
    ConfirmErase,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TitleKeys {
    pub confirm: bool,
    pub back: bool,
    pub up: bool,
    pub down: bool,
}

/// What the game has to do after a keypress on the title screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleAction {
    Nothing,
    /// Start a new game in this (empty) slot.
    New(usize),
    /// Load the game in this slot.
    Continue(usize),
    /// Delete the save in this slot (then call [`TitleScreen::set_slot`]).
    Erase(usize),
}

const CONTINUE: &str = "Continue";
const ERASE: &str = "Erase";
const BACK: &str = "Back";
const NO: &str = "No, keep it";
const YES: &str = "Yes, erase it";

#[derive(Debug, Clone)]
pub struct TitleScreen {
    slots: Vec<SlotState>,
    mode: TitleMode,
    slot_menu: ListMenu,
    choices: Vec<&'static str>,
    choice_menu: ListMenu,
    /// A message under the list, e.g. why a load failed.
    pub notice: String,
}

impl TitleScreen {
    pub fn new(slots: Vec<SlotState>) -> Self {
        let len = slots.len();
        Self {
            slots,
            mode: TitleMode::Slots,
            slot_menu: ListMenu::new(len, len.max(1)),
            choices: Vec::new(),
            choice_menu: ListMenu::new(0, 3),
            notice: String::new(),
        }
    }

    pub fn mode(&self) -> TitleMode {
        self.mode
    }

    pub fn slots(&self) -> &[SlotState] {
        &self.slots
    }

    /// The highlighted slot.
    pub fn slot(&self) -> usize {
        self.slot_menu.selected().unwrap_or(0)
    }

    /// The choices under the chosen slot (empty while choosing a slot).
    pub fn choices(&self) -> &[&'static str] {
        &self.choices
    }

    pub fn choice(&self) -> usize {
        self.choice_menu.selected().unwrap_or(0)
    }

    /// Records what is now in a slot (after erasing it, say) and goes back
    /// to the slot list.
    pub fn set_slot(&mut self, slot: usize, state: SlotState) {
        if let Some(s) = self.slots.get_mut(slot) {
            *s = state;
        }
        self.show_slots();
    }

    fn show_slots(&mut self) {
        self.mode = TitleMode::Slots;
        self.choices.clear();
    }

    fn show_choices(&mut self, mode: TitleMode, choices: Vec<&'static str>) {
        self.mode = mode;
        self.choice_menu = ListMenu::new(choices.len(), choices.len().max(1));
        self.choices = choices;
    }

    pub fn update(&mut self, keys: TitleKeys) -> TitleAction {
        if self.slots.is_empty() {
            return TitleAction::Nothing;
        }
        let slot = self.slot();
        match self.mode {
            TitleMode::Slots => {
                if keys.up {
                    self.slot_menu.prev();
                }
                if keys.down {
                    self.slot_menu.next();
                }
                if keys.confirm {
                    self.notice.clear();
                    let slot = self.slot();
                    match self.slots[slot] {
                        SlotState::Empty => return TitleAction::New(slot),
                        SlotState::Used(_) => self.show_choices(TitleMode::Actions, vec![CONTINUE, ERASE, BACK]),
                        SlotState::Damaged => self.show_choices(TitleMode::Actions, vec![ERASE, BACK]),
                    }
                }
            }
            TitleMode::Actions => {
                if keys.up {
                    self.choice_menu.prev();
                }
                if keys.down {
                    self.choice_menu.next();
                }
                if keys.back {
                    self.show_slots();
                } else if keys.confirm {
                    match self.choices[self.choice()] {
                        CONTINUE => return TitleAction::Continue(slot),
                        ERASE => self.show_choices(TitleMode::ConfirmErase, vec![NO, YES]),
                        _ => self.show_slots(),
                    }
                }
            }
            TitleMode::ConfirmErase => {
                if keys.up {
                    self.choice_menu.prev();
                }
                if keys.down {
                    self.choice_menu.next();
                }
                if keys.back {
                    self.show_slots();
                } else if keys.confirm {
                    if self.choices[self.choice()] == YES {
                        return TitleAction::Erase(slot);
                    }
                    self.show_slots();
                }
            }
        }
        TitleAction::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn used() -> SlotState {
        SlotState::Used(SlotInfo { level: 3, day: 5, gold: 120, map: "forest".into() })
    }

    fn press(t: &mut TitleScreen, confirm: bool, back: bool, up: bool, down: bool) -> TitleAction {
        t.update(TitleKeys { confirm, back, up, down })
    }

    const OK: (bool, bool, bool, bool) = (true, false, false, false);
    const DOWN: (bool, bool, bool, bool) = (false, false, false, true);
    const BACKK: (bool, bool, bool, bool) = (false, true, false, false);

    fn go(t: &mut TitleScreen, k: (bool, bool, bool, bool)) -> TitleAction {
        press(t, k.0, k.1, k.2, k.3)
    }

    #[test]
    fn an_empty_slot_starts_a_new_game() {
        let mut t = TitleScreen::new(vec![SlotState::Empty, used()]);
        assert_eq!(go(&mut t, OK), TitleAction::New(0));
    }

    #[test]
    fn a_used_slot_offers_continue_erase_back() {
        let mut t = TitleScreen::new(vec![used()]);
        assert_eq!(go(&mut t, OK), TitleAction::Nothing);
        assert_eq!(t.mode(), TitleMode::Actions);
        assert_eq!(t.choices(), ["Continue", "Erase", "Back"]);
        assert_eq!(go(&mut t, OK), TitleAction::Continue(0));
    }

    #[test]
    fn a_damaged_slot_can_only_be_erased() {
        let mut t = TitleScreen::new(vec![SlotState::Damaged]);
        go(&mut t, OK);
        assert_eq!(t.choices(), ["Erase", "Back"]);
    }

    #[test]
    fn erasing_asks_first_and_defaults_to_no() {
        let mut t = TitleScreen::new(vec![used(), SlotState::Empty]);
        go(&mut t, OK);
        go(&mut t, DOWN); // Erase
        assert_eq!(go(&mut t, OK), TitleAction::Nothing);
        assert_eq!(t.mode(), TitleMode::ConfirmErase);
        assert_eq!(t.choice(), 0, "the safe answer is highlighted");
        assert_eq!(go(&mut t, OK), TitleAction::Nothing); // No
        assert_eq!(t.mode(), TitleMode::Slots);
        assert_eq!(t.slots()[0], used());

        go(&mut t, OK);
        go(&mut t, DOWN);
        go(&mut t, OK);
        go(&mut t, DOWN); // Yes
        assert_eq!(go(&mut t, OK), TitleAction::Erase(0));
        t.set_slot(0, SlotState::Empty);
        assert_eq!(t.slots()[0], SlotState::Empty);
        assert_eq!(t.mode(), TitleMode::Slots);
    }

    #[test]
    fn back_steps_out_one_level() {
        let mut t = TitleScreen::new(vec![used()]);
        go(&mut t, OK);
        go(&mut t, BACKK);
        assert_eq!(t.mode(), TitleMode::Slots);
        go(&mut t, OK);
        go(&mut t, DOWN);
        go(&mut t, OK); // erase question
        go(&mut t, BACKK);
        assert_eq!(t.mode(), TitleMode::Slots, "backing out of the question changes nothing");
        assert_eq!(t.slots()[0], used());
    }

    #[test]
    fn the_cursor_moves_between_slots() {
        let mut t = TitleScreen::new(vec![SlotState::Empty, SlotState::Empty, SlotState::Empty]);
        go(&mut t, DOWN);
        go(&mut t, DOWN);
        assert_eq!(t.slot(), 2);
        assert_eq!(go(&mut t, OK), TitleAction::New(2));
    }

    #[test]
    fn a_screen_with_no_slots_does_nothing() {
        let mut t = TitleScreen::new(vec![]);
        assert_eq!(go(&mut t, OK), TitleAction::Nothing);
    }

    #[test]
    fn slots_are_summarised_from_their_saves() {
        let mut data = SaveData::new();
        data.set("map", "forest").unwrap();
        data.set("hero.level", 4).unwrap();
        data.set("calendar.day", 6).unwrap();
        data.set("gold", 75).unwrap();
        let state = SlotState::from_save(&data);
        assert_eq!(state.summary(), "Lv 4  Day 7  75 gold  Forest");
    }

    #[test]
    fn old_saves_missing_newer_parts_still_count_as_used() {
        let mut data = SaveData::new();
        data.set("map", "village").unwrap();
        assert_eq!(
            SlotState::from_save(&data),
            SlotState::Used(SlotInfo { level: 1, day: 1, gold: 0, map: "village".into() })
        );
    }

    #[test]
    fn saves_with_no_map_or_bad_numbers_are_damaged() {
        assert_eq!(SlotState::from_save(&SaveData::new()), SlotState::Damaged);
        let mut data = SaveData::new();
        data.set("map", "village").unwrap();
        data.set("gold", "lots").unwrap();
        assert_eq!(SlotState::from_save(&data), SlotState::Damaged);
    }

    #[test]
    fn files_are_empty_used_or_damaged() {
        let dir = std::env::temp_dir().join(format!("fire_opal_title_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("slot.txt");
        assert_eq!(SlotState::from_file(&path), SlotState::Empty);
        let mut data = SaveData::new();
        data.set("map", "cabin").unwrap();
        data.save_to_file(&path).unwrap();
        assert!(matches!(SlotState::from_file(&path), SlotState::Used(_)));
        std::fs::write(&path, "not a save").unwrap();
        assert_eq!(SlotState::from_file(&path), SlotState::Damaged);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
