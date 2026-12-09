//! Tests: sound.

use super::*;

#[test]
fn farming_plays_a_sound_for_each_tool_and_a_no_for_mistakes() {
    let mut game = RpgGame::new();
    give(&mut game, "turnip_seed", 1);
    aim_at(&mut game, PLOT);
    let sounds = |game: &mut RpgGame| game.take_sounds();
    game.select_tool(Tool::Hoe);
    game.use_held_tool();
    assert_eq!(sounds(&mut game), [Sfx::Till]);
    game.use_held_tool();
    assert_eq!(sounds(&mut game), [Sfx::Deny], "already tilled");
    game.select_tool(Tool::Seeds);
    game.use_held_tool();
    assert_eq!(sounds(&mut game), [Sfx::Plant]);
    game.select_tool(Tool::WateringCan);
    game.use_held_tool();
    assert_eq!(sounds(&mut game), [Sfx::Water]);
    game.begin_day();
    grow(&mut game, 3);
    game.select_tool(Tool::Hand);
    game.use_held_tool();
    assert_eq!(sounds(&mut game), [Sfx::Harvest]);
}

#[test]
fn leveling_up_picking_things_up_and_shopping_make_sounds() {
    let mut game = RpgGame::new();
    game.skills.gain(FARMING, 29).unwrap();
    assert!(game.award(FARMING, 1).is_some());
    assert_eq!(game.take_sounds(), [Sfx::LevelUp]);
    assert!(game.award(FARMING, 1).is_none());
    assert!(game.take_sounds().is_empty(), "no level, no jingle");

    stand_on(&mut game, "apple1");
    game.step(1.0 / 60.0);
    assert_eq!(game.take_sounds(), [Sfx::Pickup]);

    // A full bag says no instead.
    let mut full = RpgGame::new();
    let db = items::item_db();
    full.inventory.add(&db, "old_key", INVENTORY_SLOTS as u32).unwrap();
    stand_on(&mut full, "apple1");
    full.step(1.0 / 60.0);
    assert_eq!(full.take_sounds(), [Sfx::Deny]);
}

#[test]
fn muting_silences_everything_and_unmuting_brings_it_back() {
    let mut game = RpgGame::new();
    game.play(Sfx::Coin);
    game.toggle_mute();
    assert!(game.muted);
    assert_eq!(game.toast.as_ref().unwrap().0, "Sound off");
    game.play(Sfx::Hit);
    assert!(game.take_sounds().is_empty(), "muted");
    assert!(game.sfx.is_empty(), "the queue is emptied either way");
    game.toggle_mute();
    assert_eq!(game.toast.as_ref().unwrap().0, "Sound on");
    game.play(Sfx::Hit);
    assert_eq!(game.take_sounds(), [Sfx::Hit]);
}

#[test]
fn the_sound_queue_never_grows_without_bound() {
    let mut game = RpgGame::new();
    for _ in 0..1000 {
        game.play(Sfx::Pickup);
    }
    assert_eq!(game.take_sounds().len(), 32);
}

#[test]
fn warping_and_shopping_play_sounds() {
    let mut game = RpgGame::new();
    game.pos = body_at_spawn(&game, "cabin_door");
    game.prev_pos = game.pos;
    settle(&mut game, Vec2::new(0.0, -1.0), 120);
    if game.area.name == "cabin" {
        assert!(game.take_sounds().contains(&Sfx::Door), "walking through a door");
    }

    let mut game = RpgGame::new();
    game.calendar = Calendar::at(0, 6 * 60);
    stand_below(&mut game, "Merchant");
    assert!(game.start_talk(800.0));
    talk_through(&mut game);
    assert!(game.shop.is_some());
    game.sfx.clear();
    let before = game.gold.gold();
    game.update_shop(shop_screen::Keys { confirm: true, ..Default::default() }); // buy the first thing in stock
    assert!(game.gold.gold() < before, "the first listing is affordable at the start");
    assert_eq!(game.take_sounds(), [Sfx::Coin]);
    game.update_shop(shop_screen::Keys::default());
    assert!(game.take_sounds().is_empty(), "no deal, no coin sound");
}

#[test]
fn each_map_and_battle_has_its_own_tune_and_it_changes_only_when_needed() {
    let mut game = RpgGame::new();
    assert_eq!(game.music_change(), Some(Some(Track::Village)), "the first frame starts the village tune");
    assert_eq!(game.music_change(), None, "and then leaves it playing");

    game.enter("cabin", "door").unwrap();
    assert_eq!(game.music_change(), Some(Some(Track::Cabin)));
    game.enter("village", "start").unwrap();
    assert_eq!(game.music_change(), Some(Some(Track::Village)));
    game.enter("forest", "gate").unwrap();
    assert_eq!(game.music_change(), Some(Some(Track::Forest)));
    assert_eq!(game.music_change(), None);

    game.start_battle(0);
    assert!(game.battle.is_some());
    assert_eq!(game.music_change(), Some(Some(Track::Battle)), "a fight has its own music");
    game.battle = None;
    assert_eq!(game.music_change(), Some(Some(Track::Forest)), "back to the map's tune afterwards");
}

#[test]
fn muting_stops_the_music_and_unmuting_restarts_it() {
    let mut game = RpgGame::new();
    game.music_change();
    game.toggle_mute();
    assert_eq!(game.music_change(), Some(None), "muted: stop");
    assert_eq!(game.music_change(), None);
    game.toggle_mute();
    assert_eq!(game.music_change(), Some(Some(Track::Village)));
}

#[test]
fn every_map_in_the_game_has_a_tune() {
    for (name, _) in MAPS {
        assert!(Track::for_map(name).is_some(), "map '{name}' has no music");
    }
}

// ---- skills ----


/// What the data file says `action` earns in `skill`.
pub(super) fn xp_of(game: &RpgGame, skill: &str, action: &str) -> u32 {
    progression::xp(&game.skill_db, skill, action)
}
