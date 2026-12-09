//! Tests: skills.

use super::*;

#[test]
fn experience_and_perks_follow_the_skill_data() {
    use engine_rpg::{SkillDb, SkillDef};
    let mut game = RpgGame::new();
    give(&mut game, "turnip_seed", 1);
    // A different data file: tilling is worth 7 and harvests pay +1 from level 2.
    game.skill_db = SkillDb::new(vec![
        SkillDef::new(FARMING, "Farming").with_perk("harvest", &[2]).with_xp("till", 7).with_xp("water", 1).with_xp("plant", 1).with_xp("harvest", 1),
        SkillDef::new(FORAGING, "Foraging").with_perk("pickup", &[2]).with_xp("forage", 1),
    ])
    .unwrap();
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::Hoe);
    game.use_tool().unwrap();
    assert_eq!(game.skills.xp(FARMING), 7, "tilling pays what the file says");
    game.skills.gain(FARMING, 1_000).unwrap();
    assert_eq!(progression::harvest_bonus(&game.skill_db, game.skills.level(FARMING)), 1, "the perk steps at the file's level");
}

pub(super) fn grow_ripe_turnip(game: &mut RpgGame) {
    game.farm.till("village", PLOT).unwrap();
    game.farm.plant(&game.crops, "village", PLOT, "turnip", Season::Spring).unwrap();
    grow(game, 4);
}

#[test]
fn everything_starts_at_level_one() {
    let game = RpgGame::new();
    assert_eq!((game.skills.level(FARMING), game.skills.level(FORAGING)), (1, 1));
    assert_eq!(game.skills.xp(FARMING), 0);
}

#[test]
fn farming_actions_earn_farming_experience() {
    let mut game = RpgGame::new();
    give(&mut game, "turnip_seed", 2);
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::Hoe);
    game.use_tool().unwrap();
    assert_eq!(game.skills.xp(FARMING), xp_of(&game, FARMING, "till"));
    game.select_tool(Tool::WateringCan);
    game.use_tool().unwrap(); // bare soil: nothing to look after yet
    assert_eq!(game.skills.xp(FARMING), xp_of(&game, FARMING, "till"), "watering bare soil earns nothing");
    game.select_tool(Tool::Seeds);
    game.use_tool().unwrap();
    assert_eq!(game.skills.xp(FARMING), xp_of(&game, FARMING, "till") + xp_of(&game, FARMING, "plant"));
    game.begin_day();
    game.select_tool(Tool::WateringCan);
    game.use_tool().unwrap(); // now there is a crop
    assert_eq!(game.skills.xp(FARMING), xp_of(&game, FARMING, "till") + xp_of(&game, FARMING, "plant") + xp_of(&game, FARMING, "water"));
}

#[test]
fn refused_actions_earn_nothing() {
    let mut game = RpgGame::new();
    aim_at(&mut game, (24, 19)); // outside the field
    assert!(game.use_tool().is_err());
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::WateringCan);
    assert!(game.use_tool().is_err(), "nothing tilled");
    game.select_tool(Tool::Hand);
    assert!(game.use_tool().is_err());
    assert_eq!(game.skills.xp(FARMING), 0);
}

#[test]
fn harvesting_earns_more_for_slower_crops() {
    let mut game = RpgGame::new();
    grow_ripe_turnip(&mut game);
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::Hand);
    game.use_tool().unwrap();
    assert_eq!(game.skills.xp(FARMING), progression::harvest_xp(&game.skill_db, 4));
}

#[test]
fn reaching_a_level_is_announced_in_the_message() {
    let mut game = RpgGame::new();
    game.skills.gain(FARMING, 29).unwrap(); // one short of level 2 (needs 30)
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::Hoe);
    let message = game.use_tool().unwrap();
    assert_eq!(message, "Tilled the soil. Farming level 2!");
    assert_eq!(game.skills.level(FARMING), 2);
}

#[test]
fn a_high_farming_level_brings_in_bigger_harvests() {
    let mut game = RpgGame::new();
    game.skills.gain(FARMING, 240).unwrap(); // level 5
    assert_eq!(game.skills.level(FARMING), 5);
    grow_ripe_turnip(&mut game);
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::Hand);
    assert!(game.use_tool().unwrap().starts_with("Harvested Turnip x2."));
    assert_eq!(game.inventory.count("turnip"), 2);
}

#[test]
fn the_bonus_needs_room_in_the_bag_too() {
    let mut game = RpgGame::new();
    game.skills.gain(FARMING, 240).unwrap();
    grow_ripe_turnip(&mut game);
    for item in ["apple", "potion", "old_key", "turnip_seed", "tomato_seed", "pumpkin_seed", "tomato"] {
        give(&mut game, item, 1);
    }
    give(&mut game, "turnip", 98); // one slot, with room for 1 more but the harvest is 2
    assert_eq!(game.inventory.len(), 8, "the bag is full of different things");
    assert_eq!(game.inventory.room_for(&game.assets.db, "turnip").unwrap(), 1);
    aim_at(&mut game, PLOT);
    game.select_tool(Tool::Hand);
    assert_eq!(game.use_tool().unwrap_err(), "Your bag is full.");
    assert!(game.farm.plot("village", PLOT).unwrap().is_ripe(&game.crops), "the crop is still there");
}

#[test]
fn foraged_pickups_earn_experience_and_others_do_not() {
    let mut game = RpgGame::new();
    stand_on(&mut game, "apple1");
    game.step(1.0 / 60.0);
    assert_eq!(game.skills.xp(FORAGING), xp_of(&game, FORAGING, "forage"));
    stand_on(&mut game, "potion1");
    game.step(1.0 / 60.0);
    assert_eq!(game.skills.xp(FORAGING), xp_of(&game, FORAGING, "forage"), "a potion is not foraged");
    stand_on(&mut game, "turnipseeds");
    game.step(1.0 / 60.0);
    assert_eq!(game.skills.xp(FORAGING), xp_of(&game, FORAGING, "forage"), "seeds are not foraged");
}

#[test]
fn a_skilled_forager_finds_extra() {
    let mut game = RpgGame::new();
    game.skills.gain(FORAGING, 80).unwrap(); // level 3
    assert_eq!(game.skills.level(FORAGING), 3);
    stand_on(&mut game, "apple1");
    game.step(1.0 / 60.0);
    assert_eq!(game.inventory.count("apple"), 2, "1 on the ground + 1 bonus");
    assert_eq!(game.toast.as_ref().unwrap().0, "Picked up Apple x2");
    stand_on(&mut game, "potion1");
    game.step(1.0 / 60.0);
    assert_eq!(game.inventory.count("potion"), 1, "no bonus for things that are not foraged");
}

#[test]
fn a_nearly_full_bag_keeps_the_rest_of_a_foraged_pickup_on_the_ground() {
    let mut game = RpgGame::new();
    game.skills.gain(FORAGING, 80).unwrap();
    for item in ["potion", "old_key", "turnip_seed", "tomato_seed", "pumpkin_seed", "tomato", "pumpkin"] {
        give(&mut game, item, 1);
    }
    give(&mut game, "apple", 8); // 7 more fit in the stack (max 9)... 1 left
    assert_eq!(game.inventory.room_for(&game.assets.db, "apple").unwrap(), 1);
    stand_on(&mut game, "apple3"); // 2 on the ground + 1 bonus = 3, only 1 fits
    game.step(1.0 / 60.0);
    assert_eq!(game.inventory.count("apple"), 9);
    let left = game.area.pickups.iter().find(|p| p.key == "village/apple3").expect("still on the ground");
    assert!(left.qty >= 1 && left.qty <= 2, "{}", left.qty);
    assert!(!game.picked.contains("village/apple3"));
}

#[test]
fn skills_show_in_the_pause_menu() {
    let mut game = RpgGame::new();
    game.open_pause();
    game.update_pause(false, false, false, true); // Equipment
    game.update_pause(false, false, false, true); // Skills
    game.update_pause(true, false, false, false);
    assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Skills);
    game.update_pause(false, true, false, false); // back
    assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Main);
    let mut renderer = Renderer::new(800, 600);
    game.skills.gain(FARMING, 1_000_000).unwrap(); // a maxed skill draws too
    game.update_pause(true, false, false, false);
    let pause = game.pause.as_ref().unwrap();
    draw_pause(&mut renderer, pause, &game.inventory, &game.assets.db, &game.hero, &game.calendar, &game.skills, &game.skill_db, game.volume, game.muted, (&game.assets.quests, &game.quests, &game.species), &game.equipment);
}

/// Moves the pause menu's cursor onto the Volume entry.
pub(super) fn select_volume_entry(game: &mut RpgGame) {
    game.open_pause();
    for _ in 0..VOLUME_ENTRY {
        game.update_pause(false, false, false, true);
    }
    assert_eq!(game.pause.as_ref().unwrap().main.selected(), Some(VOLUME_ENTRY));
    assert_eq!(PAUSE_ENTRIES[VOLUME_ENTRY], "Volume");
}
