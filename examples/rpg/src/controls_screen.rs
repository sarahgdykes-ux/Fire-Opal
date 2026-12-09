//! The controls screen: every action with its two keys. Pick a row, pick a
//! slot, press Enter and then the new key. The rules are
//! `engine_rpg::Controls`.

use engine_core::{Color, Rect, Vec2};
use engine_graphics::Renderer;
use engine_rpg::{Control, Controls, ListMenu};

const ROWS: usize = 9;
const TEXT: u32 = 2;
const GOLD: Color = Color { r: 1.0, g: 0.85, b: 0.3, a: 1.0 };
/// The last row resets everything.
const RESET_ROW: usize = Control::ALL.len();

#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    pub confirm: bool,
    /// Leaves the screen (the menu key or Escape).
    pub back: bool,
    /// Escape itself, which cancels a key capture.
    pub escape: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    /// The first key that went down this frame, by name.
    pub pressed: Option<&'static str>,
}

/// What one frame of the screen did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub leave: bool,
    /// The controls changed and should be saved.
    pub changed: bool,
}

pub struct ControlsScreen {
    list: ListMenu,
    slot: usize,
    capturing: bool,
    notice: String,
    notice_is_error: bool,
}

impl ControlsScreen {
    pub fn new() -> Self {
        Self { list: ListMenu::new(RESET_ROW + 1, ROWS), slot: 0, capturing: false, notice: String::new(), notice_is_error: false }
    }

    /// While true, the next key pressed becomes the binding, so the game must
    /// not treat it as anything else.
    pub fn is_capturing(&self) -> bool {
        self.capturing
    }

    #[cfg(test)]
    pub fn notice(&self) -> &str {
        &self.notice
    }

    fn say(&mut self, text: String, error: bool) {
        self.notice = text;
        self.notice_is_error = error;
    }

    fn chosen(&self) -> Option<Control> {
        self.list.selected().and_then(|i| Control::ALL.get(i).copied())
    }

    pub fn update(&mut self, keys: Keys, controls: &mut Controls) -> Frame {
        let mut frame = Frame::default();
        if self.capturing {
            if keys.escape {
                self.capturing = false;
                self.say("Cancelled.".to_string(), false);
            } else if let (Some(key), Some(control)) = (keys.pressed, self.chosen()) {
                self.capturing = false;
                match controls.bind(control, self.slot, key) {
                    Ok(bound) => {
                        frame.changed = true;
                        let text = match bound.swapped_with {
                            Some((other, _)) => format!("{key} is now {}. {} took the old key.", control.label(), other.label()),
                            None => format!("{key} is now {}.", control.label()),
                        };
                        self.say(text, false);
                    }
                    Err(e) => self.say(e.to_string(), true),
                }
            }
            return frame;
        }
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
        if keys.left || keys.right {
            self.slot = 1 - self.slot.min(1);
        }
        if keys.confirm {
            match self.chosen() {
                Some(control) => {
                    self.capturing = true;
                    self.say(format!("Press the new key for {}  (Esc cancels)", control.label()), false);
                }
                None if self.list.selected() == Some(RESET_ROW) => {
                    controls.reset();
                    frame.changed = true;
                    self.say("Controls reset to the standard keys.".to_string(), false);
                }
                None => {}
            }
        } else if keys.pressed == Some("Backspace") {
            if let Some(control) = self.chosen() {
                match controls.clear(control, self.slot) {
                    Ok(()) => {
                        frame.changed = true;
                        self.say("Key removed.".to_string(), false);
                    }
                    Err(e) => self.say(e.to_string(), true),
                }
            }
        }
        frame
    }

    pub fn draw(&self, renderer: &mut Renderer, controls: &Controls) {
        let (w, h) = (renderer.width() as f32, renderer.height() as f32);
        let (pw, ph) = (560.0_f32.min(w - 20.0), 340.0_f32.min(h - 20.0));
        let rect = Rect::from_min_size(Vec2::new((w - pw) / 2.0, (h - ph) / 2.0), Vec2::new(pw, ph));
        renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
        renderer.draw_rect(rect, Color::WHITE);
        let x = (rect.min.x + 14.0) as i32;
        let mut y = (rect.min.y + 12.0) as i32;
        renderer.draw_text(x, y, "Controls", GOLD, TEXT);
        renderer.draw_text(x + 300, y + 4, "Key 1", Color::new(0.7, 0.7, 0.75, 1.0), 1);
        renderer.draw_text(x + 400, y + 4, "Key 2", Color::new(0.7, 0.7, 0.75, 1.0), 1);
        y += 32;
        for i in self.list.visible() {
            let selected = self.list.selected() == Some(i);
            let colour = if selected { GOLD } else { Color::WHITE };
            let marker = if selected { ">" } else { " " };
            if let Some(control) = Control::ALL.get(i) {
                renderer.draw_text(x + 8, y, &format!("{marker} {}", control.label()), colour, 1);
                for (slot, key) in controls.keys(*control).iter().enumerate() {
                    let sx = x + 300 + slot as i32 * 100;
                    let here = selected && self.slot == slot;
                    let text = match (here && self.capturing, key) {
                        (true, _) => "...".to_string(),
                        (false, Some(k)) => (*k).to_string(),
                        (false, None) => "-".to_string(),
                    };
                    if here {
                        renderer.fill_rect(Rect::from_min_size(Vec2::new((sx - 4) as f32, (y - 3) as f32), Vec2::new(86.0, 18.0)), Color::new(0.25, 0.25, 0.4, 1.0));
                    }
                    renderer.draw_text(sx, y, &text, if here { GOLD } else { Color::new(0.8, 0.9, 1.0, 1.0) }, 1);
                }
            } else {
                renderer.draw_text(x + 8, y, &format!("{marker} Reset to standard keys"), colour, 1);
            }
            y += 22;
        }
        if self.list.more_below() {
            renderer.draw_text(x + 8, y - 4, "...", Color::new(0.6, 0.6, 0.6, 1.0), 1);
        }
        if !self.notice.is_empty() {
            let colour = if self.notice_is_error { Color::new(1.0, 0.6, 0.6, 1.0) } else { Color::new(0.6, 1.0, 0.6, 1.0) };
            renderer.draw_text(x, rect.max.y as i32 - 48, &self.notice, colour, 1);
        }
        renderer.draw_text(x, rect.max.y as i32 - 32, "Up/Down: choose  Left/Right: key slot  Enter: change", Color::new(0.6, 0.6, 0.6, 1.0), 1);
        renderer.draw_text(x, rect.max.y as i32 - 18, "Backspace: remove key  Esc: back  (Esc and Enter can't be changed)", Color::new(0.6, 0.6, 0.6, 1.0), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(screen: &mut ControlsScreen, controls: &mut Controls, f: impl FnOnce(&mut Keys)) -> Frame {
        let mut keys = Keys::default();
        f(&mut keys);
        screen.update(keys, controls)
    }

    fn select(screen: &mut ControlsScreen, controls: &mut Controls, control: Control) {
        let index = Control::ALL.iter().position(|c| *c == control).unwrap();
        for _ in 0..index {
            press(screen, controls, |k| k.down = true);
        }
    }

    #[test]
    fn choosing_a_row_and_pressing_a_key_rebinds_it() {
        let (mut screen, mut controls) = (ControlsScreen::new(), Controls::new());
        select(&mut screen, &mut controls, Control::Mute);
        assert!(!press(&mut screen, &mut controls, |k| k.confirm = true).changed);
        assert!(screen.is_capturing());
        let frame = press(&mut screen, &mut controls, |k| k.pressed = Some("N"));
        assert!(frame.changed && !screen.is_capturing());
        assert_eq!(controls.keys(Control::Mute)[0], Some("N"));
        assert!(screen.notice().contains("N is now Mute"), "{}", screen.notice());
    }

    #[test]
    fn the_second_slot_can_be_chosen_with_left_and_right() {
        let (mut screen, mut controls) = (ControlsScreen::new(), Controls::new());
        select(&mut screen, &mut controls, Control::Mute);
        press(&mut screen, &mut controls, |k| k.right = true);
        press(&mut screen, &mut controls, |k| k.confirm = true);
        press(&mut screen, &mut controls, |k| k.pressed = Some("N"));
        assert_eq!(controls.keys(Control::Mute), [Some("M"), Some("N")]);
        press(&mut screen, &mut controls, |k| k.left = true);
        press(&mut screen, &mut controls, |k| k.confirm = true);
        press(&mut screen, &mut controls, |k| k.pressed = Some("B"));
        assert_eq!(controls.keys(Control::Mute), [Some("B"), Some("N")]);
    }

    #[test]
    fn escape_cancels_a_capture_and_enter_is_refused() {
        let (mut screen, mut controls) = (ControlsScreen::new(), Controls::new());
        press(&mut screen, &mut controls, |k| k.confirm = true);
        let frame = press(&mut screen, &mut controls, |k| k.escape = true);
        assert!(!frame.changed && !frame.leave && !screen.is_capturing());
        assert!(controls.is_default());
        press(&mut screen, &mut controls, |k| k.confirm = true);
        let frame = press(&mut screen, &mut controls, |k| k.pressed = Some("Enter"));
        assert!(!frame.changed && !screen.is_capturing());
        assert!(screen.notice().contains("can't be changed"), "{}", screen.notice());
        assert!(controls.is_default());
    }

    #[test]
    fn using_a_key_twice_swaps_and_says_so() {
        let (mut screen, mut controls) = (ControlsScreen::new(), Controls::new());
        select(&mut screen, &mut controls, Control::UseTool);
        press(&mut screen, &mut controls, |k| k.confirm = true);
        press(&mut screen, &mut controls, |k| k.pressed = Some("M"));
        assert_eq!(controls.keys(Control::UseTool)[0], Some("M"));
        assert_eq!(controls.keys(Control::Mute)[0], Some("F"));
        assert!(screen.notice().contains("Mute sound took the old key"), "{}", screen.notice());
    }

    #[test]
    fn backspace_removes_a_key_but_never_the_last() {
        let (mut screen, mut controls) = (ControlsScreen::new(), Controls::new());
        press(&mut screen, &mut controls, |k| k.right = true);
        assert!(press(&mut screen, &mut controls, |k| k.pressed = Some("Backspace")).changed);
        assert_eq!(controls.keys(Control::MoveUp), [Some("W"), None]);
        press(&mut screen, &mut controls, |k| k.left = true);
        let frame = press(&mut screen, &mut controls, |k| k.pressed = Some("Backspace"));
        assert!(!frame.changed);
        assert!(screen.notice().contains("at least one key"), "{}", screen.notice());
    }

    #[test]
    fn the_last_row_resets_and_back_leaves() {
        let (mut screen, mut controls) = (ControlsScreen::new(), Controls::new());
        controls.bind(Control::Tool1, 0, "Z").unwrap();
        press(&mut screen, &mut controls, |k| k.up = true); // wraps to the reset row
        assert!(press(&mut screen, &mut controls, |k| k.confirm = true).changed);
        assert!(controls.is_default() && !screen.is_capturing());
        assert!(press(&mut screen, &mut controls, |k| k.back = true).leave);
    }

    #[test]
    fn drawing_every_row_is_fine() {
        let mut controls = Controls::new();
        let mut screen = ControlsScreen::new();
        let mut renderer = Renderer::new(800, 600);
        for _ in 0..=Control::ALL.len() {
            renderer.set_clear_color(Color::BLACK);
            renderer.clear();
            screen.draw(&mut renderer, &controls);
            let lit = (0..600).flat_map(|y| (0..800).map(move |x| (x, y))).filter(|&(x, y)| renderer.framebuffer().get_pixel(x, y) != Some(Color::BLACK)).count();
            assert!(lit > 8000, "lit pixels: {lit}");
            press(&mut screen, &mut controls, |k| k.down = true);
        }
        press(&mut screen, &mut controls, |k| k.confirm = true);
        screen.draw(&mut renderer, &controls);
    }
}
