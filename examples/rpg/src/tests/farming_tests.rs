//! Tests: farming.

use super::*;

#[test]
fn fields_and_beds_come_from_the_maps() {
    let game = RpgGame::new();
    assert_eq!(game.area.fields.len(), 1);
    assert!(game.area.beds.is_empty());
    let cabin = load("cabin", &game.assets).unwrap();
    assert_eq!(cabin.beds.len(), 1);
    assert!(cabin.fields.is_empty());
}

#[test]
fn the_game_starts_on_the_first_spring_morning() {
    let game = RpgGame::new();
    assert_eq!(game.calendar.date_text(), "Spring 1, Year 1");
    assert_eq!(game.calendar.clock_text(), "6:00 AM");
    assert!(game.farm.is_empty());
}

#[test]
fn tools_work_on_the_tile_in_front_and_only_inside_a_field() {
    let mut game = RpgGame::new();
    aim_at(&mut game, (24, 19)); // just left of the field
    assert_eq!(game.use_tool().unwrap_err(), "You can't farm here.");
    aim_at(&mut game, PLOT);
    assert_eq!(game.use_tool().unwrap(), "Tilled the soil.");
    assert!(game.farm.plot("village", PLOT).is_some());
    assert!(game.farm.plot("village", (24, 19)).is_none());
    assert_eq!(game.use_tool().unwrap_err(), "The soil is already tilled.");
}

#[test]
fn the_target_tile_follows_where_the_player_faces() {
    let mut game = RpgGame::new();
    let middle = game.area.map.tile_rect(27, 19).center();
    game.pos = middle;
    for (dir, expected) in [
        (Vec2::new(1.0, 0.0), (28, 19)),
        (Vec2::new(-1.0, 0.0), (26, 19)),
        (Vec2::new(0.0, -1.0), (27, 18)),
        (Vec2::new(0.0, 1.0), (27, 20)),
    ] {
        game.mover.steer(dir);
        assert_eq!(game.target_tile(), expected);
    }
}

#[test]
fn a_crop_goes_from_seed_to_harvest() {
    let mut game = RpgGame::new();
    give(&mut game, "turnip_seed", 3);
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::Hoe);
    game.use_tool().unwrap();
    game.select_tool(Tool::WateringCan);
    assert_eq!(game.use_tool().unwrap(), "Watered.");
    assert!(game.use_tool().unwrap_err().contains("already watered"));
    game.select_tool(Tool::Seeds);
    assert_eq!(game.use_tool().unwrap(), "Planted Turnip.");
    assert_eq!(game.inventory.count("turnip_seed"), 2);
    game.select_tool(Tool::Hand);
    assert!(game.use_tool().unwrap_err().contains("isn't ripe"));

    game.begin_day(); // watered earlier today
    grow(&mut game, 3);
    assert_eq!(game.use_tool().unwrap(), "Harvested Turnip x1.");
    assert_eq!(game.inventory.count("turnip"), 1);
    assert!(game.farm.plot("village", PLOT).unwrap().crop.is_none());
    assert!(game.use_tool().unwrap_err().contains("nothing to pick"));
}

#[test]
fn planting_needs_seeds_and_the_right_season_and_wastes_nothing() {
    let mut game = RpgGame::new();
    aim_at(&mut game, PLOT);
    game.use_tool().unwrap(); // hoe
    game.select_tool(Tool::Seeds);
    assert_eq!(game.use_tool().unwrap_err(), "You have no Turnip seeds.");

    give(&mut game, "turnip_seed", 1);
    game.calendar = Calendar::at(28, 0); // Summer 1
    assert_eq!(game.use_tool().unwrap_err(), "Turnip won't grow in Summer.");
    assert_eq!(game.inventory.count("turnip_seed"), 1, "the seed is not used up");
    assert!(game.farm.plot("village", PLOT).unwrap().crop.is_none());
}

#[test]
fn choosing_seeds_again_cycles_through_the_crops() {
    let mut game = RpgGame::new();
    let name = |g: &RpgGame| g.seed_in_hand().unwrap().0;
    game.select_tool(Tool::Seeds);
    assert_eq!(name(&game), "Turnip");
    game.select_tool(Tool::Seeds);
    assert_eq!(name(&game), "Tomato");
    game.select_tool(Tool::Seeds);
    game.select_tool(Tool::Seeds);
    assert_eq!(name(&game), "Turnip", "wraps round");
    game.select_tool(Tool::Hoe);
    game.select_tool(Tool::Seeds);
    assert_eq!(name(&game), "Turnip", "coming back from another tool keeps the choice");
}

#[test]
fn a_full_bag_cannot_take_the_harvest_and_the_crop_stays() {
    let mut game = RpgGame::new();
    game.farm.till("village", PLOT).unwrap();
    game.farm.plant(&game.crops, "village", PLOT, "turnip", Season::Spring).unwrap();
    grow(&mut game, 4);
    for item in ["apple", "potion", "old_key", "turnip_seed", "tomato_seed", "pumpkin_seed", "tomato", "pumpkin"] {
        give(&mut game, item, 1);
    }
    assert_eq!(game.inventory.len(), 8);
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::Hand);
    assert_eq!(game.use_tool().unwrap_err(), "Your bag is full.");
    assert!(game.farm.plot("village", PLOT).unwrap().is_ripe(&game.crops), "still there to pick later");
}

#[test]
fn sleeping_in_the_bed_heals_and_starts_the_next_day() {
    let mut game = RpgGame::new();
    game.enter("cabin", "door").unwrap();
    let bed = game.area.beds[0];
    game.hero.set_hp(2);
    game.pos = Vec2::new(bed.center().x, bed.max.y + PLAYER_BOX / 2.0 + 1.0);
    game.prev_pos = game.pos;
    game.mover.steer(Vec2::new(0.0, -1.0));
    assert!(game.bed_in_front().is_some());
    assert!(game.try_sleep());
    assert_eq!(game.calendar.date_text(), "Spring 2, Year 1");
    assert_eq!(game.calendar.clock_text(), "6:00 AM");
    assert_eq!(game.hero.hp(), game.hero.max_hp());
    assert!(game.toast.as_ref().unwrap().0.starts_with("Good morning!"));
}

#[test]
fn you_cannot_sleep_away_from_the_bed_and_the_bed_is_solid() {
    let mut game = RpgGame::new();
    assert!(!game.try_sleep());
    assert_eq!(game.calendar.day(), 0);
    game.enter("cabin", "door").unwrap();
    assert!(!game.try_sleep(), "standing at the door is not at the bed");
    let bed = game.area.beds[0];
    assert!(RpgGame::area_blocks(&game.area, Rect::from_center(bed.center(), Vec2::splat(10.0))));
}

#[test]
fn crops_grow_while_the_hero_sleeps() {
    let mut game = RpgGame::new();
    game.farm.till("village", PLOT).unwrap();
    game.farm.plant(&game.crops, "village", PLOT, "turnip", Season::Spring).unwrap();
    game.farm.water("village", PLOT).unwrap();
    game.enter("cabin", "door").unwrap();
    game.sleep_in_bed();
    let age = game.farm.plot("village", PLOT).unwrap().crop.as_ref().unwrap().age;
    assert_eq!(age, 1);
    assert!(!game.farm.plot("village", PLOT).unwrap().watered, "the soil dried overnight");
}

#[test]
fn passing_out_at_bedtime_wakes_you_in_the_cabin() {
    let mut game = RpgGame::new();
    game.hero.set_hp(2);
    game.calendar = Calendar::at(0, DAY_MINUTES - 1);
    game.tick_time(10.0);
    assert_eq!(game.area.name, "cabin");
    assert_eq!(game.calendar.day(), 1);
    assert_eq!(game.hero.hp(), game.hero.max_hp() / 2, "only half health after collapsing");
    assert!(game.toast.as_ref().unwrap().0.starts_with("You passed out."));
    game.hero.set_hp(game.hero.max_hp());
    game.calendar = Calendar::at(1, DAY_MINUTES - 1);
    game.tick_time(10.0);
    assert_eq!(game.hero.hp(), game.hero.max_hp(), "never takes health away");
}

#[test]
fn the_clock_stops_during_conversations_menus_and_battles() {
    let mut game = RpgGame::new();
    game.tick_time(10.0);
    let running = game.calendar.minutes_since_wake();
    assert!(running > 0);
    game.open_pause();
    game.tick_time(100.0);
    assert_eq!(game.calendar.minutes_since_wake(), running, "menu open");
    game.pause = None;
    stand_on_foe(&mut game, "slime1");
    game.step(1.0 / 60.0);
    assert!(game.battle.is_some());
    game.tick_time(100.0);
    assert_eq!(game.calendar.minutes_since_wake(), running, "mid-battle");
    game.battle = None;
    game.tick_time(10.0);
    assert!(game.calendar.minutes_since_wake() > running);
}

#[test]
fn a_new_season_is_announced_and_withers_the_wrong_crops() {
    let mut game = RpgGame::new();
    game.farm.till("village", PLOT).unwrap();
    game.farm.plant(&game.crops, "village", PLOT, "turnip", Season::Spring).unwrap();
    game.calendar = Calendar::at(27, 0); // Spring 28
    let line = game.begin_day();
    assert!(line.starts_with("A new season begins: Summer!"), "{line}");
    assert!(line.contains("withered"), "{line}");
    assert!(game.farm.plot("village", PLOT).unwrap().crop.is_none());
}

#[test]
fn ripe_crops_are_mentioned_in_the_morning() {
    let mut game = RpgGame::new();
    game.farm.till("village", PLOT).unwrap();
    game.farm.plant(&game.crops, "village", PLOT, "turnip", Season::Spring).unwrap();
    grow(&mut game, 3);
    game.farm.water("village", PLOT).unwrap();
    let line = game.begin_day();
    assert!(line.contains("1 crop(s) are ripe!"), "{line}");
}

#[test]
fn it_is_dark_outside_at_night_but_never_indoors() {
    let mut game = RpgGame::new();
    assert!(game.night_tint() > 0.0 && game.night_tint() < 0.3, "a slightly dim dawn");
    game.calendar = Calendar::at(0, 60); // 7 AM
    assert_eq!(game.night_tint(), 0.0, "bright morning");
    game.calendar = Calendar::at(0, 6 * 60); // noon
    assert_eq!(game.night_tint(), 0.0);
    game.calendar = Calendar::at(0, 15 * 60); // 9 PM
    assert!((game.night_tint() - DARKEST_NIGHT).abs() < 1e-5);
    game.calendar = Calendar::at(0, 13 * 60 + 30); // 7:30 PM: dusk
    assert!(game.night_tint() > 0.0 && game.night_tint() < DARKEST_NIGHT);
    game.enter("cabin", "door").unwrap();
    assert_eq!(game.night_tint(), 0.0);
}

#[test]
fn the_calendar_and_farm_survive_a_save() {
    let mut game = game_with_save_file("farm");
    game.calendar = Calendar::at(30, 400);
    game.farm.till("village", PLOT).unwrap();
    game.farm.till("village", (26, 19)).unwrap();
    game.farm.water("village", (26, 19)).unwrap();
    game.save_game(&game.save_path.clone()).unwrap();

    let mut fresh = RpgGame::new();
    fresh.load_game(&game.save_path).unwrap();
    assert_eq!(fresh.calendar, game.calendar);
    assert_eq!(fresh.farm, game.farm);
    cleanup(&game);
}

#[test]
fn saves_from_before_farming_load_with_a_fresh_calendar_and_empty_fields() {
    let mut game = RpgGame::new();
    let old: String = game
        .to_save()
        .unwrap()
        .to_text()
        .lines()
        .filter(|l| !l.starts_with("calendar.") && !l.starts_with("farm."))
        .map(|l| format!("{l}\n"))
        .collect();
    game.calendar = Calendar::at(50, 100);
    game.farm.till("village", PLOT).unwrap();
    game.apply_save(&SaveData::from_text(&old).unwrap()).unwrap();
    assert_eq!(game.calendar, Calendar::new());
    assert!(game.farm.is_empty());
}

#[test]
fn bad_calendar_or_farm_data_is_refused_and_changes_nothing() {
    let mut game = RpgGame::new();
    game.farm.till("village", PLOT).unwrap();
    let before = game.to_save().unwrap();
    for (key, value) in [
        ("calendar.minutes", "99999"),
        ("calendar.day", "-3"),
        ("farm.village.1.1", "soggy"),
        ("farm.village.1.1", "dry corn 1"),
        ("farm.village.x.1", "dry"),
    ] {
        let mut data = game.to_save().unwrap();
        data.set(key, value).unwrap();
        assert!(game.apply_save(&data).is_err(), "{key}={value}");
        assert_eq!(game.to_save().unwrap(), before, "{key}={value} must change nothing");
    }
}

#[test]
fn healing_works_on_harvested_crops() {
    let mut game = RpgGame::new();
    give(&mut game, "pumpkin", 1);
    game.hero.set_hp(1);
    game.open_pause();
    game.update_pause(true, false, false, false); // Items
    game.update_pause(true, false, false, false); // use
    assert_eq!(game.hero.hp(), 15, "a pumpkin heals 14");
    assert_eq!(game.inventory.count("pumpkin"), 0);
}

// ---- sound ----
