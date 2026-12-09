//! Rebindable controls: which keys do what. Every action has two key slots,
//! a key can only be in one place at a time, and `Escape` and `Enter` are
//! fixed so a bad binding can never lock the player out of the menus.
//!
//! Keys are named by text ("W", "Up", "Space"); the game maps those names to
//! its input library's key codes, so this stays plain, testable logic.

use std::fmt;

use crate::save::{SaveData, SaveError};

/// Names of every key that can be bound. Matches the engine's key list.
pub const KEY_NAMES: [&str; 45] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "Space", "Enter", "Escape", "Tab", "Backspace", "Left", "Right", "Up", "Down",
];

/// Keys that cannot be rebound and always keep their meaning.
pub const RESERVED: [&str; 2] = ["Escape", "Enter"];

/// Key slots per action.
pub const SLOTS: usize = 2;

/// Something the player can do with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    Interact,
    UseTool,
    Menu,
    Mute,
    Release,
    Companion,
    Tool1,
    Tool2,
    Tool3,
    Tool4,
}

impl Control {
    pub const ALL: [Control; 14] = [
        Control::MoveUp,
        Control::MoveDown,
        Control::MoveLeft,
        Control::MoveRight,
        Control::Interact,
        Control::UseTool,
        Control::Menu,
        Control::Mute,
        Control::Release,
        Control::Companion,
        Control::Tool1,
        Control::Tool2,
        Control::Tool3,
        Control::Tool4,
    ];

    fn index(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }

    /// The name shown on the controls screen.
    pub fn label(self) -> &'static str {
        match self {
            Control::MoveUp => "Move up / menu up",
            Control::MoveDown => "Move down / menu down",
            Control::MoveLeft => "Move left",
            Control::MoveRight => "Move right",
            Control::Interact => "Talk / interact / confirm",
            Control::UseTool => "Use tool / collect",
            Control::Menu => "Open menu",
            Control::Mute => "Mute sound",
            Control::Release => "Release companion",
            Control::Companion => "Set companion",
            Control::Tool1 => "Tool: hoe",
            Control::Tool2 => "Tool: watering can",
            Control::Tool3 => "Tool: seeds",
            Control::Tool4 => "Tool: hand",
        }
    }

    /// The name used in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Control::MoveUp => "move_up",
            Control::MoveDown => "move_down",
            Control::MoveLeft => "move_left",
            Control::MoveRight => "move_right",
            Control::Interact => "interact",
            Control::UseTool => "use_tool",
            Control::Menu => "menu",
            Control::Mute => "mute",
            Control::Release => "release",
            Control::Companion => "companion",
            Control::Tool1 => "tool1",
            Control::Tool2 => "tool2",
            Control::Tool3 => "tool3",
            Control::Tool4 => "tool4",
        }
    }

    fn defaults(self) -> [Option<&'static str>; SLOTS] {
        match self {
            Control::MoveUp => [Some("W"), Some("Up")],
            Control::MoveDown => [Some("S"), Some("Down")],
            Control::MoveLeft => [Some("A"), Some("Left")],
            Control::MoveRight => [Some("D"), Some("Right")],
            Control::Interact => [Some("E"), Some("Space")],
            Control::UseTool => [Some("F"), None],
            Control::Menu => [Some("Tab"), Some("I")],
            Control::Mute => [Some("M"), None],
            Control::Release => [Some("R"), None],
            Control::Companion => [Some("C"), None],
            Control::Tool1 => [Some("1"), None],
            Control::Tool2 => [Some("2"), None],
            Control::Tool3 => [Some("3"), None],
            Control::Tool4 => [Some("4"), None],
        }
    }
}

/// Why a binding change was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlError {
    /// Not a key this game knows.
    UnknownKey(String),
    /// `Escape` and `Enter` can't be rebound.
    Reserved(String),
    /// An action needs at least one key.
    LastKey(Control),
    /// A slot number out of range.
    BadSlot(usize),
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ControlError::UnknownKey(k) => write!(f, "'{k}' is not a key that can be used"),
            ControlError::Reserved(k) => write!(f, "{k} can't be changed"),
            ControlError::LastKey(c) => write!(f, "{} needs at least one key", c.label()),
            ControlError::BadSlot(s) => write!(f, "there is no key slot {s}"),
        }
    }
}

impl std::error::Error for ControlError {}

/// What a successful [`Controls::bind`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bound {
    /// The key was already used here; it moved, and this action/slot took
    /// over the key that was in the slot being set (a swap).
    pub swapped_with: Option<(Control, usize)>,
}

/// The key list that matches `name`, as a `'static` name.
pub fn key_name(name: &str) -> Option<&'static str> {
    KEY_NAMES.iter().copied().find(|k| k.eq_ignore_ascii_case(name))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controls {
    keys: [[Option<&'static str>; SLOTS]; 14],
}

impl Default for Controls {
    fn default() -> Self {
        let mut keys = [[None; SLOTS]; 14];
        for c in Control::ALL {
            keys[c.index()] = c.defaults();
        }
        Self { keys }
    }
}

impl Controls {
    pub fn new() -> Self {
        Self::default()
    }

    /// The keys bound to `control`, one per slot.
    pub fn keys(&self, control: Control) -> [Option<&'static str>; SLOTS] {
        self.keys[control.index()]
    }

    /// Whether `key` is one of `control`'s keys.
    pub fn uses(&self, control: Control, key: &str) -> bool {
        self.keys(control).iter().flatten().any(|k| *k == key)
    }

    /// The action that has `key`, if any.
    pub fn owner(&self, key: &str) -> Option<(Control, usize)> {
        for c in Control::ALL {
            for (slot, k) in self.keys(c).iter().enumerate() {
                if *k == Some(key) {
                    return Some((c, slot));
                }
            }
        }
        None
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Back to the standard keys.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Puts `key` in `slot` of `control`. If the key was in use elsewhere it
    /// moves here and that place gets the key this slot held (a swap), so no
    /// key is ever in two places and nothing is left empty by accident.
    pub fn bind(&mut self, control: Control, slot: usize, key: &str) -> Result<Bound, ControlError> {
        if slot >= SLOTS {
            return Err(ControlError::BadSlot(slot));
        }
        let key = key_name(key).ok_or_else(|| ControlError::UnknownKey(key.to_string()))?;
        if RESERVED.contains(&key) {
            return Err(ControlError::Reserved(key.to_string()));
        }
        let old = self.keys[control.index()][slot];
        if old == Some(key) {
            return Ok(Bound { swapped_with: None });
        }
        let owner = self.owner(key);
        self.keys[control.index()][slot] = Some(key);
        let mut swapped_with = None;
        if let Some((other, other_slot)) = owner {
            // The old key goes to where this key came from; if this slot was
            // empty, that leaves the other place empty, which is only allowed
            // while it still has another key.
            let others = self.keys[other.index()];
            let remaining = others.iter().enumerate().filter(|(s, k)| *s != other_slot && k.is_some()).count();
            if old.is_none() && remaining == 0 {
                self.keys[control.index()][slot] = old;
                return Err(ControlError::LastKey(other));
            }
            self.keys[other.index()][other_slot] = old;
            swapped_with = Some((other, other_slot));
        }
        Ok(Bound { swapped_with })
    }

    /// Empties a slot. An action must keep at least one key.
    pub fn clear(&mut self, control: Control, slot: usize) -> Result<(), ControlError> {
        if slot >= SLOTS {
            return Err(ControlError::BadSlot(slot));
        }
        let bound = self.keys(control).iter().flatten().count();
        if self.keys(control)[slot].is_some() && bound <= 1 {
            return Err(ControlError::LastKey(control));
        }
        self.keys[control.index()][slot] = None;
        Ok(())
    }

    /// The controls as a settings file: `key.<action>.<slot>=<key or none>`.
    pub fn to_save(&self) -> SaveData {
        let mut data = SaveData::new();
        for c in Control::ALL {
            for (slot, k) in self.keys(c).iter().enumerate() {
                // The keys are fixed, valid names, so setting cannot fail.
                let _ = data.set(&format!("key.{}.{}", c.id(), slot + 1), k.unwrap_or("none"));
            }
        }
        data
    }

    /// Reads a settings file written by [`to_save`](Self::to_save). Actions
    /// the file doesn't mention keep their standard keys. A file that names an
    /// unknown or reserved key, uses a key twice or leaves an action without
    /// keys is refused whole.
    pub fn from_save(data: &SaveData) -> Result<Controls, SaveError> {
        let mut controls = Controls::default();
        let mut seen: Vec<&'static str> = Vec::new();
        for c in Control::ALL {
            let mut slots = controls.keys(c);
            let mut mentioned = false;
            for (slot, entry) in slots.iter_mut().enumerate() {
                let name = format!("key.{}.{}", c.id(), slot + 1);
                if let Some(value) = data.get(&name) {
                    mentioned = true;
                    *entry = if value == "none" {
                        None
                    } else {
                        let key = key_name(value).ok_or_else(|| SaveError(format!("{name}: '{value}' is not a key")))?;
                        if RESERVED.contains(&key) {
                            return Err(SaveError(format!("{name}: {key} can't be rebound")));
                        }
                        Some(key)
                    };
                }
            }
            if mentioned {
                controls.keys[c.index()] = slots;
            }
            if controls.keys(c).iter().all(|k| k.is_none()) {
                return Err(SaveError(format!("{} has no keys", c.label())));
            }
        }
        // A file that mentions only some actions can clash with the standard
        // keys of the others, so check the final result.
        for c in Control::ALL {
            for k in controls.keys(c).iter().flatten() {
                if seen.contains(k) {
                    return Err(SaveError(format!("{k} is used twice")));
                }
                seen.push(k);
            }
        }
        Ok(controls)
    }
}

/// How a key reads on screen: single letters and digits as is, others by name.
pub fn key_label(key: Option<&str>) -> String {
    key.map_or_else(|| "-".to_string(), |k| k.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_keys_have_no_clashes_and_every_action_has_a_key() {
        let c = Controls::new();
        let mut seen = Vec::new();
        for control in Control::ALL {
            assert!(c.keys(control)[0].is_some(), "{control:?}");
            for k in c.keys(control).iter().flatten() {
                assert!(KEY_NAMES.contains(k));
                assert!(!RESERVED.contains(k), "{k}");
                assert!(!seen.contains(k), "{k} twice");
                seen.push(*k);
            }
        }
        assert!(c.is_default());
    }

    #[test]
    fn binding_a_free_key_replaces_the_slot() {
        let mut c = Controls::new();
        let r = c.bind(Control::Mute, 0, "n").unwrap();
        assert_eq!(r.swapped_with, None);
        assert_eq!(c.keys(Control::Mute), [Some("N"), None]);
        assert!(c.uses(Control::Mute, "N"));
        assert!(!c.uses(Control::Mute, "M"));
        assert!(!c.is_default());
    }

    #[test]
    fn binding_a_key_in_use_swaps_the_two() {
        let mut c = Controls::new();
        let r = c.bind(Control::UseTool, 0, "M").unwrap();
        assert_eq!(r.swapped_with, Some((Control::Mute, 0)));
        assert_eq!(c.keys(Control::UseTool)[0], Some("M"));
        assert_eq!(c.keys(Control::Mute)[0], Some("F"));
        assert_eq!(c.owner("M"), Some((Control::UseTool, 0)));
        assert_eq!(c.owner("F"), Some((Control::Mute, 0)));
    }

    #[test]
    fn swapping_inside_one_action_flips_its_slots() {
        let mut c = Controls::new();
        c.bind(Control::Menu, 0, "I").unwrap();
        assert_eq!(c.keys(Control::Menu), [Some("I"), Some("Tab")]);
    }

    #[test]
    fn binding_the_same_key_again_changes_nothing() {
        let mut c = Controls::new();
        let before = c.clone();
        assert_eq!(c.bind(Control::Mute, 0, "M").unwrap().swapped_with, None);
        assert_eq!(c, before);
    }

    #[test]
    fn taking_a_key_for_an_empty_slot_cannot_strip_the_other_action() {
        let mut c = Controls::new();
        // Mute's second slot is empty; taking F would leave Use tool empty.
        let before = c.clone();
        assert_eq!(c.bind(Control::Mute, 1, "F"), Err(ControlError::LastKey(Control::UseTool)));
        assert_eq!(c, before);
        // Taking one of two keys is fine and leaves the other action with one.
        let r = c.bind(Control::Mute, 1, "Up").unwrap();
        assert_eq!(r.swapped_with, Some((Control::MoveUp, 1)));
        assert_eq!(c.keys(Control::MoveUp), [Some("W"), None]);
        assert_eq!(c.keys(Control::Mute), [Some("M"), Some("Up")]);
    }

    #[test]
    fn reserved_unknown_and_out_of_range_are_refused() {
        let mut c = Controls::new();
        assert_eq!(c.bind(Control::Mute, 0, "Escape"), Err(ControlError::Reserved("Escape".into())));
        assert_eq!(c.bind(Control::Mute, 0, "enter"), Err(ControlError::Reserved("Enter".into())));
        assert_eq!(c.bind(Control::Mute, 0, "Banana"), Err(ControlError::UnknownKey("Banana".into())));
        assert_eq!(c.bind(Control::Mute, 2, "N"), Err(ControlError::BadSlot(2)));
        assert!(c.is_default());
    }

    #[test]
    fn clearing_keeps_at_least_one_key() {
        let mut c = Controls::new();
        c.clear(Control::MoveUp, 1).unwrap();
        assert_eq!(c.keys(Control::MoveUp), [Some("W"), None]);
        assert_eq!(c.clear(Control::MoveUp, 0), Err(ControlError::LastKey(Control::MoveUp)));
        // Clearing an already empty slot is harmless.
        c.clear(Control::MoveUp, 1).unwrap();
        assert_eq!(c.clear(Control::Mute, 5), Err(ControlError::BadSlot(5)));
    }

    #[test]
    fn reset_restores_the_standard_keys() {
        let mut c = Controls::new();
        c.bind(Control::Tool1, 0, "Z").unwrap();
        c.bind(Control::Menu, 1, "Q").unwrap();
        c.reset();
        assert!(c.is_default());
    }

    #[test]
    fn controls_round_trip_through_a_settings_file() {
        let mut c = Controls::new();
        c.bind(Control::UseTool, 0, "G").unwrap();
        c.bind(Control::Mute, 1, "Up").unwrap();
        c.clear(Control::Menu, 1).unwrap();
        let text = c.to_save().to_text();
        let back = Controls::from_save(&SaveData::from_text(&text).unwrap()).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn an_empty_settings_file_means_the_standard_keys() {
        assert!(Controls::from_save(&SaveData::new()).unwrap().is_default());
    }

    #[test]
    fn a_damaged_settings_file_is_refused() {
        let load = |key: &str, value: &str| {
            let mut d = Controls::new().to_save();
            d.set(key, value).unwrap();
            Controls::from_save(&d)
        };
        assert!(load("key.mute.1", "Banana").is_err());
        assert!(load("key.mute.1", "Escape").is_err());
        assert!(load("key.mute.1", "F").is_err(), "F is also Use tool");
        assert!(load("key.mute.1", "none").is_err(), "Mute would have no key");
        assert!(load("key.mute.1", "n").is_ok());
        // Only some actions mentioned, clashing with a standard key.
        let mut d = SaveData::new();
        d.set("key.mute.1", "F").unwrap();
        assert!(Controls::from_save(&d).is_err());
    }

    #[test]
    fn key_names_match_without_regard_to_case_and_are_unique() {
        assert_eq!(key_name("space"), Some("Space"));
        assert_eq!(key_name("w"), Some("W"));
        assert_eq!(key_name("nope"), None);
        for (i, a) in KEY_NAMES.iter().enumerate() {
            assert!(!KEY_NAMES[i + 1..].contains(a), "{a} listed twice");
        }
    }

    #[test]
    fn every_action_has_a_distinct_id() {
        for (i, a) in Control::ALL.iter().enumerate() {
            for b in &Control::ALL[i + 1..] {
                assert_ne!(a.id(), b.id());
            }
        }
    }
}
