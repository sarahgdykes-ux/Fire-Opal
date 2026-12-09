//! Sizes, speeds, file names and other fixed numbers of the game.

use super::*;

/// How loud the sound effects are (0 to 1).
pub(crate) const SFX_VOLUME: f32 = 0.5;
/// Background music is quieter than the effects.
pub(crate) const MUSIC_VOLUME: f32 = 0.25;
/// Gold in the purse at the start of a new game.
pub(crate) const START_GOLD: u32 = 100;
/// How many fixed steps behind the hero a companion trails, and how close it may stand.
pub(crate) const FOLLOW_STEPS: usize = 18;
pub(crate) const FOLLOW_GAP: f32 = 26.0;
/// World units per Tiled pixel: the 16px art is drawn at 2x.
pub(crate) const SCALE: f32 = 2.0;
pub(crate) const WALK_SPEED: f32 = 140.0;
pub(crate) const PLAYER_BOX: f32 = 20.0; // collision box is a square around the body centre
pub(crate) const FEET_OFFSET: f32 = PLAYER_BOX / 2.0; // box centre to the ground contact point

/// Every map the game can load, by the name warps refer to.
pub(crate) const MAPS: [(&str, &str); 6] = [
    ("village", include_str!("../assets/village.json")),
    ("cabin", include_str!("../assets/cabin.json")),
    ("forest", include_str!("../assets/forest.json")),
    ("town", include_str!("../assets/town.json")),
    ("hollow", include_str!("../assets/hollow.json")),
    ("hollow2", include_str!("../assets/hollow2.json")),
];
/// How far in front of the player (world units) they can reach to talk.
pub(crate) const TALK_REACH: f32 = 14.0;
pub(crate) const TEXT_SCALE: u32 = 2; // dialogue text size: 16px glyphs
pub(crate) const LINE_HEIGHT: i32 = 20;
pub(crate) const BOX_MARGIN: f32 = 20.0;
pub(crate) const BOX_HEIGHT: f32 = 170.0;
pub(crate) const BOX_PADDING: f32 = 16.0;
pub(crate) const INVENTORY_SLOTS: usize = 8;
/// The save files, one per slot. The first is the single save file older
/// versions of the game used, so existing saves show up in slot 1.
pub(crate) const SAVE_SLOTS: [&str; 3] = ["savegame.txt", "savegame2.txt", "savegame3.txt"];
pub(crate) const QUEST_ROWS: usize = 5;
pub(crate) const ITEM_ROWS: usize = 6; // item rows visible in the menu at once
pub(crate) const PICKUP_SIZE: f32 = 24.0; // world units; walk over it to pick it up
pub(crate) const TOAST_SECONDS: f32 = 2.5;
pub(crate) const PAUSE_ENTRIES: [&str; 10] = ["Items", "Equipment", "Skills", "Quests", "Save", "Load", "Volume", "Controls", "Title", "Close"];
/// The entry that goes back to the title screen.
pub(crate) const TITLE_ENTRY: usize = 8;
/// The entry that opens the controls screen.
pub(crate) const CONTROLS_ENTRY: usize = 7;
/// Rebound keys are kept here, next to the saves.
pub(crate) const SETTINGS_FILE: &str = "settings.txt";
/// Which pause-menu entry is the volume slider.
pub(crate) const VOLUME_ENTRY: usize = 6;
pub(crate) const START_MAP: &str = "village";
pub(crate) const START_SPAWN: &str = "start";
pub(crate) const HERO_NAME: &str = "Hero";
pub(crate) const FOE_SIZE: Vec2 = Vec2 { x: 28.0, y: 20.0 }; // touching this starts a battle
pub(crate) const INDOOR_MAPS: [&str; 3] = ["cabin", "hollow", "hollow2"]; // not tinted at night
pub(crate) const DARKEST_NIGHT: f32 = 0.6; // how opaque the night tint gets
pub(crate) const FLEE_COOLDOWN: f32 = 2.0; // seconds enemies leave you alone after you run or wake up
