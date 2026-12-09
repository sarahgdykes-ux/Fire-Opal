//! Tests: places.

use super::*;

#[test]
fn a_locked_door_blocks_until_the_right_key_opens_it() {
    let db = items::item_db();
    let mut game = RpgGame::new();
    let door = stand_at_vault_door(&mut game);
    assert!(game.hits_obstacle(Rect::from_center(door.center(), Vec2::new(10.0, 10.0))), "a shut door is solid");
    assert!(game.door_in_front().is_some());
    // Without the key: told what is missing, door stays shut.
    assert!(game.try_unlock_door());
    assert!(game.toast.as_ref().unwrap().0.contains("Old Key"));
    assert_eq!(game.area.doors.len(), 1);
    assert!(game.opened.is_empty());
    // With the key: opens, uses up the key, and is no longer solid.
    game.inventory.add(&db, "old_key", 1).unwrap();
    assert!(game.try_unlock_door());
    assert!(game.area.doors.is_empty());
    assert_eq!(game.inventory.count("old_key"), 0, "the key is used up");
    assert!(game.opened.contains("hollow2/vault_door"));
    assert!(!game.hits_obstacle(Rect::from_center(door.center(), Vec2::new(10.0, 10.0))));
    assert!(!game.try_unlock_door(), "nothing left to unlock");
}

#[test]
fn an_opened_door_stays_open_after_leaving_and_after_a_save() {
    let db = items::item_db();
    let mut game = game_with_save_file("door");
    stand_at_vault_door(&mut game);
    game.inventory.add(&db, "old_key", 1).unwrap();
    assert!(game.try_unlock_door());
    game.enter("hollow", "stairs_up").unwrap();
    game.enter("hollow2", "up_stairs").unwrap();
    assert!(game.area.doors.is_empty(), "leaving and returning keeps it open");
    game.save_game(&game.save_path.clone()).unwrap();
    let mut fresh = RpgGame::new();
    fresh.load_game(&game.save_path).unwrap();
    assert!(fresh.opened.contains("hollow2/vault_door"));
    assert!(fresh.area.doors.is_empty());
    // An older save with no opened doors loads with the door shut.
    let text: String = std::fs::read_to_string(&game.save_path).unwrap().lines().filter(|l| !l.starts_with("opened.")).map(|l| format!("{l}\n")).collect();
    std::fs::write(&game.save_path, text).unwrap();
    let mut old = RpgGame::new();
    old.load_game(&game.save_path).unwrap();
    assert!(old.opened.is_empty());
    assert_eq!(old.area.doors.len(), 1);
    cleanup(&game);
}

#[test]
fn the_stairs_join_both_floors_without_bouncing() {
    let mut game = RpgGame::new();
    game.enter("hollow", "stairs_up").unwrap();
    let down = game.area.objects.warps.iter().find(|w| w.map == "hollow2").expect("stairs down").rect;
    game.pos = Vec2::new(down.center().x, down.center().y);
    game.prev_pos = game.pos;
    settle(&mut game, Vec2::new(0.0, 0.0), 2);
    assert_eq!(game.area.name, "hollow2");
    settle(&mut game, Vec2::new(0.0, 0.0), 30);
    assert_eq!(game.area.name, "hollow2", "arriving does not warp straight back");
    assert_eq!(game.music_change().flatten(), Some(Track::Hollow));
}

/// Puts the player in the cabin, just south of the storage chest and facing it.
pub(super) fn stand_at_chest(game: &mut RpgGame) {
    game.enter("cabin", "door").unwrap();
    let chest = game.area.chests[0];
    game.pos = Vec2::new(chest.center().x, chest.max.y + PLAYER_BOX / 2.0 + 4.0);
    game.prev_pos = game.pos;
    game.mover = TopDownMover::new(WALK_SPEED).with_facing(Direction::Up);
}

#[test]
fn the_cabin_chest_opens_stores_items_and_closes() {
    let db = items::item_db();
    let mut game = RpgGame::new();
    game.inventory.add(&db, "apple", 3).unwrap();
    stand_at_chest(&mut game);
    assert!(game.hits_obstacle(game.area.chests[0]), "the chest is solid");
    assert!(game.chest_in_front().is_some());
    assert!(game.try_open_chest());
    assert!(game.chest_screen.is_some() && !game.time_flows());
    game.update_chest(chest_screen::Keys { confirm: true, ..Default::default() });
    assert_eq!((game.inventory.count("apple"), game.chest.count("apple")), (0, 3));
    game.update_chest(chest_screen::Keys { back: true, ..Default::default() });
    assert!(game.chest_screen.is_none() && game.time_flows());
    game.pos = Vec2::new(game.pos.x, game.pos.y + 200.0);
    assert!(!game.try_open_chest(), "nowhere near the chest");
}

#[test]
fn the_chest_keeps_its_items_through_a_save_and_old_saves_have_an_empty_one() {
    let db = items::item_db();
    let mut game = game_with_save_file("chest");
    game.chest.add(&db, "potion", 4).unwrap();
    game.chest.add(&db, "old_key", 1).unwrap();
    game.save_game(&game.save_path.clone()).unwrap();
    let mut fresh = RpgGame::new();
    fresh.load_game(&game.save_path).unwrap();
    assert_eq!(fresh.chest, game.chest);
    assert_eq!(fresh.chest.count("potion"), 4);
    // A save from before chests existed loads with an empty chest.
    let text: String = std::fs::read_to_string(&game.save_path).unwrap().lines().filter(|l| !l.starts_with("chest.")).map(|l| format!("{l}\n")).collect();
    std::fs::write(&game.save_path, text).unwrap();
    let mut old = RpgGame::new();
    old.chest.add(&db, "apple", 1).unwrap();
    old.load_game(&game.save_path).unwrap();
    assert!(old.chest.is_empty());
    cleanup(&game);
}

/// Puts the player in `map`, just south of its first crafting station and facing it.
pub(super) fn stand_at_station(game: &mut RpgGame, map: &str, spawn: &str) {
    game.enter(map, spawn).unwrap();
    let rect = game.area.stations[0].rect;
    game.pos = Vec2::new(rect.center().x, rect.max.y + PLAYER_BOX / 2.0 + 4.0);
    game.prev_pos = game.pos;
    game.mover = TopDownMover::new(WALK_SPEED).with_facing(Direction::Up);
}

#[test]
fn the_cabin_workbench_crafts_from_the_bag_and_earns_crafting_experience() {
    let db = items::item_db();
    let mut game = RpgGame::new();
    stand_at_station(&mut game, "cabin", "door");
    assert!(game.hits_obstacle(game.area.stations[0].rect), "the bench is solid");
    assert!(game.try_open_station());
    assert!(game.craft_screen.is_some() && !game.time_flows());
    // Brew Potion is the first recipe: 3 berries and a slime jelly make 2 potions.
    game.inventory.add(&db, "berry", 3).unwrap();
    game.inventory.add(&db, "slime_jelly", 1).unwrap();
    game.update_craft(craft_screen::Keys { confirm: true, ..Default::default() });
    assert_eq!((game.inventory.count("berry"), game.inventory.count("slime_jelly"), game.inventory.count("potion")), (0, 0, 2));
    assert_eq!(game.skills.xp(progression::CRAFTING), 3);
    // Nothing left: nothing happens and no experience.
    game.update_craft(craft_screen::Keys { confirm: true, ..Default::default() });
    assert_eq!(game.inventory.count("potion"), 2);
    assert_eq!(game.skills.xp(progression::CRAFTING), 3);
    game.update_craft(craft_screen::Keys { back: true, ..Default::default() });
    assert!(game.craft_screen.is_none() && game.time_flows());
}

#[test]
fn the_crafting_perk_adds_to_food_and_potions_but_never_gear() {
    let db = items::item_db();
    let mut game = RpgGame::new();
    game.skills.gain(progression::CRAFTING, 100_000).unwrap();
    let bonus = progression::craft_bonus(&game.skill_db, game.skills.level(progression::CRAFTING));
    assert!(bonus >= 1, "a master crafter gets a bonus");
    stand_at_station(&mut game, "cabin", "door");
    assert!(game.try_open_station());
    game.inventory.add(&db, "berry", 3).unwrap();
    game.inventory.add(&db, "slime_jelly", 1).unwrap();
    game.update_craft(craft_screen::Keys { confirm: true, ..Default::default() });
    assert_eq!(game.inventory.count("potion"), 2 + bonus);
    // The anvil's gear recipes make exactly one.
    game.craft_screen = None;
    stand_at_station(&mut game, "town", "west_gate");
    assert!(game.try_open_station());
    game.inventory.add(&db, "fox_fur", 3).unwrap();
    game.inventory.add(&db, "slime_jelly", 1).unwrap();
    game.update_craft(craft_screen::Keys { confirm: true, ..Default::default() }); // Sew Leather Vest comes first at the anvil
    assert_eq!(game.inventory.count("leather_vest"), 1);
}

/// The first day (after Spring 1) that has `wanted` weather, as a day number.
pub(super) fn day_with(wanted: Weather) -> u32 {
    (1..400).find(|&d| Weather::for_day(d, Calendar::at(d, 0).season()) == wanted).expect("such a day exists")
}

#[test]
fn a_rainy_morning_waters_the_crops_and_a_sunny_one_does_not() {
    let rainy = day_with(Weather::Rainy);
    let mut game = RpgGame::new();
    game.farm.till("village", PLOT).unwrap();
    game.calendar = Calendar::at(rainy - 1, 0);
    let line = game.begin_day();
    assert_eq!(game.weather(), Weather::Rainy);
    assert!(game.farm.plot("village", PLOT).unwrap().watered, "the rain watered the soil");
    assert!(line.contains("Today: rain") && line.contains("waters your crops"), "{line}");

    let sunny = day_with(Weather::Sunny);
    let mut game = RpgGame::new();
    game.farm.till("village", PLOT).unwrap();
    game.calendar = Calendar::at(sunny - 1, 0);
    let line = game.begin_day();
    assert_eq!(game.weather(), Weather::Sunny);
    assert!(!game.farm.plot("village", PLOT).unwrap().watered);
    assert!(line.contains("Today: sunny") && !line.contains("waters"), "{line}");
}

#[test]
fn soil_tilled_in_the_rain_is_wet_at_once_and_the_forecast_looks_ahead() {
    let mut game = RpgGame::new();
    game.calendar = Calendar::at(day_with(Weather::Rainy), 60);
    aim_at(&mut game, PLOT);
    assert_eq!(game.use_tool().unwrap(), "Tilled the soil.");
    assert!(game.farm.plot("village", PLOT).unwrap().watered);
    game.calendar = Calendar::at(day_with(Weather::Snowy) - 1, 0);
    assert_eq!(game.forecast(), Weather::Snowy);
}
