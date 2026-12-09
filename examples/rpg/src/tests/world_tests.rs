//! Tests: world.

use super::*;

#[test]
fn every_bundled_map_loads() {
    let assets = assets();
    for (name, _) in MAPS {
        let area = load(name, &assets).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(area.name, name);
    }
    assert!(load("nowhere", &assets).is_err());
}

#[test]
fn spawn_is_free() {
    let game = RpgGame::new();
    let rect = RpgGame::player_rect_at(game.pos);
    assert!(!game.area.map.overlaps_solid(rect));
    assert!(!game.hits_obstacle(rect));
}

#[test]
fn trees_come_from_the_map_and_block_only_at_the_trunk() {
    let game = RpgGame::new();
    assert_eq!(game.area.trees.len(), 9);
    assert_eq!(game.area.trunks.len(), 9);
    for trunk in &game.area.trunks {
        assert!(!game.area.map.overlaps_solid(*trunk), "a tree stands in a wall");
    }
}

#[test]
fn walking_moves_and_faces_the_right_way() {
    let mut game = RpgGame::new();
    let start = game.pos;
    settle(&mut game, Vec2::new(1.0, 0.0), 30);
    assert!(game.pos.x > start.x);
    assert_eq!(game.mover.facing(), Direction::Right);
    assert_eq!(game.mover.clip(), "walk_right");
}

#[test]
fn the_border_wall_holds_the_player_and_shows_idle() {
    let mut game = RpgGame::new();
    // Off the road: the road's east end is the way into the forest.
    game.pos = Vec2::new(game.pos.x, 12.0 * 32.0 + 16.0);
    game.prev_pos = game.pos;
    settle(&mut game, Vec2::new(1.0, 0.0), 1200); // far longer than the walk to the east wall
    assert!(!game.area.map.overlaps_solid(RpgGame::player_rect_at(game.pos)));
    assert_eq!(game.area.name, "village", "walking along open ground doesn't warp");
    assert_eq!(game.mover.clip(), "idle_right");
}

/// Walks in `dir` a little at a time until the map changes (or gives up).
pub(super) fn walk_until_map_changes(game: &mut RpgGame, dir: Vec2) {
    let from = game.area.name.clone();
    for _ in 0..200 {
        if game.area.name != from {
            return;
        }
        settle(game, dir, 10);
    }
}

#[test]
fn the_east_road_leads_through_the_forest_to_the_town_and_back_without_bouncing() {
    let mut game = RpgGame::new();
    walk_until_map_changes(&mut game, Vec2::new(1.0, 0.0));
    assert_eq!(game.area.name, "forest", "the road ends at the forest gate");
    assert!(!game.area.foes.is_empty(), "the forest has wild creatures");
    settle(&mut game, Vec2::new(0.0, 0.0), 30);
    assert_eq!(game.area.name, "forest", "arriving does not warp straight back");
    walk_until_map_changes(&mut game, Vec2::new(1.0, 0.0));
    assert_eq!(game.area.name, "town", "the forest road ends at the town gate");
    settle(&mut game, Vec2::new(0.0, 0.0), 30);
    assert_eq!(game.area.name, "town", "arriving does not warp straight back");
    walk_until_map_changes(&mut game, Vec2::new(-1.0, 0.0));
    assert_eq!(game.area.name, "forest", "the town's west gate leads back to the forest");
    settle(&mut game, Vec2::new(0.0, 0.0), 30);
    walk_until_map_changes(&mut game, Vec2::new(-1.0, 0.0));
    assert_eq!(game.area.name, "village", "the west end of the forest road leads home");
}

#[test]
fn tree_trunks_block_the_player() {
    let mut game = RpgGame::new();
    let trunk = *game.area.trunks.iter().find(|t| t.center().x > 900.0).expect("a tree east of the path");
    game.pos = Vec2::new(trunk.center().x - 96.0, trunk.center().y);
    game.prev_pos = game.pos;
    settle(&mut game, Vec2::new(1.0, 0.0), 300);
    assert!(!game.hits_obstacle(RpgGame::player_rect_at(game.pos)));
    assert!(game.pos.x < trunk.center().x, "walked through the trunk");
}

#[test]
fn the_cabin_door_leads_inside_and_back_out_without_bouncing() {
    let mut game = RpgGame::new();
    game.pos = body_at_spawn(&game, "cabin_door");
    game.prev_pos = game.pos;

    settle(&mut game, Vec2::new(0.0, -1.0), 60); // up through the door, then keep pushing up
    assert_eq!(game.area.name, "cabin");
    let inside = game.area.objects.spawn("door").unwrap();
    assert!(game.pos.distance(Vec2::new(inside.x, inside.y - FEET_OFFSET)) < 150.0);
    assert!(!game.area.map.overlaps_solid(RpgGame::player_rect_at(game.pos)));

    settle(&mut game, Vec2::new(0.0, 1.0), 60); // back down and out
    assert_eq!(game.area.name, "village");
    assert!(!game.camera_ready, "the camera re-centres after a warp");
}

#[test]
fn a_broken_warp_leaves_the_player_where_they_are() {
    let mut game = RpgGame::new();
    let before = game.pos;
    assert!(game.enter("nowhere", "start").is_err());
    assert!(game.enter("cabin", "no-such-spawn").is_err());
    assert_eq!(game.pos, before);
    assert_eq!(game.area.name, "village");
}

#[test]
fn npcs_come_from_the_map_and_block_walking() {
    let mut game = RpgGame::new();
    assert_eq!(game.area.npcs.len(), 2, "the Elder and the Merchant");
    stand_below(&mut game, "Elder");
    let before = game.pos;
    settle(&mut game, Vec2::new(0.0, -1.0), 60); // push up into the Elder
    assert!(game.pos.y < before.y + 0.01 && game.pos.y > before.y - 3.0, "walked into the NPC");
    assert!(!game.hits_obstacle(RpgGame::player_rect_at(game.pos)));
}

#[test]
fn talking_needs_an_npc_in_front() {
    let mut game = RpgGame::new();
    assert!(!game.start_talk(800.0), "nobody near the spawn");
    stand_below(&mut game, "Elder");
    game.mover.steer(Vec2::new(0.0, 1.0)); // turn away from the Elder
    assert!(!game.start_talk(800.0), "facing away");
    game.mover.steer(Vec2::new(0.0, -1.0));
    assert!(game.start_talk(800.0));
    assert!(game.talk.is_some());
}

#[test]
fn the_player_stands_still_while_talking() {
    let mut game = RpgGame::new();
    stand_below(&mut game, "Elder");
    game.start_talk(800.0);
    let before = game.pos;
    settle(&mut game, Vec2::new(1.0, 0.0), 30);
    assert_eq!(game.pos, before);
    assert_eq!(game.mover.clip(), "idle_up");
}

#[test]
fn a_text_property_becomes_pages_that_end_the_conversation() {
    let mut game = RpgGame::new();
    stand_below(&mut game, "Elder");
    game.start_talk(800.0);
    for _ in 0..10 {
        game.update_talk(100.0, true, false, false); // finish typing, then next page
        if game.talk.is_none() {
            break;
        }
    }
    assert!(game.talk.is_none(), "three pages end after a few confirms");
    assert_eq!(game.tips, 0);
}

#[test]
fn the_hermit_gives_a_tip_only_if_asked() {
    let mut game = RpgGame::new();
    game.enter("cabin", "door").unwrap();
    stand_below(&mut game, "Hermit");
    assert!(game.start_talk(800.0));
    game.update_talk(100.0, false, false, false); // type the page out
    game.update_talk(0.0, true, false, false); // "Yes please" (the first choice)
    game.update_talk(100.0, false, false, false);
    game.update_talk(0.0, true, false, false); // finish the advice page
    assert!(game.talk.is_none());
    assert_eq!(game.tips, 1);

    assert!(game.start_talk(800.0));
    game.update_talk(100.0, false, false, false);
    game.update_talk(0.0, false, false, true); // down to "No thanks"
    game.update_talk(0.0, true, false, false);
    game.update_talk(100.0, false, false, false);
    game.update_talk(0.0, true, false, false);
    assert!(game.talk.is_none());
    assert_eq!(game.tips, 1, "declining gives no tip");
}

#[test]
fn every_npc_has_a_valid_script() {
    let assets = assets();
    for (name, _) in MAPS {
        load(name, &assets).unwrap_or_else(|e| panic!("{e}"));
    }
    assert!(npc_script("X", &Properties::default()).is_err(), "needs text or script");
}

#[test]
fn dialogue_text_fits_the_box() {
    let wrap = dialogue_wrap(800.0);
    for line in wrap("A fairly long sentence that has to wrap across more than one line of the box, for sure.") {
        assert!(measure_text(&line, TEXT_SCALE).0 as f32 <= 800.0 - 2.0 * BOX_MARGIN - 2.0 * BOX_PADDING);
    }
}

#[test]
fn every_clip_the_mover_can_ask_for_exists() {
    for dir in Direction::ALL {
        for walking in [false, true] {
            let mut m = TopDownMover::new(1.0).with_facing(dir);
            m.report_motion(if walking { Vec2::new(1.0, 0.0) } else { Vec2::ZERO });
            let mut animator = make_player_animator(&make_character_sheet(PLAYER_SHIRT));
            assert!(animator.play(m.clip()), "missing clip {}", m.clip());
            assert_eq!(animator.current_name(), Some(m.clip()));
        }
    }
}
