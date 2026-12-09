//! Tests: bag and saving.

use super::*;

#[test]
fn walking_onto_an_item_picks_it_up_once() {
    let mut game = RpgGame::new();
    assert_eq!(game.area.pickups.len(), 7);
    stand_on(&mut game, "apple1");
    game.step(1.0 / 60.0);
    assert_eq!(game.inventory.count("apple"), 1);
    assert_eq!(game.area.pickups.len(), 6);
    assert!(game.picked.contains("village/apple1"));
    assert_eq!(game.toast.as_ref().map(|t| t.0.as_str()), Some("Picked up Apple x1"));
    game.step(1.0 / 60.0);
    assert_eq!(game.inventory.count("apple"), 1, "not picked up twice");
}

#[test]
fn collected_items_stay_gone_after_leaving_and_returning() {
    let mut game = RpgGame::new();
    stand_on(&mut game, "apple3"); // two apples
    game.step(1.0 / 60.0);
    assert_eq!(game.inventory.count("apple"), 2);
    game.enter("cabin", "door").unwrap();
    game.enter("village", "start").unwrap();
    assert_eq!(game.area.pickups.len(), 6);
    assert!(game.area.pickups.iter().all(|p| p.key != "village/apple3"));
}

#[test]
fn a_full_bag_leaves_the_item_where_it_is() {
    let mut game = RpgGame::new();
    let db = items::item_db();
    game.inventory.add(&db, "old_key", INVENTORY_SLOTS as u32).unwrap(); // one key per slot: no room anywhere
    stand_on(&mut game, "apple1");
    game.step(1.0 / 60.0);
    assert_eq!(game.inventory.count("apple"), 0);
    assert_eq!(game.area.pickups.len(), 7);
    assert!(game.picked.is_empty());
    assert_eq!(game.toast.as_ref().map(|t| t.0.as_str()), Some("Your bag is full"));
}

#[test]
fn a_nearly_full_bag_takes_what_fits() {
    let mut game = RpgGame::new();
    let db = items::item_db();
    game.inventory.add(&db, "old_key", INVENTORY_SLOTS as u32 - 1).unwrap();
    game.inventory.add(&db, "apple", 8).unwrap(); // the last slot holds 8 of 9
    stand_on(&mut game, "apple3"); // 2 apples: one fits
    game.step(1.0 / 60.0);
    assert_eq!(game.inventory.count("apple"), 9);
    let left = game.area.pickups.iter().find(|p| p.key == "village/apple3").expect("the rest stays");
    assert_eq!(left.qty, 1);
    assert!(!game.picked.contains("village/apple3"));
}

#[test]
fn the_pause_menu_opens_navigates_and_closes() {
    let mut game = RpgGame::new();
    game.open_pause();
    assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Main);
    game.update_pause(false, false, false, true); // down to Skills
    game.update_pause(false, false, true, false); // and back up to Items
    game.update_pause(true, false, false, false); // open Items
    assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Items);
    game.update_pause(false, true, false, false); // back
    assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Main);
    game.update_pause(false, true, false, false); // close
    assert!(game.pause.is_none());
}

#[test]
fn the_close_entry_closes_the_menu() {
    let mut game = RpgGame::new();
    game.open_pause();
    game.update_pause(false, false, true, false); // wrap up to "Close"
    game.update_pause(true, false, false, false);
    assert!(game.pause.is_none());
}

#[test]
fn the_player_stands_still_while_the_menu_is_open() {
    let mut game = RpgGame::new();
    game.open_pause();
    let before = game.pos;
    settle(&mut game, Vec2::new(1.0, 0.0), 30);
    assert_eq!(game.pos, before);
}

#[test]
fn the_item_list_follows_the_bag() {
    let mut game = RpgGame::new();
    let db = items::item_db();
    game.inventory.add(&db, "potion", 2).unwrap();
    game.inventory.add(&db, "old_key", 1).unwrap();
    game.open_pause();
    game.update_pause(true, false, false, false); // Items
    let pause = game.pause.as_ref().unwrap();
    assert_eq!(pause.items.len(), 2);
    assert_eq!(pause.items.selected(), Some(0));
}

#[test]
fn saving_and_loading_restores_everything() {
    let mut game = game_with_save_file("roundtrip");
    stand_on(&mut game, "apple3");
    game.step(1.0 / 60.0); // 2 apples
    game.inventory.add(&items::item_db(), "potion", 1).unwrap();
    game.tips = 2;
    game.enter("cabin", "door").unwrap();
    game.mover.steer(Vec2::new(-1.0, 0.0)); // face left
    let (map, pos) = (game.area.name.clone(), game.pos);

    game.save_game(&game.save_path.clone()).unwrap();

    let mut fresh = RpgGame::new();
    fresh.load_game(&game.save_path).unwrap();
    assert_eq!(fresh.area.name, map);
    assert_eq!(fresh.pos, pos);
    assert_eq!(fresh.mover.facing(), Direction::Left);
    assert_eq!(fresh.tips, 2);
    assert_eq!(fresh.inventory, game.inventory);
    assert_eq!(fresh.picked, game.picked);
    fresh.enter("village", "start").unwrap();
    assert!(fresh.area.pickups.iter().all(|p| p.key != "village/apple3"), "collected pickups stay collected");
    cleanup(&game);
}

#[test]
fn the_same_game_always_writes_the_same_file() {
    let mut game = RpgGame::new();
    for name in ["apple1", "apple2", "potion1"] {
        stand_on(&mut game, name);
        game.step(1.0 / 60.0);
    }
    assert_eq!(game.to_save().unwrap().to_text(), game.to_save().unwrap().to_text());
}

#[test]
fn menu_save_and_load_work_end_to_end() {
    let mut game = game_with_save_file("menu");
    stand_on(&mut game, "apple1");
    game.step(1.0 / 60.0);
    game.open_pause();
    game.update_pause(false, false, false, true); // Equipment
    game.update_pause(false, false, false, true); // Skills
    game.update_pause(false, false, false, true); // Quests
    game.update_pause(false, false, false, true); // Save
    game.update_pause(true, false, false, false);
    assert_eq!(game.pause.as_ref().unwrap().notice, "Game saved.");
    assert!(game.save_path.exists());

    game.inventory.remove("apple", 1);
    game.update_pause(false, false, false, true); // Load
    game.update_pause(true, false, false, false);
    assert!(game.pause.is_none(), "loading closes the menu");
    assert_eq!(game.inventory.count("apple"), 1);
    cleanup(&game);
}

#[test]
fn loading_with_no_save_file_says_so_and_changes_nothing() {
    let mut game = game_with_save_file("nofile");
    let before = (game.pos, game.tips);
    game.open_pause();
    for _ in 0..5 {
        game.update_pause(false, false, false, true); // Equipment, Skills, Quests, Save, Load
    }
    game.update_pause(true, false, false, false);
    assert!(game.pause.as_ref().unwrap().notice.contains("couldn't read"));
    assert_eq!((game.pos, game.tips), before);
    cleanup(&game);
}

#[test]
fn a_bad_save_is_refused_and_leaves_the_game_alone() {
    let mut game = RpgGame::new();
    let good = game.to_save().unwrap().to_text();
    let before = game.to_save().unwrap();
    let broken = |from: &str, to: &str| SaveData::from_text(&good.replace(from, to)).unwrap();

    let cases = [
        broken("map=village", "map=atlantis"),
        broken("facing=down", "facing=sideways"),
        broken("tips=0", "tips=many"),
        broken("pos.x=", "pos.x=nan\nignored="),
    ];
    for data in cases {
        assert!(game.apply_save(&data).is_err());
        assert_eq!(game.to_save().unwrap(), before, "a refused save must change nothing");
    }

    let mut walled = SaveData::from_text(&good).unwrap();
    walled.set("pos.x", 5.0f32).unwrap(); // inside the stone border
    walled.set("pos.y", 5.0f32).unwrap();
    assert!(game.apply_save(&walled).unwrap_err().0.contains("inside a wall"));

    let mut bad_bag = SaveData::from_text(&good).unwrap();
    bad_bag.set("inv.count", 1).unwrap();
    bad_bag.set("inv.0", "sword:1").unwrap();
    assert!(game.apply_save(&bad_bag).unwrap_err().0.contains("unknown item"));
    assert_eq!(game.to_save().unwrap(), before);
}
