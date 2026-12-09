//! The game's items and their icons (drawn in code, like the other art).

use engine::{SpriteSheet, Texture};
use engine_core::Color;
use engine_rpg::ItemDb;

/// The items, read from `assets/data/items.json` (the pictures are `icon` numbers into [`make_item_sheet`]).
pub fn item_db() -> ItemDb {
    try_item_db().unwrap_or_else(|e| panic!("{e}"))
}

/// Like [`item_db`], but says what is wrong instead of stopping the game.
pub fn try_item_db() -> Result<ItemDb, String> {
    let text = crate::source::text("data/items.json", include_str!("../assets/data/items.json"))?;
    engine_rpg::parse_items(&text).map_err(|e| e.to_string())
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
    let mut tex = Texture::new(ICON * 26, ICON);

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

    // 12: mushroom
    put(&mut tex, 12, 3, 4, 10, 5, Color::new(0.85, 0.15, 0.15, 1.0));
    put(&mut tex, 12, 4, 3, 8, 7, Color::new(0.85, 0.15, 0.15, 1.0));
    put(&mut tex, 12, 5, 4, 2, 2, Color::WHITE);
    put(&mut tex, 12, 9, 6, 2, 2, Color::WHITE);
    put(&mut tex, 12, 6, 9, 4, 5, Color::new(0.95, 0.9, 0.75, 1.0));
    // 13: forest berries (a bunch of three)
    let berry = Color::new(0.45, 0.15, 0.6, 1.0);
    put(&mut tex, 13, 3, 8, 5, 5, berry);
    put(&mut tex, 13, 8, 8, 5, 5, berry);
    put(&mut tex, 13, 5, 4, 5, 5, berry);
    put(&mut tex, 13, 4, 9, 1, 1, Color::new(0.8, 0.6, 0.9, 1.0));
    put(&mut tex, 13, 7, 2, 2, 2, leaf);
    // 14: spore dust (a little pouch)
    let pouch = Color::new(0.55, 0.4, 0.25, 1.0);
    put(&mut tex, 14, 4, 6, 8, 8, pouch);
    put(&mut tex, 14, 5, 4, 6, 3, pouch);
    put(&mut tex, 14, 6, 3, 4, 1, Color::new(0.9, 0.8, 0.3, 1.0));
    put(&mut tex, 14, 6, 9, 1, 1, Color::new(0.8, 0.95, 0.6, 1.0));
    put(&mut tex, 14, 9, 8, 1, 1, Color::new(0.8, 0.95, 0.6, 1.0));
    put(&mut tex, 14, 8, 11, 1, 1, Color::new(0.8, 0.95, 0.6, 1.0));
    // 15: fox fur (a russet tuft)
    let fur = Color::new(0.9, 0.5, 0.1, 1.0);
    put(&mut tex, 15, 4, 7, 8, 5, fur);
    put(&mut tex, 15, 3, 8, 10, 3, fur);
    put(&mut tex, 15, 5, 5, 6, 8, fur);
    put(&mut tex, 15, 6, 10, 4, 2, Color::new(0.97, 0.9, 0.75, 1.0));

    let steel = Color::new(0.8, 0.85, 0.9, 1.0);
    let dark_steel = Color::new(0.5, 0.55, 0.62, 1.0);
    let hilt = Color::new(0.45, 0.28, 0.12, 1.0);
    // 16: wooden sword
    let wood = Color::new(0.72, 0.5, 0.25, 1.0);
    for i in 0..9 {
        put(&mut tex, 16, 10 - i, 2 + i, 2, 2, wood);
    }
    put(&mut tex, 16, 3, 10, 5, 2, hilt); // guard
    put(&mut tex, 16, 3, 11, 2, 4, hilt); // grip
    // 17: iron sword
    for i in 0..9 {
        put(&mut tex, 17, 10 - i, 2 + i, 2, 2, steel);
        put(&mut tex, 17, 11 - i, 3 + i, 1, 1, dark_steel);
    }
    put(&mut tex, 17, 2, 10, 6, 2, Color::new(0.9, 0.75, 0.2, 1.0)); // guard
    put(&mut tex, 17, 3, 11, 2, 4, hilt); // grip
    // 18: leather vest
    let leather = Color::new(0.6, 0.38, 0.18, 1.0);
    put(&mut tex, 18, 3, 3, 10, 11, leather);
    put(&mut tex, 18, 1, 3, 3, 5, leather); // shoulders
    put(&mut tex, 18, 12, 3, 3, 5, leather);
    put(&mut tex, 18, 6, 3, 4, 3, Color::TRANSPARENT); // neck
    put(&mut tex, 18, 7, 6, 2, 8, Color::new(0.4, 0.25, 0.1, 1.0)); // lacing
    // 19: iron mail
    put(&mut tex, 19, 3, 3, 10, 11, dark_steel);
    put(&mut tex, 19, 1, 3, 3, 5, steel);
    put(&mut tex, 19, 12, 3, 3, 5, steel);
    put(&mut tex, 19, 6, 3, 4, 3, Color::TRANSPARENT);
    for row in 0..4 {
        put(&mut tex, 19, 4, 6 + row * 2, 8, 1, steel); // rings of mail
    }
    // 20: sprint charm (a feather on a cord)
    let cord = Color::new(0.5, 0.35, 0.2, 1.0);
    put(&mut tex, 20, 7, 1, 2, 4, cord);
    put(&mut tex, 20, 6, 4, 4, 1, cord);
    put(&mut tex, 20, 6, 5, 4, 9, Color::new(0.9, 0.95, 1.0, 1.0)); // feather
    put(&mut tex, 20, 7, 5, 2, 10, Color::new(0.6, 0.75, 0.95, 1.0)); // quill
    // 21: heart charm (a red stone on a cord)
    let red_stone = Color::new(0.85, 0.15, 0.25, 1.0);
    put(&mut tex, 21, 7, 1, 2, 3, cord);
    put(&mut tex, 21, 3, 5, 4, 4, red_stone);
    put(&mut tex, 21, 9, 5, 4, 4, red_stone);
    put(&mut tex, 21, 4, 9, 8, 2, red_stone);
    put(&mut tex, 21, 6, 11, 4, 2, red_stone);
    put(&mut tex, 21, 7, 13, 2, 1, red_stone);
    put(&mut tex, 21, 4, 6, 2, 2, Color::new(1.0, 0.6, 0.65, 1.0)); // shine
    // 22: glow moss (a soft blue-green clump)
    let moss = Color::new(0.2, 0.75, 0.7, 1.0);
    put(&mut tex, 22, 3, 8, 10, 5, moss);
    put(&mut tex, 22, 5, 6, 6, 3, moss);
    put(&mut tex, 22, 6, 4, 3, 3, moss);
    put(&mut tex, 22, 4, 12, 8, 2, Color::new(0.1, 0.45, 0.45, 1.0)); // shade
    put(&mut tex, 22, 6, 7, 2, 2, Color::new(0.8, 1.0, 0.95, 1.0)); // glow
    put(&mut tex, 22, 10, 9, 1, 1, Color::new(0.8, 1.0, 0.95, 1.0));
    // 23: elixir (a round flask of glowing blue)
    let flask = Color::new(0.75, 0.9, 1.0, 1.0);
    let tonic = Color::new(0.2, 0.55, 0.95, 1.0);
    put(&mut tex, 23, 6, 2, 4, 3, Color::new(0.55, 0.35, 0.15, 1.0)); // cork
    put(&mut tex, 23, 7, 5, 2, 2, flask);
    put(&mut tex, 23, 4, 7, 8, 7, flask);
    put(&mut tex, 23, 5, 8, 6, 5, tonic);
    put(&mut tex, 23, 6, 8, 2, 2, Color::new(0.8, 0.95, 1.0, 1.0)); // glow
    // 24: hearty stew (a bowl with steam)
    let bowl = Color::new(0.6, 0.35, 0.2, 1.0);
    put(&mut tex, 24, 2, 8, 12, 5, bowl);
    put(&mut tex, 24, 4, 13, 8, 1, bowl);
    put(&mut tex, 24, 3, 7, 10, 2, Color::new(0.85, 0.5, 0.2, 1.0)); // stew
    put(&mut tex, 24, 5, 7, 2, 1, Color::new(0.4, 0.7, 0.3, 1.0)); // a pea
    put(&mut tex, 24, 6, 3, 1, 3, Color::new(0.9, 0.9, 0.95, 1.0)); // steam
    put(&mut tex, 24, 9, 2, 1, 4, Color::new(0.9, 0.9, 0.95, 1.0));
    // 25: iron ore (a rusty lump)
    let rock = Color::new(0.45, 0.42, 0.42, 1.0);
    put(&mut tex, 25, 3, 7, 10, 6, rock);
    put(&mut tex, 25, 5, 5, 6, 3, rock);
    put(&mut tex, 25, 4, 8, 3, 2, Color::new(0.7, 0.35, 0.2, 1.0)); // rust
    put(&mut tex, 25, 9, 10, 3, 2, Color::new(0.7, 0.35, 0.2, 1.0));
    put(&mut tex, 25, 6, 6, 2, 1, Color::new(0.7, 0.7, 0.72, 1.0)); // glint

    SpriteSheet::new(tex, ICON, ICON)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_has_a_picture_and_pictures_are_not_shared_by_accident() {
        let db = item_db();
        let sheet = make_item_sheet();
        let mut used = std::collections::HashSet::new();
        for item in db.iter() {
            assert!((item.icon as usize) < sheet.frame_count(), "'{}' uses icon {} but the sheet has {}", item.id, item.icon, sheet.frame_count());
            assert!(used.insert(item.icon), "'{}' shares icon {} with another item", item.id, item.icon);
        }
    }

    #[test]
    fn the_data_file_matches_what_the_game_expects_by_name() {
        let db = item_db();
        for id in ["treat", "apple", "turnip", "slime_jelly"] {
            assert!(db.get(id).is_some(), "items.json must define '{id}' (the game refers to it)");
        }
    }
}
