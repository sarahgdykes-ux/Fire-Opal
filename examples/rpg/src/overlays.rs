//! Drawing the dialogue box and the title screen.

use super::*;

/// The dialogue's wrapping for a window `window_width` pixels wide.
pub(crate) fn dialogue_wrap(window_width: f32) -> impl Fn(&str) -> Vec<String> + 'static {
    let max_width = (window_width - 2.0 * BOX_MARGIN - 2.0 * BOX_PADDING).max(16.0);
    move |text| wrap_text(text, max_width, |s| measure_text(s, TEXT_SCALE).0 as f32)
}

pub(crate) fn draw_dialogue(renderer: &mut Renderer, talk: &Conversation) {
    let (w, h) = (renderer.width() as f32, renderer.height() as f32);
    let rect = Rect::from_min_size(
        Vec2::new(BOX_MARGIN, h - BOX_HEIGHT - BOX_MARGIN),
        Vec2::new(w - 2.0 * BOX_MARGIN, BOX_HEIGHT),
    );
    renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
    renderer.draw_rect(rect, Color::WHITE);

    let x = (rect.min.x + BOX_PADDING) as i32;
    let mut y = (rect.min.y + 12.0) as i32;
    renderer.draw_text(x, y, talk.speaker(), Color::new(1.0, 0.85, 0.3, 1.0), TEXT_SCALE);
    y += 28;
    for line in talk.visible_lines() {
        if !line.is_empty() {
            renderer.draw_text(x, y, &line, Color::WHITE, TEXT_SCALE);
        }
        y += LINE_HEIGHT;
    }
    if talk.is_complete() {
        for (i, choice) in talk.choices().iter().enumerate() {
            let selected = i == talk.selected();
            let color = if selected { Color::new(1.0, 0.85, 0.3, 1.0) } else { Color::WHITE };
            let label = format!("{} {}", if selected { ">" } else { " " }, choice.text);
            renderer.draw_text(x + 8, y, &label, color, TEXT_SCALE);
            y += LINE_HEIGHT;
        }
        if talk.choices().is_empty() {
            let (tw, th) = measure_text("E", TEXT_SCALE);
            let (px, py) = (rect.max.x as i32 - tw as i32 - 14, rect.max.y as i32 - th as i32 - 10);
            renderer.draw_text(px, py, "E", Color::new(0.7, 0.7, 0.7, 1.0), TEXT_SCALE);
        }
    }
}

/// The title screen: the game's name, the save slots, and the choices under
/// the slot being looked at.
pub(crate) fn draw_title(renderer: &mut Renderer, title: &TitleScreen) {
    let (w, h) = (renderer.width() as f32, renderer.height() as f32);
    renderer.fill_rect(Rect::from_min_size(Vec2::ZERO, Vec2::new(w, h)), Color::new(0.04, 0.03, 0.1, 1.0));
    let gold = Color::new(1.0, 0.85, 0.3, 1.0);
    let centre = |renderer: &mut Renderer, y: i32, text: &str, color: Color, scale: u32| {
        let half = measure_text(text, scale).0 as i32 / 2;
        renderer.draw_text(w as i32 / 2 - half, y, text, color, scale);
    };
    centre(renderer, 50, "FIRE OPAL", gold, 5);
    centre(renderer, 100, "a farming and monster taming adventure", Color::new(0.8, 0.8, 0.9, 1.0), 1);

    let x = (w / 2.0 - 190.0).max(10.0) as i32;
    let mut y = 150;
    for (i, state) in title.slots().iter().enumerate() {
        let selected = title.slot() == i;
        let label = format!("{} Slot {}   {}", if selected { ">" } else { " " }, i + 1, state.summary());
        let color = match (selected, state) {
            (true, _) => gold,
            (false, SlotState::Empty) => Color::new(0.6, 0.6, 0.65, 1.0),
            (false, _) => Color::WHITE,
        };
        renderer.draw_text(x, y, &label, color, TEXT_SCALE);
        y += LINE_HEIGHT + 4;
        if selected && !title.choices().is_empty() {
            if title.mode() == TitleMode::ConfirmErase {
                renderer.draw_text(x + 24, y, "Erase this save for good?", Color::new(1.0, 0.6, 0.5, 1.0), 1);
                y += 16;
            }
            for (j, choice) in title.choices().iter().enumerate() {
                let on = title.choice() == j;
                let text = format!("{} {choice}", if on { ">" } else { " " });
                renderer.draw_text(x + 24, y, &text, if on { gold } else { Color::WHITE }, TEXT_SCALE);
                y += LINE_HEIGHT;
            }
            y += 6;
        }
    }
    if !title.notice.is_empty() {
        renderer.draw_text(x, y + 10, &title.notice, Color::new(1.0, 0.6, 0.5, 1.0), 1);
    }
    let hint = match title.mode() {
        TitleMode::Slots => "W/S: choose   E: select (an empty slot starts a new game)   M: sound",
        _ => "W/S: choose   E: select   Esc: back",
    };
    centre(renderer, h as i32 - 24, hint, Color::new(0.6, 0.6, 0.6, 1.0), 1);
}
