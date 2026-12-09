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
    Control, Controls, EquipSlot, Equipment, Inventory, ItemDb, ListMenu, MapObjects, Node, ObjectiveKind, QuestDb, QuestLog, Rng, SaveData, SaveError, Script, SkillDb,
    Ranch, Skills, SlotState, SpeciesDb, TitleAction, TitleKeys, TitleMode, TitleScreen, TopDownMover, Volume, Wallet, Weather,
};
use engine_tiled::{Properties, TiledMap};

mod battle;
mod creatures;
mod enemies;
mod farming;
mod items;
mod music;
mod progression;
mod quests;
mod chest_screen;
mod craft_screen;
mod controls_screen;
mod keymap;
mod weather_fx;
mod recipes;
mod ranch_screen;
mod shop_screen;
mod sfx;
mod shops;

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

/// World units per Tiled pixel: the 16px art is drawn at 2x.
/// Gold in the purse at the start of a new game.
/// How loud the sound effects are (0 to 1).
const SFX_VOLUME: f32 = 0.5;
/// Background music is quieter than the effects.
const MUSIC_VOLUME: f32 = 0.25;
const START_GOLD: u32 = 100;
/// How many fixed steps behind the hero a companion trails, and how close it may stand.
const FOLLOW_STEPS: usize = 18;
const FOLLOW_GAP: f32 = 26.0;
const SCALE: f32 = 2.0;
const WALK_SPEED: f32 = 140.0;
const PLAYER_BOX: f32 = 20.0; // collision box is a square around the body centre
const FEET_OFFSET: f32 = PLAYER_BOX / 2.0; // box centre to the ground contact point

/// Every map the game can load, by the name warps refer to.
const MAPS: [(&str, &str); 6] = [
    ("village", include_str!("../assets/village.json")),
    ("cabin", include_str!("../assets/cabin.json")),
    ("forest", include_str!("../assets/forest.json")),
    ("town", include_str!("../assets/town.json")),
    ("hollow", include_str!("../assets/hollow.json")),
    ("hollow2", include_str!("../assets/hollow2.json")),
];
/// How far in front of the player (world units) they can reach to talk.
const TALK_REACH: f32 = 14.0;
const TEXT_SCALE: u32 = 2; // dialogue text size: 16px glyphs
const LINE_HEIGHT: i32 = 20;
const BOX_MARGIN: f32 = 20.0;
const BOX_HEIGHT: f32 = 170.0;
const BOX_PADDING: f32 = 16.0;
const INVENTORY_SLOTS: usize = 8;
/// The save files, one per slot. The first is the single save file older
/// versions of the game used, so existing saves show up in slot 1.
const SAVE_SLOTS: [&str; 3] = ["savegame.txt", "savegame2.txt", "savegame3.txt"];
const QUEST_ROWS: usize = 5;
const ITEM_ROWS: usize = 6; // item rows visible in the menu at once
const PICKUP_SIZE: f32 = 24.0; // world units; walk over it to pick it up
const TOAST_SECONDS: f32 = 2.5;
const PAUSE_ENTRIES: [&str; 10] = ["Items", "Equipment", "Skills", "Quests", "Save", "Load", "Volume", "Controls", "Title", "Close"];
/// The entry that goes back to the title screen.
const TITLE_ENTRY: usize = 8;
/// The entry that opens the controls screen.
const CONTROLS_ENTRY: usize = 7;
/// Rebound keys are kept here, next to the saves.
const SETTINGS_FILE: &str = "settings.txt";
/// Which pause-menu entry is the volume slider.
const VOLUME_ENTRY: usize = 6;
const START_MAP: &str = "village";
const START_SPAWN: &str = "start";
const HERO_NAME: &str = "Hero";
const FOE_SIZE: Vec2 = Vec2 { x: 28.0, y: 20.0 }; // touching this starts a battle
const INDOOR_MAPS: [&str; 3] = ["cabin", "hollow", "hollow2"]; // not tinted at night
const DARKEST_NIGHT: f32 = 0.6; // how opaque the night tint gets
const FLEE_COOLDOWN: f32 = 2.0; // seconds enemies leave you alone after you run or wake up

fn noise(x: u32, y: u32, seed: u32) -> u32 {
    (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ seed.wrapping_mul(83_492_791)) % 100
}

fn shade(r: f32, g: f32, b: f32, s: f32) -> Color {
    Color::new((r * s).min(1.0), (g * s).min(1.0), (b * s).min(1.0), 1.0)
}

fn make_tileset() -> Tileset {
    let mut atlas = Texture::new(80, 16);
    for y in 0..16 {
        for x in 0..16 {
            let n = noise(x, y, 1);
            let g = if n < 15 { 0.85 } else if n > 88 { 1.12 } else { 1.0 };
            atlas.set_pixel(x, y, shade(0.30, 0.65, 0.28, g));

            let n = noise(x, y, 2);
            let d = if n < 20 { 0.88 } else { 1.0 };
            atlas.set_pixel(16 + x, y, shade(0.72, 0.60, 0.40, d));

            let offset = if (y / 8) % 2 == 1 { 4 } else { 0 };
            let stone = if y % 8 == 0 || (x + offset) % 8 == 0 {
                shade(0.55, 0.55, 0.58, 1.0)
            } else {
                shade(0.42, 0.42, 0.46, 0.95 + noise(x, y, 3) as f32 / 800.0)
            };
            atlas.set_pixel(32 + x, y, stone);

            let wave = if (x + y * 2) % 7 == 0 { 1.15 } else { 1.0 };
            atlas.set_pixel(48 + x, y, shade(0.20, 0.45, 0.80, wave));

            let plank = if x % 8 == 0 { 0.8 } else { 1.0 } * if noise(x, y, 4) < 12 { 0.92 } else { 1.0 };
            atlas.set_pixel(64 + x, y, shade(0.62, 0.42, 0.22, plank));
        }
    }
    Tileset::new(atlas, 16, 16) // which tiles are solid comes from the map file
}

// ---------------------------------------------------------------------------
// Character art: a 12-frame sheet of 16x16 frames drawn in code. Frame index =
// direction * 3 + pose, with directions in `Direction::ALL` order (down, up,
// left, right) and poses 0 = standing, 1 and 2 = the two walking steps.
// ---------------------------------------------------------------------------

const FRAME: u32 = 16;

fn dir_index(dir: Direction) -> usize {
    Direction::ALL.iter().position(|d| *d == dir).expect("every direction is in ALL")
}

fn fill(tex: &mut Texture, frame: usize, x: i32, y: i32, w: i32, h: i32, color: Color) {
    for yy in y..y + h {
        for xx in x..x + w {
            if (0..FRAME as i32).contains(&xx) && (0..FRAME as i32).contains(&yy) {
                tex.set_pixel(frame as u32 * FRAME + xx as u32, yy as u32, color);
            }
        }
    }
}

fn draw_character_frame(tex: &mut Texture, dir: Direction, pose: usize, shirt: Color) {
    let frame = dir_index(dir) * 3 + pose;
    let skin = Color::new(0.96, 0.76, 0.60, 1.0);
    let hair = Color::new(0.35, 0.20, 0.10, 1.0);
    let pants = Color::new(0.20, 0.30, 0.70, 1.0);
    let shoes = Color::new(0.15, 0.10, 0.10, 1.0);

    // In a walking pose one leg is lifted a pixel.
    let (lift_a, lift_b) = match pose {
        1 => (1, 0),
        2 => (0, 1),
        _ => (0, 0),
    };

    // Legs and shoes (the feet end on the bottom row).
    let (ax, bx, leg_w) = match dir {
        Direction::Left | Direction::Right => (5, 8, 3),
        _ => (5, 9, 3),
    };
    fill(tex, frame, ax, 10, leg_w, 4 - lift_a, pants);
    fill(tex, frame, bx, 10, leg_w, 4 - lift_b, pants);
    fill(tex, frame, ax, 14 - lift_a, leg_w, 2 - 0, shoes);
    fill(tex, frame, bx, 14 - lift_b, leg_w, 2 - 0, shoes);
    // Torso and head.
    fill(tex, frame, 4, 6, 8, 5, shirt);
    fill(tex, frame, 5, 1, 6, 6, skin);
    match dir {
        Direction::Down => {
            fill(tex, frame, 5, 1, 6, 2, hair);
            fill(tex, frame, 6, 4, 1, 1, Color::BLACK);
            fill(tex, frame, 9, 4, 1, 1, Color::BLACK);
        }
        Direction::Up => fill(tex, frame, 5, 1, 6, 5, hair), // back of the head
        Direction::Left => {
            fill(tex, frame, 5, 1, 6, 2, hair);
            fill(tex, frame, 8, 1, 3, 4, hair);
            fill(tex, frame, 5, 4, 1, 1, Color::BLACK);
        }
        Direction::Right => {
            fill(tex, frame, 5, 1, 6, 2, hair);
            fill(tex, frame, 5, 1, 3, 4, hair);
            fill(tex, frame, 10, 4, 1, 1, Color::BLACK);
        }
    }
}

const PLAYER_SHIRT: Color = Color { r: 0.85, g: 0.20, b: 0.20, a: 1.0 };
const NPC_SHIRT: Color = Color { r: 0.25, g: 0.60, b: 0.35, a: 1.0 };

fn make_character_sheet(shirt: Color) -> SpriteSheet {
    let mut tex = Texture::new(FRAME * 12, FRAME);
    for dir in Direction::ALL {
        for pose in 0..3 {
            draw_character_frame(&mut tex, dir, pose, shirt);
        }
    }
    SpriteSheet::new(tex, FRAME, FRAME)
}

fn make_player_animator(sheet: &SpriteSheet) -> Animator {
    let mut animator = Animator::new();
    for dir in Direction::ALL {
        let base = dir_index(dir) * 3;
        // Static strings keep `TopDownMover::clip` allocation-free, so the names are spelled out.
        let (idle, walk) = match dir {
            Direction::Down => ("idle_down", "walk_down"),
            Direction::Up => ("idle_up", "walk_up"),
            Direction::Left => ("idle_left", "walk_left"),
            Direction::Right => ("idle_right", "walk_right"),
        };
        animator
            .add(idle, sheet.animation([base], 1.0, AnimationPlayMode::Loop))
            .add(walk, sheet.animation([base + 1, base, base + 2, base], 8.0, AnimationPlayMode::Loop));
    }
    animator.play("idle_down");
    animator
}

fn make_tree_texture() -> Texture {
    let mut tex = Texture::new(16, 24);
    for y in 0..24u32 {
        for x in 0..16u32 {
            let (dx, dy) = (x as f32 - 7.5, y as f32 - 8.0);
            if dx * dx + dy * dy <= 49.0 {
                let s = if noise(x, y, 5) < 25 { 0.8 } else { 1.0 };
                tex.set_pixel(x, y, shade(0.15, 0.50, 0.18, s));
            } else if (6..10).contains(&x) && y >= 15 {
                tex.set_pixel(x, y, shade(0.45, 0.30, 0.15, 1.0));
            }
        }
    }
    tex
}

/// A character standing in a map that the player can talk to.
struct Npc {
    name: String,
    feet: Vec2,
    rect: Rect, // blocks movement and is what "talk" reaches
    sprite: Sprite,
    script: Script,
    shop: Option<String>, // opens this shop when the conversation ends
    quests: Vec<String>,  // quests this person gives, in the order they offer them
}

/// Things every area needs that are loaded once.
struct Assets {
    tree_texture: Arc<Texture>,
    npc_sheet: SpriteSheet,
    item_sheet: SpriteSheet,
    enemy_textures: Vec<(&'static str, Arc<Texture>)>,
    db: ItemDb,
    quests: QuestDb,
    recipes: engine_rpg::RecipeDb,
}

impl Assets {
    fn load() -> Self {
        let db = items::item_db();
        let quests = quests::quest_db(&db, &creatures::species_db(&db));
        Self {
            tree_texture: Arc::new(make_tree_texture()),
            npc_sheet: make_character_sheet(NPC_SHIRT),
            item_sheet: items::make_item_sheet(),
            enemy_textures: enemies::all().iter().map(|k| (k.id, Arc::new(enemies::make_texture(k)))).collect(),
            recipes: recipes::recipe_db(&db),
            db,
            quests,
        }
    }

    fn enemy_texture(&self, id: &str) -> Option<Arc<Texture>> {
        self.enemy_textures.iter().find(|(i, _)| *i == id).map(|(_, t)| t.clone())
    }
}

/// An enemy (or group of them) standing in a map. Touching it starts a battle.
struct Foe {
    key: String, // "map/name": what a save file remembers as defeated
    kinds: Vec<&'static EnemyKind>,
    rect: Rect,
    sprite: Sprite,
}

/// An item lying on the ground. Walking over it picks it up.
struct Pickup {
    key: String, // "map/name": what a save file remembers as collected
    item: String,
    qty: u32,
    forage: bool, // foraged: gives Foraging experience and may give extra
    rect: Rect,
    sprite: Sprite,
}

/// A locked door: solid until the player unlocks it with `item`, which it uses up.
struct Door {
    key: String, // "map/name": what a save file remembers as opened
    item: String,
    rect: Rect,
}

/// A crafting station (workbench, anvil, ...): solid; press E facing it.
struct Station {
    rect: Rect,
    station: String, // which recipes it offers
}

/// One loaded map: tiles, objects from its Tiled file, and scenery.
struct Area {
    name: String,
    map: TileMap,
    objects: MapObjects,
    trees: Vec<Sprite>,
    trunks: Vec<Rect>, // tree trunks block movement; the foliage does not
    npcs: Vec<Npc>,
    pickups: Vec<Pickup>,
    foes: Vec<Foe>,
    fields: Vec<Rect>, // where the soil can be tilled
    beds: Vec<Rect>,   // solid; stand in front and press E to sleep
    barns: Vec<Rect>,  // solid; stand in front and press E to visit the ranch
    doors: Vec<Door>,  // locked doors still shut; solid, press E with the key
    stairs: Vec<Rect>, // just decoration, drawn over a warp
    chests: Vec<Rect>, // solid; stand in front and press E to use the storage chest
    stations: Vec<Station>, // solid; stand in front and press E to craft
}

/// The conversation for an NPC: a code-defined branching script if its `script`
/// property names one, otherwise its `text` property split into pages.
fn npc_script(name: &str, properties: &Properties) -> Result<Script, String> {
    if let Some(key) = properties.get_str("script") {
        return match key {
            "hermit" => Ok(hermit_script()),
            other => Err(format!("npc '{name}' uses unknown script '{other}'")),
        };
    }
    let text = properties
        .get_str("text")
        .ok_or_else(|| format!("npc '{name}' needs a 'text' or 'script' property"))?;
    Script::from_pages(name, text).map_err(|e| format!("npc '{name}': {e}"))
}

fn hermit_script() -> Script {
    Script::new(vec![
        Node::say("hello", "Hermit", "Hm? A visitor. Care for some advice?")
            .choice("Yes please", Some("advice"))
            .choice("No thanks", Some("bye"))
            .choice("Say that again", Some("hello")),
        Node::say("advice", "Hermit", "Never trust a tree that stands perfectly still. They are up to something.")
            .with_event("tip"),
        Node::say("bye", "Hermit", "Suit yourself. The door is behind you."),
    ])
    .expect("the hermit's script is valid")
}

/// Objects that a save file remembers are named with lowercase letters,
/// digits, '_' or '-' so their "map/name" key is safe to write.
fn check_key_name(map: &str, what: &str, name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!("{map}: {what} is named '{name}'; use lowercase letters, digits, '_' or '-'"))
    }
}

/// `picked` and `defeated` hold the keys of pickups already collected and
/// enemies already beaten, which are left out.
fn load_area(
    name: &str,
    assets: &Assets,
    picked: &HashSet<String>,
    defeated: &HashSet<String>,
    opened: &HashSet<String>,
) -> Result<Area, String> {
    let (_, text) = MAPS
        .iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| format!("no map called '{name}'"))?;
    let tiled = TiledMap::from_json_str(text).map_err(|e| format!("{name}: {e}"))?;
    let tileset = make_tileset().with_solid(&tiled.solid_tile_ids());
    let map = TileMap::from_tiled(&tiled, tileset, SCALE).map_err(|e| format!("{name}: {e}"))?;
    let objects = MapObjects::from_tiled(&tiled, SCALE).map_err(|e| format!("{name}: {e}"))?;

    let mut trees = Vec::new();
    let mut trunks = Vec::new();
    for tree in objects.props_of("tree") {
        trees.push(
            Sprite::new(assets.tree_texture.clone())
                .with_pivot(Vec2::new(0.5, 1.0)) // bottom-centre: position is the base of the trunk
                .with_scale(Vec2::new(2.0, 2.0))
                .with_position(tree.pos),
        );
        trunks.push(Rect::from_center(Vec2::new(tree.pos.x, tree.pos.y - 8.0), Vec2::new(14.0, 16.0)));
    }

    let mut npcs = Vec::new();
    for prop in objects.props_of("npc") {
        let sprite = assets
            .npc_sheet
            .sprite(0) // standing, facing down
            .expect("frame 0 exists")
            .with_pivot(Vec2::new(0.5, 1.0))
            .with_scale(Vec2::new(2.0, 2.0))
            .with_position(prop.pos);
        let shop = prop.properties.get_str("shop").map(str::to_string);
        if let Some(id) = &shop {
            if shops::shop(&assets.db, id).is_none() {
                return Err(format!("{name}: npc '{}' uses unknown shop '{id}'", prop.name));
            }
        }
        let quests: Vec<String> = prop
            .properties
            .get_str("quests")
            .map(|list| list.split(',').map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).collect())
            .unwrap_or_default();
        for q in &quests {
            if assets.quests.get(q).is_none() {
                return Err(format!("{name}: npc '{}' gives unknown quest '{q}'", prop.name));
            }
        }
        npcs.push(Npc {
            name: prop.name.clone(),
            shop,
            quests,
            feet: prop.pos,
            rect: Rect::from_center(Vec2::new(prop.pos.x, prop.pos.y - 7.0), Vec2::new(20.0, 14.0)),
            sprite,
            script: npc_script(&prop.name, &prop.properties).map_err(|e| format!("{name}: {e}"))?,
        });
    }
    let mut pickups = Vec::new();
    for prop in objects.props_of("pickup") {
        check_key_name(name, "a pickup", &prop.name)?;
        let key = format!("{name}/{}", prop.name);
        if picked.contains(&key) {
            continue;
        }
        let item = prop
            .properties
            .get_str("item")
            .ok_or_else(|| format!("{name}: pickup '{}' needs an 'item' property", prop.name))?;
        let def = assets
            .db
            .get(item)
            .ok_or_else(|| format!("{name}: pickup '{}' uses unknown item '{item}'", prop.name))?;
        let qty = prop.properties.get_f64("qty").unwrap_or(1.0);
        if qty < 1.0 || qty.fract() != 0.0 || qty > 999.0 {
            return Err(format!("{name}: pickup '{}' has a bad 'qty'", prop.name));
        }
        pickups.push(Pickup {
            key,
            item: item.to_string(),
            qty: qty as u32,
            forage: prop.properties.get_bool("forage").unwrap_or(false),
            rect: Rect::from_center(prop.pos, Vec2::splat(PICKUP_SIZE)),
            sprite: assets
                .item_sheet
                .sprite(def.icon as usize)
                .ok_or_else(|| format!("{name}: item '{item}' has no icon {}", def.icon))?
                .with_scale(Vec2::new(2.0, 2.0))
                .with_position(prop.pos),
        });
    }
    let mut foes = Vec::new();
    for prop in objects.props_of("enemy") {
        check_key_name(name, "an enemy", &prop.name)?;
        let key = format!("{name}/{}", prop.name);
        if defeated.contains(&key) {
            continue;
        }
        let list = prop
            .properties
            .get_str("kinds")
            .ok_or_else(|| format!("{name}: enemy '{}' needs a 'kinds' property", prop.name))?;
        let kinds = enemies::parse_kinds(list).map_err(|e| format!("{name}: enemy '{}': {e}", prop.name))?;
        let texture = assets
            .enemy_texture(kinds[0].id)
            .ok_or_else(|| format!("{name}: no picture for '{}'", kinds[0].id))?;
        foes.push(Foe {
            key,
            kinds,
            rect: Rect::from_center(Vec2::new(prop.pos.x, prop.pos.y - 8.0), FOE_SIZE),
            sprite: Sprite::new(texture)
                .with_pivot(Vec2::new(0.5, 1.0))
                .with_scale(Vec2::new(2.0, 2.0))
                .with_position(prop.pos),
        });
    }
    let mut fields = Vec::new();
    for prop in objects.props_of("field") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: field '{}' needs a box, not a point", prop.name));
        }
        fields.push(prop.rect);
    }
    let mut beds = Vec::new();
    for prop in objects.props_of("bed") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: bed '{}' needs a box, not a point", prop.name));
        }
        beds.push(prop.rect);
    }
    let mut barns = Vec::new();
    for prop in objects.props_of("barn") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: barn '{}' needs a box, not a point", prop.name));
        }
        barns.push(prop.rect);
    }
    let mut doors = Vec::new();
    for prop in objects.props_of("door") {
        check_key_name(name, "a door", &prop.name)?;
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: door '{}' needs a box, not a point", prop.name));
        }
        let item = prop.properties.get_str("key").ok_or_else(|| format!("{name}: door '{}' needs a 'key' item", prop.name))?;
        if assets.db.get(item).is_none() {
            return Err(format!("{name}: door '{}' needs unknown item '{item}'", prop.name));
        }
        let key = format!("{name}/{}", prop.name);
        if opened.contains(&key) {
            continue;
        }
        doors.push(Door { key, item: item.to_string(), rect: prop.rect });
    }
    let stairs = objects.props_of("stairs").map(|p| p.rect).collect();
    let mut chests = Vec::new();
    for prop in objects.props_of("chest") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: chest '{}' needs a box, not a point", prop.name));
        }
        chests.push(prop.rect);
    }
    let mut stations = Vec::new();
    for prop in objects.props_of("workbench") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: workbench '{}' needs a box, not a point", prop.name));
        }
        let station = prop.properties.get_str("station").ok_or_else(|| format!("{name}: workbench '{}' needs a 'station' property", prop.name))?;
        if recipes::station_title(station).is_none() {
            return Err(format!("{name}: workbench '{}' uses unknown station '{station}'", prop.name));
        }
        stations.push(Station { rect: prop.rect, station: station.to_string() });
    }
    Ok(Area { name: name.to_string(), map, objects, trees, trunks, npcs, pickups, foes, fields, beds, barns, doors, stairs, chests, stations })
}

/// The dialogue's wrapping for a window `window_width` pixels wide.
fn dialogue_wrap(window_width: f32) -> impl Fn(&str) -> Vec<String> + 'static {
    let max_width = (window_width - 2.0 * BOX_MARGIN - 2.0 * BOX_PADDING).max(16.0);
    move |text| wrap_text(text, max_width, |s| measure_text(s, TEXT_SCALE).0 as f32)
}

fn draw_dialogue(renderer: &mut Renderer, talk: &Conversation) {
    let (w, h) = (renderer.width() as f32, renderer.height() as f32);
    let rect = Rect::from_min_size(
        Vec2::new(BOX_MARGIN, h - BOX_HEIGHT - BOX_MARGIN),
        Vec2::new(w - 2.0 * BOX_MARGIN, BOX_HEIGHT),
    );
    renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
    renderer.draw_rect(rect, Color::WHITE);

    let x = (rect.min.x + BOX_PADDING) as i32;
    let mut y = (rect.min.y + 12.0) as i32;
    renderer.draw_text(x, y, talk.speaker(), Color::new(1.0, 0.85, 0.3, 1.0), TEXT_SCALE);
    y += 28;
    for line in talk.visible_lines() {
        if !line.is_empty() {
            renderer.draw_text(x, y, &line, Color::WHITE, TEXT_SCALE);
        }
        y += LINE_HEIGHT;
    }
    if talk.is_complete() {
        for (i, choice) in talk.choices().iter().enumerate() {
            let selected = i == talk.selected();
            let color = if selected { Color::new(1.0, 0.85, 0.3, 1.0) } else { Color::WHITE };
            let label = format!("{} {}", if selected { ">" } else { " " }, choice.text);
            renderer.draw_text(x + 8, y, &label, color, TEXT_SCALE);
            y += LINE_HEIGHT;
        }
        if talk.choices().is_empty() {
            let (tw, th) = measure_text("E", TEXT_SCALE);
            let (px, py) = (rect.max.x as i32 - tw as i32 - 14, rect.max.y as i32 - th as i32 - 10);
            renderer.draw_text(px, py, "E", Color::new(0.7, 0.7, 0.7, 1.0), TEXT_SCALE);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Main,
    Items,
    Gear,
    Skills,
    Quests,
}

/// The pause menu: a short main list, and the item list under "Items".
struct Pause {
    screen: Screen,
    main: ListMenu,
    items: ListMenu,
    gear: ListMenu,
    quests: ListMenu,
    notice: String, // result of the last Save / Load, shown at the bottom
}

impl Pause {
    fn new(inventory: &Inventory, active_quests: usize) -> Self {
        Self {
            screen: Screen::Main,
            main: ListMenu::new(PAUSE_ENTRIES.len(), PAUSE_ENTRIES.len()),
            items: ListMenu::new(inventory.len(), ITEM_ROWS),
            gear: ListMenu::new(EquipSlot::ALL.len(), EquipSlot::ALL.len()),
            quests: ListMenu::new(active_quests, QUEST_ROWS),
            notice: String::new(),
        }
    }
}

/// What a keypress in the pause menu asks the game to do (decided while the
/// menu is borrowed, done afterwards).
enum PauseAction {
    Nothing,
    Close,
    Save,
    Load,
    /// Back to the title screen.
    Title,
    /// Open the controls screen.
    Controls,
    /// Use the item in this bag slot.
    Use(usize),
    /// Take off the gear in this slot.
    TakeOff(EquipSlot),
}

fn draw_pause(
    renderer: &mut Renderer,
    pause: &Pause,
    inventory: &Inventory,
    db: &ItemDb,
    hero: &Hero,
    calendar: &Calendar,
    skills: &Skills,
    skill_db: &SkillDb,
    volume: Volume,
    muted: bool,
    quests: (&QuestDb, &QuestLog, &SpeciesDb),
    equipment: &Equipment,
) {
    let (w, h) = (renderer.width() as f32, renderer.height() as f32);
    let (pw, ph) = (440.0_f32.min(w - 20.0), 320.0_f32.min(h - 20.0));
    let rect = Rect::from_min_size(Vec2::new((w - pw) / 2.0, (h - ph) / 2.0), Vec2::new(pw, ph));
    renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
    renderer.draw_rect(rect, Color::WHITE);

    let gold = Color::new(1.0, 0.85, 0.3, 1.0);
    let x = (rect.min.x + BOX_PADDING) as i32;
    let mut y = (rect.min.y + 12.0) as i32;
    match pause.screen {
        Screen::Main => {
            renderer.draw_text(x, y, "Menu", gold, TEXT_SCALE);
            y += 36;
            for (i, entry) in PAUSE_ENTRIES.iter().enumerate() {
                let selected = pause.main.selected() == Some(i);
                let label = format!("{} {entry}", if selected { ">" } else { " " });
                renderer.draw_text(x + 8, y, &label, if selected { gold } else { Color::WHITE }, TEXT_SCALE);
                if i == VOLUME_ENTRY {
                    let bar = Rect::from_min_size(Vec2::new((x + 140) as f32, (y + 4) as f32), Vec2::new(150.0, 10.0));
                    renderer.fill_rect(bar, Color::new(0.2, 0.2, 0.25, 1.0));
                    let fraction = f32::from(volume.level()) / f32::from(Volume::MAX);
                    if fraction > 0.0 {
                        let fill = if muted { Color::new(0.5, 0.5, 0.5, 1.0) } else { Color::new(0.4, 0.7, 1.0, 1.0) };
                        renderer.fill_rect(Rect::from_min_size(bar.min, Vec2::new(bar.size().x * fraction, 10.0)), fill);
                    }
                    renderer.draw_rect(bar, Color::WHITE);
                    let words = if muted { format!("{}% (muted)", volume.percent()) } else { format!("{}%", volume.percent()) };
                    renderer.draw_text(x + 300, y + 3, &words, Color::new(0.8, 0.8, 0.8, 1.0), 1);
                }
                y += LINE_HEIGHT + 4;
            }
            let status = format!(
                "{}  Lv {}  HP {}/{}  XP {}/{}",
                hero.name,
                hero.level(),
                hero.hp(),
                hero.max_hp(),
                hero.xp(),
                hero.xp_to_next()
            );
            renderer.draw_text(x, y + 12, &status, Color::new(0.8, 0.9, 1.0, 1.0), 1);
            let when = format!("{}  {}", calendar.date_text(), calendar.clock_text());
            renderer.draw_text(x, y + 28, &when, Color::new(0.8, 0.9, 1.0, 1.0), 1);
        }
        Screen::Gear => {
            renderer.draw_text(x, y, "Equipment", gold, TEXT_SCALE);
            y += 32;
            let bonus = hero.bonus();
            let stat = |label: &str, total: u32, extra: u32| if extra > 0 { format!("{label} {total} (+{extra})") } else { format!("{label} {total}") };
            let line = format!(
                "{}   {}   {}   {}",
                stat("HP", hero.max_hp(), bonus.max_hp),
                stat("ATK", hero.attack(), bonus.attack),
                stat("DEF", hero.defense(), bonus.defense),
                stat("SPD", hero.speed(), bonus.speed)
            );
            renderer.draw_text(x + 8, y, &line, Color::new(0.8, 0.8, 0.8, 1.0), 1);
            y += 24;
            for (i, slot) in EquipSlot::ALL.iter().enumerate() {
                let selected = pause.gear.selected() == Some(i);
                let item = equipment.get(*slot).and_then(|id| db.get(id));
                let label = match item {
                    Some(d) => format!("{} {}: {}", if selected { ">" } else { " " }, slot.label(), d.name),
                    None => format!("{} {}: (nothing)", if selected { ">" } else { " " }, slot.label()),
                };
                let color = if selected { gold } else if item.is_some() { Color::WHITE } else { Color::new(0.6, 0.6, 0.65, 1.0) };
                renderer.draw_text(x + 8, y, &label, color, TEXT_SCALE);
                y += LINE_HEIGHT;
            }
            if let Some(d) = pause.gear.selected().and_then(|i| EquipSlot::ALL.get(i)).and_then(|s| equipment.get(*s)).and_then(|id| db.get(id)) {
                let mut dy = (rect.max.y - 56.0) as i32;
                if let Some(e) = d.equip {
                    renderer.draw_text(x, dy, &e.bonus.text(), gold, 1);
                    dy += 14;
                }
                renderer.draw_text(x, dy, &d.description, Color::new(0.8, 0.8, 0.8, 1.0), 1);
            }
        }
        Screen::Skills => {
            renderer.draw_text(x, y, "Skills", gold, TEXT_SCALE);
            y += 36;
            for def in skill_db.iter() {
                let level = skills.level(&def.id);
                renderer.draw_text(x + 8, y, &format!("{}  Lv {level}", def.name), Color::WHITE, TEXT_SCALE);
                let (xp_line, fraction) = match skills.progress(&def.id) {
                    Some((xp, need)) => (format!("{xp}/{need} XP"), xp as f32 / need as f32),
                    None => ("MAX".to_string(), 1.0),
                };
                let bar = Rect::from_min_size(Vec2::new((x + 8) as f32, (y + 22) as f32), Vec2::new(160.0, 8.0));
                renderer.fill_rect(bar, Color::new(0.2, 0.2, 0.25, 1.0));
                renderer.fill_rect(
                    Rect::from_min_size(bar.min, Vec2::new((bar.size().x * fraction).max(1.0), 8.0)),
                    Color::new(0.4, 0.8, 0.45, 1.0),
                );
                renderer.draw_rect(bar, Color::WHITE);
                renderer.draw_text(x + 176, y + 21, &xp_line, Color::new(0.8, 0.8, 0.8, 1.0), 1);
                renderer.draw_text(x + 8, y + 36, &def.perk_text(level), Color::new(0.8, 0.9, 1.0, 1.0), 1);
                y += 64;
            }
        }
        Screen::Quests => {
            let (qdb, log, species) = quests;
            let active = log.active();
            renderer.draw_text(x, y, &format!("Quests   {} active, {} done", active.len(), log.done_count()), gold, TEXT_SCALE);
            y += 32;
            if active.is_empty() {
                renderer.draw_text(x + 8, y, "(none yet - talk to people)", Color::WHITE, TEXT_SCALE);
            }
            for i in pause.quests.visible() {
                let name = qdb.get(active[i]).map_or(active[i], |q| q.name.as_str());
                let selected = pause.quests.selected() == Some(i);
                let label = format!("{} {name}", if selected { ">" } else { " " });
                renderer.draw_text(x + 8, y, &label, if selected { gold } else { Color::WHITE }, TEXT_SCALE);
                y += LINE_HEIGHT;
            }
            if let Some(def) = pause.quests.selected().and_then(|i| active.get(i)).and_then(|id| qdb.get(id)) {
                let mut dy = (rect.min.y + 12.0) as i32 + 32 + QUEST_ROWS as i32 * LINE_HEIGHT + 8;
                let max_width = pw - 2.0 * BOX_PADDING;
                for line in wrap_text(&def.description, max_width, |t| measure_text(t, 1).0 as f32) {
                    renderer.draw_text(x, dy, &line, Color::new(0.8, 0.8, 0.8, 1.0), 1);
                    dy += 12;
                }
                dy += 4;
                let progress = log.progress(qdb, &def.id, |item| inventory.count(item));
                for (o, (have, need)) in def.objectives.iter().zip(progress) {
                    let color = if have >= need { Color::new(0.5, 1.0, 0.5, 1.0) } else { Color::WHITE };
                    let line = quests::objective_line(o.kind, &o.target, have, need, db, species);
                    renderer.draw_text(x + 8, dy, &line, color, 1);
                    dy += 14;
                }
                renderer.draw_text(x, dy + 4, &format!("Reward: {}", quests::reward_text(def, db)), gold, 1);
            }
        }
        Screen::Items => {
            let title = format!("Items {}/{}   HP {}/{}", inventory.len(), inventory.capacity(), hero.hp(), hero.max_hp());
            renderer.draw_text(x, y, &title, gold, TEXT_SCALE);
            y += 32;
            if inventory.is_empty() {
                renderer.draw_text(x + 8, y, "(empty)", Color::WHITE, TEXT_SCALE);
            }
            if pause.items.more_above() {
                renderer.draw_text(rect.max.x as i32 - 40, y - 4, "^", Color::WHITE, TEXT_SCALE);
            }
            for i in pause.items.visible() {
                let slot = &inventory.slots()[i];
                let name = db.get(&slot.item).map_or(slot.item.as_str(), |d| d.name.as_str());
                let selected = pause.items.selected() == Some(i);
                let label = format!("{} {name} x{}", if selected { ">" } else { " " }, slot.count);
                renderer.draw_text(x + 8, y, &label, if selected { gold } else { Color::WHITE }, TEXT_SCALE);
                y += LINE_HEIGHT;
            }
            if pause.items.more_below() {
                renderer.draw_text(rect.max.x as i32 - 40, rect.min.y as i32 + 32 + (ITEM_ROWS as i32 - 1) * LINE_HEIGHT, "v", Color::WHITE, TEXT_SCALE);
            }
            if let Some(slot) = pause.items.selected().and_then(|i| inventory.slots().get(i)) {
                if let Some(def) = db.get(&slot.item) {
                    let max_width = pw - 2.0 * BOX_PADDING;
                    let mut dy = (rect.max.y - 56.0) as i32;
                    if let Some(e) = def.equip {
                        renderer.draw_text(x, dy - 14, &format!("{}: {}", e.slot.label(), e.bonus.text()), gold, 1);
                    }
                    for line in wrap_text(&def.description, max_width, |t| measure_text(t, 1).0 as f32) {
                        renderer.draw_text(x, dy, &line, Color::new(0.8, 0.8, 0.8, 1.0), 1);
                        dy += 12;
                    }
                }
            }
        }
    }
    if !pause.notice.is_empty() {
        renderer.draw_text(x, (rect.max.y - 28.0) as i32, &pause.notice, Color::new(0.6, 1.0, 0.6, 1.0), 1);
    }
    let hint = match pause.screen {
        Screen::Main => "W/S: choose   E: select   A/D: volume   Tab: close",
        Screen::Items => "W/S: choose   E: use or wear   Tab: back",
        Screen::Skills => "Tab: back",
        Screen::Gear => "W/S: choose   E: take off   Tab: back",
        Screen::Quests => "W/S: choose   Tab: back",
    };
    renderer.draw_text(x, (rect.max.y - 14.0) as i32, hint, Color::new(0.6, 0.6, 0.6, 1.0), 1);
}

/// The title screen: the game's name, the save slots, and the choices under
/// the slot being looked at.
fn draw_title(renderer: &mut Renderer, title: &TitleScreen) {
    let (w, h) = (renderer.width() as f32, renderer.height() as f32);
    renderer.fill_rect(Rect::from_min_size(Vec2::ZERO, Vec2::new(w, h)), Color::new(0.04, 0.03, 0.1, 1.0));
    let gold = Color::new(1.0, 0.85, 0.3, 1.0);
    let centre = |renderer: &mut Renderer, y: i32, text: &str, color: Color, scale: u32| {
        let half = measure_text(text, scale).0 as i32 / 2;
        renderer.draw_text(w as i32 / 2 - half, y, text, color, scale);
    };
    centre(renderer, 50, "FIRE OPAL", gold, 5);
    centre(renderer, 100, "a farming and monster taming adventure", Color::new(0.8, 0.8, 0.9, 1.0), 1);

    let x = (w / 2.0 - 190.0).max(10.0) as i32;
    let mut y = 150;
    for (i, state) in title.slots().iter().enumerate() {
        let selected = title.slot() == i;
        let label = format!("{} Slot {}   {}", if selected { ">" } else { " " }, i + 1, state.summary());
        let color = match (selected, state) {
            (true, _) => gold,
            (false, SlotState::Empty) => Color::new(0.6, 0.6, 0.65, 1.0),
            (false, _) => Color::WHITE,
        };
        renderer.draw_text(x, y, &label, color, TEXT_SCALE);
        y += LINE_HEIGHT + 4;
        if selected && !title.choices().is_empty() {
            if title.mode() == TitleMode::ConfirmErase {
                renderer.draw_text(x + 24, y, "Erase this save for good?", Color::new(1.0, 0.6, 0.5, 1.0), 1);
                y += 16;
            }
            for (j, choice) in title.choices().iter().enumerate() {
                let on = title.choice() == j;
                let text = format!("{} {choice}", if on { ">" } else { " " });
                renderer.draw_text(x + 24, y, &text, if on { gold } else { Color::WHITE }, TEXT_SCALE);
                y += LINE_HEIGHT;
            }
            y += 6;
        }
    }
    if !title.notice.is_empty() {
        renderer.draw_text(x, y + 10, &title.notice, Color::new(1.0, 0.6, 0.5, 1.0), 1);
    }
    let hint = match title.mode() {
        TitleMode::Slots => "W/S: choose   E: select (an empty slot starts a new game)   M: sound",
        _ => "W/S: choose   E: select   Esc: back",
    };
    centre(renderer, h as i32 - 24, hint, Color::new(0.6, 0.6, 0.6, 1.0), 1);
}

struct RpgGame {
    area: Area,
    assets: Assets,
    pos: Vec2,      // centre of the player's collision box
    prev_pos: Vec2, // position before the last fixed step, for smooth rendering
    input: Vec2,
    mover: TopDownMover,
    sprite: Sprite,
    animator: Animator,
    camera_ready: bool,
    talk: Option<Conversation>,
    prompt_npc: Option<usize>, // the NPC in front of the player, if any
    tips: u32,                 // how many pieces of advice the hermit has given
    inventory: Inventory,
    picked: HashSet<String>, // keys of pickups already collected, across maps
    opened: HashSet<String>, // keys of locked doors already unlocked, across maps
    pause: Option<Pause>,
    toast: Option<(String, f32)>, // a short message and the seconds it has left
    /// Where the save slots live, the file of the slot being played, and the
    /// title screen while it is up.
    save_dir: PathBuf,
    save_path: PathBuf,
    title: Option<TitleScreen>,
    hero: Hero,
    defeated: HashSet<String>, // keys of enemies already beaten, across maps
    battle: Option<BattleScreen>,
    battle_foe: Option<String>, // key of the enemy being fought
    flee_cooldown: f32,         // seconds before enemies can start another battle
    rng: Rng,
    calendar: Calendar,
    farm: Farm,
    crops: CropDb,
    tool: Tool,
    seed_choice: usize, // which crop's seeds the Seeds tool plants
    prompt_bed: bool,
    skills: Skills,
    skill_db: SkillDb,
    /// Sounds waiting to be played, and whether the player muted them.
    sfx: Vec<Sfx>,
    muted: bool,
    /// The player's volume setting, and whether the playing music still
    /// has to be told about a change.
    volume: Volume,
    volume_dirty: bool,
    sounds_loaded: bool,
    /// The tune the engine was last told to play, and its handle for stopping it.
    music_now: Option<Track>,
    music_handle: Option<SoundHandle>,
    gold: Wallet,
    quests: QuestLog,
    equipment: Equipment,
    shop: Option<ShopScreen>,
    ranch: Ranch,
    species: SpeciesDb,
    ranch_screen: Option<RanchScreen>,
    prompt_barn: bool,
    chest: Inventory, // the storage chest's contents, shared by every chest
    chest_screen: Option<ChestScreen>,
    prompt_chest: bool,
    craft_screen: Option<CraftScreen>,
    /// The controls screen, opened from the pause menu (which stays open under it).
    controls_screen: Option<ControlsScreen>,
    /// Which keys do what.
    controls: Controls,
    prompt_station: bool,
    weather_time: f32, // seconds, for animating rain and snow
    trail: VecDeque<Vec2>, // where the hero has been, for the companion to follow
    follower: Vec2,        // the companion's body centre in the world
    talk_shop: Option<String>, // the shop to open once the current conversation ends
}

impl RpgGame {
    fn new() -> Self {
        let sheet = make_character_sheet(PLAYER_SHIRT);
        let sprite = sheet
            .sprite(0)
            .expect("frame 0 exists")
            .with_pivot(Vec2::new(0.5, 1.0)) // bottom-centre: position is the feet
            .with_scale(Vec2::new(2.0, 2.0));

        let assets = Assets::load();
        let skill_db = progression::skill_db();
        let area = load_area(START_MAP, &assets, &HashSet::new(), &HashSet::new(), &HashSet::new()).expect("the bundled start map is valid");
        let feet = area.objects.spawn(START_SPAWN).expect("the start map has a 'start' spawn");
        let pos = Vec2::new(feet.x, feet.y - FEET_OFFSET);
        Self {
            area,
            assets,
            pos,
            prev_pos: pos,
            input: Vec2::ZERO,
            mover: TopDownMover::new(WALK_SPEED),
            sprite,
            animator: make_player_animator(&sheet),
            camera_ready: false,
            talk: None,
            prompt_npc: None,
            tips: 0,
            inventory: Inventory::new(INVENTORY_SLOTS),
            picked: HashSet::new(),
            opened: HashSet::new(),
            pause: None,
            toast: None,
            save_dir: PathBuf::from("."),
            save_path: PathBuf::from(SAVE_SLOTS[0]),
            title: None,
            hero: Hero::new(HERO_NAME),
            defeated: HashSet::new(),
            battle: None,
            battle_foe: None,
            flee_cooldown: 0.0,
            rng: Rng::from_time(),
            calendar: Calendar::new(),
            farm: Farm::new(),
            crops: farming::crop_db(),
            tool: Tool::Hoe,
            seed_choice: 0,
            prompt_bed: false,
            skills: Skills::new(&skill_db),
            sfx: Vec::new(),
            muted: false,
            volume: Volume::default(),
            volume_dirty: false,
            sounds_loaded: false,
            music_now: None,
            music_handle: None,
            skill_db,
            gold: Wallet::new(START_GOLD),
            quests: QuestLog::new(),
            equipment: Equipment::new(),
            shop: None,
            ranch: Ranch::new(creatures::RANCH_CAPACITY),
            species: creatures::species_db(&items::item_db()),
            ranch_screen: None,
            prompt_barn: false,
            chest: Inventory::new(chest_screen::CHEST_SLOTS),
            chest_screen: None,
            prompt_chest: false,
            craft_screen: None,
            controls_screen: None,
            controls: Controls::new(),
            prompt_station: false,
            weather_time: 0.0,
            trail: VecDeque::new(),
            follower: pos,
            talk_shop: None,
        }
    }

    fn player_rect_at(center: Vec2) -> Rect {
        Rect::from_center(center, Vec2::new(PLAYER_BOX, PLAYER_BOX))
    }

    /// Whether `rect` overlaps a tree trunk or a person.
    fn hits_obstacle(&self, rect: Rect) -> bool {
        Self::area_blocks(&self.area, rect)
    }

    fn area_blocks(area: &Area, rect: Rect) -> bool {
        area.trunks.iter().any(|t| t.intersects(rect))
            || area.npcs.iter().any(|n| n.rect.intersects(rect))
            || area.beds.iter().any(|b| b.intersects(rect))
            || area.barns.iter().any(|b| b.intersects(rect))
            || area.doors.iter().any(|d| d.rect.intersects(rect))
            || area.chests.iter().any(|c| c.intersects(rect))
            || area.stations.iter().any(|s| s.rect.intersects(rect))
    }

    /// Switches to map `map` and puts the player at its spawn `spawn`. If the
    /// map or spawn doesn't exist the player stays where they are.
    fn enter(&mut self, map: &str, spawn: &str) -> Result<(), String> {
        let area = load_area(map, &self.assets, &self.picked, &self.defeated, &self.opened)?;
        let feet = area
            .objects
            .spawn(spawn)
            .ok_or_else(|| format!("map '{map}' has no spawn '{spawn}'"))?;
        self.pos = Vec2::new(feet.x, feet.y - FEET_OFFSET);
        self.prev_pos = self.pos; // no sliding in from the old map
        self.area = area;
        self.reset_follower();
        self.camera_ready = false; // snap the camera to the new place
        self.prompt_npc = None;
        self.prompt_bed = false;
        Ok(())
    }

    /// The NPC the player could talk to right now (in front of them and in reach).
    fn npc_in_front(&self) -> Option<usize> {
        let rects: Vec<Rect> = self.area.npcs.iter().map(|n| n.rect).collect();
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &rects)
    }

    /// The barn the player is facing and close enough to use.
    fn barn_in_front(&self) -> Option<usize> {
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &self.area.barns)
    }

    /// Opens the ranch when facing the barn. Returns whether it did.
    fn try_open_barn(&mut self) -> bool {
        if self.barn_in_front().is_none() {
            return false;
        }
        self.ranch_screen = Some(RanchScreen::new(&self.ranch));
        true
    }

    /// The storage chest the player is facing and close enough to use.
    fn chest_in_front(&self) -> Option<usize> {
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &self.area.chests)
    }

    /// Opens the chest when facing it. Returns whether it did.
    fn try_open_chest(&mut self) -> bool {
        if self.chest_in_front().is_none() {
            return false;
        }
        self.chest_screen = Some(ChestScreen::new(&self.inventory, &self.chest));
        true
    }

    /// One frame of the chest screen. Closes it when the player leaves.
    fn update_chest(&mut self, keys: chest_screen::Keys) {
        let Some(screen) = self.chest_screen.as_mut() else {
            return;
        };
        if screen.update(keys, &self.assets.db, &mut self.inventory, &mut self.chest) {
            self.chest_screen = None;
        }
    }

    /// The crafting station the player is facing and close enough to use.
    fn station_in_front(&self) -> Option<usize> {
        let rects: Vec<Rect> = self.area.stations.iter().map(|s| s.rect).collect();
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &rects)
    }

    /// Opens the crafting screen when facing a station. Returns whether it did.
    fn try_open_station(&mut self) -> bool {
        let Some(i) = self.station_in_front() else {
            return false;
        };
        let station = self.area.stations[i].station.clone();
        let title = recipes::station_title(&station).unwrap_or("Crafting");
        self.craft_screen = Some(CraftScreen::new(title, &station, &self.assets.recipes));
        true
    }

    /// One frame of the crafting screen: crafts, pays out experience, closes on leaving.
    fn update_craft(&mut self, keys: craft_screen::Keys) {
        let Some(screen) = self.craft_screen.as_mut() else {
            return;
        };
        let level = self.skills.level(progression::CRAFTING);
        let bonus = progression::craft_bonus(&self.skill_db, level);
        let db = &self.assets.db;
        // Food and potions get the perk bonus; gear never does.
        let extra_for = |r: &engine_rpg::Recipe| if db.get(&r.output).map_or(false, |d| d.equip.is_none()) { bonus } else { 0 };
        let frame = screen.update(keys, &self.assets.recipes, &self.assets.db, &mut self.inventory, &extra_for);
        if frame.leave {
            self.craft_screen = None;
            return;
        }
        if frame.crafted.is_some() {
            self.play(Sfx::Pickup);
            let xp = progression::xp(&self.skill_db, progression::CRAFTING, "craft");
            if let Some(line) = self.award(progression::CRAFTING, xp) {
                self.show_toast(line);
            }
        }
    }

    /// Puts the companion right beside the hero (after a warp, a load or a change of companion).
    fn reset_follower(&mut self) {
        self.trail.clear();
        self.follower = self.pos + Vec2::new(0.0, FOLLOW_GAP);
    }

    /// Moves the companion along the hero's trail, staying a little way back.
    fn follow(&mut self) {
        self.trail.push_back(self.pos);
        if self.trail.len() > FOLLOW_STEPS {
            if let Some(target) = self.trail.pop_front() {
                if (target - self.pos).length() > FOLLOW_GAP {
                    self.follower = target;
                }
            }
        }
    }

    /// One frame of the ranch screen. Closes it when the player leaves.
    fn update_ranch(&mut self, keys: ranch_screen::Keys) {
        let Some(screen) = self.ranch_screen.as_mut() else {
            return;
        };
        if screen.update(keys, &self.species, &self.assets.db, &mut self.ranch, &mut self.inventory) {
            self.ranch_screen = None;
            self.reset_follower();
        }
    }

    /// The bed the player is facing and close enough to use.
    fn bed_in_front(&self) -> Option<usize> {
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &self.area.beds)
    }

    /// The locked door the player is facing and close enough to try.
    fn door_in_front(&self) -> Option<usize> {
        let rects: Vec<Rect> = self.area.doors.iter().map(|d| d.rect).collect();
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &rects)
    }

    /// Tries the door in front of the player: opens it (using up the key) or says what is missing.
    fn try_unlock_door(&mut self) -> bool {
        let Some(i) = self.door_in_front() else {
            return false;
        };
        let (item, key) = (self.area.doors[i].item.clone(), self.area.doors[i].key.clone());
        let name = self.assets.db.get(&item).map_or(item.clone(), |d| d.name.clone());
        if self.inventory.remove(&item, 1) {
            self.opened.insert(key);
            self.area.doors.remove(i);
            self.show_toast(format!("You unlock the door with the {name}."));
        } else {
            self.show_toast(format!("The door is locked. It needs a {name}."));
        }
        true
    }

    /// Starts talking to the NPC in front of the player. Returns whether anyone was there.
    fn start_talk(&mut self, window_width: f32) -> bool {
        let Some(i) = self.npc_in_front() else {
            return false;
        };
        let mut script = self.area.npcs[i].script.clone();
        self.talk_shop = self.area.npcs[i].shop.clone();
        // A quest to hand in, offer or remind about comes before the usual talk.
        let name = self.area.npcs[i].name.clone();
        let givers = self.area.npcs[i].quests.clone();
        if let Some(quest_script) = quests::script_for(&name, &givers, &self.assets.quests, &self.quests, &self.inventory, &self.assets.db) {
            script = quest_script;
            self.talk_shop = None;
        }
        // A shopkeeper outside opening hours only says when to come back.
        if let Some(notice) = self.talk_shop.as_deref().and_then(|id| shops::shop(&self.assets.db, id)).and_then(|shop| shop.closed_notice(&self.calendar)) {
            if let Ok(closed) = Script::from_pages(&self.area.npcs[i].name, &notice) {
                script = closed;
                self.talk_shop = None;
            }
        }
        self.talk = Some(Conversation::start(script, dialogue_wrap(window_width)));
        self.prompt_npc = None;
        true
    }

    /// Runs one frame of an open conversation: typing, the confirm and
    /// up/down keys, and events. Closes it when it ends.
    fn update_talk(&mut self, dt: f32, confirm: bool, up: bool, down: bool) {
        let Some(talk) = self.talk.as_mut() else {
            return;
        };
        talk.update(dt);
        if up {
            talk.select_prev();
        }
        if down {
            talk.select_next();
        }
        if confirm {
            talk.advance();
        }
        let events = talk.take_events();
        let finished = talk.is_finished();
        for event in events {
            if event == "tip" {
                self.tips += 1;
            } else if let Some(id) = event.strip_prefix("quest_start:") {
                self.accept_quest(id);
            } else if let Some(id) = event.strip_prefix("quest_done:") {
                self.complete_quest(id);
            }
        }
        if finished {
            self.talk = None;
            if let Some(id) = self.talk_shop.take() {
                self.open_shop(&id);
            }
        }
    }

    /// The player accepts quest `id` (from a conversation).
    fn accept_quest(&mut self, id: &str) {
        if self.quests.accept(&self.assets.quests, id).is_ok() {
            let name = self.assets.quests.get(id).map_or(id, |q| q.name.as_str());
            self.show_toast(format!("Quest started: {name}"));
            self.play(Sfx::Pickup);
        }
    }

    /// Hands in quest `id`: takes what it asks you to bring and gives the
    /// reward. Does nothing unless the quest is really ready and the bag has
    /// room (the giver checks both before saying so).
    fn complete_quest(&mut self, id: &str) {
        let Some(def) = self.assets.quests.get(id).cloned() else {
            return;
        };
        if !quests::bag_has_room(&def, &self.inventory, &self.assets.db) {
            return;
        }
        let bag = &self.inventory;
        let Ok(reward) = self.quests.complete(&self.assets.quests, id, |item| bag.count(item)) else {
            return;
        };
        for o in def.objectives.iter().filter(|o| o.kind == ObjectiveKind::Bring) {
            self.inventory.remove(&o.target, o.count);
        }
        let gold = reward.gold.min(self.gold.room());
        let _ = self.gold.add(gold);
        for (item, qty) in &reward.items {
            let _ = self.inventory.add(&self.assets.db, item, *qty);
        }
        let levels = self.hero.gain_xp(reward.xp);
        let mut message = format!("Quest complete: {}!  {}", def.name, quests::reward_text(&def, &self.assets.db));
        if let Some(level) = levels.last() {
            message.push_str(&format!("  Level {level}!"));
        }
        self.show_toast(message);
        self.play(Sfx::Victory);
    }

    /// Something happened that quests may count. Returns a line about any
    /// quest it moved forward ("First Harvest 2/3"), if there is one.
    fn record_quest(&mut self, kind: ObjectiveKind, target: &str, count: u32) -> Option<String> {
        let moved = self.quests.record(&self.assets.quests, kind, target, count);
        let bag = &self.inventory;
        let lines: Vec<String> = moved
            .iter()
            .filter_map(|id| {
                let def = self.assets.quests.get(id)?;
                let progress = self.quests.progress(&self.assets.quests, id, |item| bag.count(item));
                let (have, need) = progress.iter().fold((0, 0), |(h, n), (a, b)| (h + a, n + b));
                Some(if have >= need { format!("{}: ready to hand in!", def.name) } else { format!("{} {have}/{need}", def.name) })
            })
            .collect();
        if lines.is_empty() { None } else { Some(lines.join("  ")) }
    }

    /// Opens the shop called `id` (the stock depends on today's season).
    fn open_shop(&mut self, id: &str) {
        if let Some(shop) = shops::shop(&self.assets.db, id) {
            self.shop = Some(ShopScreen::new(shop, self.calendar.season(), &self.assets.db, &self.inventory));
        }
    }

    /// Runs one frame of an open shop. Closes it when the player leaves.
    fn update_shop(&mut self, keys: shop_screen::Keys) {
        let Some(screen) = self.shop.as_mut() else {
            return;
        };
        let before = self.gold.gold();
        let closed = screen.update(keys, &self.assets.db, &mut self.inventory, &mut self.gold);
        if self.gold.gold() != before {
            self.play(Sfx::Coin); // bought or sold something
        }
        if closed {
            self.shop = None;
        }
    }

    /// Queues a sound effect (played at the end of the frame).
    fn play(&mut self, sound: Sfx) {
        if self.sfx.len() < 32 {
            self.sfx.push(sound);
        }
    }

    /// Hands the queued sounds to the engine (which stays silent without a
    /// sound device). The sounds are generated and loaded on the first call.
    fn play_queued_sounds(&mut self, engine: &mut Engine) {
        if !self.sounds_loaded {
            for sound in Sfx::ALL {
                engine.load_sound(sound.name(), Sound::new(sound.wav(), 1, sfx::SAMPLE_RATE));
            }
            for track in Track::ALL {
                engine.load_sound(track.name(), Sound::new(track.wav(), 1, sfx::SAMPLE_RATE));
            }
            self.sounds_loaded = true;
        }
        let (sfx_volume, music_volume) = (self.sfx_volume(), self.music_volume());
        if std::mem::take(&mut self.volume_dirty) {
            if let Some(handle) = self.music_handle {
                engine.set_sound_volume(handle, music_volume);
            }
        }
        for sound in self.take_sounds() {
            engine.play_sound(sound.name(), SoundSettings { volume: sfx_volume, speed: 1.0, looping: false });
        }
        if let Some(next) = self.music_change() {
            if let Some(handle) = self.music_handle.take() {
                engine.stop_sound(handle);
            }
            if let Some(track) = next {
                self.music_handle = engine.play_sound(track.name(), SoundSettings { volume: music_volume, speed: 1.0, looping: true });
            }
        }
    }

    /// The tune that should be playing now: the battle tune during a fight,
    /// otherwise the map's, and none while muted.
    fn wanted_music(&self) -> Option<Track> {
        if self.muted {
            None
        } else if self.battle.is_some() {
            Some(Track::Battle)
        } else {
            Track::for_map(&self.area.name)
        }
    }

    /// `Some(new tune)` when the music has to change (`Some(None)` means
    /// stop), remembering it; `None` when the right tune is already playing.
    fn music_change(&mut self) -> Option<Option<Track>> {
        let wanted = self.wanted_music();
        if wanted == self.music_now {
            return None;
        }
        self.music_now = wanted;
        Some(wanted)
    }

    /// Turns sound on or off (the M key).
    fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.sfx.clear();
        self.show_toast(if self.muted { "Sound off" } else { "Sound on" }.to_string());
    }

    /// The sounds to play now: none while muted. Empties the queue either way.
    fn take_sounds(&mut self) -> Vec<Sfx> {
        let queued = std::mem::take(&mut self.sfx);
        if self.muted {
            Vec::new()
        } else {
            queued
        }
    }

    /// Shows `message` for a couple of seconds (keeps the timer if it is already showing).
    fn show_toast(&mut self, message: String) {
        if self.toast.as_ref().map_or(true, |(m, _)| *m != message) {
            self.toast = Some((message, TOAST_SECONDS));
        }
    }

    /// Picks up whatever the player is standing on, as far as the bag has room.
    fn collect_pickups(&mut self) {
        let body = Self::player_rect_at(self.pos);
        let mut i = 0;
        while i < self.area.pickups.len() {
            if !self.area.pickups[i].rect.intersects(body) {
                i += 1;
                continue;
            }
            let (item, on_ground) = (self.area.pickups[i].item.clone(), self.area.pickups[i].qty);
            let forage = self.area.pickups[i].forage;
            let bonus = if forage { progression::forage_bonus(&self.skill_db, self.skills.level(progression::FORAGING)) } else { 0 };
            let qty = on_ground + bonus;
            let name = self.assets.db.get(&item).map_or(item.clone(), |d| d.name.clone());
            match self.inventory.add(&self.assets.db, &item, qty) {
                Ok(left) if left == qty => {
                    self.show_toast("Your bag is full".to_string());
                    self.play(Sfx::Deny);
                    i += 1;
                }
                Ok(left) => {
                    let taken = qty - left;
                    let message = if left == 0 {
                        let pickup = self.area.pickups.remove(i);
                        self.picked.insert(pickup.key);
                        format!("Picked up {name} x{taken}")
                    } else {
                        self.area.pickups[i].qty = left.min(on_ground); // the rest stays on the ground
                        i += 1;
                        format!("Picked up {name} x{taken}")
                    };
                    let message = if forage { {
                        let xp = progression::xp(&self.skill_db, progression::FORAGING, "forage");
                        self.with_xp(message, progression::FORAGING, xp)
                    } } else { message };
                    self.show_toast(message);
                    self.play(Sfx::Pickup);
                }
                Err(e) => {
                    eprintln!("pickup failed: {e}");
                    i += 1;
                }
            }
        }
    }

    // ---- time and farming ----

    /// Whether the game clock is running (it stops for conversations, menus and battles).
    fn time_flows(&self) -> bool {
        self.title.is_none() && self.talk.is_none() && self.pause.is_none() && self.battle.is_none() && self.shop.is_none() && self.ranch_screen.is_none() && self.chest_screen.is_none() && self.craft_screen.is_none()
    }

    /// Lets `dt` seconds of real time pass. Reaching bedtime makes the hero pass out.
    /// Today's weather (worked out from the date, so it needs no saving).
    fn weather(&self) -> Weather {
        Weather::for_day(self.calendar.day(), self.calendar.season())
    }

    /// Tomorrow's weather, as a forecast.
    fn forecast(&self) -> Weather {
        let tomorrow = self.calendar.day() + 1;
        Weather::for_day(tomorrow, Calendar::at(tomorrow, 0).season())
    }

    fn tick_time(&mut self, dt: f32) {
        self.weather_time += dt;
        if self.time_flows() && self.calendar.tick(dt) {
            self.pass_out();
        }
    }

    /// Starts the next day: crops grow overnight. Returns a line about it.
    fn begin_day(&mut self) -> String {
        self.calendar.sleep();
        // Wild enemies return overnight, so a quest can always be finished.
        self.defeated.clear();
        let season = self.calendar.season();
        let report = self.farm.new_day(&self.crops, season);
        let weather = self.weather();
        let watered = if weather.waters_crops() { self.farm.water_all() } else { 0 };
        let mut line = self.calendar.date_text();
        line.push_str(&format!("  Today: {}.", weather.name().to_lowercase()));
        if watered > 0 {
            line.push_str(" The rain waters your crops.");
        }
        if self.calendar.day_of_season() == 1 {
            line = format!("A new season begins: {season}! {line}");
        }
        if report.withered > 0 {
            line.push_str(&format!("  {} crop(s) withered.", report.withered));
        } else if report.ripe > 0 {
            line.push_str(&format!("  {} crop(s) are ripe!", report.ripe));
        }
        let ranch = self.ranch.begin_day(&self.species);
        if ranch.produced > 0 {
            line.push_str(&format!("  {} goods waiting at the barn.", ranch.produced));
        }
        if !ranch.hungry.is_empty() {
            line.push_str(&format!("  {} went hungry.", ranch.hungry.join(", ")));
        }
        line
    }

    /// Sleeps in the bed: full health and a new day.
    fn sleep_in_bed(&mut self) {
        self.hero.restore_full();
        let line = self.begin_day();
        self.show_toast(format!("Good morning! {line}"));
    }

    /// The hero collapses at bedtime: half health at least, and wakes up in the cabin.
    fn pass_out(&mut self) {
        let half = self.hero.max_hp() / 2;
        if self.hero.hp() < half {
            self.hero.set_hp(half);
        }
        if let Err(message) = self.enter("cabin", "door") {
            eprintln!("could not wake up in the cabin: {message}");
        }
        let line = self.begin_day();
        self.show_toast(format!("You passed out. {line}"));
    }

    /// Wants to sleep? Only when facing the bed.
    fn try_sleep(&mut self) -> bool {
        if self.bed_in_front().is_none() {
            return false;
        }
        self.sleep_in_bed();
        true
    }

    /// The tile just in front of the player.
    fn target_tile(&self) -> (i32, i32) {
        let ahead = self.pos + self.mover.facing().to_vector() * (PLAYER_BOX / 2.0 + 12.0);
        self.area.map.world_to_tile(ahead)
    }

    /// Whether `tile` is inside one of the map's fields.
    fn in_field(&self, tile: (i32, i32)) -> bool {
        let middle = self.area.map.tile_rect(tile.0, tile.1).center();
        self.area.fields.iter().any(|f| f.contains(middle))
    }

    /// Picks a tool; picking Seeds again switches to the next kind of seed.
    fn select_tool(&mut self, tool: Tool) {
        if tool == Tool::Seeds && self.tool == Tool::Seeds && !self.crops.is_empty() {
            self.seed_choice = (self.seed_choice + 1) % self.crops.len();
        }
        self.tool = tool;
    }

    /// The seeds the Seeds tool would plant: (crop name, seed item, how many are in the bag).
    fn seed_in_hand(&self) -> Option<(String, String, u32)> {
        let def = self.crops.iter().nth(self.seed_choice)?;
        Some((def.name.clone(), def.seed_item.clone(), self.inventory.count(&def.seed_item)))
    }

    /// Gives experience in `skill`. If that reaches a new level, returns a
    /// line to add to the message ("Farming level 3! Now +1 per harvest!").
    fn award(&mut self, skill: &str, xp: u32) -> Option<String> {
        let levels = self.skills.gain(skill, xp).ok()?;
        let reached = *levels.last()?;
        self.play(Sfx::LevelUp);
        let def = self.skill_db.get(skill);
        let name = def.map_or(skill, |d| d.name.as_str());
        let mut line = format!("{name} level {reached}!");
        for level in levels {
            if let Some(unlock) = def.and_then(|d| d.unlock_text(level)) {
                line.push(' ');
                line.push_str(&unlock);
            }
        }
        Some(line)
    }

    /// `message` plus a level-up line if `xp` in `skill` earned one.
    fn with_xp(&mut self, message: String, skill: &str, xp: u32) -> String {
        match self.award(skill, xp) {
            Some(level_up) => format!("{message} {level_up}"),
            None => message,
        }
    }

    /// Uses the held tool (the F key): shows what happened and plays its sound,
    /// or a "no" sound with the reason.
    fn use_held_tool(&mut self) {
        let tool = self.tool;
        match self.use_tool() {
            Ok(message) => {
                self.play(match tool {
                    Tool::Hoe => Sfx::Till,
                    Tool::WateringCan => Sfx::Water,
                    Tool::Seeds => Sfx::Plant,
                    Tool::Hand => Sfx::Harvest,
                });
                self.show_toast(message);
            }
            Err(message) => {
                self.play(Sfx::Deny);
                self.show_toast(message);
            }
        }
    }

    /// Uses the held tool on the tile in front. Returns what happened, or why not.
    fn use_tool(&mut self) -> Result<String, String> {
        let tile = self.target_tile();
        if !self.in_field(tile) {
            return Err("You can't farm here.".to_string());
        }
        let map = self.area.name.clone();
        match self.tool {
            Tool::Hoe => {
                self.farm.till(&map, tile).map_err(|e| e.0)?;
                if self.weather().waters_crops() {
                    let _ = self.farm.water(&map, tile); // rain falls on new soil too
                }
                let xp = progression::xp(&self.skill_db, progression::FARMING, "till");
                Ok(self.with_xp("Tilled the soil.".to_string(), progression::FARMING, xp))
            }
            Tool::WateringCan => {
                let has_crop = self.farm.plot(&map, tile).is_some_and(|p| p.crop.is_some());
                self.farm.water(&map, tile).map_err(|e| e.0)?;
                let xp = if has_crop { progression::xp(&self.skill_db, progression::FARMING, "water") } else { 0 };
                Ok(self.with_xp("Watered.".to_string(), progression::FARMING, xp))
            }
            Tool::Seeds => {
                let def = self.crops.iter().nth(self.seed_choice).ok_or("There are no seeds.")?.clone();
                if !self.inventory.has(&def.seed_item, 1) {
                    return Err(format!("You have no {} seeds.", def.name));
                }
                self.farm.plant(&self.crops, &map, tile, &def.id, self.calendar.season()).map_err(|e| e.0)?;
                self.inventory.remove(&def.seed_item, 1);
                let xp = progression::xp(&self.skill_db, progression::FARMING, "plant");
                Ok(self.with_xp(format!("Planted {}.", def.name), progression::FARMING, xp))
            }
            Tool::Hand => {
                let Some((item, qty)) = self.farm.ripe_yield(&self.crops, &map, tile) else {
                    // Not ripe or nothing there: harvesting says which.
                    return Err(self.farm.harvest(&self.crops, &map, tile).err().map_or_else(|| "Nothing happened.".to_string(), |e| e.0));
                };
                let qty = qty + progression::harvest_bonus(&self.skill_db, self.skills.level(progression::FARMING));
                let room = self.inventory.room_for(&self.assets.db, &item).map_err(|e| e.to_string())?;
                if room < qty {
                    return Err("Your bag is full.".to_string());
                }
                let days = self
                    .farm
                    .plot(&map, tile)
                    .and_then(|p| p.crop.as_ref())
                    .and_then(|c| self.crops.get(&c.id))
                    .map_or(0, |d| d.days_to_grow);
                self.farm.harvest(&self.crops, &map, tile).map_err(|e| e.0)?;
                self.inventory.add(&self.assets.db, &item, qty).map_err(|e| e.to_string())?;
                let name = self.assets.db.get(&item).map_or(item.clone(), |d| d.name.clone());
                let xp = progression::harvest_xp(&self.skill_db, days);
                let mut message = self.with_xp(format!("Harvested {name} x{qty}."), progression::FARMING, xp);
                if let Some(line) = self.record_quest(ObjectiveKind::Harvest, &item, 1) {
                    message.push_str(&format!("  {line}"));
                }
                Ok(message)
            }
        }
    }

    /// How dark the night tint is right now, from 0 (none) to `DARKEST_NIGHT`.
    fn night_tint(&self) -> f32 {
        if INDOOR_MAPS.contains(&self.area.name.as_str()) {
            return 0.0;
        }
        (1.0 - self.calendar.daylight()) / 0.7 * DARKEST_NIGHT
    }

    /// One frame of the controls screen: saves the settings whenever a key changes.
    fn update_controls(&mut self, keys: controls_screen::Keys) {
        let Some(screen) = self.controls_screen.as_mut() else {
            return;
        };
        let frame = screen.update(keys, &mut self.controls);
        if frame.changed {
            self.save_settings();
        }
        if frame.leave {
            self.controls_screen = None;
        }
    }

    fn settings_path(&self) -> PathBuf {
        self.save_dir.join(SETTINGS_FILE)
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.controls.to_save().save_to_file(self.settings_path()) {
            self.show_toast(format!("Couldn't save the controls: {e}"));
        }
    }

    /// Reads the settings file if there is one. A damaged file is ignored (the
    /// standard keys are used) and the player is told.
    fn load_settings(&mut self) {
        let path = self.settings_path();
        if !path.exists() {
            return;
        }
        match SaveData::load_from_file(&path).and_then(|d| Controls::from_save(&d)) {
            Ok(controls) => self.controls = controls,
            Err(e) => self.show_toast(format!("Controls file ignored: {e}")),
        }
    }

    /// The first key of `control`, for on-screen hints.
    fn key_hint(&self, control: Control) -> &'static str {
        self.controls.keys(control).iter().flatten().next().copied().unwrap_or("-")
    }

    fn open_pause(&mut self) {
        self.pause = Some(Pause::new(&self.inventory, self.quests.active().len()));
    }

    /// One frame of the pause menu. `back` closes the menu (or leaves the item list).
    fn update_pause(&mut self, confirm: bool, back: bool, up: bool, down: bool) {
        let inventory_len = self.inventory.len();
        let active_quests = self.quests.active().len();
        let action = {
            let Some(pause) = self.pause.as_mut() else {
                return;
            };
            match pause.screen {
                Screen::Main => {
                    if up {
                        pause.main.prev();
                    }
                    if down {
                        pause.main.next();
                    }
                    if back {
                        PauseAction::Close
                    } else if confirm {
                        pause.notice.clear();
                        match pause.main.selected() {
                            Some(0) => {
                                pause.screen = Screen::Items;
                                pause.items.set_len(inventory_len);
                                PauseAction::Nothing
                            }
                            Some(1) => {
                                pause.screen = Screen::Gear;
                                PauseAction::Nothing
                            }
                            Some(2) => {
                                pause.screen = Screen::Skills;
                                PauseAction::Nothing
                            }
                            Some(3) => {
                                pause.screen = Screen::Quests;
                                pause.quests.set_len(active_quests);
                                PauseAction::Nothing
                            }
                            Some(4) => PauseAction::Save,
                            Some(5) => PauseAction::Load,
                            Some(VOLUME_ENTRY) => PauseAction::Nothing,
                            Some(CONTROLS_ENTRY) => PauseAction::Controls,
                            Some(TITLE_ENTRY) => PauseAction::Title,
                            _ => PauseAction::Close,
                        }
                    } else {
                        PauseAction::Nothing
                    }
                }
                Screen::Skills => {
                    if back {
                        pause.screen = Screen::Main;
                    }
                    PauseAction::Nothing
                }
                Screen::Gear => {
                    if up {
                        pause.gear.prev();
                    }
                    if down {
                        pause.gear.next();
                    }
                    if back {
                        pause.screen = Screen::Main;
                        PauseAction::Nothing
                    } else if confirm {
                        pause.notice.clear();
                        pause.gear.selected().and_then(|i| EquipSlot::ALL.get(i)).map_or(PauseAction::Nothing, |s| PauseAction::TakeOff(*s))
                    } else {
                        PauseAction::Nothing
                    }
                }
                Screen::Quests => {
                    if up {
                        pause.quests.prev();
                    }
                    if down {
                        pause.quests.next();
                    }
                    if back {
                        pause.screen = Screen::Main;
                    }
                    PauseAction::Nothing
                }
                Screen::Items => {
                    if up {
                        pause.items.prev();
                    }
                    if down {
                        pause.items.next();
                    }
                    if back {
                        pause.screen = Screen::Main;
                        PauseAction::Nothing
                    } else if confirm {
                        pause.notice.clear();
                        pause.items.selected().map_or(PauseAction::Nothing, PauseAction::Use)
                    } else {
                        PauseAction::Nothing
                    }
                }
            }
        };
        match action {
            PauseAction::Nothing => {}
            PauseAction::Close => self.pause = None,
            PauseAction::Use(slot) => self.use_item(slot),
            PauseAction::TakeOff(slot) => self.take_off(slot),
            PauseAction::Controls => self.controls_screen = Some(ControlsScreen::new()),
            PauseAction::Title => {
                self.pause = None;
                self.show_title();
            }
            PauseAction::Save => {
                let notice = match self.save_game(&self.save_path.clone()) {
                    Ok(()) => "Game saved.".to_string(),
                    Err(e) => e.to_string(),
                };
                if let Some(pause) = self.pause.as_mut() {
                    pause.notice = notice;
                }
            }
            PauseAction::Load => match self.load_game(&self.save_path.clone()) {
                Ok(()) => self.show_toast("Game loaded".to_string()), // loading closes the menu
                Err(e) => {
                    if let Some(pause) = self.pause.as_mut() {
                        pause.notice = e.to_string();
                    }
                }
            },
        }
    }

    /// The save file of slot `slot` (counting from 0).
    fn slot_path(&self, slot: usize) -> PathBuf {
        self.save_dir.join(SAVE_SLOTS[slot])
    }

    /// Puts the title screen up, looking at what each slot holds right now.
    fn show_title(&mut self) {
        let slots = (0..SAVE_SLOTS.len()).map(|i| SlotState::from_file(self.slot_path(i))).collect();
        self.title = Some(TitleScreen::new(slots));
    }

    /// One frame of the title screen.
    fn update_title(&mut self, keys: TitleKeys) {
        let action = match self.title.as_mut() {
            Some(title) => title.update(keys),
            None => return,
        };
        match action {
            TitleAction::Nothing => {}
            TitleAction::New(slot) => self.start_new_game(slot),
            TitleAction::Continue(slot) => {
                let path = self.slot_path(slot);
                match self.load_game(&path) {
                    Ok(()) => {
                        self.save_path = path;
                        self.title = None;
                        self.show_toast("Game loaded".to_string());
                    }
                    Err(e) => {
                        if let Some(title) = self.title.as_mut() {
                            title.notice = e.to_string();
                        }
                    }
                }
            }
            TitleAction::Erase(slot) => {
                let path = self.slot_path(slot);
                let result = match std::fs::remove_file(&path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("couldn't erase '{}': {e}", path.display())),
                    _ => Ok(()),
                };
                if let Some(title) = self.title.as_mut() {
                    match result {
                        Ok(()) => title.set_slot(slot, SlotState::from_file(&path)),
                        Err(message) => title.notice = message,
                    }
                }
            }
        }
    }

    /// Starts a fresh game that saves to `slot`. The player's sound settings
    /// carry over.
    fn start_new_game(&mut self, slot: usize) {
        let mut fresh = RpgGame::new();
        fresh.save_dir = self.save_dir.clone();
        fresh.save_path = self.slot_path(slot);
        fresh.sfx = std::mem::take(&mut self.sfx);
        fresh.muted = self.muted;
        fresh.volume = self.volume;
        fresh.controls = self.controls.clone();
        fresh.volume_dirty = true;
        fresh.sounds_loaded = self.sounds_loaded;
        fresh.music_now = self.music_now;
        fresh.music_handle = self.music_handle.take();
        *self = fresh;
        self.show_toast("New game".to_string());
    }

    /// Left/right on the Volume entry of the pause menu: one step quieter
    /// (negative) or louder, with a blip to hear the new level.
    fn nudge_volume(&mut self, steps: i32) {
        let on_slider = self
            .pause
            .as_ref()
            .is_some_and(|p| p.screen == Screen::Main && p.main.selected() == Some(VOLUME_ENTRY));
        if on_slider && self.volume.step(steps) {
            self.volume_dirty = true;
            self.play(Sfx::Pickup);
        }
    }

    /// What sound effects and the music are played at: their tuned volume
    /// times the player's setting.
    fn sfx_volume(&self) -> f32 {
        (SFX_VOLUME * self.volume.gain()).min(1.0)
    }

    fn music_volume(&self) -> f32 {
        (MUSIC_VOLUME * self.volume.gain()).min(1.0)
    }

    /// Uses the item in bag slot `slot` from the menu. Only healing items do
    /// anything, and only when there is health to restore.
    fn use_item(&mut self, slot: usize) {
        let Some(id) = self.inventory.slots().get(slot).map(|s| s.item.clone()) else {
            return;
        };
        let notice = match self.assets.db.get(&id) {
            Some(def) if def.heal > 0 => {
                if self.hero.hp() >= self.hero.max_hp() {
                    "Your health is already full.".to_string()
                } else {
                    self.inventory.remove(&id, 1);
                    let restored = self.hero.heal(def.heal);
                    format!("{} restored {restored} HP.", def.name)
                }
            }
            Some(def) if def.equip.is_some() => {
                let name = def.name.clone();
                match self.equipment.equip(&mut self.inventory, &self.assets.db, &id) {
                    Ok((_, replaced)) => {
                        self.refresh_gear();
                        self.play(Sfx::Pickup);
                        match replaced.and_then(|r| self.assets.db.get(&r).map(|d| d.name.clone())) {
                            Some(old) => format!("Wearing {name}. {old} went back in the bag."),
                            None => format!("Wearing {name}."),
                        }
                    }
                    Err(e) => e.to_string(),
                }
            }
            _ => "That can't be used here.".to_string(),
        };
        let bag_len = self.inventory.len();
        if let Some(pause) = self.pause.as_mut() {
            pause.items.set_len(bag_len);
            pause.notice = notice;
        }
    }

    /// Works out what the worn gear adds and gives it to the hero.
    fn refresh_gear(&mut self) {
        self.hero.set_bonus(self.equipment.bonus(&self.assets.db));
    }

    /// Takes off the gear in `slot` (from the Equipment page).
    fn take_off(&mut self, slot: EquipSlot) {
        let notice = match self.equipment.unequip(&mut self.inventory, &self.assets.db, slot) {
            Ok(item) => {
                self.refresh_gear();
                self.play(Sfx::Pickup);
                let name = self.assets.db.get(&item).map_or(item.as_str(), |d| d.name.as_str());
                format!("Took off {name}.")
            }
            Err(e) => e.to_string(),
        };
        let bag_len = self.inventory.len();
        if let Some(pause) = self.pause.as_mut() {
            pause.items.set_len(bag_len);
            pause.notice = notice;
        }
    }

    /// Everything worth keeping, as save data.
    fn to_save(&self) -> Result<SaveData, SaveError> {
        let mut data = SaveData::new();
        data.set("map", &self.area.name)?;
        data.set("pos.x", self.pos.x)?;
        data.set("pos.y", self.pos.y)?;
        data.set("facing", self.mover.facing().name())?;
        data.set("tips", self.tips)?;
        self.inventory.save_into(&mut data)?;
        self.chest.save_under(&mut data, "chest")?;
        self.hero.save_into(&mut data)?;
        self.calendar.save_into(&mut data)?;
        self.farm.save_into(&mut data)?;
        self.skills.save_into(&mut data)?;
        self.gold.save_into(&mut data)?;
        self.ranch.save_into(&mut data)?;
        self.volume.save_into(&mut data)?;
        self.quests.save_into(&mut data)?;
        self.equipment.save_into(&mut data)?;
        let mut defeated: Vec<&String> = self.defeated.iter().collect();
        defeated.sort();
        for key in defeated {
            data.set(&format!("defeated.{key}"), true)?;
        }
        let mut picked: Vec<&String> = self.picked.iter().collect();
        picked.sort(); // the same game always writes the same file
        for key in picked {
            data.set(&format!("picked.{key}"), true)?;
        }
        let mut opened: Vec<&String> = self.opened.iter().collect();
        opened.sort();
        for key in opened {
            data.set(&format!("opened.{key}"), true)?;
        }
        Ok(data)
    }

    /// Restores a game from save data. Everything is checked first; if
    /// anything is wrong the game is left exactly as it was.
    fn apply_save(&mut self, data: &SaveData) -> Result<(), SaveError> {
        let map = data.require("map")?.to_string();
        let pos = Vec2::new(data.require_f32("pos.x")?, data.require_f32("pos.y")?);
        let facing = Direction::from_name(data.require("facing")?)
            .ok_or_else(|| SaveError("'facing' is not a direction".into()))?;
        let tips = data.require_u32("tips")?;
        let inventory = Inventory::load_from(data, &self.assets.db)?;
        // Older saves have no chest: an empty one.
        let chest = if data.get("chest.size").is_some() {
            Inventory::load_under(data, &self.assets.db, "chest")?
        } else {
            Inventory::new(chest_screen::CHEST_SLOTS)
        };
        let picked: HashSet<String> =
            data.keys_with_prefix("picked.").map(|k| k["picked.".len()..].to_string()).collect();
        // Older saves have no opened doors.
        let opened: HashSet<String> =
            data.keys_with_prefix("opened.").map(|k| k["opened.".len()..].to_string()).collect();

        // Saves from before combat have no hero: start fresh rather than refuse them.
        // Older saves wear nothing.
        let equipment = Equipment::load_from(data, &self.assets.db)?;
        let bonus = equipment.bonus(&self.assets.db);
        let hero = if data.get("hero.level").is_some() {
            Hero::load_from_with(data, HERO_NAME, bonus)?
        } else {
            let mut hero = Hero::new(HERO_NAME);
            hero.set_bonus(bonus);
            hero.restore_full();
            hero
        };
        if hero.hp() == 0 {
            return Err(SaveError("'hero.hp' must be at least 1".into()));
        }
        let defeated: HashSet<String> =
            data.keys_with_prefix("defeated.").map(|k| k["defeated.".len()..].to_string()).collect();
        // Older saves have no calendar or farm: start the clock fresh and the fields empty.
        let calendar = if data.get("calendar.day").is_some() { Calendar::load_from(data)? } else { Calendar::new() };
        let farm = Farm::load_from(data, &self.crops)?;
        let skills = Skills::load_from(data, &self.skill_db)?;
        // Older saves have no purse: start with the usual pocket money.
        let ranch = Ranch::load_from(data, &self.species, creatures::RANCH_CAPACITY)?;
        let gold = if data.get("gold").is_some() { Wallet::load_from(data)? } else { Wallet::new(START_GOLD) };

        // Older saves have no volume: keep the setting the player has now.
        let volume = Volume::load_from(data)?;
        // Older saves have no quests: an empty log.
        let quests = QuestLog::load_from(data, &self.assets.quests)?;

        let area = load_area(&map, &self.assets, &picked, &defeated, &opened).map_err(SaveError)?;
        let body = Self::player_rect_at(pos);
        if area.map.overlaps_solid(body) || Self::area_blocks(&area, body) {
            return Err(SaveError("the saved position is inside a wall or object".into()));
        }

        self.area = area;
        self.pos = pos;
        self.prev_pos = pos;
        self.mover = TopDownMover::new(WALK_SPEED).with_facing(facing);
        self.tips = tips;
        self.inventory = inventory;
        self.chest = chest;
        self.picked = picked;
        self.opened = opened;
        self.hero = hero;
        self.calendar = calendar;
        self.farm = farm;
        self.skills = skills;
        self.gold = gold;
        self.ranch = ranch;
        self.quests = quests;
        self.equipment = equipment;
        if let Some(volume) = volume {
            self.volume = volume;
            self.volume_dirty = true;
        }
        self.reset_follower();
        self.ranch_screen = None;
        self.prompt_barn = false;
        self.chest_screen = None;
        self.prompt_chest = false;
        self.craft_screen = None;
        self.prompt_station = false;
        self.shop = None;
        self.talk_shop = None;
        self.prompt_bed = false;
        self.defeated = defeated;
        self.battle = None;
        self.battle_foe = None;
        self.flee_cooldown = FLEE_COOLDOWN; // a moment to look around after loading
        self.talk = None;
        self.pause = None;
        self.prompt_npc = None;
        self.camera_ready = false;
        Ok(())
    }

    fn save_game(&self, path: &Path) -> Result<(), SaveError> {
        self.to_save()?.save_to_file(path)
    }

    fn load_game(&mut self, path: &Path) -> Result<(), SaveError> {
        let data = SaveData::load_from_file(path)?;
        self.apply_save(&data)
    }

    /// Advances the player by one fixed step of `dt` seconds. Each axis is
    /// resolved on its own so the player slides along walls and obstacles.
    /// The player stands still while talking. Ends by following a warp if the
    /// player is standing on one.
    fn step(&mut self, dt: f32) {
        self.prev_pos = self.pos;
        let frozen = self.title.is_some() || self.talk.is_some() || self.pause.is_some() || self.battle.is_some() || self.shop.is_some() || self.ranch_screen.is_some() || self.chest_screen.is_some() || self.craft_screen.is_some();
        let input = if frozen { Vec2::ZERO } else { self.input };
        let motion = self.mover.steer(input) * dt;

        let mut rect = Self::player_rect_at(self.pos);
        for part in [Vec2::new(motion.x, 0.0), Vec2::new(0.0, motion.y)] {
            let moved = self.area.map.move_rect(rect, part).rect;
            if !self.hits_obstacle(moved) {
                rect = moved;
            }
        }

        let new_pos = rect.center();
        self.mover.report_motion(new_pos - self.pos);
        self.pos = new_pos;
        if self.ranch.companion().is_some() {
            self.follow();
        }
        self.collect_pickups();

        if self.flee_cooldown > 0.0 {
            self.flee_cooldown = (self.flee_cooldown - dt).max(0.0);
        } else if !frozen {
            let touching = self.area.foes.iter().position(|f| f.rect.intersects(Self::player_rect_at(self.pos)));
            if let Some(i) = touching {
                self.start_battle(i);
                return; // no warping out of a fight that just began
            }
        }

        if let Some(warp) = self.area.objects.warp_at(rect).cloned() {
            match self.enter(&warp.map, &warp.spawn) {
                Ok(()) => self.play(Sfx::Door),
                Err(message) => eprintln!("warp failed: {message}"),
            }
        }
    }

    /// Begins a battle with the enemies of `foe` (an index into this map's foes).
    fn start_battle(&mut self, foe: usize) {
        let kinds = self.area.foes[foe].kinds.clone();
        let seed = self.rng.next_u64();
        match BattleScreen::new(&self.hero, kinds, seed) {
            Ok(mut screen) => {
                screen.set_ranch_room(self.ranch.capacity() - self.ranch.len());
                if let Some((def, stats)) = self.ranch.companion_fighter(&self.species) {
                    if let Some(kind) = enemies::kind(&def.id) {
                        screen = match screen.with_ally(kind, stats) {
                            Ok(with) => with,
                            Err(e) => return eprintln!("the companion could not join: {e}"),
                        };
                        if let Some(ability) = self.ranch.companion_ability(&self.species) {
                            screen = match screen.with_ability(ability) {
                                Ok(with) => with,
                                Err(e) => return eprintln!("the companion's ability could not be used: {e}"),
                            };
                        }
                    }
                }
                self.battle = Some(screen);
                self.battle_foe = Some(self.area.foes[foe].key.clone());
                self.prompt_npc = None;
            }
            Err(e) => {
                eprintln!("battle could not start: {e}");
                self.flee_cooldown = FLEE_COOLDOWN; // don't retry every frame
            }
        }
    }

    /// One frame of a battle. When it ends, its result is applied to the game.
    fn update_battle(&mut self, dt: f32, keys: Keys) {
        let Some(screen) = self.battle.as_mut() else {
            return;
        };
        let finish = screen.update(dt, keys, &mut self.inventory, &self.assets.db);
        for sound in screen.take_sounds() {
            self.play(sound);
        }
        let Some(finish) = finish else {
            return;
        };
        let mut tamed: Vec<&'static str> = Vec::new();
        if let Some(screen) = self.battle.take() {
            self.hero = screen.hero().clone();
            if finish == Finish::Victory && screen.ally_standing() {
                self.ranch.companion_won();
            }
            // Anything tamed joins the ranch, however the fight ended.
            for kind in screen.tamed_kinds() {
                if let Err(e) = self.ranch.add(&self.species, kind.id) {
                    eprintln!("could not add a tamed {}: {e}", kind.id);
                }
                tamed.push(kind.id);
            }
        }
        let foe = self.battle_foe.take();
        // Quests count what was tamed, and on a win what was beaten (the
        // tamed ones don't count as beaten).
        let mut beaten: Vec<&'static str> = Vec::new();
        if finish == Finish::Victory {
            if let Some(f) = foe.as_ref().and_then(|key| self.area.foes.iter().find(|f| &f.key == key)) {
                beaten = f.kinds.iter().map(|k| k.id).collect();
                for id in &tamed {
                    if let Some(at) = beaten.iter().position(|b| b == id) {
                        beaten.remove(at);
                    }
                }
            }
        }
        let mut quest_lines: Vec<String> = Vec::new();
        for id in &tamed {
            quest_lines.extend(self.record_quest(ObjectiveKind::Tame, id, 1));
        }
        for id in &beaten {
            quest_lines.extend(self.record_quest(ObjectiveKind::Defeat, id, 1));
        }
        match finish {
            Finish::Victory => {
                if let Some(key) = foe {
                    self.area.foes.retain(|f| f.key != key);
                    self.defeated.insert(key);
                }
            }
            Finish::Fled => self.flee_cooldown = FLEE_COOLDOWN,
            Finish::Defeat => {
                self.hero.restore_full();
                if let Err(message) = self.enter(START_MAP, START_SPAWN) {
                    eprintln!("could not return to the village: {message}");
                }
                self.flee_cooldown = FLEE_COOLDOWN;
                self.show_toast("You wake up back in the village".to_string());
            }
        }
        if !quest_lines.is_empty() && finish != Finish::Defeat {
            self.show_toast(quest_lines.join("  "));
        }
    }

    /// The companion's picture, standing where it follows (if there is one).
    fn companion_sprite(&self) -> Option<Sprite> {
        let (def, _) = self.ranch.companion_fighter(&self.species)?;
        let texture = self.assets.enemy_texture(&def.id)?;
        Some(
            Sprite::new(texture)
                .with_pivot(Vec2::new(0.5, 1.0))
                .with_scale(Vec2::new(1.5, 1.5))
                .with_position(Vec2::new(self.follower.x, self.follower.y + FEET_OFFSET)),
        )
    }

    fn render_pos(&self, alpha: f32) -> Vec2 {
        let alpha = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 1.0 };
        self.prev_pos.lerp(self.pos, alpha)
    }

    fn animate(&mut self, dt: f32, alpha: f32) {
        self.animator.play(self.mover.clip());
        self.animator.update(dt);
        self.animator.apply(&mut self.sprite);
        let p = self.render_pos(alpha);
        self.sprite.position = Vec2::new(p.x, p.y + FEET_OFFSET); // feet
    }
}

impl Game for RpgGame {
    fn fixed_update(&mut self, _engine: &mut Engine, dt: f32) {
        self.step(dt);
    }

    fn update(&mut self, engine: &mut Engine) {
        let keyboard = engine.keyboard();
        let controls = &self.controls;
        let held = |c: Control| keymap::held(keyboard, controls, c);
        let pressed = |c: Control| keymap::just_pressed(keyboard, controls, c);
        let mut input = Vec2::ZERO;
        if held(Control::MoveLeft) {
            input.x -= 1.0;
        }
        if held(Control::MoveRight) {
            input.x += 1.0;
        }
        if held(Control::MoveUp) {
            input.y -= 1.0;
        }
        if held(Control::MoveDown) {
            input.y += 1.0;
        }
        // Enter and Escape are fixed; everything else follows the controls screen.
        let enter = keyboard.is_just_pressed(KeyCode::Enter);
        let confirm = pressed(Control::Interact) || enter;
        let up = pressed(Control::MoveUp);
        let down = pressed(Control::MoveDown);
        let left = pressed(Control::MoveLeft);
        let right = pressed(Control::MoveRight);
        let menu_key = pressed(Control::Menu);
        let use_key = pressed(Control::UseTool);
        let mute_key = pressed(Control::Mute);
        let picked_tool = [
            (Control::Tool1, Tool::Hoe),
            (Control::Tool2, Tool::WateringCan),
            (Control::Tool3, Tool::Seeds),
            (Control::Tool4, Tool::Hand),
        ]
        .iter()
        .find(|(c, _)| pressed(*c))
        .map(|(_, t)| *t);
        let escape = keyboard.is_just_pressed(KeyCode::Escape);
        let back = menu_key || escape;
        let capturing = self.controls_screen.as_ref().is_some_and(|s| s.is_capturing());
        let pressed_key = keymap::pressed_key(keyboard);
        let (release_key, companion_key) = (pressed(Control::Release), pressed(Control::Companion));
        self.input = input;

        let dt = engine.delta_time();
        let alpha = engine.alpha();
        let window_width = engine.renderer().map_or(800.0, |r| r.width() as f32);

        if self.title.is_some() {
            self.update_title(TitleKeys { confirm, back, up, down });
        } else if self.battle.is_some() {
            self.update_battle(dt, Keys { confirm, back, up, down });
        } else if self.talk.is_some() {
            self.update_talk(dt, confirm, up, down);
        } else if self.shop.is_some() {
            self.update_shop(shop_screen::Keys { confirm, all: use_key, back, up, down, left, right });
        } else if self.ranch_screen.is_some() {
            self.update_ranch(ranch_screen::Keys { confirm, collect: use_key, release: release_key, companion: companion_key, back, up, down });
        } else if self.craft_screen.is_some() {
            self.update_craft(craft_screen::Keys { confirm, back, up, down });
        } else if self.chest_screen.is_some() {
            self.update_chest(chest_screen::Keys { confirm, one: use_key, switch: left || right, back, up, down });
        } else if self.controls_screen.is_some() {
            self.update_controls(controls_screen::Keys { confirm, back, escape, up, down, left, right, pressed: pressed_key });
        } else if self.pause.is_some() {
            self.update_pause(confirm, back, up, down);
            if left {
                self.nudge_volume(-1);
            }
            if right {
                self.nudge_volume(1);
            }
        } else if menu_key {
            self.open_pause();
        } else {
            if confirm && !self.start_talk(window_width) && !self.try_open_barn() && !self.try_open_chest() && !self.try_open_station() && !self.try_unlock_door() {
                self.try_sleep();
            }
            if let Some(tool) = picked_tool {
                self.select_tool(tool);
            }
            if use_key && self.talk.is_none() {
                self.use_held_tool();
            }
        }
        if mute_key && !capturing {
            self.toggle_mute();
        }
        self.tick_time(dt);
        let free = self.time_flows();
        self.prompt_npc = if free { self.npc_in_front() } else { None };
        self.prompt_bed = free && self.bed_in_front().is_some();
        self.prompt_barn = free && self.barn_in_front().is_some();
        self.prompt_chest = free && self.chest_in_front().is_some();
        self.prompt_station = free && self.station_in_front().is_some();
        if let Some(toast) = self.toast.as_mut() {
            toast.1 -= dt;
        }
        if self.toast.as_ref().is_some_and(|t| t.1 <= 0.0) {
            self.toast = None;
        }
        self.animate(dt, alpha);
        self.play_queued_sounds(engine);

        let target = self.render_pos(alpha);
        let bounds = self.area.map.world_bounds();
        let camera = engine.camera_mut();
        if !self.camera_ready {
            camera.set_position(target); // start on the player, not the origin
            self.camera_ready = true;
        } else {
            camera.follow_smooth(target, 8.0, dt);
        }
        camera.clamp_to(bounds); // maps smaller than the window are centred
    }

    fn render(&mut self, engine: &mut Engine) {
        if let Some((camera, renderer)) = engine.camera_and_renderer() {
            renderer.set_clear_color(Color::new(0.08, 0.10, 0.08, 1.0));
            renderer.clear();
            self.area.map.render(renderer, camera);
            for field in &self.area.fields {
                renderer.draw_rect_world(camera, *field, Color::new(1.0, 1.0, 1.0, 0.25));
            }
            for (tile, plot) in self.farm.plots_in(&self.area.name) {
                farming::draw_plot(renderer, camera, self.area.map.tile_rect(tile.0, tile.1), plot, &self.crops);
            }
            if self.time_flows() {
                let tile = self.target_tile();
                if self.in_field(tile) {
                    renderer.draw_rect_world(camera, self.area.map.tile_rect(tile.0, tile.1), Color::WHITE);
                }
            }
            for bed in &self.area.beds {
                farming::draw_bed(renderer, camera, *bed);
            }
            for barn in &self.area.barns {
                farming::draw_barn(renderer, camera, *barn);
            }
            for chest in &self.area.chests {
                farming::draw_chest(renderer, camera, *chest);
            }
            for station in &self.area.stations {
                farming::draw_station(renderer, camera, station.rect, &station.station);
            }
            for stairs in &self.area.stairs {
                farming::draw_stairs(renderer, camera, *stairs);
            }
            for door in &self.area.doors {
                farming::draw_door(renderer, camera, door.rect);
            }
            for pickup in &self.area.pickups {
                renderer.draw_sprite(camera, &pickup.sprite); // items lie on the ground, under everyone
            }

            // Trees, people and the player share one list sorted by feet, so
            // lower things draw in front of higher ones.
            let mut drawables: Vec<&Sprite> = self.area.trees.iter().collect();
            drawables.extend(self.area.npcs.iter().map(|n| &n.sprite));
            drawables.extend(self.area.foes.iter().map(|f| &f.sprite));
            drawables.push(&self.sprite);
            let companion = self.companion_sprite();
            if let Some(sprite) = &companion {
                drawables.push(sprite);
            }
            y_sort(&mut drawables, |s| s.position.y);
            for sprite in drawables {
                renderer.draw_sprite(camera, sprite);
            }

            let tint = self.night_tint();
            if tint > 0.0 {
                let (w, h) = (renderer.width() as f32, renderer.height() as f32);
                renderer.fill_rect(Rect::from_min_size(Vec2::ZERO, Vec2::new(w, h)), Color::new(0.02, 0.03, 0.2, tint));
            }
            if !INDOOR_MAPS.contains(&self.area.name.as_str()) {
                weather_fx::draw(renderer, self.weather(), self.weather_time);
            }
            if self.prompt_bed {
                if let Some(bed) = self.area.beds.first() {
                    let screen = camera.world_to_screen(Vec2::new(bed.center().x, bed.min.y - 8.0));
                    let label = "[E] sleep";
                    let half_width = measure_text(label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, label, Color::WHITE, 1);
                }
            }

            if self.time_flows() {
                if let Some(door) = self.door_in_front().map(|i| self.area.doors[i].rect) {
                    let screen = camera.world_to_screen(Vec2::new(door.center().x, door.min.y - 8.0));
                    let label = "[E] unlock";
                    let half_width = measure_text(label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, label, Color::WHITE, 1);
                }
            }

            if self.prompt_station {
                if let Some(station) = self.station_in_front().map(|i| &self.area.stations[i]) {
                    let screen = camera.world_to_screen(Vec2::new(station.rect.center().x, station.rect.min.y - 8.0));
                    let label = format!("[E] {}", recipes::station_title(&station.station).unwrap_or("craft").to_lowercase());
                    let half_width = measure_text(&label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, &label, Color::WHITE, 1);
                }
            }

            if self.prompt_chest {
                if let Some(chest) = self.area.chests.first() {
                    let screen = camera.world_to_screen(Vec2::new(chest.center().x, chest.min.y - 8.0));
                    let label = "[E] storage";
                    let half_width = measure_text(label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, label, Color::WHITE, 1);
                }
            }

            if self.prompt_barn {
                if let Some(barn) = self.area.barns.first() {
                    let screen = camera.world_to_screen(Vec2::new(barn.center().x, barn.min.y - 8.0));
                    let label = "[E] ranch";
                    let half_width = measure_text(label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, label, Color::WHITE, 1);
                }
            }

            // Name tags (and a talk prompt) above NPCs: world position to screen.
            for (i, npc) in self.area.npcs.iter().enumerate() {
                let label = if self.prompt_npc == Some(i) { format!("{}  [E] talk", npc.name) } else { npc.name.clone() };
                let screen = camera.world_to_screen(Vec2::new(npc.feet.x, npc.feet.y - 60.0));
                let half_width = measure_text(&label, 1).0 as i32 / 2;
                renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, &label, Color::WHITE, 1);
            }

            renderer.draw_text(10, 10, &self.area.name, Color::WHITE, 2);
            let hud = format!(
                "Lv {}  HP {}/{}   Gold: {}   Tips: {}   Bag: {}/{}",
                self.hero.level(),
                self.hero.hp(),
                self.hero.max_hp(),
                self.gold.gold(),
                self.tips,
                self.inventory.len(),
                self.inventory.capacity()
            );
            renderer.draw_text(10, 34, &hud, Color::new(1.0, 0.85, 0.3, 1.0), 1);
            let when = format!("{}  {}   {} (tomorrow: {})", self.calendar.date_text(), self.calendar.clock_text(), self.weather().name(), self.forecast().name());
            renderer.draw_text(10, 48, &when, Color::new(0.8, 0.9, 1.0, 1.0), 1);
            let held = match (self.tool, self.seed_in_hand()) {
                (Tool::Seeds, Some((name, _, count))) => format!("Tool: Seeds - {name} x{count}"),
                (tool, _) => format!("Tool: {}", tool.name()),
            };
            renderer.draw_text(10, 62, &held, Color::new(1.0, 0.85, 0.3, 1.0), 1);
            let y = renderer.height() as i32 - 18;
            let hint = format!(
                "{}{}{}{}: walk   {}: talk/sleep   {}-{}: tool   {}: use   {}: menu   {}: sound",
                self.key_hint(Control::MoveUp),
                self.key_hint(Control::MoveLeft),
                self.key_hint(Control::MoveDown),
                self.key_hint(Control::MoveRight),
                self.key_hint(Control::Interact),
                self.key_hint(Control::Tool1),
                self.key_hint(Control::Tool4),
                self.key_hint(Control::UseTool),
                self.key_hint(Control::Menu),
                self.key_hint(Control::Mute),
            );
            renderer.draw_text(10, y, &hint, Color::WHITE, 1);

            if let Some((message, _)) = &self.toast {
                let half_width = measure_text(message, TEXT_SCALE).0 as i32 / 2;
                renderer.draw_text(renderer.width() as i32 / 2 - half_width, 84, message, Color::WHITE, TEXT_SCALE);
            }
            if let Some(talk) = &self.talk {
                draw_dialogue(renderer, talk);
            }
            if let Some(shop) = &self.shop {
                shop.draw(renderer, &self.assets.db, &self.inventory, &self.gold);
            }
            if let Some(ranch_screen) = &self.ranch_screen {
                ranch_screen.draw(renderer, &self.species, &self.assets.db, &self.ranch);
            }
            if let Some(craft_screen) = &self.craft_screen {
                craft_screen.draw(renderer, &self.assets.recipes, &self.assets.db, &self.inventory);
            }
            if let Some(chest_screen) = &self.chest_screen {
                chest_screen.draw(renderer, &self.assets.db, &self.inventory, &self.chest);
            }
            if let Some(pause) = &self.pause {
                draw_pause(renderer, pause, &self.inventory, &self.assets.db, &self.hero, &self.calendar, &self.skills, &self.skill_db, self.volume, self.muted, (&self.assets.quests, &self.quests, &self.species), &self.equipment);
            }
            if let Some(screen) = &self.controls_screen {
                screen.draw(renderer, &self.controls);
            }
            if let Some(battle) = &self.battle {
                battle.draw(renderer); // covers the whole screen
            }
            if let Some(title) = &self.title {
                draw_title(renderer, title);
            }
        }
    }
}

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
    let mut game = RpgGame::new();
    game.load_settings();
    game.show_title();
    engine::run_with(game, window_config());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(game: &mut RpgGame, input: Vec2, steps: usize) {
        game.input = input;
        for _ in 0..steps {
            game.step(1.0 / 60.0);
        }
    }

    fn body_at_spawn(game: &RpgGame, name: &str) -> Vec2 {
        let feet = game.area.objects.spawn(name).expect("spawn exists");
        Vec2::new(feet.x, feet.y - FEET_OFFSET)
    }

    /// Puts the player just below the NPC `name`, facing up at it.
    fn stand_below(game: &mut RpgGame, name: &str) {
        let npc = game.area.npcs.iter().find(|n| n.name == name).expect("npc exists");
        game.pos = Vec2::new(npc.rect.center().x, npc.rect.max.y + FEET_OFFSET + 1.0);
        game.prev_pos = game.pos;
        game.mover.steer(Vec2::new(0.0, -1.0)); // face up
    }

    fn assets() -> Assets {
        Assets::load()
    }

    fn load(name: &str, assets: &Assets) -> Result<Area, String> {
        load_area(name, assets, &HashSet::new(), &HashSet::new(), &HashSet::new())
    }

    /// A fresh game that saves to its own temporary file.
    fn game_with_save_file(tag: &str) -> RpgGame {
        let mut game = RpgGame::new();
        let dir = std::env::temp_dir().join(format!("fire_opal_rpg_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        game.save_dir = dir.clone();
        game.save_path = dir.join("save.txt");
        game
    }

    fn cleanup(game: &RpgGame) {
        let _ = std::fs::remove_dir_all(game.save_path.parent().unwrap());
    }

    /// Puts the player on top of the pickup called `name` in the current map.
    fn stand_on(game: &mut RpgGame, name: &str) {
        let key = format!("{}/{name}", game.area.name);
        let pickup = game.area.pickups.iter().find(|p| p.key == key).expect("pickup exists");
        game.pos = pickup.rect.center();
        game.prev_pos = game.pos;
    }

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
    fn walk_until_map_changes(game: &mut RpgGame, dir: Vec2) {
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

    const PRESS: Keys = Keys { confirm: true, back: false, up: false, down: false };

    fn stand_on_foe(game: &mut RpgGame, name: &str) {
        let key = format!("{}/{name}", game.area.name);
        let foe = game.area.foes.iter().find(|f| f.key == key).expect("enemy exists");
        game.pos = foe.rect.center();
        game.prev_pos = game.pos;
    }

    /// Presses confirm (Attack, then whatever comes next) until the battle is over.
    fn fight_on(game: &mut RpgGame) {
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
    fn stand_at_vault_door(game: &mut RpgGame) -> Rect {
        game.enter("hollow2", "up_stairs").unwrap();
        let door = game.area.doors.iter().find(|d| d.key == "hollow2/vault_door").expect("the vault door is shut").rect;
        game.pos = Vec2::new(door.center().x, door.max.y + PLAYER_BOX / 2.0 + 4.0);
        game.prev_pos = game.pos;
        game.mover = TopDownMover::new(WALK_SPEED).with_facing(Direction::Up);
        door
    }

    #[test]
    fn a_locked_door_blocks_until_the_right_key_opens_it() {
        let db = items::item_db();
        let mut game = RpgGame::new();
        let door = stand_at_vault_door(&mut game);
        assert!(game.hits_obstacle(Rect::from_center(door.center(), Vec2::new(10.0, 10.0))), "a shut door is solid");
        assert!(game.door_in_front().is_some());
        // Without the key: told what is missing, door stays shut.
        assert!(game.try_unlock_door());
        assert!(game.toast.as_ref().unwrap().0.contains("Old Key"));
        assert_eq!(game.area.doors.len(), 1);
        assert!(game.opened.is_empty());
        // With the key: opens, uses up the key, and is no longer solid.
        game.inventory.add(&db, "old_key", 1).unwrap();
        assert!(game.try_unlock_door());
        assert!(game.area.doors.is_empty());
        assert_eq!(game.inventory.count("old_key"), 0, "the key is used up");
        assert!(game.opened.contains("hollow2/vault_door"));
        assert!(!game.hits_obstacle(Rect::from_center(door.center(), Vec2::new(10.0, 10.0))));
        assert!(!game.try_unlock_door(), "nothing left to unlock");
    }

    #[test]
    fn an_opened_door_stays_open_after_leaving_and_after_a_save() {
        let db = items::item_db();
        let mut game = game_with_save_file("door");
        stand_at_vault_door(&mut game);
        game.inventory.add(&db, "old_key", 1).unwrap();
        assert!(game.try_unlock_door());
        game.enter("hollow", "stairs_up").unwrap();
        game.enter("hollow2", "up_stairs").unwrap();
        assert!(game.area.doors.is_empty(), "leaving and returning keeps it open");
        game.save_game(&game.save_path.clone()).unwrap();
        let mut fresh = RpgGame::new();
        fresh.load_game(&game.save_path).unwrap();
        assert!(fresh.opened.contains("hollow2/vault_door"));
        assert!(fresh.area.doors.is_empty());
        // An older save with no opened doors loads with the door shut.
        let text: String = std::fs::read_to_string(&game.save_path).unwrap().lines().filter(|l| !l.starts_with("opened.")).map(|l| format!("{l}\n")).collect();
        std::fs::write(&game.save_path, text).unwrap();
        let mut old = RpgGame::new();
        old.load_game(&game.save_path).unwrap();
        assert!(old.opened.is_empty());
        assert_eq!(old.area.doors.len(), 1);
        cleanup(&game);
    }

    #[test]
    fn the_stairs_join_both_floors_without_bouncing() {
        let mut game = RpgGame::new();
        game.enter("hollow", "stairs_up").unwrap();
        let down = game.area.objects.warps.iter().find(|w| w.map == "hollow2").expect("stairs down").rect;
        game.pos = Vec2::new(down.center().x, down.center().y);
        game.prev_pos = game.pos;
        settle(&mut game, Vec2::new(0.0, 0.0), 2);
        assert_eq!(game.area.name, "hollow2");
        settle(&mut game, Vec2::new(0.0, 0.0), 30);
        assert_eq!(game.area.name, "hollow2", "arriving does not warp straight back");
        assert_eq!(game.music_change().flatten(), Some(Track::Hollow));
    }

    /// Puts the player in the cabin, just south of the storage chest and facing it.
    fn stand_at_chest(game: &mut RpgGame) {
        game.enter("cabin", "door").unwrap();
        let chest = game.area.chests[0];
        game.pos = Vec2::new(chest.center().x, chest.max.y + PLAYER_BOX / 2.0 + 4.0);
        game.prev_pos = game.pos;
        game.mover = TopDownMover::new(WALK_SPEED).with_facing(Direction::Up);
    }

    #[test]
    fn the_cabin_chest_opens_stores_items_and_closes() {
        let db = items::item_db();
        let mut game = RpgGame::new();
        game.inventory.add(&db, "apple", 3).unwrap();
        stand_at_chest(&mut game);
        assert!(game.hits_obstacle(game.area.chests[0]), "the chest is solid");
        assert!(game.chest_in_front().is_some());
        assert!(game.try_open_chest());
        assert!(game.chest_screen.is_some() && !game.time_flows());
        game.update_chest(chest_screen::Keys { confirm: true, ..Default::default() });
        assert_eq!((game.inventory.count("apple"), game.chest.count("apple")), (0, 3));
        game.update_chest(chest_screen::Keys { back: true, ..Default::default() });
        assert!(game.chest_screen.is_none() && game.time_flows());
        game.pos = Vec2::new(game.pos.x, game.pos.y + 200.0);
        assert!(!game.try_open_chest(), "nowhere near the chest");
    }

    #[test]
    fn the_chest_keeps_its_items_through_a_save_and_old_saves_have_an_empty_one() {
        let db = items::item_db();
        let mut game = game_with_save_file("chest");
        game.chest.add(&db, "potion", 4).unwrap();
        game.chest.add(&db, "old_key", 1).unwrap();
        game.save_game(&game.save_path.clone()).unwrap();
        let mut fresh = RpgGame::new();
        fresh.load_game(&game.save_path).unwrap();
        assert_eq!(fresh.chest, game.chest);
        assert_eq!(fresh.chest.count("potion"), 4);
        // A save from before chests existed loads with an empty chest.
        let text: String = std::fs::read_to_string(&game.save_path).unwrap().lines().filter(|l| !l.starts_with("chest.")).map(|l| format!("{l}\n")).collect();
        std::fs::write(&game.save_path, text).unwrap();
        let mut old = RpgGame::new();
        old.chest.add(&db, "apple", 1).unwrap();
        old.load_game(&game.save_path).unwrap();
        assert!(old.chest.is_empty());
        cleanup(&game);
    }

    /// Puts the player in `map`, just south of its first crafting station and facing it.
    fn stand_at_station(game: &mut RpgGame, map: &str, spawn: &str) {
        game.enter(map, spawn).unwrap();
        let rect = game.area.stations[0].rect;
        game.pos = Vec2::new(rect.center().x, rect.max.y + PLAYER_BOX / 2.0 + 4.0);
        game.prev_pos = game.pos;
        game.mover = TopDownMover::new(WALK_SPEED).with_facing(Direction::Up);
    }

    #[test]
    fn the_cabin_workbench_crafts_from_the_bag_and_earns_crafting_experience() {
        let db = items::item_db();
        let mut game = RpgGame::new();
        stand_at_station(&mut game, "cabin", "door");
        assert!(game.hits_obstacle(game.area.stations[0].rect), "the bench is solid");
        assert!(game.try_open_station());
        assert!(game.craft_screen.is_some() && !game.time_flows());
        // Brew Potion is the first recipe: 3 berries and a slime jelly make 2 potions.
        game.inventory.add(&db, "berry", 3).unwrap();
        game.inventory.add(&db, "slime_jelly", 1).unwrap();
        game.update_craft(craft_screen::Keys { confirm: true, ..Default::default() });
        assert_eq!((game.inventory.count("berry"), game.inventory.count("slime_jelly"), game.inventory.count("potion")), (0, 0, 2));
        assert_eq!(game.skills.xp(progression::CRAFTING), 3);
        // Nothing left: nothing happens and no experience.
        game.update_craft(craft_screen::Keys { confirm: true, ..Default::default() });
        assert_eq!(game.inventory.count("potion"), 2);
        assert_eq!(game.skills.xp(progression::CRAFTING), 3);
        game.update_craft(craft_screen::Keys { back: true, ..Default::default() });
        assert!(game.craft_screen.is_none() && game.time_flows());
    }

    #[test]
    fn the_crafting_perk_adds_to_food_and_potions_but_never_gear() {
        let db = items::item_db();
        let mut game = RpgGame::new();
        game.skills.gain(progression::CRAFTING, 100_000).unwrap();
        let bonus = progression::craft_bonus(&game.skill_db, game.skills.level(progression::CRAFTING));
        assert!(bonus >= 1, "a master crafter gets a bonus");
        stand_at_station(&mut game, "cabin", "door");
        assert!(game.try_open_station());
        game.inventory.add(&db, "berry", 3).unwrap();
        game.inventory.add(&db, "slime_jelly", 1).unwrap();
        game.update_craft(craft_screen::Keys { confirm: true, ..Default::default() });
        assert_eq!(game.inventory.count("potion"), 2 + bonus);
        // The anvil's gear recipes make exactly one.
        game.craft_screen = None;
        stand_at_station(&mut game, "town", "west_gate");
        assert!(game.try_open_station());
        game.inventory.add(&db, "fox_fur", 3).unwrap();
        game.inventory.add(&db, "slime_jelly", 1).unwrap();
        game.update_craft(craft_screen::Keys { confirm: true, ..Default::default() }); // Sew Leather Vest comes first at the anvil
        assert_eq!(game.inventory.count("leather_vest"), 1);
    }

    /// The first day (after Spring 1) that has `wanted` weather, as a day number.
    fn day_with(wanted: Weather) -> u32 {
        (1..400).find(|&d| Weather::for_day(d, Calendar::at(d, 0).season()) == wanted).expect("such a day exists")
    }

    #[test]
    fn a_rainy_morning_waters_the_crops_and_a_sunny_one_does_not() {
        let rainy = day_with(Weather::Rainy);
        let mut game = RpgGame::new();
        game.farm.till("village", PLOT).unwrap();
        game.calendar = Calendar::at(rainy - 1, 0);
        let line = game.begin_day();
        assert_eq!(game.weather(), Weather::Rainy);
        assert!(game.farm.plot("village", PLOT).unwrap().watered, "the rain watered the soil");
        assert!(line.contains("Today: rain") && line.contains("waters your crops"), "{line}");

        let sunny = day_with(Weather::Sunny);
        let mut game = RpgGame::new();
        game.farm.till("village", PLOT).unwrap();
        game.calendar = Calendar::at(sunny - 1, 0);
        let line = game.begin_day();
        assert_eq!(game.weather(), Weather::Sunny);
        assert!(!game.farm.plot("village", PLOT).unwrap().watered);
        assert!(line.contains("Today: sunny") && !line.contains("waters"), "{line}");
    }

    #[test]
    fn soil_tilled_in_the_rain_is_wet_at_once_and_the_forecast_looks_ahead() {
        let mut game = RpgGame::new();
        game.calendar = Calendar::at(day_with(Weather::Rainy), 60);
        aim_at(&mut game, PLOT);
        assert_eq!(game.use_tool().unwrap(), "Tilled the soil.");
        assert!(game.farm.plot("village", PLOT).unwrap().watered);
        game.calendar = Calendar::at(day_with(Weather::Snowy) - 1, 0);
        assert_eq!(game.forecast(), Weather::Snowy);
    }

    #[test]
    fn hero_and_defeated_enemies_survive_a_save() {
        let mut game = game_with_save_file("combat");
        game.hero.gain_xp(10);
        game.hero.set_hp(7);
        game.defeated.insert("village/slime1".to_string());
        game.area.foes.retain(|f| f.key != "village/slime1");
        game.save_game(&game.save_path.clone()).unwrap();

        let mut fresh = RpgGame::new();
        fresh.load_game(&game.save_path).unwrap();
        assert_eq!(fresh.hero, game.hero);
        assert_eq!(fresh.hero.level(), 2);
        assert!(fresh.defeated.contains("village/slime1"));
        assert!(fresh.area.foes.iter().all(|f| f.key != "village/slime1"));
        assert_eq!(fresh.area.foes.len(), 2);
        cleanup(&game);
    }

    #[test]
    fn loading_clears_a_battle_in_progress() {
        let mut game = game_with_save_file("midbattle");
        game.save_game(&game.save_path.clone()).unwrap();
        stand_on_foe(&mut game, "slime1");
        game.step(1.0 / 60.0);
        assert!(game.battle.is_some());
        game.load_game(&game.save_path.clone()).unwrap();
        assert!(game.battle.is_none() && game.battle_foe.is_none());
        game.step(1.0 / 60.0);
        assert!(game.battle.is_none(), "a moment of peace after loading");
        cleanup(&game);
    }

    #[test]
    fn saves_from_before_combat_still_load_with_a_fresh_hero() {
        let mut game = RpgGame::new();
        let old: String = game
            .to_save()
            .unwrap()
            .to_text()
            .lines()
            .filter(|l| !l.starts_with("hero.") && !l.starts_with("defeated."))
            .map(|l| format!("{l}\n"))
            .collect();
        game.hero.gain_xp(10);
        game.apply_save(&SaveData::from_text(&old).unwrap()).unwrap();
        assert_eq!(game.hero, Hero::new(HERO_NAME));
    }

    #[test]
    fn bad_hero_data_is_refused_and_changes_nothing() {
        let mut game = RpgGame::new();
        let before = game.to_save().unwrap();
        for (key, value) in [("hero.level", "99"), ("hero.hp", "0"), ("hero.hp", "500"), ("hero.xp", "9999"), ("hero.level", "x")] {
            let mut data = game.to_save().unwrap();
            data.set(key, value).unwrap();
            assert!(game.apply_save(&data).is_err(), "{key}={value}");
            assert_eq!(game.to_save().unwrap(), before);
        }
    }

    // ---- time and farming ----

    use engine_rpg::{calendar::DAY_MINUTES, Season};

    /// Stands just below `tile`, facing up at it.
    fn aim_at(game: &mut RpgGame, tile: (i32, i32)) {
        let middle = game.area.map.tile_rect(tile.0, tile.1).center();
        game.pos = Vec2::new(middle.x, middle.y + 22.0);
        game.prev_pos = game.pos;
        game.mover.steer(Vec2::new(0.0, -1.0));
        assert_eq!(game.target_tile(), tile, "the player should be aiming at the tile");
    }

    const PLOT: (i32, i32) = (27, 19); // inside the village field

    fn give(game: &mut RpgGame, item: &str, qty: u32) {
        game.inventory.add(&items::item_db(), item, qty).unwrap();
    }

    /// Waters the plot and lets a night pass, `days` times.
    fn grow(game: &mut RpgGame, days: u32) {
        for _ in 0..days {
            let _ = game.farm.water("village", PLOT); // rain may have done it already
            game.begin_day();
        }
    }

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

    #[test]
    fn farming_plays_a_sound_for_each_tool_and_a_no_for_mistakes() {
        let mut game = RpgGame::new();
        give(&mut game, "turnip_seed", 1);
        aim_at(&mut game, PLOT);
        let sounds = |game: &mut RpgGame| game.take_sounds();
        game.select_tool(Tool::Hoe);
        game.use_held_tool();
        assert_eq!(sounds(&mut game), [Sfx::Till]);
        game.use_held_tool();
        assert_eq!(sounds(&mut game), [Sfx::Deny], "already tilled");
        game.select_tool(Tool::Seeds);
        game.use_held_tool();
        assert_eq!(sounds(&mut game), [Sfx::Plant]);
        game.select_tool(Tool::WateringCan);
        game.use_held_tool();
        assert_eq!(sounds(&mut game), [Sfx::Water]);
        game.begin_day();
        grow(&mut game, 3);
        game.select_tool(Tool::Hand);
        game.use_held_tool();
        assert_eq!(sounds(&mut game), [Sfx::Harvest]);
    }

    #[test]
    fn leveling_up_picking_things_up_and_shopping_make_sounds() {
        let mut game = RpgGame::new();
        game.skills.gain(FARMING, 29).unwrap();
        assert!(game.award(FARMING, 1).is_some());
        assert_eq!(game.take_sounds(), [Sfx::LevelUp]);
        assert!(game.award(FARMING, 1).is_none());
        assert!(game.take_sounds().is_empty(), "no level, no jingle");

        stand_on(&mut game, "apple1");
        game.step(1.0 / 60.0);
        assert_eq!(game.take_sounds(), [Sfx::Pickup]);

        // A full bag says no instead.
        let mut full = RpgGame::new();
        let db = items::item_db();
        full.inventory.add(&db, "old_key", INVENTORY_SLOTS as u32).unwrap();
        stand_on(&mut full, "apple1");
        full.step(1.0 / 60.0);
        assert_eq!(full.take_sounds(), [Sfx::Deny]);
    }

    #[test]
    fn muting_silences_everything_and_unmuting_brings_it_back() {
        let mut game = RpgGame::new();
        game.play(Sfx::Coin);
        game.toggle_mute();
        assert!(game.muted);
        assert_eq!(game.toast.as_ref().unwrap().0, "Sound off");
        game.play(Sfx::Hit);
        assert!(game.take_sounds().is_empty(), "muted");
        assert!(game.sfx.is_empty(), "the queue is emptied either way");
        game.toggle_mute();
        assert_eq!(game.toast.as_ref().unwrap().0, "Sound on");
        game.play(Sfx::Hit);
        assert_eq!(game.take_sounds(), [Sfx::Hit]);
    }

    #[test]
    fn the_sound_queue_never_grows_without_bound() {
        let mut game = RpgGame::new();
        for _ in 0..1000 {
            game.play(Sfx::Pickup);
        }
        assert_eq!(game.take_sounds().len(), 32);
    }

    #[test]
    fn warping_and_shopping_play_sounds() {
        let mut game = RpgGame::new();
        game.pos = body_at_spawn(&game, "cabin_door");
        game.prev_pos = game.pos;
        settle(&mut game, Vec2::new(0.0, -1.0), 120);
        if game.area.name == "cabin" {
            assert!(game.take_sounds().contains(&Sfx::Door), "walking through a door");
        }

        let mut game = RpgGame::new();
        game.calendar = Calendar::at(0, 6 * 60);
        stand_below(&mut game, "Merchant");
        assert!(game.start_talk(800.0));
        talk_through(&mut game);
        assert!(game.shop.is_some());
        game.sfx.clear();
        let before = game.gold.gold();
        game.update_shop(shop_screen::Keys { confirm: true, ..Default::default() }); // buy the first thing in stock
        assert!(game.gold.gold() < before, "the first listing is affordable at the start");
        assert_eq!(game.take_sounds(), [Sfx::Coin]);
        game.update_shop(shop_screen::Keys::default());
        assert!(game.take_sounds().is_empty(), "no deal, no coin sound");
    }

    #[test]
    fn each_map_and_battle_has_its_own_tune_and_it_changes_only_when_needed() {
        let mut game = RpgGame::new();
        assert_eq!(game.music_change(), Some(Some(Track::Village)), "the first frame starts the village tune");
        assert_eq!(game.music_change(), None, "and then leaves it playing");

        game.enter("cabin", "door").unwrap();
        assert_eq!(game.music_change(), Some(Some(Track::Cabin)));
        game.enter("village", "start").unwrap();
        assert_eq!(game.music_change(), Some(Some(Track::Village)));
        game.enter("forest", "gate").unwrap();
        assert_eq!(game.music_change(), Some(Some(Track::Forest)));
        assert_eq!(game.music_change(), None);

        game.start_battle(0);
        assert!(game.battle.is_some());
        assert_eq!(game.music_change(), Some(Some(Track::Battle)), "a fight has its own music");
        game.battle = None;
        assert_eq!(game.music_change(), Some(Some(Track::Forest)), "back to the map's tune afterwards");
    }

    #[test]
    fn muting_stops_the_music_and_unmuting_restarts_it() {
        let mut game = RpgGame::new();
        game.music_change();
        game.toggle_mute();
        assert_eq!(game.music_change(), Some(None), "muted: stop");
        assert_eq!(game.music_change(), None);
        game.toggle_mute();
        assert_eq!(game.music_change(), Some(Some(Track::Village)));
    }

    #[test]
    fn every_map_in_the_game_has_a_tune() {
        for (name, _) in MAPS {
            assert!(Track::for_map(name).is_some(), "map '{name}' has no music");
        }
    }

    // ---- skills ----

    use progression::{FARMING, FORAGING};

    /// What the data file says `action` earns in `skill`.
    fn xp_of(game: &RpgGame, skill: &str, action: &str) -> u32 {
        progression::xp(&game.skill_db, skill, action)
    }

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

    fn grow_ripe_turnip(game: &mut RpgGame) {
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
    fn select_volume_entry(game: &mut RpgGame) {
        game.open_pause();
        for _ in 0..VOLUME_ENTRY {
            game.update_pause(false, false, false, true);
        }
        assert_eq!(game.pause.as_ref().unwrap().main.selected(), Some(VOLUME_ENTRY));
        assert_eq!(PAUSE_ENTRIES[VOLUME_ENTRY], "Volume");
    }

    #[test]
    fn left_and_right_change_the_volume_on_its_menu_entry() {
        let mut game = RpgGame::new();
        select_volume_entry(&mut game);
        let start = game.volume.level();
        game.nudge_volume(1);
        assert_eq!(game.volume.level(), start + 1);
        assert!(game.volume_dirty, "the playing music has to hear about it");
        game.nudge_volume(-2);
        assert_eq!(game.volume.level(), start - 1);
        assert_eq!(game.take_sounds(), vec![Sfx::Pickup, Sfx::Pickup], "a blip per change");
    }

    #[test]
    fn the_volume_stops_at_both_ends_without_blipping() {
        let mut game = RpgGame::new();
        select_volume_entry(&mut game);
        for _ in 0..30 {
            game.nudge_volume(-1);
        }
        assert!(game.volume.is_silent());
        game.take_sounds();
        game.nudge_volume(-1);
        assert!(game.take_sounds().is_empty());
        for _ in 0..30 {
            game.nudge_volume(1);
        }
        assert_eq!(game.volume.level(), Volume::MAX);
    }

    #[test]
    fn the_volume_only_changes_on_its_own_entry() {
        let mut game = RpgGame::new();
        game.open_pause(); // cursor on Items
        game.nudge_volume(1);
        assert_eq!(game.volume, Volume::default());
        let mut game = RpgGame::new();
        game.nudge_volume(1); // no menu at all
        assert_eq!(game.volume, Volume::default());
        select_volume_entry(&mut game);
        game.update_pause(true, false, false, false); // E on the slider does nothing
        assert!(game.pause.is_some());
        assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Main);
    }

    #[test]
    fn the_setting_scales_what_is_played() {
        let mut game = RpgGame::new();
        assert_eq!(game.sfx_volume(), SFX_VOLUME);
        assert_eq!(game.music_volume(), MUSIC_VOLUME);
        game.volume = Volume::new(0);
        assert_eq!(game.sfx_volume(), 0.0);
        assert_eq!(game.music_volume(), 0.0);
        game.volume = Volume::new(Volume::MAX);
        assert!(game.sfx_volume() <= 1.0 && game.sfx_volume() > SFX_VOLUME);
        assert!(game.music_volume() > MUSIC_VOLUME);
    }

    #[test]
    fn the_volume_is_saved_with_the_game_and_old_saves_keep_the_current_one() {
        let mut game = game_with_save_file("volume");
        game.volume = Volume::new(8);
        game.save_game(&game.save_path.clone()).unwrap();
        game.volume = Volume::new(2);
        game.load_game(&game.save_path.clone()).unwrap();
        assert_eq!(game.volume.level(), 8);
        assert!(game.volume_dirty);

        let mut data = game.to_save().unwrap();
        let text: String = data.to_text().lines().filter(|l| !l.starts_with("volume=")).collect::<Vec<_>>().join("\n");
        data = SaveData::from_text(&(text + "\n")).unwrap();
        assert!(data.get("volume").is_none());
        game.volume = Volume::new(3);
        game.apply_save(&data).unwrap();
        assert_eq!(game.volume.level(), 3, "an old save leaves the setting alone");
    }

    #[test]
    fn a_damaged_volume_refuses_the_save_and_changes_nothing() {
        let mut game = game_with_save_file("badvolume");
        let mut data = game.to_save().unwrap();
        data.set("volume", 99).unwrap();
        game.volume = Volume::new(4);
        assert!(game.apply_save(&data).is_err());
        assert_eq!(game.volume.level(), 4);
    }

    #[test]
    fn the_menu_draws_the_slider() {
        let mut game = RpgGame::new();
        let mut renderer = Renderer::new(640, 480);
        select_volume_entry(&mut game);
        for muted in [false, true] {
            game.muted = muted;
            let pause = game.pause.as_ref().unwrap();
            draw_pause(&mut renderer, pause, &game.inventory, &game.assets.db, &game.hero, &game.calendar, &game.skills, &game.skill_db, game.volume, game.muted, (&game.assets.quests, &game.quests, &game.species), &game.equipment);
        }
    }

    /// Opens the pause menu (if it isn't open), moves to entry `index` and selects it.
    fn pause_select(game: &mut RpgGame, index: usize) {
        if game.pause.is_none() {
            game.open_pause();
        }
        let from = game.pause.as_ref().unwrap().main.selected().unwrap();
        for _ in from..index {
            game.update_pause(false, false, false, true);
        }
        game.update_pause(true, false, false, false);
    }

    fn title_keys(confirm: bool, down: bool) -> TitleKeys {
        TitleKeys { confirm, back: false, up: false, down }
    }

    #[test]
    fn the_game_opens_on_the_title_screen_and_the_world_waits() {
        let mut game = game_with_save_file("title_wait");
        game.show_title();
        let title = game.title.as_ref().unwrap();
        assert_eq!(title.slots().len(), SAVE_SLOTS.len());
        assert!(title.slots().iter().all(|s| *s == SlotState::Empty));
        assert!(!game.time_flows());
        let (before, clock) = (game.pos, game.calendar.clone());
        game.input = Vec2::new(1.0, 0.0);
        for _ in 0..30 {
            game.step(1.0 / 60.0);
        }
        game.tick_time(5.0);
        assert_eq!(game.pos, before);
        assert_eq!(game.calendar, clock);
        cleanup(&game);
    }

    #[test]
    fn an_empty_slot_starts_a_fresh_game_and_keeps_the_sound_settings() {
        let mut game = game_with_save_file("title_new");
        game.gold.add(500).unwrap();
        game.hero.gain_xp(500);
        game.muted = true;
        game.volume = Volume::new(8);
        game.show_title();
        game.update_title(title_keys(false, true)); // slot 2
        game.update_title(title_keys(true, false));
        assert!(game.title.is_none());
        assert_eq!(game.save_path, game.save_dir.join(SAVE_SLOTS[1]));
        assert_eq!(game.gold.gold(), START_GOLD, "a new game starts poor");
        assert_eq!(game.hero.level(), 1);
        assert!(game.muted);
        assert_eq!(game.volume.level(), 8);
        assert!(game.time_flows());
        cleanup(&game);
    }

    #[test]
    fn saving_fills_the_slot_and_the_title_can_continue_it() {
        let mut game = game_with_save_file("title_continue");
        game.show_title();
        game.update_title(title_keys(true, false)); // new game, slot 1
        game.gold.add(77).unwrap();
        pause_select(&mut game, 4); // Save
        assert!(game.save_dir.join(SAVE_SLOTS[0]).exists());

        game.gold = Wallet::new(0);
        pause_select(&mut game, TITLE_ENTRY);
        assert!(game.pause.is_none());
        let title = game.title.as_ref().unwrap();
        match &title.slots()[0] {
            SlotState::Used(info) => assert_eq!(info.gold, START_GOLD + 77),
            other => panic!("slot 1 should be in use, not {other:?}"),
        }
        assert_eq!(title.slots()[1], SlotState::Empty);

        game.update_title(title_keys(true, false)); // open slot 1
        game.update_title(title_keys(true, false)); // Continue
        assert!(game.title.is_none());
        assert_eq!(game.gold.gold(), START_GOLD + 77);
        cleanup(&game);
    }

    #[test]
    fn a_damaged_slot_cannot_be_continued_but_can_be_erased() {
        let mut game = game_with_save_file("title_damaged");
        let path = game.save_dir.join(SAVE_SLOTS[0]);
        std::fs::write(&path, "garbage").unwrap();
        game.show_title();
        assert_eq!(game.title.as_ref().unwrap().slots()[0], SlotState::Damaged);
        game.update_title(title_keys(true, false)); // Erase / Back
        assert_eq!(game.title.as_ref().unwrap().choices(), ["Erase", "Back"]);
        game.update_title(title_keys(true, false)); // Erase -> question
        game.update_title(title_keys(false, true)); // Yes
        game.update_title(title_keys(true, false));
        assert!(!path.exists());
        assert_eq!(game.title.as_ref().unwrap().slots()[0], SlotState::Empty);
        cleanup(&game);
    }

    #[test]
    fn a_save_that_will_not_load_keeps_the_title_up_with_a_reason() {
        let mut game = game_with_save_file("title_refuse");
        let path = game.save_dir.join(SAVE_SLOTS[0]);
        // A valid-looking summary (it has a map) that fails to load.
        std::fs::write(&path, "fire-opal-save 1\nmap=village\n").unwrap();
        game.show_title();
        assert!(matches!(game.title.as_ref().unwrap().slots()[0], SlotState::Used(_)));
        game.update_title(title_keys(true, false));
        game.update_title(title_keys(true, false)); // Continue
        assert!(game.title.is_some());
        assert!(!game.title.as_ref().unwrap().notice.is_empty());
        cleanup(&game);
    }

    #[test]
    fn the_title_screen_draws_in_every_mode() {
        let mut game = game_with_save_file("title_draw");
        let mut renderer = Renderer::new(800, 600);
        std::fs::write(game.save_dir.join(SAVE_SLOTS[0]), "garbage").unwrap();
        game.show_title();
        draw_title(&mut renderer, game.title.as_ref().unwrap());
        game.update_title(title_keys(true, false));
        draw_title(&mut renderer, game.title.as_ref().unwrap());
        game.update_title(title_keys(true, false));
        draw_title(&mut renderer, game.title.as_ref().unwrap());
        game.title.as_mut().unwrap().notice = "something went wrong".into();
        draw_title(&mut renderer, game.title.as_ref().unwrap());
        cleanup(&game);
    }


    /// Talks to `name` and clicks through (choosing the first choice, which accepts a quest).
    fn talk_to(game: &mut RpgGame, name: &str) {
        game.calendar = Calendar::at(0, 6 * 60);
        stand_below(game, name);
        assert!(game.start_talk(800.0), "{name} has something to say");
        talk_through(game);
    }

    /// Accepts and finishes `id` outright (no rewards), for tests that need it done.
    fn finish_quest(game: &mut RpgGame, id: &str) {
        game.quests.accept(&game.assets.quests, id).unwrap();
        let def = game.assets.quests.get(id).unwrap().clone();
        for o in &def.objectives {
            if o.kind != ObjectiveKind::Bring {
                game.quests.record(&game.assets.quests, o.kind, &o.target, o.count);
            }
        }
        game.quests.complete(&game.assets.quests, id, |_| 99).unwrap();
    }

    #[test]
    fn the_elder_offers_a_quest_and_accepting_starts_it() {
        let mut game = RpgGame::new();
        assert!(game.quests.active().is_empty());
        talk_to(&mut game, "Elder");
        assert_eq!(game.quests.active(), vec!["slime_trouble"]);
        assert!(game.toast.as_ref().unwrap().0.contains("Quest started: Slime Trouble"));
        // Talking again is a reminder: nothing new starts.
        talk_to(&mut game, "Elder");
        assert_eq!(game.quests.active(), vec!["slime_trouble"]);
    }

    #[test]
    fn declining_leaves_the_quest_on_offer() {
        let mut game = RpgGame::new();
        game.calendar = Calendar::at(0, 6 * 60);
        stand_below(&mut game, "Elder");
        assert!(game.start_talk(800.0));
        for _ in 0..200 {
            if game.talk.is_none() {
                break;
            }
            let talk = game.talk.as_mut().unwrap();
            if talk.is_complete() && !talk.choices().is_empty() {
                talk.select_next(); // "Not right now."
            }
            game.update_talk(1.0, true, false, false);
        }
        assert!(game.quests.active().is_empty());
        talk_to(&mut game, "Elder"); // offered again, and accepted this time
        assert_eq!(game.quests.active().len(), 1);
    }

    #[test]
    fn handing_in_pays_the_reward_and_the_next_quest_follows() {
        let mut game = RpgGame::new();
        talk_to(&mut game, "Elder");
        game.record_quest(ObjectiveKind::Defeat, "slime", 2);
        let (gold, potions, xp) = (game.gold.gold(), game.inventory.count("potion"), game.hero.xp());
        talk_to(&mut game, "Elder"); // hand in
        assert_eq!(game.gold.gold(), gold + 40);
        assert_eq!(game.inventory.count("potion"), potions + 2);
        assert_eq!(game.inventory.count("wooden_sword"), 1, "the first quest gives the first weapon");
        assert!(game.hero.xp() != xp || game.hero.level() > 1, "experience was paid");
        assert_eq!(game.quests.done_count(), 1);
        assert!(game.quests.active().is_empty());
        talk_to(&mut game, "Elder"); // the next quest is offered
        assert_eq!(game.quests.active().len(), 1);
        assert_ne!(game.quests.active()[0], "slime_trouble");
    }

    #[test]
    fn a_full_bag_keeps_the_quest_waiting() {
        let mut game = RpgGame::new();
        talk_to(&mut game, "Elder");
        game.record_quest(ObjectiveKind::Defeat, "slime", 2);
        game.inventory = Inventory::new(1);
        give(&mut game, "apple", 1);
        let gold = game.gold.gold();
        talk_to(&mut game, "Elder");
        assert_eq!(game.quests.done_count(), 0);
        assert_eq!(game.gold.gold(), gold, "nothing is paid while the bag is full");
        game.inventory = Inventory::new(2); // room for the sword and the potions
        talk_to(&mut game, "Elder");
        assert_eq!(game.quests.done_count(), 1);
    }

    #[test]
    fn bring_quests_take_the_items_when_handed_in() {
        let mut game = RpgGame::new();
        game.enter("forest", "gate").unwrap();
        talk_to(&mut game, "Forager");
        assert_eq!(game.quests.active(), vec!["foragers_basket"]);
        give(&mut game, "mushroom", 3);
        give(&mut game, "berry", 2);
        talk_to(&mut game, "Forager");
        assert_eq!(game.quests.done_count(), 1);
        assert_eq!(game.inventory.count("mushroom"), 1, "only what was asked is taken");
        assert_eq!(game.inventory.count("berry"), 0);
        assert_eq!(game.inventory.count("treat"), 2);
    }

    #[test]
    fn quests_that_are_not_ready_do_not_pay() {
        let mut game = RpgGame::new();
        game.enter("forest", "gate").unwrap();
        talk_to(&mut game, "Forager");
        give(&mut game, "mushroom", 2); // berries still missing
        let gold = game.gold.gold();
        talk_to(&mut game, "Forager");
        assert_eq!(game.quests.done_count(), 0);
        assert_eq!(game.gold.gold(), gold);
        assert_eq!(game.inventory.count("mushroom"), 2);
    }

    #[test]
    fn winning_a_battle_counts_toward_a_defeat_quest() {
        let mut game = RpgGame::new();
        game.quests.accept(&game.assets.quests, "slime_trouble").unwrap();
        game.hero.gain_xp(100_000); // strong enough to win
        game.hero.restore_full();
        let foe = game.area.foes.iter().position(|f| f.kinds.len() == 1 && f.kinds[0].id == "slime").expect("a lone slime");
        game.start_battle(foe);
        for _ in 0..400 {
            if game.battle.is_none() {
                break;
            }
            press_battle(&mut game, CONFIRM_KEY);
        }
        assert!(game.battle.is_none(), "the fight ended");
        assert!(game.defeated.contains("village/slime1"));
        let progress = game.quests.progress(&game.assets.quests, "slime_trouble", |_| 0);
        assert_eq!(progress, vec![(1, 2)]);
        assert!(game.toast.as_ref().unwrap().0.contains("Slime Trouble 1/2"));
    }

    #[test]
    fn taming_counts_toward_a_tame_quest() {
        let mut tamed_one = false;
        for seed in 0..40 {
            let mut game = RpgGame::new();
            game.rng = Rng::new(seed);
            finish_quest(&mut game, "slime_trouble");
            finish_quest(&mut game, "first_harvest");
            game.quests.accept(&game.assets.quests, "friend_for_the_farm").unwrap();
            give(&mut game, battle::TREAT, 6);
            let foe = game.area.foes.iter().position(|f| f.kinds.len() == 1 && f.kinds[0].id == "slime").expect("a lone slime");
            game.start_battle(foe);
            for _ in 0..300 {
                let Some(screen) = game.battle.as_ref() else { break };
                if screen.phase() == battle::Phase::Menu {
                    if game.inventory.count(battle::TREAT) == 0 {
                        break;
                    }
                    for _ in 0..3 {
                        press_battle(&mut game, DOWN_KEY);
                    }
                }
                press_battle(&mut game, CONFIRM_KEY);
            }
            if game.ranch.len() == 1 {
                assert!(game.quests.is_ready(&game.assets.quests, "friend_for_the_farm", |_| 0));
                tamed_one = true;
                break;
            }
        }
        assert!(tamed_one, "a slime should be tamed within 40 seeds");
    }

    #[test]
    fn harvesting_counts_toward_a_harvest_quest() {
        let mut game = RpgGame::new();
        finish_quest(&mut game, "slime_trouble");
        game.quests.accept(&game.assets.quests, "first_harvest").unwrap();
        give(&mut game, "turnip_seed", 3);
        aim_at(&mut game, PLOT);
        game.select_tool(Tool::Hoe);
        game.use_tool().unwrap();
        game.select_tool(Tool::WateringCan);
        game.use_tool().unwrap();
        game.select_tool(Tool::Seeds);
        game.use_tool().unwrap();
        game.begin_day();
        grow(&mut game, 3);
        game.select_tool(Tool::Hand);
        let message = game.use_tool().unwrap();
        assert!(message.contains("First Harvest 1/3"), "{message}");
        assert_eq!(game.quests.progress(&game.assets.quests, "first_harvest", |_| 0), vec![(1, 3)]);
    }

    #[test]
    fn the_quest_page_lists_active_quests() {
        let mut game = RpgGame::new();
        let mut renderer = Renderer::new(800, 600);
        pause_select(&mut game, 3); // Quests (empty)
        assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Quests);
        let draw = |game: &RpgGame, renderer: &mut Renderer| {
            let pause = game.pause.as_ref().unwrap();
            draw_pause(renderer, pause, &game.inventory, &game.assets.db, &game.hero, &game.calendar, &game.skills, &game.skill_db, game.volume, game.muted, (&game.assets.quests, &game.quests, &game.species), &game.equipment);
        };
        draw(&game, &mut renderer);
        game.update_pause(false, true, false, false); // back
        game.quests.accept(&game.assets.quests, "slime_trouble").unwrap();
        game.pause = None;
        pause_select(&mut game, 3);
        assert_eq!(game.pause.as_ref().unwrap().quests.len(), 1);
        draw(&game, &mut renderer);
        game.update_pause(false, true, false, false);
        assert_eq!(game.pause.as_ref().unwrap().screen, Screen::Main);
    }

    #[test]
    fn the_quest_log_survives_a_save_and_old_saves_start_empty() {
        let mut game = game_with_save_file("quests");
        finish_quest(&mut game, "slime_trouble");
        game.quests.accept(&game.assets.quests, "first_harvest").unwrap();
        game.quests.record(&game.assets.quests, ObjectiveKind::Harvest, "turnip", 2);
        game.save_game(&game.save_path.clone()).unwrap();
        let mut fresh = RpgGame::new();
        fresh.load_game(&game.save_path).unwrap();
        assert_eq!(fresh.quests, game.quests);

        let text: String = game.to_save().unwrap().to_text().lines().filter(|l| !l.starts_with("quest.")).collect::<Vec<_>>().join("\n");
        let old = SaveData::from_text(&(text + "\n")).unwrap();
        fresh.apply_save(&old).unwrap();
        assert_eq!(fresh.quests, QuestLog::new());
        cleanup(&game);
    }

    #[test]
    fn a_damaged_quest_save_is_refused_and_changes_nothing() {
        let mut game = RpgGame::new();
        let mut data = game.to_save().unwrap();
        data.set("quest.slime_trouble", "active:99").unwrap();
        finish_quest(&mut game, "slime_trouble");
        let before = game.quests.clone();
        assert!(game.apply_save(&data).is_err());
        assert_eq!(game.quests, before);
        data.set("quest.slime_trouble", "done").unwrap();
        data.set("quest.nonsense", "done").unwrap();
        assert!(game.apply_save(&data).is_err());
    }

    #[test]
    fn wild_enemies_come_back_after_a_night_so_quests_can_always_be_finished() {
        let mut game = RpgGame::new();
        game.defeated.insert("village/slime1".to_string());
        game.begin_day();
        assert!(game.defeated.is_empty());
        game.enter("village", "start").unwrap();
        assert!(game.area.foes.iter().any(|f| f.key == "village/slime1"));
    }

    #[test]
    fn every_quest_giver_in_the_maps_names_real_quests() {
        let game = RpgGame::new();
        let mut givers = 0;
        for map in MAPS {
            let area = load(map.0, &game.assets).unwrap();
            for npc in &area.npcs {
                for q in &npc.quests {
                    assert!(game.assets.quests.get(q).is_some(), "{} gives '{q}'", npc.name);
                    givers += 1;
                }
            }
        }
        assert!(givers >= 5, "every bundled quest has a giver");
        let mut npc_quests: Vec<String> = Vec::new();
        for map in MAPS {
            for npc in load(map.0, &game.assets).unwrap().npcs {
                npc_quests.extend(npc.quests);
            }
        }
        for q in game.assets.quests.iter() {
            assert!(npc_quests.contains(&q.id), "nobody gives '{}'", q.id);
        }
    }

    /// Opens the Items page and uses (wears) the first bag slot holding `item`.
    fn wear(game: &mut RpgGame, item: &str) -> String {
        let slot = game.inventory.slots().iter().position(|s| s.item == item).expect("the item is in the bag");
        if game.pause.is_none() {
            game.open_pause();
        }
        game.use_item(slot);
        game.pause.as_ref().unwrap().notice.clone()
    }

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

    fn talk_through(game: &mut RpgGame) {
        for _ in 0..200 {
            if game.talk.is_none() {
                return;
            }
            game.update_talk(1.0, true, false, false);
        }
        panic!("the conversation never ended");
    }

    fn keys() -> shop_screen::Keys {
        shop_screen::Keys::default()
    }

    #[test]
    fn talking_to_the_merchant_ends_in_the_shop() {
        let mut game = RpgGame::new();
        game.calendar = Calendar::at(0, 6 * 60); // noon on a Monday
        stand_below(&mut game, "Merchant");
        assert!(game.start_talk(800.0));
        assert!(game.shop.is_none(), "the greeting comes first");
        talk_through(&mut game);
        assert!(game.shop.is_some());
        assert!(game.talk_shop.is_none());
    }

    #[test]
    fn a_closed_shop_gets_a_closed_sign_instead_of_a_greeting_and_a_shop() {
        let mut game = RpgGame::new();
        stand_below(&mut game, "Merchant");
        // A new game starts at 6:00 AM, before the General Store opens.
        assert!(game.start_talk(800.0));
        assert!(game.talk_shop.is_none(), "no shop to open");
        talk_through(&mut game);
        assert!(game.shop.is_none(), "the shop stays shut");

        // Sunday at noon: closed all day.
        game.calendar = Calendar::at(6, 6 * 60);
        assert!(game.start_talk(800.0));
        assert!(game.talk_shop.is_none());
        talk_through(&mut game);
        assert!(game.shop.is_none());

        // Saturday at noon: open, with the usual greeting.
        game.calendar = Calendar::at(5, 6 * 60);
        assert!(game.start_talk(800.0));
        assert_eq!(game.talk_shop.as_deref(), Some("general"));
        talk_through(&mut game);
        assert!(game.shop.is_some());
    }

    #[test]
    fn every_shop_in_the_data_has_sensible_hours_the_player_can_meet() {
        let db = items::item_db();
        let general = shops::shop(&db, "general").unwrap();
        // The player wakes at 6:00 AM; the day is long enough to shop in before bed.
        assert!(!general.is_open(&Calendar::at(0, 0)), "the General Store opens after the player wakes");
        assert!(general.is_open(&Calendar::at(0, 6 * 60)), "open at noon on a Monday");
        let forager = shops::shop(&db, "forager").unwrap();
        for day in 0..7 {
            let open_days = (0..DAY_MINUTES).step_by(30).any(|m| forager.is_open(&Calendar::at(day, m)));
            assert_eq!(open_days, day % 7 != 2, "the Forager is closed on Wednesdays only (day {day})");
        }
    }

    #[test]
    fn ordinary_npcs_do_not_open_a_shop() {
        let mut game = RpgGame::new();
        stand_below(&mut game, "Elder");
        assert!(game.start_talk(800.0));
        talk_through(&mut game);
        assert!(game.shop.is_none());
    }

    #[test]
    fn a_new_game_starts_with_pocket_money_and_buying_works() {
        let mut game = RpgGame::new();
        assert_eq!(game.gold.gold(), START_GOLD);
        game.calendar = Calendar::new();
        let season = game.calendar.season();
        game.open_shop("general");
        game.update_shop(shop_screen::Keys { confirm: true, ..keys() });
        let listing_price = shops::general_store(&game.assets.db).stock(season)[0].price;
        assert_eq!(game.gold.gold(), START_GOLD - listing_price);
        assert_eq!(game.inventory.len(), 1);
    }

    #[test]
    fn selling_a_harvest_earns_gold() {
        let mut game = RpgGame::new();
        give(&mut game, "pumpkin", 2);
        game.open_shop("general");
        game.update_shop(shop_screen::Keys { right: true, ..keys() });
        game.update_shop(shop_screen::Keys { all: true, ..keys() });
        assert_eq!(game.gold.gold(), START_GOLD + 280);
        assert_eq!(game.inventory.count("pumpkin"), 0);
    }

    #[test]
    fn time_and_walking_stop_while_shopping_and_resume_after() {
        let mut game = RpgGame::new();
        game.open_shop("general");
        assert!(!game.time_flows());
        let (clock, pos) = (game.calendar.clock_text(), game.pos);
        game.input = Vec2::new(1.0, 0.0);
        game.tick_time(600.0);
        game.step(0.5);
        assert_eq!((game.calendar.clock_text(), game.pos), (clock, pos));
        game.update_shop(shop_screen::Keys { back: true, ..keys() });
        assert!(game.shop.is_none() && game.time_flows());
    }

    #[test]
    fn gold_survives_saving_and_loading() {
        let mut game = RpgGame::new();
        game.gold = Wallet::new(777);
        let data = game.to_save().unwrap();
        let mut other = RpgGame::new();
        other.apply_save(&data).unwrap();
        assert_eq!(other.gold.gold(), 777);
    }

    #[test]
    fn old_saves_without_gold_still_load_with_pocket_money() {
        let mut game = RpgGame::new();
        game.gold = Wallet::new(777);
        let text = game.to_save().unwrap().to_text();
        let old: String = text.lines().filter(|l| !l.starts_with("gold")).map(|l| format!("{l}\n")).collect();
        let data = SaveData::from_text(&old).unwrap();
        assert!(data.get("gold").is_none());
        game.apply_save(&data).unwrap();
        assert_eq!(game.gold.gold(), START_GOLD);
    }

    #[test]
    fn a_bad_gold_value_is_refused_and_changes_nothing() {
        let mut game = RpgGame::new();
        game.gold = Wallet::new(50);
        let mut data = game.to_save().unwrap();
        data.set("gold", engine_rpg::MAX_GOLD + 1).unwrap();
        assert!(game.apply_save(&data).is_err());
        assert_eq!(game.gold.gold(), 50);
    }

    #[test]
    fn loading_closes_an_open_shop() {
        let mut game = RpgGame::new();
        let data = game.to_save().unwrap();
        game.open_shop("general");
        game.apply_save(&data).unwrap();
        assert!(game.shop.is_none());
    }

    // ---- taming and the ranch ----

    fn press_battle(game: &mut RpgGame, keys: Keys) {
        game.update_battle(0.0, keys);
    }

    const CONFIRM_KEY: Keys = Keys { confirm: true, back: false, up: false, down: false };
    const DOWN_KEY: Keys = Keys { confirm: false, back: false, up: false, down: true };

    /// Fights the lone slime with treats until it joins or the treats run out.
    fn tame_the_slime(seed: u64, treats: u32) -> RpgGame {
        let mut game = RpgGame::new();
        game.rng = Rng::new(seed);
        give(&mut game, battle::TREAT, treats);
        let foe = game.area.foes.iter().position(|f| f.kinds.len() == 1 && f.kinds[0].id == "slime").expect("a lone slime");
        game.start_battle(foe);
        for _ in 0..300 {
            let Some(screen) = game.battle.as_ref() else { break };
            if screen.phase() == battle::Phase::Menu {
                if game.inventory.count(battle::TREAT) == 0 {
                    break;
                }
                for _ in 0..3 {
                    press_battle(&mut game, DOWN_KEY);
                }
            }
            press_battle(&mut game, CONFIRM_KEY);
        }
        game
    }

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

    fn with_companion(species: &str) -> RpgGame {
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

    fn controls_keys(f: impl FnOnce(&mut controls_screen::Keys)) -> controls_screen::Keys {
        let mut keys = controls_screen::Keys::default();
        f(&mut keys);
        keys
    }

    #[test]
    fn the_pause_menu_opens_the_controls_screen_and_back_returns_to_it() {
        let mut game = game_with_save_file("controls_open");
        pause_select(&mut game, CONTROLS_ENTRY);
        assert!(game.controls_screen.is_some() && game.pause.is_some());
        assert_eq!(PAUSE_ENTRIES[CONTROLS_ENTRY], "Controls");
        assert_eq!(PAUSE_ENTRIES[TITLE_ENTRY], "Title");
        game.update_controls(controls_keys(|k| k.back = true));
        assert!(game.controls_screen.is_none() && game.pause.is_some());
        cleanup(&game);
    }

    #[test]
    fn rebinding_a_key_is_saved_to_the_settings_file_and_loaded_again() {
        let mut game = game_with_save_file("controls_save");
        assert!(!game.settings_path().exists());
        game.controls_screen = Some(ControlsScreen::new());
        game.update_controls(controls_keys(|k| k.confirm = true)); // Move up, first key
        game.update_controls(controls_keys(|k| k.pressed = Some("T")));
        assert_eq!(game.controls.keys(Control::MoveUp)[0], Some("T"));
        assert!(game.settings_path().exists());
        let mut fresh = RpgGame::new();
        fresh.save_dir = game.save_dir.clone();
        fresh.load_settings();
        assert_eq!(fresh.controls, game.controls);
        assert!(fresh.toast.is_none());
        cleanup(&game);
    }

    #[test]
    fn a_damaged_settings_file_falls_back_to_the_standard_keys_and_says_so() {
        let mut game = game_with_save_file("controls_bad");
        std::fs::write(game.settings_path(), "not a settings file").unwrap();
        game.load_settings();
        assert!(game.controls.is_default());
        assert!(game.toast.as_ref().is_some_and(|t| t.0.starts_with("Controls file ignored")));
        let mut clash = Controls::new().to_save();
        clash.set("key.mute.1", "F").unwrap();
        clash.save_to_file(game.settings_path()).unwrap();
        game.toast = None;
        game.load_settings();
        assert!(game.controls.is_default() && game.toast.is_some());
        cleanup(&game);
    }

    #[test]
    fn a_new_game_keeps_the_players_keys() {
        let mut game = game_with_save_file("controls_new");
        game.controls.bind(Control::Mute, 0, "N").unwrap();
        game.start_new_game(1);
        assert_eq!(game.controls.keys(Control::Mute)[0], Some("N"));
        cleanup(&game);
    }

    #[test]
    fn the_hud_hint_follows_the_bound_keys() {
        let mut game = game_with_save_file("controls_hint");
        assert_eq!(game.key_hint(Control::UseTool), "F");
        game.controls.bind(Control::UseTool, 0, "G").unwrap();
        assert_eq!(game.key_hint(Control::UseTool), "G");
        game.controls.bind(Control::Tool1, 0, "Z").unwrap();
        game.controls.clear(Control::Tool1, 1).unwrap();
        assert_eq!(game.key_hint(Control::Tool1), "Z");
        cleanup(&game);
    }

    #[test]
    fn the_window_is_set_up_for_the_fixed_canvas() {
        let config = window_config();
        assert_eq!(config.canvas_size, Some(CANVAS_SIZE));
        // The canvas has the same shape as the window it opens in, so there are no bars at first.
        let layout = engine_core::Layout::compute(CANVAS_SIZE, config.window_size, config.scale_mode).unwrap();
        assert_eq!((layout.x, layout.y), (0, 0));
        assert_eq!((layout.width, layout.height), config.window_size);
    }

    #[test]
    fn every_screen_fits_the_canvas() {
        // Panels are placed from the renderer's size, so draw each at the real canvas size.
        let mut game = game_with_save_file("canvas_fit");
        let mut renderer = Renderer::new(CANVAS_SIZE.0, CANVAS_SIZE.1);
        game.open_pause();
        let pause = game.pause.as_ref().unwrap();
        draw_pause(&mut renderer, pause, &game.inventory, &game.assets.db, &game.hero, &game.calendar, &game.skills, &game.skill_db, game.volume, game.muted, (&game.assets.quests, &game.quests, &game.species), &game.equipment);
        ControlsScreen::new().draw(&mut renderer, &game.controls);
        let recipes = &game.assets.recipes;
        CraftScreen::new("Workbench", "workbench", recipes).draw(&mut renderer, recipes, &game.assets.db, &game.inventory);
        assert!(CANVAS_SIZE.1 >= 360 + 20 && CANVAS_SIZE.0 >= 560 + 20, "the biggest panel (560x360) must fit");
        cleanup(&game);
    }
}
