//! Tests: battles.

use super::*;

#[test]
fn every_pickup_names_a_real_item() {
    let assets = assets();
    for (name, _) in MAPS {
        let area = load(name, &assets).unwrap_or_else(|e| panic!("{e}"));
        for pickup in &area.pickups {
            assert!(assets.db.get(&pickup.item).is_some());
            assert!(pickup.qty >= 1);
        }
    }
}

// ---- combat ----

pub(super) const PRESS: Keys = Keys { confirm: true, back: false, up: false, down: false };

pub(super) fn stand_on_foe(game: &mut RpgGame, name: &str) {
    let key = format!("{}/{name}", game.area.name);
    let foe = game.area.foes.iter().find(|f| f.key == key).expect("enemy exists");
    game.pos = foe.rect.center();
    game.prev_pos = game.pos;
}

/// Presses confirm (Attack, then whatever comes next) until the battle is over.
pub(super) fn fight_on(game: &mut RpgGame) {
    for _ in 0..400 {
        if game.battle.is_none() {
            return;
        }
        game.update_battle(0.0, PRESS);
    }
    panic!("the battle never ended");
}

#[test]
fn enemies_come_from_the_map() {
    let game = RpgGame::new();
    let keys: Vec<&str> = game.area.foes.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["village/slime1", "village/pack1", "village/bat1"]);
    let pack = &game.area.foes[1];
    assert_eq!(pack.kinds.iter().map(|k| k.id).collect::<Vec<_>>(), ["slime", "bat"]);
    assert!(load("cabin", &game.assets).unwrap().foes.is_empty());
}

#[test]
fn enemies_need_valid_names_and_kinds() {
    let assets = assets();
    let broken = |from: &str, to: &str| {
        let text = MAPS[0].1.replace(from, to);
        let tiled = TiledMap::from_json_str(&text).unwrap();
        MapObjects::from_tiled(&tiled, SCALE).unwrap();
        text
    };
    for (from, to, wanted) in [
        ("\"value\": \"slime\"", "\"value\": \"dragon\"", "dragon"),
        ("\"name\": \"slime1\"", "\"name\": \"Slime One\"", "an enemy"),
    ] {
        let text = broken(from, to);
        let tiled = TiledMap::from_json_str(&text).unwrap();
        let objects = MapObjects::from_tiled(&tiled, SCALE).unwrap();
        // load_area reads the bundled text, so check the same rules directly.
        let err = objects
            .props_of("enemy")
            .find_map(|p| {
                check_key_name("village", "an enemy", &p.name)
                    .and_then(|_| enemies::parse_kinds(p.properties.get_str("kinds").unwrap_or("")).map(|_| ()))
                    .err()
            })
            .expect("the edit should break an enemy");
        assert!(err.contains(wanted), "{err}");
    }
    assert!(load("village", &assets).is_ok());
}

#[test]
fn touching_an_enemy_starts_a_battle_and_freezes_the_player() {
    let mut game = RpgGame::new();
    stand_on_foe(&mut game, "slime1");
    game.step(1.0 / 60.0);
    assert!(game.battle.is_some());
    assert_eq!(game.battle_foe.as_deref(), Some("village/slime1"));
    let before = game.pos;
    settle(&mut game, Vec2::new(1.0, 0.0), 30);
    assert_eq!(game.pos, before, "no walking mid-battle");
}

#[test]
fn walking_up_to_an_enemy_starts_a_battle() {
    let mut game = RpgGame::new();
    let foe = game.area.foes[0].rect.center();
    game.pos = Vec2::new(foe.x - 90.0, foe.y);
    game.prev_pos = game.pos;
    settle(&mut game, Vec2::new(1.0, 0.0), 120);
    assert!(game.battle.is_some(), "the hero walked into it");
}

#[test]
fn winning_removes_the_enemy_for_good_and_gives_xp() {
    let mut game = RpgGame::new();
    game.rng = Rng::new(42);
    stand_on_foe(&mut game, "slime1");
    game.step(1.0 / 60.0);
    fight_on(&mut game);
    assert!(game.area.foes.iter().all(|f| f.key != "village/slime1"));
    assert!(game.defeated.contains("village/slime1"));
    assert_eq!(game.hero.xp(), 6, "a slime is worth 6 XP");
    assert!(game.hero.hp() >= 1);
    game.enter("cabin", "door").unwrap();
    game.enter("village", "start").unwrap();
    assert!(game.area.foes.iter().all(|f| f.key != "village/slime1"), "still gone after a map change");
    assert_eq!(game.area.foes.len(), 2);
}

#[test]
fn losing_sends_the_hero_home_at_full_health() {
    let mut game = RpgGame::new();
    game.rng = Rng::new(7);
    game.hero.set_hp(1);
    stand_on_foe(&mut game, "pack1");
    game.step(1.0 / 60.0);
    fight_on(&mut game);
    assert_eq!(game.hero.hp(), game.hero.max_hp());
    assert_eq!(game.area.name, START_MAP);
    assert_eq!(game.pos, body_at_spawn(&game, START_SPAWN));
    assert!(game.area.foes.iter().any(|f| f.key == "village/pack1"), "the enemies are still there");
    assert!(game.defeated.is_empty());
    assert!(game.toast.is_some());
    game.step(1.0 / 60.0);
    assert!(game.battle.is_none(), "no ambush on waking up");
}

#[test]
fn running_away_leaves_a_moment_before_the_enemy_can_start_another_fight() {
    let mut game = RpgGame::new();
    game.flee_cooldown = FLEE_COOLDOWN;
    stand_on_foe(&mut game, "bat1");
    game.step(1.0 / 60.0);
    assert!(game.battle.is_none(), "the cooldown protects the hero");
    for _ in 0..(FLEE_COOLDOWN * 60.0) as usize + 5 {
        game.step(1.0 / 60.0);
    }
    assert!(game.battle.is_some(), "after the cooldown it attacks again");
}

#[test]
fn the_pause_menu_cannot_open_during_a_battle() {
    let mut game = RpgGame::new();
    stand_on_foe(&mut game, "slime1");
    game.step(1.0 / 60.0);
    game.update_battle(0.0, Keys { back: true, ..Keys::default() });
    assert!(game.pause.is_none());
    assert!(game.battle.is_some());
}

#[test]
fn potions_used_in_battle_leave_the_bag() {
    let mut game = RpgGame::new();
    game.inventory.add(&items::item_db(), "potion", 1).unwrap();
    game.hero.set_hp(4);
    stand_on_foe(&mut game, "slime1");
    game.step(1.0 / 60.0);
    let down = Keys { down: true, ..Keys::default() };
    game.update_battle(0.0, down);
    game.update_battle(0.0, down); // Item
    game.update_battle(0.0, PRESS); // open the list
    game.update_battle(0.0, PRESS); // drink
    assert_eq!(game.inventory.count("potion"), 0);
}

#[test]
fn healing_from_the_pause_menu_works_and_never_wastes_items() {
    let mut game = RpgGame::new();
    let db = items::item_db();
    game.inventory.add(&db, "potion", 2).unwrap();
    game.inventory.add(&db, "old_key", 1).unwrap();
    game.hero.set_hp(5);
    game.open_pause();
    game.update_pause(true, false, false, false); // Items; the potion is selected
    game.update_pause(true, false, false, false); // use it
    assert_eq!(game.hero.hp(), 20, "a potion heals 20 but only up to the maximum");
    assert_eq!(game.inventory.count("potion"), 1);
    assert_eq!(game.pause.as_ref().unwrap().notice, "Potion restored 15 HP.");

    game.update_pause(true, false, false, false); // full health: not wasted
    assert_eq!(game.inventory.count("potion"), 1);
    assert!(game.pause.as_ref().unwrap().notice.contains("already full"));

    game.hero.set_hp(1);
    game.update_pause(false, false, false, true); // the key
    game.update_pause(true, false, false, false);
    assert!(game.pause.as_ref().unwrap().notice.contains("can't be used"));
    assert_eq!(game.inventory.count("old_key"), 1);
    assert_eq!(game.hero.hp(), 1);
}

#[test]
fn using_the_last_item_shrinks_the_menu_list() {
    let mut game = RpgGame::new();
    game.inventory.add(&items::item_db(), "apple", 1).unwrap();
    game.hero.set_hp(3);
    game.open_pause();
    game.update_pause(true, false, false, false);
    game.update_pause(true, false, false, false);
    assert!(game.inventory.is_empty());
    assert_eq!(game.pause.as_ref().unwrap().items.len(), 0);
    game.update_pause(true, false, false, false); // confirming an empty list is harmless
    assert_eq!(game.hero.hp(), 8);
}

/// Puts the player just south of the vault door on floor 2, facing it.
pub(super) fn stand_at_vault_door(game: &mut RpgGame) -> Rect {
    game.enter("hollow2", "up_stairs").unwrap();
    let door = game.area.doors.iter().find(|d| d.key == "hollow2/vault_door").expect("the vault door is shut").rect;
    game.pos = Vec2::new(door.center().x, door.max.y + PLAYER_BOX / 2.0 + 4.0);
    game.prev_pos = game.pos;
    game.mover = TopDownMover::new(WALK_SPEED).with_facing(Direction::Up);
    door
}
