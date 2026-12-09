//! Tests: ranch.

use super::*;

#[test]
fn a_tamed_slime_joins_the_ranch_and_leaves_the_map() {
    let mut joined = false;
    for seed in 0..40 {
        let game = tame_the_slime(seed, 6);
        if game.ranch.len() == 1 {
            assert_eq!(game.ranch.creatures()[0].species, "slime");
            assert!(game.battle.is_none());
            assert!(game.defeated.contains("village/slime1"), "a tamed foe doesn't come back");
            assert!(game.area.foes.iter().all(|f| f.key != "village/slime1"));
            assert!(game.inventory.count(battle::TREAT) < 6, "the treat was used");
            joined = true;
            break;
        }
    }
    assert!(joined, "a slime should be tamed within 40 seeds");
}

#[test]
fn without_treats_nothing_is_tamed() {
    let game = tame_the_slime(1, 0);
    assert!(game.ranch.is_empty());
    assert!(game.battle.is_some(), "the fight is still on");
}

#[test]
fn the_barn_is_solid_and_opens_the_ranch_when_faced() {
    let mut game = RpgGame::new();
    let barn = game.area.barns[0];
    assert!(RpgGame::area_blocks(&game.area, Rect::from_center(barn.center(), Vec2::splat(10.0))));
    game.pos = Vec2::new(barn.center().x, barn.max.y + PLAYER_BOX / 2.0 + 1.0);
    game.prev_pos = game.pos;
    game.mover.steer(Vec2::new(0.0, -1.0));
    assert!(game.barn_in_front().is_some());
    assert!(game.try_open_barn());
    assert!(game.ranch_screen.is_some() && !game.time_flows());
    game.update_ranch(ranch_screen::Keys { back: true, ..Default::default() });
    assert!(game.ranch_screen.is_none() && game.time_flows());
}

#[test]
fn walking_up_to_the_barn_does_nothing_unless_facing_it() {
    let mut game = RpgGame::new();
    assert!(!game.try_open_barn(), "nowhere near the barn");
}

#[test]
fn a_fed_creature_makes_goods_overnight_and_the_morning_says_so() {
    let mut game = RpgGame::new();
    game.ranch.add(&game.species, "slime").unwrap();
    give(&mut game, "apple", 1);
    game.ranch.feed(&game.species, &game.assets.db, &mut game.inventory, 0).unwrap();
    let line = game.begin_day();
    assert!(line.contains("1 goods waiting at the barn"), "{line}");
    game.ranch.collect(&game.species, &game.assets.db, &mut game.inventory);
    assert_eq!(game.inventory.count("slime_jelly"), 1);
    let line = game.begin_day();
    assert!(line.contains("Slime went hungry"), "{line}");
}

#[test]
fn the_ranch_survives_saving_and_older_saves_have_an_empty_one() {
    let mut game = RpgGame::new();
    game.ranch.add(&game.species, "bat").unwrap();
    let data = game.to_save().unwrap();
    let mut other = RpgGame::new();
    other.apply_save(&data).unwrap();
    assert_eq!(other.ranch, game.ranch);

    let text = data.to_text();
    let old: String = text.lines().filter(|l| !l.starts_with("ranch.")).map(|l| format!("{l}\n")).collect();
    other.apply_save(&SaveData::from_text(&old).unwrap()).unwrap();
    assert!(other.ranch.is_empty());
}

#[test]
fn a_bad_ranch_in_a_save_is_refused_and_changes_nothing() {
    let mut game = RpgGame::new();
    game.ranch.add(&game.species, "slime").unwrap();
    let mut data = game.to_save().unwrap();
    data.set("ranch.0.species", "dragon").unwrap();
    let before = game.to_save().unwrap();
    assert!(game.apply_save(&data).is_err());
    assert_eq!(game.to_save().unwrap(), before);
}

#[test]
fn the_general_store_sells_treats() {
    let db = items::item_db();
    let store = shops::general_store(&db);
    assert!(store.stock(engine_rpg::Season::Spring).iter().any(|l| l.item == battle::TREAT));
}

// ---- companions ----

pub(super) fn with_companion(species: &str) -> RpgGame {
    let mut game = RpgGame::new();
    game.ranch.add(&game.species, species).unwrap();
    game.ranch.set_companion(&game.species, Some(0)).unwrap();
    game.reset_follower();
    game
}

#[test]
fn the_companion_trails_the_hero_and_stays_a_little_way_back() {
    let mut game = with_companion("slime");
    assert!(game.companion_sprite().is_some());
    let start = game.pos;
    game.input = Vec2::new(0.0, 1.0);
    for _ in 0..120 {
        game.step(1.0 / 60.0);
    }
    assert!(game.pos.y > start.y + 20.0, "the hero moved");
    let gap = (game.pos - game.follower).length();
    assert!(gap >= FOLLOW_GAP * 0.9 && gap < FOLLOW_GAP * 4.0, "gap {gap}");
    // Standing still lets it catch up but never stand on top of the hero.
    game.input = Vec2::ZERO;
    for _ in 0..200 {
        game.step(1.0 / 60.0);
    }
    assert!((game.pos - game.follower).length() >= FOLLOW_GAP * 0.9);
}

#[test]
fn nobody_follows_without_a_companion() {
    let mut game = RpgGame::new();
    assert!(game.companion_sprite().is_none());
    game.input = Vec2::new(1.0, 0.0);
    for _ in 0..30 {
        game.step(1.0 / 60.0);
    }
    assert!(game.trail.is_empty());
}

#[test]
fn warping_puts_the_companion_beside_the_hero() {
    let mut game = with_companion("bat");
    game.follower = Vec2::new(-999.0, -999.0);
    game.enter("cabin", "door").unwrap();
    assert!((game.follower - game.pos).length() < FOLLOW_GAP * 2.0);
}

#[test]
fn a_companion_with_a_special_move_still_joins_the_battle() {
    for species in ["slime", "bat"] {
        let mut game = with_companion(species);
        assert!(game.species.get(species).unwrap().ability.is_some());
        game.start_battle(0);
        assert!(game.battle.as_ref().unwrap().ally_standing(), "{species} joins with its ability");
    }
}

#[test]
fn the_companion_fights_and_grows_fonder_after_a_win() {
    let mut won = false;
    for seed in 0..40 {
        let mut game = with_companion("slime");
        game.rng = Rng::new(seed);
        let foe = game.area.foes.iter().position(|f| f.kinds.len() == 1 && f.kinds[0].id == "slime").unwrap();
        game.start_battle(foe);
        assert!(game.battle.as_ref().unwrap().ally_standing(), "the companion joins");
        for _ in 0..400 {
            let Some(screen) = game.battle.as_ref() else { break };
            if screen.phase() == battle::Phase::Menu {
                press_battle(&mut game, CONFIRM_KEY); // Attack
            } else {
                press_battle(&mut game, CONFIRM_KEY);
            }
        }
        if game.battle.is_none() && game.defeated.contains("village/slime1") {
            assert_eq!(game.ranch.creatures()[0].bond(), engine_rpg::COMPANION_BOND);
            won = true;
            break;
        }
    }
    assert!(won, "some seed should win");
}

#[test]
fn the_companion_survives_a_save_and_load() {
    let mut game = with_companion("slime");
    game.ranch.add(&game.species, "bat").unwrap();
    let data = game.to_save().unwrap();
    let mut other = RpgGame::new();
    other.apply_save(&data).unwrap();
    assert_eq!(other.ranch.companion(), Some(0));
    assert!(other.companion_sprite().is_some());
}

#[test]
fn closing_the_ranch_after_choosing_brings_the_companion_out() {
    let mut game = RpgGame::new();
    game.ranch.add(&game.species, "slime").unwrap();
    game.ranch_screen = Some(RanchScreen::new(&game.ranch));
    game.update_ranch(ranch_screen::Keys { companion: true, ..Default::default() });
    game.update_ranch(ranch_screen::Keys { back: true, ..Default::default() });
    assert!(game.companion_sprite().is_some());
    assert!((game.follower - game.pos).length() < FOLLOW_GAP * 2.0);
}

pub(super) fn controls_keys(f: impl FnOnce(&mut controls_screen::Keys)) -> controls_screen::Keys {
    let mut keys = controls_screen::Keys::default();
    f(&mut keys);
    keys
}
