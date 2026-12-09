//! Connects the rebindable control names (`engine_rpg::Controls`) to the
//! engine's real keys.

use engine_input::{KeyCode, Keyboard};
use engine_rpg::{Control, Controls, KEY_NAMES};

/// The engine key for a control-key name such as "W" or "Space".
pub fn code(name: &str) -> Option<KeyCode> {
    Some(match name {
        "1" => KeyCode::Key1,
        "2" => KeyCode::Key2,
        "3" => KeyCode::Key3,
        "4" => KeyCode::Key4,
        "5" => KeyCode::Key5,
        "6" => KeyCode::Key6,
        "7" => KeyCode::Key7,
        "8" => KeyCode::Key8,
        "9" => KeyCode::Key9,
        "0" => KeyCode::Key0,
        "A" => KeyCode::A,
        "B" => KeyCode::B,
        "C" => KeyCode::C,
        "D" => KeyCode::D,
        "E" => KeyCode::E,
        "F" => KeyCode::F,
        "G" => KeyCode::G,
        "H" => KeyCode::H,
        "I" => KeyCode::I,
        "J" => KeyCode::J,
        "K" => KeyCode::K,
        "L" => KeyCode::L,
        "M" => KeyCode::M,
        "N" => KeyCode::N,
        "O" => KeyCode::O,
        "P" => KeyCode::P,
        "Q" => KeyCode::Q,
        "R" => KeyCode::R,
        "S" => KeyCode::S,
        "T" => KeyCode::T,
        "U" => KeyCode::U,
        "V" => KeyCode::V,
        "W" => KeyCode::W,
        "X" => KeyCode::X,
        "Y" => KeyCode::Y,
        "Z" => KeyCode::Z,
        "Space" => KeyCode::Space,
        "Enter" => KeyCode::Enter,
        "Escape" => KeyCode::Escape,
        "Tab" => KeyCode::Tab,
        "Backspace" => KeyCode::Backspace,
        "Left" => KeyCode::Left,
        "Right" => KeyCode::Right,
        "Up" => KeyCode::Up,
        "Down" => KeyCode::Down,
        _ => return None,
    })
}

/// The first key that went down this frame, by name (`Escape` included).
pub fn pressed_key(keyboard: &Keyboard) -> Option<&'static str> {
    KEY_NAMES.iter().copied().find(|name| code(name).is_some_and(|k| keyboard.is_just_pressed(k)))
}

/// Whether any key of `control` went down this frame.
pub fn just_pressed(keyboard: &Keyboard, controls: &Controls, control: Control) -> bool {
    controls.keys(control).iter().flatten().any(|name| code(name).is_some_and(|k| keyboard.is_just_pressed(k)))
}

/// Whether any key of `control` is held down.
pub fn held(keyboard: &Keyboard, controls: &Controls, control: Control) -> bool {
    controls.keys(control).iter().flatten().any(|name| code(name).is_some_and(|k| keyboard.is_pressed(k)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bindable_key_name_maps_to_its_own_engine_key() {
        let mut seen = Vec::new();
        for name in KEY_NAMES {
            let key = code(name).unwrap_or_else(|| panic!("{name} has no engine key"));
            assert!(!seen.contains(&key), "{name} shares a key");
            seen.push(key);
        }
        assert_eq!(code("Banana"), None);
    }

    #[test]
    fn bound_keys_are_read_from_the_keyboard() {
        let mut controls = Controls::new();
        let mut kb = Keyboard::new();
        kb.press(KeyCode::F);
        assert!(just_pressed(&kb, &controls, Control::UseTool));
        assert!(held(&kb, &controls, Control::UseTool));
        assert!(!just_pressed(&kb, &controls, Control::Mute));
        controls.bind(Control::UseTool, 0, "G").unwrap();
        assert!(!just_pressed(&kb, &controls, Control::UseTool), "F no longer uses the tool");
        kb.press(KeyCode::G);
        assert!(just_pressed(&kb, &controls, Control::UseTool));
        kb.update();
        assert!(!just_pressed(&kb, &controls, Control::UseTool));
        assert!(held(&kb, &controls, Control::UseTool));
    }

    #[test]
    fn the_pressed_key_is_reported_by_name() {
        let mut kb = Keyboard::new();
        assert_eq!(pressed_key(&kb), None);
        kb.press(KeyCode::Space);
        assert_eq!(pressed_key(&kb), Some("Space"));
        kb.update();
        assert_eq!(pressed_key(&kb), None);
    }
}
