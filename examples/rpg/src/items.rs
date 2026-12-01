//! The game's items and their icons (drawn in code, like the other art).

use engine::{SpriteSheet, Texture};
use engine_core::Color;
use engine_rpg::{ItemDb, ItemDef};

pub fn item_db() -> ItemDb {
    ItemDb::new(vec![
        ItemDef::new("apple", "Apple", "A crisp red apple.").with_max_stack(9).with_icon(0).with_heal(5).with_value(4),
        ItemDef::new("potion", "Potion", "Smells faintly of mint.").with_max_stack(5).with_icon(1).with_heal(20).with_value(20),
        ItemDef::new("old_key", "Old Key", "Opens something, somewhere.").with_max_stack(1).with_icon(2),
        ItemDef::new("turnip_seed", "Turnip Seeds", "Plant in spring. Ripe in 4 days.").with_icon(3).with_value(10),
        ItemDef::new("tomato_seed", "Tomato Seeds", "Plant in summer. Ripe in 6 days, then again every 3.").with_icon(4).with_value(15),
        ItemDef::new("pumpkin_seed", "Pumpkin Seeds", "Plant in autumn. Ripe in 8 days.").with_icon(5).with_value(30),
        ItemDef::new("turnip", "Turnip", "Crunchy and a little bitter.").with_icon(6).with_heal(6).with_value(45),
        ItemDef::new("tomato", "Tomato", "Sun-warm and juicy.").with_icon(7).with_heal(8).with_value(35),
        ItemDef::new("pumpkin", "Pumpkin", "Heavy, sweet and filling.").with_icon(8).with_heal(14).with_value(140),
        ItemDef::new("treat", "Treat", "Wild creatures find these hard to resist. Used to tame.").with_icon(9).with_value(6),
        ItemDef::new("slime_jelly", "Slime Jelly", "Wobbly, sweet and oddly useful.").with_icon(10).with_value(25),
        ItemDef::new("bat_down", "Bat Down", "Impossibly soft.").with_icon(11).with_value(60),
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
    let mut tex = Texture::new(ICON * 12, ICON);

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

    // 3-5: seed packets (turnip, tomato, pumpkin), 6-8: the crops
    let paper = Color::new(0.93, 0.88, 0.7, 1.0);
    let colours = [
        Color::new(0.7, 0.4, 0.8, 1.0),
        Color::new(0.85, 0.2, 0.15, 1.0),
        Color::new(0.95, 0.55, 0.1, 1.0),
    ];
    for (i, colour) in colours.iter().enumerate() {
        let icon = 3 + i as u32;
        put(&mut tex, icon, 3, 2, 10, 13, paper);
        put(&mut tex, icon, 3, 2, 10, 2, *colour);
        put(&mut tex, icon, 5, 7, 6, 5, *colour);
        put(&mut tex, icon, 7, 8, 2, 3, paper);
    }
    let leaf = Color::new(0.2, 0.65, 0.2, 1.0);
    // 6: turnip
    put(&mut tex, 6, 4, 6, 8, 7, Color::new(0.92, 0.88, 0.95, 1.0));
    put(&mut tex, 6, 5, 5, 6, 8, Color::new(0.92, 0.88, 0.95, 1.0));
    put(&mut tex, 6, 4, 6, 8, 3, Color::new(0.7, 0.3, 0.6, 1.0));
    put(&mut tex, 6, 7, 1, 2, 5, leaf);
    // 7: tomato
    put(&mut tex, 7, 3, 6, 10, 8, Color::new(0.88, 0.15, 0.1, 1.0));
    put(&mut tex, 7, 4, 5, 8, 10, Color::new(0.88, 0.15, 0.1, 1.0));
    put(&mut tex, 7, 5, 6, 2, 2, Color::new(1.0, 0.6, 0.55, 1.0));
    put(&mut tex, 7, 5, 4, 6, 2, leaf);
    // 8: pumpkin
    put(&mut tex, 8, 2, 6, 12, 8, Color::new(0.95, 0.5, 0.1, 1.0));
    put(&mut tex, 8, 3, 5, 10, 10, Color::new(0.95, 0.5, 0.1, 1.0));
    put(&mut tex, 8, 7, 6, 1, 8, Color::new(0.75, 0.35, 0.05, 1.0));
    put(&mut tex, 8, 7, 2, 2, 4, Color::new(0.3, 0.5, 0.15, 1.0));

    // 9: treat (a little biscuit)
    let biscuit = Color::new(0.85, 0.6, 0.3, 1.0);
    put(&mut tex, 9, 3, 6, 10, 6, biscuit);
    put(&mut tex, 9, 4, 5, 8, 8, biscuit);
    put(&mut tex, 9, 5, 7, 1, 1, Color::new(0.5, 0.3, 0.1, 1.0));
    put(&mut tex, 9, 8, 9, 1, 1, Color::new(0.5, 0.3, 0.1, 1.0));
    put(&mut tex, 9, 10, 7, 1, 1, Color::new(0.5, 0.3, 0.1, 1.0));
    // 10: slime jelly (a green jar)
    let jar = Color::new(0.75, 0.9, 0.8, 1.0);
    put(&mut tex, 10, 5, 2, 6, 2, Color::new(0.5, 0.35, 0.2, 1.0));
    put(&mut tex, 10, 4, 4, 8, 10, jar);
    put(&mut tex, 10, 5, 6, 6, 7, Color::new(0.3, 0.8, 0.35, 1.0));
    put(&mut tex, 10, 6, 7, 2, 2, Color::new(0.7, 1.0, 0.7, 1.0));
    // 11: bat down (a soft tuft)
    let fluff = Color::new(0.55, 0.45, 0.65, 1.0);
    put(&mut tex, 11, 4, 7, 8, 5, fluff);
    put(&mut tex, 11, 3, 8, 10, 3, fluff);
    put(&mut tex, 11, 5, 5, 6, 8, fluff);
    put(&mut tex, 11, 6, 6, 3, 2, Color::new(0.75, 0.65, 0.85, 1.0));

    SpriteSheet::new(tex, ICON, ICON)
}
