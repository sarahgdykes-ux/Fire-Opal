//! Top-down RPG starter: four-way walking with directional animation, tile
//! and tree collision, a following camera, Y-sorting, and maps loaded from
//! Tiled JSON files (`assets/*.json`) with spawn points, warps between maps
//! and trees and NPCs placed as map objects, plus a typewriter dialogue box
//! with branching choices, items, menus and save files, and turn-based
//! battles against enemies placed in the maps, and a farm: a day/night clock
//! and calendar, crops that grow while you sleep, and a bed. Edit the maps in
//! the Tiled editor.

// Release builds on Windows open no console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use engine::{
    AnimationPlayMode, Animator, Engine, Game, Sound, SoundHandle, SoundSettings, Sprite, SpriteSheet, Texture,
    TileMap, Tileset,
};
use engine_core::{Color, Rect, Vec2};
use engine_graphics::{font::measure_text, Renderer};
use engine_input::KeyCode;
use engine_rpg::{
    find_interaction, wrap_text, y_sort, Calendar, Conversation, CropDb, Direction, Farm, Hero,
    Control, Controls, EquipSlot, FileWatcher, Equipment, Inventory, ItemDb, ListMenu, MapObjects, Node, ObjectiveKind, QuestDb, QuestLog, Rng, SaveData, SaveError, Script, SkillDb,
    Ranch, Skills, SlotState, SpeciesDb, TitleAction, TitleKeys, TitleMode, TitleScreen, TopDownMover, Volume, Wallet, Weather,
};
use engine_tiled::{Properties, TiledMap};

mod actions;
mod art;
mod battle;
mod chest_screen;
mod consts;
mod controls_screen;
mod craft_screen;
mod creatures;
mod dialogue;
mod enemies;
mod farming;
mod frame;
mod game;
mod items;
mod keymap;
mod music;
mod overlays;
mod pause;
mod progression;
mod quests;
mod ranch_screen;
mod recipes;
mod saving;
mod screens;
mod sfx;
mod source;
mod hot_reload;
mod shop_screen;
mod shops;
mod sound;
mod weather_fx;
mod world;
#[cfg(test)]
mod tests;

use battle::{BattleScreen, Finish, Keys};
use enemies::EnemyKind;
use farming::Tool;
use chest_screen::ChestScreen;
use craft_screen::CraftScreen;
use controls_screen::ControlsScreen;
use ranch_screen::RanchScreen;
use music::Track;
use sfx::Sfx;
use shop_screen::ShopScreen;

#[allow(unused_imports)]
use actions::*;
#[allow(unused_imports)]
use art::*;
#[allow(unused_imports)]
use consts::*;
#[allow(unused_imports)]
use dialogue::*;
#[allow(unused_imports)]
use frame::*;
#[allow(unused_imports)]
use game::*;
#[allow(unused_imports)]
use overlays::*;
#[allow(unused_imports)]
use pause::*;
#[allow(unused_imports)]
use saving::*;
#[allow(unused_imports)]
use screens::*;
#[allow(unused_imports)]
use sound::*;
#[allow(unused_imports)]
use world::*;

/// The game draws on a fixed 960x540 canvas (30x17 tiles on screen) that is
/// scaled up to the window, so it looks the same on any display and costs the
/// same to draw however big the window is.
const CANVAS_SIZE: (u32, u32) = (960, 540);

fn window_config() -> engine::Config {
    engine::Config {
        title: "Fire Opal".to_string(),
        window_size: (1280, 720),
        canvas_size: Some(CANVAS_SIZE),
        scale_mode: engine::ScaleMode::Fit,
    }
}

fn main() {
    if let Some(root) = source::root() {
        eprintln!("fire-opal: reading maps and data from {} (they reload when the files change)", root.display());
    }
    let mut game = RpgGame::new();
    game.load_settings();
    game.show_title();
    engine::run_with(game, window_config());
}
