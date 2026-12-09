//! Tests for the whole game, by feature. This file holds what several of them share.

use super::*;
use engine_rpg::{calendar::DAY_MINUTES, Season};
use progression::{FARMING, FORAGING};

mod bag_and_saving_tests;
mod hot_reload_tests;
mod battles_tests;
mod controls_tests;
mod equipment_tests;
mod farming_tests;
mod hero_saves_tests;
mod places_tests;
mod quests_tests;
mod ranch_tests;
mod shops_tests;
mod skills_tests;
mod sound_tests;
mod title_tests;
mod volume_tests;
mod world_tests;

#[allow(unused_imports)]
use bag_and_saving_tests::*;
#[allow(unused_imports)]
use hot_reload_tests::*;
#[allow(unused_imports)]
use battles_tests::*;
#[allow(unused_imports)]
use controls_tests::*;
#[allow(unused_imports)]
use equipment_tests::*;
#[allow(unused_imports)]
use farming_tests::*;
#[allow(unused_imports)]
use hero_saves_tests::*;
#[allow(unused_imports)]
use places_tests::*;
#[allow(unused_imports)]
use quests_tests::*;
#[allow(unused_imports)]
use ranch_tests::*;
#[allow(unused_imports)]
use shops_tests::*;
#[allow(unused_imports)]
use skills_tests::*;
#[allow(unused_imports)]
use sound_tests::*;
#[allow(unused_imports)]
use title_tests::*;
#[allow(unused_imports)]
use volume_tests::*;
#[allow(unused_imports)]
use world_tests::*;

pub(super) fn settle(game: &mut RpgGame, input: Vec2, steps: usize) {
    game.input = input;
    for _ in 0..steps {
        game.step(1.0 / 60.0);
    }
}

pub(super) fn body_at_spawn(game: &RpgGame, name: &str) -> Vec2 {
    let feet = game.area.objects.spawn(name).expect("spawn exists");
    Vec2::new(feet.x, feet.y - FEET_OFFSET)
}

/// Puts the player just below the NPC `name`, facing up at it.
pub(super) fn stand_below(game: &mut RpgGame, name: &str) {
    let npc = game.area.npcs.iter().find(|n| n.name == name).expect("npc exists");
    game.pos = Vec2::new(npc.rect.center().x, npc.rect.max.y + FEET_OFFSET + 1.0);
    game.prev_pos = game.pos;
    game.mover.steer(Vec2::new(0.0, -1.0)); // face up
}

pub(super) fn assets() -> Assets {
    Assets::load()
}

pub(super) fn load(name: &str, assets: &Assets) -> Result<Area, String> {
    load_area(name, assets, &HashSet::new(), &HashSet::new(), &HashSet::new())
}

/// A fresh game that saves to its own temporary file.
pub(super) fn game_with_save_file(tag: &str) -> RpgGame {
    let mut game = RpgGame::new();
    let dir = std::env::temp_dir().join(format!("fire_opal_rpg_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    game.save_dir = dir.clone();
    game.save_path = dir.join("save.txt");
    game
}

pub(super) fn cleanup(game: &RpgGame) {
    let _ = std::fs::remove_dir_all(game.save_path.parent().unwrap());
}

/// Puts the player on top of the pickup called `name` in the current map.
pub(super) fn stand_on(game: &mut RpgGame, name: &str) {
    let key = format!("{}/{name}", game.area.name);
    let pickup = game.area.pickups.iter().find(|p| p.key == key).expect("pickup exists");
    game.pos = pickup.rect.center();
    game.prev_pos = game.pos;
}
