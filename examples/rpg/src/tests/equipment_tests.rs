//! Tests: equipment.

use super::*;

#[test]
fn wearing_gear_from_the_bag_raises_stats_and_swapping_returns_the_old_piece() {
    let mut game = RpgGame::new();
    let base = (game.hero.attack(), game.hero.defense(), game.hero.speed(), game.hero.max_hp());
    give(&mut game, "wooden_sword", 1);
    give(&mut game, "iron_sword", 1);
    assert!(wear(&mut game, "wooden_sword").contains("Wearing Wooden Sword"));
    assert_eq!(game.hero.attack(), base.0 + 3);
    assert_eq!(game.inventory.count("wooden_sword"), 0);
    assert_eq!(game.equipment.get(EquipSlot::Weapon), Some("wooden_sword"));
    assert_eq!(game.hero.stats().attack, base.0 + 3, "battles use the gear's stats");

    let notice = wear(&mut game, "iron_sword");
    assert!(notice.contains("Wooden Sword went back"), "{notice}");
    assert_eq!(game.hero.attack(), base.0 + 7);
    assert_eq!(game.inventory.count("wooden_sword"), 1);

    give(&mut game, "leather_vest", 1);
    give(&mut game, "sprint_charm", 1);
    wear(&mut game, "leather_vest");
    wear(&mut game, "sprint_charm");
    assert_eq!((game.hero.defense(), game.hero.speed()), (base.1 + 3, base.2 + 3));
    assert_eq!(game.hero.max_hp(), base.3);
}

#[test]
fn health_gear_raises_the_maximum_without_healing_and_comes_off_cleanly() {
    let mut game = RpgGame::new();
    give(&mut game, "iron_mail", 1);
    wear(&mut game, "iron_mail");
    assert_eq!(game.hero.max_hp(), 30);
    assert_eq!(game.hero.hp(), 20, "no free healing");
    game.hero.restore_full();
    game.take_off(EquipSlot::Armor);
    assert_eq!(game.hero.max_hp(), 20);
    assert_eq!(game.hero.hp(), 20, "health drops to the new maximum");
    assert_eq!(game.inventory.count("iron_mail"), 1);
    assert_eq!(game.equipment.get(EquipSlot::Armor), None);
}

#[test]
fn the_equipment_page_takes_gear_off_and_a_full_bag_refuses() {
    let mut game = RpgGame::new();
    give(&mut game, "wooden_sword", 1);
    wear(&mut game, "wooden_sword");
    game.pause = None;
    pause_select(&mut game, 1); // Equipment
    assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Gear);

    // A full bag can't take it back.
    let filler: Vec<String> = game.assets.db.iter().filter(|d| d.equip.is_none()).map(|d| d.id.clone()).collect();
    game.inventory = Inventory::new(1);
    game.inventory.add(&game.assets.db, &filler[0], 1).unwrap();
    game.update_pause(true, false, false, false);
    assert!(game.pause.as_ref().unwrap().notice.contains("full"));
    assert_eq!(game.equipment.get(EquipSlot::Weapon), Some("wooden_sword"), "still worn");

    game.inventory = Inventory::new(4);
    game.update_pause(true, false, false, false);
    assert!(game.pause.as_ref().unwrap().notice.contains("Took off Wooden Sword"));
    assert_eq!(game.equipment.get(EquipSlot::Weapon), None);
    assert_eq!(game.hero.attack(), 6);

    // Empty slots say so and change nothing.
    game.update_pause(false, false, false, true); // Armor
    game.update_pause(true, false, false, false);
    assert!(game.pause.as_ref().unwrap().notice.contains("Nothing is worn"));
    game.update_pause(false, true, false, false);
    assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Main);
}

#[test]
fn gear_non_gear_and_pages_draw() {
    let mut game = RpgGame::new();
    let mut renderer = Renderer::new(800, 600);
    give(&mut game, "iron_mail", 1);
    give(&mut game, "heart_charm", 1);
    wear(&mut game, "iron_mail");
    game.pause = None;
    pause_select(&mut game, 1);
    for _ in 0..3 {
        let pause = game.pause.as_ref().unwrap();
        draw_pause(&mut renderer, pause, &game.inventory, &game.assets.db, &game.hero, &game.calendar, &game.skills, &game.skill_db, game.volume, game.muted, (&game.assets.quests, &game.quests, &game.species), &game.equipment);
        game.update_pause(false, false, false, true);
    }
    // The Items page with gear selected.
    game.pause = None;
    game.open_pause();
    game.update_pause(true, false, false, false);
    let pause = game.pause.as_ref().unwrap();
    draw_pause(&mut renderer, pause, &game.inventory, &game.assets.db, &game.hero, &game.calendar, &game.skills, &game.skill_db, game.volume, game.muted, (&game.assets.quests, &game.quests, &game.species), &game.equipment);
}

#[test]
fn worn_gear_survives_a_save_and_old_saves_wear_nothing() {
    let mut game = game_with_save_file("gear");
    give(&mut game, "iron_mail", 1);
    give(&mut game, "wooden_sword", 1);
    wear(&mut game, "iron_mail");
    wear(&mut game, "wooden_sword");
    game.hero.restore_full(); // 30/30 only because of the mail
    game.save_game(&game.save_path.clone()).unwrap();

    let mut fresh = RpgGame::new();
    fresh.load_game(&game.save_path).unwrap();
    assert_eq!(fresh.equipment, game.equipment);
    assert_eq!(fresh.hero.max_hp(), 30);
    assert_eq!(fresh.hero.hp(), 30);
    assert_eq!(fresh.hero.attack(), game.hero.attack());
    assert_eq!(fresh.inventory, game.inventory);

    let text: String = game.to_save().unwrap().to_text().lines().filter(|l| !l.starts_with("equip.")).collect::<Vec<_>>().join("\n");
    let old = SaveData::from_text(&(text + "\n"));
    // Without the mail the saved 30 HP is too much for a level 1 hero, which is refused...
    assert!(fresh.apply_save(&old.unwrap()).is_err());
    // ...but a save made without gear loads fine and wears nothing.
    let plain = RpgGame::new();
    let data = plain.to_save().unwrap();
    fresh.apply_save(&data).unwrap();
    assert_eq!(fresh.equipment, Equipment::new());
    assert_eq!(fresh.hero.attack(), 6);
    cleanup(&game);
}

#[test]
fn a_damaged_gear_save_is_refused_and_changes_nothing() {
    let mut game = RpgGame::new();
    give(&mut game, "wooden_sword", 1);
    wear(&mut game, "wooden_sword");
    let before = (game.equipment.clone(), game.hero.attack());
    for (key, value) in [("equip.weapon", "leather_vest"), ("equip.weapon", "apple"), ("equip.weapon", "ghost"), ("equip.hat", "wooden_sword")] {
        let mut data = RpgGame::new().to_save().unwrap();
        data.set(key, value).unwrap();
        assert!(game.apply_save(&data).is_err(), "{key}={value}");
        assert_eq!((game.equipment.clone(), game.hero.attack()), before);
    }
}

#[test]
fn a_new_game_starts_with_nothing_worn() {
    let mut game = game_with_save_file("gear_new");
    give(&mut game, "wooden_sword", 1);
    wear(&mut game, "wooden_sword");
    game.pause = None;
    game.start_new_game(1);
    assert_eq!(game.equipment, Equipment::new());
    assert_eq!(game.hero.attack(), 6);
    cleanup(&game);
}

#[test]
fn the_stores_stock_gear_for_less_than_it_is_worth_to_nobody_else() {
    let game = RpgGame::new();
    let items = &game.assets.db;
    let gear: Vec<&str> = items.iter().filter(|d| d.equip.is_some()).map(|d| d.id.as_str()).collect();
    assert_eq!(gear.len(), 6);
    for id in ["general", "forager"] {
        let shop = shops::shop(items, id).unwrap();
        for season in [Season::Spring, Season::Summer, Season::Autumn, Season::Winter] {
            for listing in shop.stock(season) {
                if gear.contains(&listing.item.as_str()) {
                    let worth = items.get(&listing.item).unwrap().value;
                    assert!(listing.price > worth, "{} sells for {worth} but costs only {}", listing.item, listing.price);
                }
            }
        }
    }
    // Every piece of gear can be bought somewhere or is a quest reward.
    let mut obtainable: Vec<String> = Vec::new();
    for id in ["general", "forager"] {
        obtainable.extend(shops::shop(items, id).unwrap().stock(Season::Spring).iter().map(|l| l.item.clone()));
    }
    for q in game.assets.quests.iter() {
        obtainable.extend(q.reward.items.iter().map(|(i, _)| i.clone()));
    }
    for g in gear {
        assert!(obtainable.iter().any(|o| o == g), "{g} can't be obtained");
    }
}

#[test]
fn skills_survive_a_save_and_old_saves_start_fresh() {
    let mut game = game_with_save_file("skills");
    game.skills.gain(FARMING, 100).unwrap();
    game.skills.gain(FORAGING, 7).unwrap();
    game.save_game(&game.save_path.clone()).unwrap();
    let mut fresh = RpgGame::new();
    fresh.load_game(&game.save_path).unwrap();
    assert_eq!(fresh.skills, game.skills);
    cleanup(&game);

    let old: String = game
        .to_save()
        .unwrap()
        .to_text()
        .lines()
        .filter(|l| !l.starts_with("skill."))
        .map(|l| format!("{l}\n"))
        .collect();
    game.apply_save(&SaveData::from_text(&old).unwrap()).unwrap();
    assert_eq!(game.skills.level(FARMING), 1);
}

#[test]
fn bad_skill_data_is_refused_and_changes_nothing() {
    let mut game = RpgGame::new();
    game.skills.gain(FARMING, 40).unwrap();
    let before = game.to_save().unwrap();
    for (key, value) in [("skill.farming.level", "99"), ("skill.farming.xp", "9999"), ("skill.fishing.level", "2"), ("skill.farming.level", "x")] {
        let mut data = game.to_save().unwrap();
        data.set(key, value).unwrap();
        assert!(game.apply_save(&data).is_err(), "{key}={value}");
        assert_eq!(game.to_save().unwrap(), before);
    }
}

// ---- shops and gold ----

pub(super) fn talk_through(game: &mut RpgGame) {
    for _ in 0..200 {
        if game.talk.is_none() {
            return;
        }
        game.update_talk(1.0, true, false, false);
    }
    panic!("the conversation never ended");
}

pub(super) fn keys() -> shop_screen::Keys {
    shop_screen::Keys::default()
}
