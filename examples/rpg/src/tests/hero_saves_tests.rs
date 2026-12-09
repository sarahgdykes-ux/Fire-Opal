//! Tests: hero saves.

use super::*;

#[test]
fn hero_and_defeated_enemies_survive_a_save() {
    let mut game = game_with_save_file("combat");
    game.hero.gain_xp(10);
    game.hero.set_hp(7);
    game.defeated.insert("village/slime1".to_string());
    game.area.foes.retain(|f| f.key != "village/slime1");
    game.save_game(&game.save_path.clone()).unwrap();

    let mut fresh = RpgGame::new();
    fresh.load_game(&game.save_path).unwrap();
    assert_eq!(fresh.hero, game.hero);
    assert_eq!(fresh.hero.level(), 2);
    assert!(fresh.defeated.contains("village/slime1"));
    assert!(fresh.area.foes.iter().all(|f| f.key != "village/slime1"));
    assert_eq!(fresh.area.foes.len(), 2);
    cleanup(&game);
}

#[test]
fn loading_clears_a_battle_in_progress() {
    let mut game = game_with_save_file("midbattle");
    game.save_game(&game.save_path.clone()).unwrap();
    stand_on_foe(&mut game, "slime1");
    game.step(1.0 / 60.0);
    assert!(game.battle.is_some());
    game.load_game(&game.save_path.clone()).unwrap();
    assert!(game.battle.is_none() && game.battle_foe.is_none());
    game.step(1.0 / 60.0);
    assert!(game.battle.is_none(), "a moment of peace after loading");
    cleanup(&game);
}

#[test]
fn saves_from_before_combat_still_load_with_a_fresh_hero() {
    let mut game = RpgGame::new();
    let old: String = game
        .to_save()
        .unwrap()
        .to_text()
        .lines()
        .filter(|l| !l.starts_with("hero.") && !l.starts_with("defeated."))
        .map(|l| format!("{l}\n"))
        .collect();
    game.hero.gain_xp(10);
    game.apply_save(&SaveData::from_text(&old).unwrap()).unwrap();
    assert_eq!(game.hero, Hero::new(HERO_NAME));
}

#[test]
fn bad_hero_data_is_refused_and_changes_nothing() {
    let mut game = RpgGame::new();
    let before = game.to_save().unwrap();
    for (key, value) in [("hero.level", "99"), ("hero.hp", "0"), ("hero.hp", "500"), ("hero.xp", "9999"), ("hero.level", "x")] {
        let mut data = game.to_save().unwrap();
        data.set(key, value).unwrap();
        assert!(game.apply_save(&data).is_err(), "{key}={value}");
        assert_eq!(game.to_save().unwrap(), before);
    }
}

// ---- time and farming ----


/// Stands just below `tile`, facing up at it.
pub(super) fn aim_at(game: &mut RpgGame, tile: (i32, i32)) {
    let middle = game.area.map.tile_rect(tile.0, tile.1).center();
    game.pos = Vec2::new(middle.x, middle.y + 22.0);
    game.prev_pos = game.pos;
    game.mover.steer(Vec2::new(0.0, -1.0));
    assert_eq!(game.target_tile(), tile, "the player should be aiming at the tile");
}

pub(super) const PLOT: (i32, i32) = (27, 19); // inside the village field

pub(super) fn give(game: &mut RpgGame, item: &str, qty: u32) {
    game.inventory.add(&items::item_db(), item, qty).unwrap();
}

/// Waters the plot and lets a night pass, `days` times.
pub(super) fn grow(game: &mut RpgGame, days: u32) {
    for _ in 0..days {
        let _ = game.farm.water("village", PLOT); // rain may have done it already
        game.begin_day();
    }
}
