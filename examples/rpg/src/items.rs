//! The game's items and their icons (drawn in code, like the other art).

use engine::{SpriteSheet, Texture};
use engine_core::Color;
use engine_rpg::{ItemDb, ItemDef};

pub fn item_db() -> ItemDb {
    ItemDb::new(vec![
        ItemDef::new("apple", "Apple", "A crisp red apple.").with_max_stack(9).with_icon(0).with_heal(5),
        ItemDef::new("potion", "Potion", "Smells faintly of mint.").with_max_stack(5).with_icon(1).with_heal(20),
        ItemDef::new("old_key", "Old Key", "Opens something, somewhere.").with_max_stack(1).with_icon(2),
    ])
    .expect("the item definitions are valid")
}

const ICON: u32 = 16;

fn put(tex: &mut Texture, icon: u32, x: i32, y: i32, w: i32, h: i32, color: Color) {
    for yy in y..y + h {
        for xx in x..x + w {
            if (0..ICON as i32).contains(&xx) && (0..ICON as i32).contains(&yy) {
                tex.set_pixel(icon * ICON + xx as u32, yy as u32, color);
            }
        }
    }
}

/// A sheet of 16x16 icons, in the order of the items' `icon` numbers.
pub fn make_item_sheet() -> SpriteSheet {
    let mut tex = Texture::new(ICON * 3, ICON);

    // 0: apple
    let red = Color::new(0.85, 0.15, 0.15, 1.0);
    put(&mut tex, 0, 4, 5, 8, 8, red);
    put(&mut tex, 0, 5, 4, 6, 10, red);
    put(&mut tex, 0, 5, 5, 2, 2, Color::new(1.0, 0.6, 0.6, 1.0)); // shine
    put(&mut tex, 0, 8, 2, 1, 3, Color::new(0.4, 0.25, 0.1, 1.0)); // stem
    put(&mut tex, 0, 9, 2, 3, 2, Color::new(0.2, 0.65, 0.2, 1.0)); // leaf

    // 1: potion
    let glass = Color::new(0.75, 0.85, 0.95, 1.0);
    let liquid = Color::new(0.65, 0.2, 0.85, 1.0);
    put(&mut tex, 1, 6, 2, 4, 3, Color::new(0.55, 0.35, 0.15, 1.0)); // cork
    put(&mut tex, 1, 7, 5, 2, 2, glass); // neck
    put(&mut tex, 1, 4, 7, 8, 7, glass); // body
    put(&mut tex, 1, 5, 9, 6, 4, liquid);

    // 2: key
    let gold = Color::new(0.95, 0.8, 0.2, 1.0);
    put(&mut tex, 2, 3, 3, 5, 5, gold); // bow
    put(&mut tex, 2, 4, 4, 3, 3, Color::TRANSPARENT);
    put(&mut tex, 2, 7, 6, 2, 8, gold); // shaft
    put(&mut tex, 2, 9, 10, 3, 1, gold); // teeth
    put(&mut tex, 2, 9, 12, 2, 1, gold);

    SpriteSheet::new(tex, ICON, ICON)
}
