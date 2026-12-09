# Fire Opal Game Engine

A custom 2D game engine built from scratch in Rust, designed for learning and creating complex 2D games (RPGs, strategy games).

## Architecture

The engine is built with a modular crate structure:

- **engine-core**: Core math library (Vec2, Mat3, Rect, Color), time management, error types
- **engine-ecs**: Entity Component System with entity pool, component storage, system scheduling, and world container. A standalone crate: the `engine` loop and the examples don't use it yet (the RPG keeps its state in plain structs)
- **engine-graphics**: Software rasterizer, sprite system, camera system, texture loading (PNG support), and animation system
- **engine-tilemap**: Tile maps: tilesets (atlas PNGs), layered maps, CSV/ASCII loading, camera-aware rendering, and exact swept AABB-vs-tile collision
- **engine-physics**: Rigid body dynamics, AABB colliders, collision detection/resolution, and spatial hash broadphase. A standalone crate: the `engine` loop and the examples don't use it yet (the platformer and RPG use `engine-tilemap`'s tile collision)
- **engine-input**: Keyboard, mouse, and input mapping system
- **engine-audio**: Sound loading and playback using rodio. The `engine` crate opens the default sound device at start-up and exposes `engine.load_sound(name, Sound)` and `engine.play_sound(name, SoundSettings)`; with no sound device it stays silent instead of failing
- **engine-tiled**: Reads maps saved from the [Tiled](https://www.mapeditor.org/) editor as JSON (no dependencies): tile layers, object layers, custom properties, `solid` tiles
- **engine-rpg**: Top-down RPG building blocks: four-way `Direction`, `TopDownMover` (input to velocity, facing, idle/walk clip names), `y_sort`, `MapObjects` (spawn points, warps and props from a Tiled map), `wrap_text`, branching `Script`/`Conversation` dialogue with a typewriter effect, `find_interaction` (talk to what's in front of you), `ItemDb`/`Inventory` (stacking items with a fixed number of slots), `ListMenu` (cursor and scrolling for menus), `SaveData` (readable `key=value` save files), a `Calendar` (clock, days, seasons), farming (`CropDb`, `Farm`), skills that level with use (`SkillDb`, `Skills`), shops and gold (`Shop`, `Listing`, `Wallet`), taming, a ranch and battle companions (`SpeciesDb`, `Ranch`, `capture_chance`, `Battle::with_ally`), and turn-based combat: `Battle` (rounds, speed order, crits, defend, run), `Hero` (levels and XP) and a seedable `Rng`
- **engine-ui**: UI elements (buttons, labels, panels) with layout and interaction
- **engine**: Main engine loop with winit window integration

## Features

### Core Systems
- **ECS** (`engine-ecs`, standalone, not yet used by the engine or examples): entity-component-system for game object composition
- **Software Rasterizer**: CPU-based rendering with pixel/line/triangle drawing to in-memory framebuffer
- **Physics** (`engine-physics`, standalone, not yet used by the engine or examples): AABB collision detection, impulse-based resolution, spatial partitioning
- **Input System**: Keyboard, mouse, and action mapping with deadzone support
- **Camera System**: 2D camera with position, zoom, rotation, smooth follow, and world/screen transforms. Draw with `renderer.fill_rect_world(camera, ...)`, `draw_line_world`, `draw_rect_world` (world space); the plain `fill_rect`/`draw_line` are screen space, for UI.
- **UI System**: Buttons, labels, panels with hover/click states and z-ordering
- **Animation System**: Frame-based animations with play modes (once, loop, ping-pong)

### Graphics
- Software rasterizer rendering to in-memory framebuffer
- Texture loading (PNG)
- Text: built-in 8x8 bitmap font (printable ASCII), integer scaling, multi-line, alpha blending. `renderer.draw_text(x, y, "Hello", color, scale)`; `font::measure_text` for layout. `engine.render_ui()` draws all UI widgets with their text.
- Sprite batching with z-ordering
- View culling
- Frame-based animations
- Animation play modes (Once, Loop, PingPong)

The software rasterizer draws to an in-memory framebuffer, which the engine copies to the window each frame using [softbuffer](https://crates.io/crates/softbuffer). By default the framebuffer resizes with the window; a game can ask for a fixed-size canvas instead (see "Fixed-size canvas").

### Physics
- Static, dynamic, and kinematic bodies
- AABB collision detection
- Collision resolution with restitution and friction
- Spatial hash grid for broadphase optimization

### Input
- Keyboard state tracking (pressed, just_pressed, just_released)
- Mouse tracking (position, buttons, scroll)
- Action mapping (keys/buttons to game actions)
- Axis mapping (WASD to movement vectors)

### Sprites and animation
```rust
let sheet = SpriteSheet::from_png("hero.png", 16, 16)?;       // frames numbered left-to-right, top-to-bottom
let mut animator = Animator::new();
animator.add("idle", sheet.animation([0, 1], 2.0, AnimationPlayMode::Loop))   // frames, fps, mode
        .add("run",  sheet.animation([2, 3, 4, 5], 12.0, AnimationPlayMode::Loop));

let mut sprite = sheet.sprite(0).unwrap()
    .with_pivot(Vec2::new(0.5, 1.0))      // bottom-centre: `position` is the feet
    .with_scale(Vec2::new(2.0, 2.0));

// every frame:
animator.play("run");                     // safe to call every frame; only restarts when switching
animator.update(dt);
animator.apply(&mut sprite);
sprite.flip_x = facing_left;
sprite.position = feet_position;
renderer.draw_sprite(camera, &sprite);    // or renderer.draw_sprite_batch(camera, &batch) for z-ordering
```
Sprites share their texture (`Arc`), support rotation, flips, a tint/opacity `color`, and draw crisp nearest-neighbour pixels. Offscreen and huge sprites cost almost nothing.

### Tilemaps
```rust
let tileset = Tileset::from_png("tiles.png", 16, 16)?.with_solid(&[1, 2, 3]);
let ground = TileLayer::from_csv("ground", csv_text)?;   // or from_ascii(...)
let mut map = TileMap::new(tileset, Vec2::new(32.0, 32.0), ground.width(), ground.height());
map.add_layer(ground)?;

map.render(renderer, camera);                              // all layers, only visible pixels touched
let moved = map.move_rect(player_rect, velocity * dt);    // slides along walls and floors
if moved.hit_down { /* standing on the ground */ }
```
Tile id `0` is empty and ids `1..` index the atlas left-to-right, top-to-bottom (Tiled's numbering). Solidity is a per-tile property of the tileset.

### Tiled maps
```rust
let tiled = TiledMap::from_json_str(include_str!("village.json"))?;
let tileset = Tileset::from_png("tiles.png", 16, 16)?.with_solid(&tiled.solid_tile_ids());
let map = TileMap::from_tiled(&tiled, tileset, 2.0)?;     // 2.0 = world units per Tiled pixel
let objects = MapObjects::from_tiled(&tiled, 2.0)?;       // Class `spawn` / `warp`; anything else is a prop
let feet = objects.spawn("start");                        // Option<Vec2>
if let Some(warp) = objects.warp_at(player_rect) { /* load warp.map, appear at warp.spawn */ }
```
In Tiled: tick the boolean tile property `solid` on tiles that block movement; give objects a Class (`spawn`; `warp` with string properties `map` and optional `spawn`); save as JSON with the tile layer format set to CSV and the tileset embedded. Hidden tile layers still collide, so a hidden collision layer works. Unsupported features are reported as errors, not skipped. See `examples/rpg/assets`.

### Dialogue and NPCs
```rust
let script = Script::new(vec![
    Node::say("hello", "Hermit", "Care for some advice?")
        .choice("Yes please", Some("advice")).choice("No thanks", None),
    Node::say("advice", "Hermit", "Trust no tree.").with_event("tip"),
])?;                                   // or Script::from_pages("Elder", text): pages split at blank lines
let mut talk = Conversation::start(script, |s| wrap_text(s, 700.0, |t| measure_text(t, 2).0 as f32));
talk.update(dt);                       // typewriter
talk.advance();                        // confirm key: finish typing, then next page / chosen branch
talk.select_next();                    // choice cursor
// draw talk.speaker(), talk.visible_lines(), talk.choices(), talk.selected(); stop at talk.is_finished()
for event in talk.take_events() { /* "tip" ... */ }
let who = find_interaction(player_rect, facing, 14.0, &npc_rects);   // index of the NPC in front
```
In Tiled, an object with Class `npc` and a string property `text` (blank line = new page) becomes a talking NPC in `examples/rpg`.

### Items, menus and save files
```rust
let db = ItemDb::new(vec![ItemDef::new("apple", "Apple", "A crisp red apple.").with_max_stack(9)])?;
let mut bag = Inventory::new(8);                       // 8 slots
let left = bag.add(&db, "apple", 12)?;                 // how many did NOT fit (0 = all added)
bag.remove("apple", 2);                                // all-or-nothing

let mut menu = ListMenu::new(bag.len(), 6);            // 6 rows visible
menu.next(); menu.prev(); menu.selected(); menu.visible();   // wraps; the window follows the cursor

let mut save = SaveData::new();
save.set("map", "village")?;
bag.save_into(&mut save)?;
save.save_to_file("savegame.txt")?;                    // written to a temp file, then moved into place
let save = SaveData::load_from_file("savegame.txt")?;  // strict: a damaged file is an error, never half-loaded
let bag = Inventory::load_from(&save, &db)?;           // every stack is checked against the item list
```
Save files are plain text (`fire-opal-save 1`, then one `key=value` per line). In `examples/rpg`, Tab opens the menu; objects with Class `pickup` (properties `item`, `qty`) lie on the ground and are collected by walking over them.

### Turn-based combat
```rust
let hero = Hero::new("Hero");                          // level 1: 20 HP, 6 attack, 2 defense, 5 speed
let foes = vec![("Slime".to_string(), Stats::new(10, 4, 0, 3), 6)];   // name, stats, XP reward
let mut battle = Battle::new("Hero", hero.stats(), foes, Rng::new(42))?;

let events = battle.submit(Action::Attack { target: 0 })?;   // plays one whole round
for e in &events { println!("{}", e.text()); }               // "Hero hits Slime for 6!" ...
// each event also carries everyone's HP right after it, so a screen can animate the bars

match battle.outcome() {
    Some(Outcome::Victory { xp }) => { let levels = hero.gain_xp(xp); }
    Some(Outcome::Defeat) | Some(Outcome::Fled) | None => {}
}
```
Everyone acts once per round, fastest first (the hero wins ties). Actions are `Attack`, `Defend` (half damage until your next turn), `Heal` (the game removes the item) and `Run` (easier when you are faster). The same seed always plays out the same way, which is what makes the rules testable.

In `examples/rpg`, objects with Class `enemy` and a `kinds` property (for example `slime,bat`, up to four) stand in the map; walking into one starts a battle. Winning removes it for good and gives XP, running leaves you alone for a couple of seconds, and losing wakes you in the village at full health. Potions and apples heal from the menu (Tab, Items, E) or in battle. Level, XP, HP and beaten enemies are saved; older save files without them still load. Add your own enemy kinds in `examples/rpg/assets/data/enemies.json`.

#### The forest

The village road continues east through a gap in the wall (a `warp` object with `map` = `forest`, `spawn` = `gate`) into `examples/rpg/assets/forest.json`: a river with a bridge, a pond, foraged mushrooms and berries that regrow, shroomlings and foxes (both tameable), and a Forager whose stall buys what you gather. The west end of the forest road leads home.

#### Stonebridge (the town)

The forest's east gate (`map` = `town`, `spawn` = `west_gate`) opens into `examples/rpg/assets/town.json`, a stone-and-path market town with a plaza, a pond with a pier, and no farmland. A Blacksmith runs the Stonebridge Forge (better gear, and the quest *The Smith's Order*), a Trader runs the Market Hall (seeds, potions, treats), and the Mayor gives *Stonebridge Watch* once the forest patrol is done. A few bats and foxes roam the edges. The road from the village now runs village → forest → town and back.

#### The Hollow (the dungeon)

A cave mouth in the town's north-east corner (`map` = `hollow`, `spawn` = `door`) leads into `examples/rpg/assets/hollow.json`: a dark, untinted maze of rooms and corridors with bats, shroomlings, foxes, a pool, some treasure, and a Stone Golem guarding the deepest room. The golem is an ordinary enemy kind in `enemies.json` with no matching creature, so it can't be tamed, and it is tuned to need gear and a few levels (a test checks plain attacks from a bare level-1 hero lose). The Mayor offers *Into the Hollow* after *Stonebridge Watch*. Treasure pickups there are one-time; the monsters return each night. **Storage.** The cabin has a storage chest (a `chest` object: a box, solid, like the bed). Face it and press E to open a two-column screen: your bag on the left, the chest on the right. A/D switches side, W/S chooses a stack, E moves the whole stack across and F moves one; anything that doesn't fit stays where it was. The chest holds 24 stacks, is shared by every `chest` object, and is saved with the game (`chest.*` keys; older saves get an empty chest). The moving is `engine_rpg::Inventory::transfer`, and `save_under`/`load_under` let a game keep extra bags under their own key prefix.

**Crafting.** Recipes live in `examples/rpg/assets/data/recipes.json`: each has an `id`, a `name`, a `station`, a list of `inputs` (`item`, `qty`) and an `output` (`item`, `qty`); items are checked against `items.json`, and a recipe for a station the game doesn't have is an error. The cabin has a **workbench** (potions, treats, stew, elixirs, the sprint charm) and Stonebridge has an **anvil** (leather vest, iron gear, heart charm). A station is a `workbench` map object with a `station` property. Face it and press E, choose a recipe with W/S and press E to craft: ingredients come from your bag, and if anything is missing or the result wouldn't fit nothing is used up. Each craft earns Crafting experience (`"craft"` in `skills.json`), and from level 4 and 8 potions and food come out with an extra item (gear never does). Iron Ore, needed for the anvil's gear, regrows overnight in the Hollow. The rules are the pure `engine_rpg::RecipeDb` (`craft`, `shortfalls`, `for_station`).

**Weather.** Each day has one kind of weather (sunny, cloudy, rain, storm, or snow in winter), worked out from the day number and season in `engine_rpg::Weather::for_day`, so it needs no saving, is the same every time you load, and tomorrow's can be shown as a forecast (the HUD shows today's and tomorrow's). The first day is always sunny. Rain and storms water every tilled plot each morning and any soil you till that day, so you can skip the watering can; the toast on waking says what the day is like. Outdoors the sky dims, rain and snow fall, and storms flash with lightning (`examples/rpg/src/weather_fx.rs`); indoors and in the cave nothing changes. The chances per season are in `Weather::chances`.

**Going deeper.** Stairs in the treasure room lead down to a second floor (`hollow2.json`), where Cave Newts live: a tameable creature (favourite food berry, makes Glow Moss). Stairs are an ordinary `warp` plus a `stairs` object with the same box, which only draws the steps. A locked door is a `door` object (a box with a `key` property naming an item): it is solid until the player faces it and presses E with that item, which it uses up; the door then stays open, and the save remembers it (`opened.<map>/<name>`, older saves simply have none). The Old Key lies in the golem's room, and the vault behind the door holds the best treasure. The Mayor's *The Newt Naturalist* asks you to tame a newt. To add another map, write the Tiled file, add it to `MAPS` in `examples/rpg/src/main.rs` and `examples/rpg/tests/assets.rs`, then give it a `warp` and a matching `spawn` at each end; the asset tests check that every warp lands on a real spawn, nothing stands in a wall, and every enemy kind, item and shop it names exists.

### Calendar and farming
```rust
let mut calendar = Calendar::new();                    // Spring 1, Year 1, 6:00 AM
if calendar.tick(dt) { /* bedtime (2:00 AM): the hero passes out */ }
calendar.clock_text(); calendar.date_text();           // "6:10 AM", "Spring 1, Year 1"
calendar.daylight();                                   // 0.3 (night) to 1.0, for tinting the screen
calendar.sleep();                                      // the next day starts at 6:00 AM

let crops = CropDb::new(vec![
    CropDef::new("tomato", "Tomato", "tomato_seed", "tomato", 6, &[Season::Summer]).with_regrow(3),
])?;
let mut farm = Farm::new();
farm.till("village", (27, 19))?;                       // plots are a map name and a tile
farm.plant(&crops, "village", (27, 19), "tomato", calendar.season())?;
farm.water("village", (27, 19))?;
let report = farm.new_day(&crops, calendar.season());  // watered crops grow, wrong-season crops wither
let (item, qty) = farm.harvest(&crops, "village", (27, 19))?;   // refused until ripe
```
A game day is 6 AM to 2 AM and takes about 14 real minutes; four seasons of 28 days make a year. Crops only grow on days they were watered, the soil dries every night, and a crop that doesn't suit the new season withers. Everything saves with `save_into` and loads with `load_from` (checked, like the other save data).

In `examples/rpg`: draw a box object with Class `field` in Tiled to mark where soil can be tilled, and a box with Class `bed` to place a bed (stand in front and press E to sleep). Keys 1 to 4 pick the Hoe, Watering Can, Seeds (press 3 again for the next seed type) or Hand, and F uses the tool on the tile in front. The clock stops during conversations, menus and battles, the screen darkens at night outdoors, and passing out at bedtime wakes you in the cabin on half health. Crops are defined in `examples/rpg/src/farming.rs`; harvested crops heal when eaten from the menu. Older saves without a calendar or farm still load.

### Sound

`examples/rpg` plays sound effects (`examples/rpg/src/sfx.rs`) for picking things up, each farming tool (and a "no" buzz for mistakes), level-ups, shop purchases and sales, doors, and battle hits, crits, misses, heals, taming, victory and defeat. They are made in code (short sine, square and noise tones with a quick fade) and loaded into the engine as WAV data at start-up, so there are no audio files to ship. Press **M** to mute or unmute. In your own game:

```rust
engine.load_sound("coin", Sound::new(wav_bytes, 1, 22_050));      // once
engine.play_sound("coin", SoundSettings { volume: 0.5, speed: 1.0, looping: false }); // any time
```

Each map has its own background music (`examples/rpg/src/music.rs`): a cheerful tune in the village, a slow soft one in the cabin, a sparse mysterious one in the forest, a steady marching one in the town, a slow low one in the Hollow, and a fast one with drums during battles. The tunes are written as note names (`"E5/1 G5/1 C6/2"`, note and length in beats) for a melody and a bass line, and rendered to one loop of WAV data at start-up. Play a sound with `looping: true` to repeat it without gaps, and stop it with `engine.stop_sound(handle)` using the handle `play_sound` returned. To give a new map music, add a tune to `Track` and map the map's name in `Track::for_map`; a test checks every map in the game has one. The M key silences music too.

**Equipment.** The hero wears gear in three slots: weapon, armor and charm. Gear is an ordinary item in `items.json` with an `equip` part, e.g. `"equip": {"slot": "weapon", "attack": 3}` (it can add `max_hp`, `attack`, `defense` and `speed`, must add something, and never stacks). Choose gear on the Tab menu's Items page to wear it (anything in that slot goes back to the bag), or open the Equipment page to see your stats with the gear's share, and press E on a slot to take it off (the bag needs room). The bonuses apply in battle; raising your maximum health doesn't heal you, and taking health gear off lowers your health to the new maximum. The first quest gives a Wooden Sword, the General Store sells a Wooden Sword and Leather Vest, and the Forager's Stall sells the better gear in the forest. What you wear is saved with the game (older saves wear nothing). The rules are the pure `engine_rpg::Equipment` (`equip`, `unequip`, `bonus`, `save_into`/`load_from`); `Hero::set_bonus` applies the result.

**Quests.** Quests are data in `examples/rpg/assets/data/quests.json`: each has a name, the text its giver says when offering it, reminding you and taking the hand-in, an optional `requires` (an earlier quest that must be done first), objectives, and a reward (gold, experience and items). Objective kinds are `defeat` (an enemy id), `harvest` (a crop's item id), `tame` (a species id) and `bring` (items in your bag, handed over at the end); `"target": "*"` means anything of that kind ("harvest any crop"). Kill, harvest and tame objectives count from the moment you accept the quest. To make someone a quest giver, give their Tiled NPC a `quests` property such as `slime_trouble,first_harvest`: they hand in anything finished (if the bag has room for the reward), otherwise offer the first quest that is available, otherwise remind you of one under way. The Tab menu's Quests page shows active quests with their progress and reward, and the log is saved with the game (older saves start with none). Wild enemies now come back after a night's sleep, so a quest can never become impossible. The rules live in the pure `engine_rpg::QuestLog` and `QuestDb`; `parse_quests` reads the file, strictly, and the game checks every target and reward item exists.

**Title screen and save slots.** The game opens on a title screen with three save slots (`savegame.txt`, `savegame2.txt`, `savegame3.txt` in the folder you run it from; slot 1 is the file older versions used, so existing saves appear there). Each slot shows its level, day, gold and map, or "Empty" or "Damaged save". Pick an empty slot to start a new game there, or a used one to Continue or Erase it (erasing asks first and defaults to No). The Tab menu's Save and Load use the slot you are playing, and its "Title" entry goes back to the title screen (unsaved progress is lost). The logic is the pure `engine_rpg::TitleScreen` (and `SlotState`, which summarises a save file without loading it); the game only draws it and does what `TitleAction` asks.

**Volume.** The Tab menu has a Volume entry: move onto it and press A/D (or the arrow keys) to change the level from 0 to 10 (5 is the loudness the sounds were tuned for). The music changes as you press, with a blip to hear the level, and the setting is saved and loaded with the game (older saves leave it alone). The setting itself is the small `engine_rpg::Volume` type (`louder`, `quieter`, `gain`, `save_into`/`load_from`); `engine.set_sound_volume(handle, volume)` changes a sound that is already playing.

**Controls.** The Tab menu has a Controls entry listing every action with two keys: walking (W/A/S/D and the arrow keys), talk/interact (E and Space), use tool, menu (Tab and I), mute, release/set companion, and the four tool keys. Pick a row, use Left/Right to choose the key slot, press Enter and then the new key; Esc cancels. Using a key that is already taken swaps the two actions, Backspace removes a key (every action keeps at least one), and the last row resets everything. Esc and Enter are fixed so a bad binding can never lock you out of the menus. Changes are saved straight away to `settings.txt` next to the save files (readable `key.<action>.<slot>=<key>` lines); a damaged file is ignored with a message, and a new game keeps your keys. The bottom-of-screen key hint follows your bindings. The rules are the pure `engine_rpg::Controls` (`bind`, `clear`, `reset`, `to_save`/`from_save`, with keys named by text); `examples/rpg/src/keymap.rs` maps those names to the engine's `KeyCode`s. Gamepad support isn't included yet: it needs a controller library that the engine doesn't have.

### Skills
```rust
let db = SkillDb::new(vec![SkillDef::new("farming", "Farming"), SkillDef::new("foraging", "Foraging")])?;
let mut skills = Skills::new(&db);                     // every skill at level 1
let levels = skills.gain("farming", 12)?;              // levels reached, e.g. [2] (empty if none)
skills.level("farming"); skills.progress("farming");   // 2, Some((xp, needed)) - None at the maximum
skills.save_into(&mut save)?;                          // skill.farming.level / skill.farming.xp
let skills = Skills::load_from(&save, &db)?;           // checked; skills missing from old saves start at 1
```
Going from level L to L+1 takes `20 * L + 10` experience (30, 50, 70, ...), so a default 10-level skill takes 990 in all. The engine only counts experience; your game decides what each level unlocks.

In `examples/rpg` there are two skills (`examples/rpg/src/progression.rs`). **Farming** earns experience from tilling, watering a planted crop, planting and harvesting (more for slower crops), and from level 5 (and 10) each harvest gives +1 (+2). **Foraging** earns experience from pickups marked with a `forage` boolean property in Tiled (the apples), and from level 3 (and 7) those give +1 (+2). Level-ups appear in the message line, and the menu's Skills page shows levels, progress bars and the next perk. Older saves without skills still load.

The skills live in `examples/rpg/assets/data/skills.json`: each has a name, an optional `max_level`, a `perk` (what it gives, and the levels at which the bonus goes up by one) and the experience each action earns:

```json
{ "id": "farming", "name": "Farming", "max_level": 10,
  "perk": { "what": "harvest", "levels": [5, 10] },
  "xp": { "till": 1, "water": 1, "plant": 2, "harvest": 4, "harvest_per_day": 1 } }
```

Change the numbers freely; the game checks at start-up that the farming skill defines `till`, `water`, `plant` and `harvest` (and a perk) and that foraging defines `forage` (and a perk). In code, `SkillDef::new(..).with_perk("harvest", &[5, 10]).with_xp("till", 1)`, `def.bonus(level)`, `def.perk_text(level)` and `def.unlock_text(level)`. A new skill with its own actions needs game code to award it.

### Shops and gold

```rust
let item = ItemDef::new("turnip", "Turnip", "Crunchy.").with_value(45);   // what shops pay (0 = can't be sold)
let shop = Shop::new(&db, "General Store", vec![
    Listing::new("turnip_seed", 20).in_seasons(&[Season::Spring]),       // only stocked in spring
    Listing::new("potion", 40),                                           // all year
])?;                                                                      // listings are checked against the ItemDb
let cost = shop.buy(&db, &mut inventory, &mut wallet, calendar.season(), "potion", 2)?;
let earned = shop.sell(&db, &mut inventory, &mut wallet, "turnip", 5)?;
wallet.save_into(&mut save)?;                                             // key: gold
```

Buying and selling are all-or-nothing: not enough gold, a full bag, a full purse or too few items refuse the whole trade and change nothing, with a message saying why. A purse holds up to 9,999,999 gold.

In `examples/rpg` a Merchant stands near the start (an NPC with a `shop` property naming a shop in `examples/rpg/assets/data/shops.json`); talk to him and the shop opens after his greeting. Buy and Sell tabs: **E** trades one, **F** buys as many as you can afford and carry or sells the whole stack, **A/D** switch tabs, **Esc** leaves. Time and walking pause while shopping. Prices live in `shops.json`, sale values in `items.json`. Shops can have opening hours: add `"hours": { "open": "08:00", "close": "20:00", "closed": ["sunday"] }` to a shop (24-hour times; `closed` is optional; no `hours` means always open). Outside them the shopkeeper just says when to come back instead of opening the shop, and the shop screen shows the hours under its name. The General Store is open 8 AM to 8 PM except Sundays, the Forager 7 AM to 4 PM except Wednesdays. In code: `Hours::new(open_minute, close_minute)`, `shop.with_hours(..)`, `shop.is_open(&calendar)`. New games start with 100 gold; older saves without a purse load with 100 too.

### Taming and the ranch

```rust
let species = SpeciesDb::new(&items, vec![
    SpeciesDef::new("slime", "Slime", 0.7, "apple", "slime_jelly"),   // id, name, tameness, favourite food, daily goods
])?;                                                                   // food and goods are checked against the ItemDb
let chance = capture_chance(0.7, enemy_hp, enemy_max_hp);             // weaker creatures are easier
battle.submit(Action::Tame { target: 0, chance })?;                   // rolls the odds; tamed enemies leave the fight
let mut ranch = Ranch::new(4);
ranch.add(&species, "slime")?;
ranch.feed(&species, &items, &mut inventory, 0)?;                     // favourite food, once a day, raises affection
let report = ranch.begin_day(&species);                               // fed creatures make goods, hungry ones lose affection
ranch.collect(&species, &items, &mut inventory);                      // goods go to the bag as far as they fit
ranch.save_into(&mut save)?;                                          // keys: ranch.count, ranch.<i>.*
```

A tamed enemy leaves the battle unhurt and gives no XP; a failed try wastes the turn. Affection runs 0 to 100 and decides how many goods a creature makes each day (1, then 2 from 40, then 3 from 80). Nothing runs away or dies when neglected: hungry creatures only lose a little affection and make nothing.

In `examples/rpg` the battle menu has **Tame**: it uses up a Treat (15g at the General Store), shows your odds for each target, and is refused if you have no Treats or the ranch is full (4 creatures). Tamed slimes and bats go to the ranch, which you visit by facing the red barn in the village and pressing **E**: **E** feeds the selected creature, **F** collects goods, **R** (twice) lets one go. Species are in `examples/rpg/assets/data/species.json`; a species is tamed from the enemy with the same id. Saves without a ranch load with an empty one.

### Companions

```rust
SpeciesDef::new("slime", "Slime", 0.7, "apple", "slime_jelly").with_fighter(14, 4, 0, 3)   // hp, attack, defense, speed
ranch.set_companion(&species, Some(0))?;                    // only species that can fight are accepted
if let Some((def, stats)) = ranch.companion_fighter(&species) {
    battle = battle.with_ally(&format!("Your {}", def.name), stats)?;
}
ranch.companion_won();                                      // after a win together: +2 affection
```

A companion attacks a random enemy every round on its own, and enemies go for it about a third of the time. If it falls it simply rests for the rest of that fight; nothing is lost, and it is back at full health next time. Affection makes it tougher: every 5 points adds 1 HP, every 20 adds 1 attack and every 40 adds 1 defense. Only the hero falling is a defeat, and a fight with no companion plays exactly as before.

#### Special moves

A species can have a special move its companion uses in battle instead of a plain attack, whenever it is ready:

```json
"ability": { "name": "Soothe", "kind": "heal", "amount": 10, "cooldown": 3 }
"ability": { "name": "Dive Bomb", "kind": "strike", "percent": 200, "cooldown": 3 }
"ability": { "name": "Spore Cloud", "kind": "sweep", "percent": 60, "cooldown": 4 }
```

- `heal` restores the hero's HP, but only once the hero is at 60% health or less (otherwise the companion attacks and keeps it ready).
- `strike` hits one random enemy for `percent`% of the companion's attack and cannot miss.
- `sweep` hits every living enemy for `percent`% of the companion's attack.
- `cooldown` is how many of the companion's turns must pass between uses (1 means every turn). Moves are ready at the start of each battle.

Affection makes a move better: its power (`amount` or `percent`) grows by up to 50% at full affection (half a percent per point), and from 60 affection it is ready one turn sooner (never faster than every turn). `Ability::at_bond(bond)` gives the move as it is at that affection and `ranch.companion_ability(&species)` the current companion's; the ranch screen shows each creature's move at its current strength.

The slime heals, the bat and fox strike, and the shroomling sweeps. In code: `Ability::new(name, AbilityKind::Heal { amount: 10 }, 3)?`, `SpeciesDef::with_ability(..)`, `Battle::with_ability(..)`. An ability needs a species that can fight.

In `examples/rpg` open the ranch (face the barn, **E**) and press **C** on a slime or bat to make it your companion (marked `*`); **C** again sends it home. It trails behind you in the world, joins every battle, and grows fonder when it is still standing at the end of a win. The companion is saved with the ranch.

### Data-driven content

Items, crops, species, shops, enemies and skills are plain JSON files in `examples/rpg/assets/data/` (`items.json`, `crops.json`, `species.json`, `shops.json`, `enemies.json`, `skills.json`), read by `engine_rpg::{parse_items, parse_crops, parse_species, parse_shops, parse_enemies, parse_skills}`. Add an item, change a price or add a shop without touching Rust:

```json
{ "items": [ { "id": "apple", "name": "Apple", "description": "A crisp red apple.",
               "max_stack": 9, "icon": 0, "heal": 5, "value": 4 } ] }
```

The readers are strict: an unknown field (a typo like `helth`), a wrong type, a bad season name, a duplicate id or an unknown item reference stops the game at start-up with a message naming the file and entry, such as `items.json, item 3 'apple': unknown field 'helth'`. Optional fields (`description`, `max_stack` = 99, `icon`, `heal`, `value`, a crop's `harvest_qty` and `regrow`, a species' `fighter`, a listing's `seasons`) have defaults. Item pictures are still drawn in code; an item's `icon` is its number in that sheet.

An enemy is its stats plus its picture as text art, drawn with a shared palette (the art must be square, the same size for every enemy, and use only `.` and palette characters):

```json
{ "palette": { "g": "#59cc59", "k": "#0d0d14" },
  "enemies": [ { "id": "slime", "name": "Slime", "hp": 10, "attack": 4, "defense": 0, "speed": 3, "xp": 6,
                 "art": ["................", "...16 rows like this...", "................"] } ] }
```

To use a new enemy, add it to `enemies.json` and put its id in a map's `kinds` property. To make it tameable, add a species with the same id in `species.json`; its `tameness` is used in battle, so there is only one place to set it. Enemies with no species can't be tamed.

### UI
- UI elements: Panels, Buttons, Labels (with rendered text, `text_scale`, centered button text)
- Hover and click state detection
- Z-ordering for layered UI
- Visibility and enabled states
- UI manager for element lifecycle

## Fixed-size canvas

By default the engine draws at the window's size. A game can instead ask for a fixed canvas with `engine::run_with(game, engine::Config { canvas_size: Some((960, 540)), .. })`: the game always draws at that size and the engine scales it up to the window, centred, with black bars when the shapes differ (`ScaleMode::Fit`, any scale, nearest-neighbour) or at whole-number scales only (`ScaleMode::Integer`, via `engine.set_scale_mode`). The look is the same on every display, drawing costs the same however big the window is, and the mouse position is reported in canvas pixels. The sizing maths and the scaling copy are the pure, tested `engine_core::{Layout, ScaleMode, scale_blit}`. The RPG uses a 960x540 canvas in a 1280x720 window. `run(game)` is unchanged (window-sized drawing), so the platformer works as before.

## Building

```bash
# Build all crates
cargo build

# Run tests
cargo test

# Run the platformer example
cargo run --package platformer

# Run the top-down RPG example (WASD to walk)
cargo run --package rpg
```

**Note**: If you encounter Windows file lock errors during build, try:
```bash
cargo clean
cargo build --package platformer --jobs 1
```

### Windows build of the RPG

For a fast, shareable build: `cargo build --release -p rpg` makes `target\release\rpg.exe` (no console window; the maps and data are inside the exe, so it runs on its own). Saves and `settings.txt` go in the folder you run it from. The game draws every pixel on the CPU, so use the release build for play: the debug build can run at a fraction of the speed.

To get a zip without building locally, the **Windows build** workflow (`.github/workflows/windows-build.yml`) runs the tests, builds, and zips `FireOpal.exe` with `dist-readme.txt`. Start it from the Actions tab (Run workflow) and download the `FireOpal-windows` artifact, or push a tag such as `git tag v0.1.0 && git push origin v0.1.0` to also publish a GitHub release with the zip attached.

## Current Status

The engine is functionally complete with:
- ✅ ECS crate (standalone, not yet used by the engine loop)
- ✅ Software rasterizer (renders to memory)
- ✅ Physics crate with collision (standalone, not yet used by the engine loop)
- ✅ Input system (keyboard, mouse, action mapping)
- ✅ UI system (buttons, labels, panels)
- ✅ Animation system
- ✅ Main game loop with winit (variable `update` + fixed-timestep `fixed_update`)
- ✅ Window display via softbuffer
- ✅ Tilemaps (layers, tileset atlases, tile collision, camera culling)
- ✅ Sprites (sprite sheets, animation, pivots, flips, rotation, tint)

Not done yet: world-space (camera-transformed) text (the RPG example converts positions with `camera.world_to_screen`), and clipping text to its widget.

## Example Game

A platformer example is included in `examples/platformer`. It demonstrates:
- A 60x20 tile level (grass, dirt, brick, flowers on a decoration layer) with pits, platforms, stairs and a low overhang
- Player movement with A/D and jumping with Space or the UI button (only while standing on something)
- Tile collision with `TileMap::move_rect` (walls, floors, ceilings, no tunnelling)
- A smooth camera that follows the player and stays inside the level
- UI with score text and a jump button

The tile art is generated in code so the example needs no asset files; swap in your own with `Tileset::from_png("tiles.png", 16, 16)`.

The example opens a window; the FPS counter is in the window title. Debug builds use `opt-level = 1` (see the workspace `Cargo.toml`), since a software renderer is too slow with no optimization.

### Hot reload (RPG example)

Run the game from the repository folder with a normal `cargo run -p rpg` (a debug build) and it reads its maps and data from `examples/rpg/assets` instead of from inside the program, and looks at those files twice a second. Save a map in Tiled, or edit `data/items.json`, `enemies.json`, `shops.json` and the rest, and the game picks it up within a moment: a changed current map is rebuilt in place (you stay where you are; items taken, enemies beaten and doors opened are kept), a changed data file reloads all the data and rebuilds the map, and a message at the bottom says what happened. Other maps are read fresh when you walk into them. A file with a mistake never replaces what is loaded: you keep playing with the old data and the message says "Reload failed: ..." (the full error is in the console). Data reloads are all-or-nothing, and a reload waits for a battle to end. Items you hold that you delete from `items.json` should be avoided while testing. Release builds use the files inside the program; set `FIRE_OPAL_ASSETS` to a folder to make any build read from there (and reload). The file watching is the small `engine_rpg::FileWatcher`; where files come from is `examples/rpg/src/source.rs`, and the reloading is `hot_reload.rs`.

### How the RPG example is laid out

`examples/rpg/src/main.rs` only declares the modules and starts the game. The state of the whole game is `RpgGame` in `game.rs`; what it does is spread over `world.rs` (loading maps and dealing with what is in them), `actions.rs` (tools, beds, skill experience), `dialogue.rs` (talking, quests, shops), `screens.rs` (chest, crafting, ranch, controls, battle), `pause.rs`, `saving.rs` (slots, title screen, settings), `sound.rs`, and `frame.rs` (one frame: input, update, drawing). `art.rs` draws the pictures in code, `overlays.rs` the dialogue box and title screen, and `consts.rs` holds the fixed numbers. The individual screens (`shop_screen.rs`, `craft_screen.rs`, ...) and the pure rules in `engine-rpg` are unchanged. Tests live in `src/tests/`, one file per feature.

## Design Philosophy

- **From-scratch implementation**: Core engine logic built from first principles for learning
- **Data-oriented where it helps**: the ECS crate stores components for cache-friendly iteration; the example games currently use plain structs
- **Modular structure**: Independent subsystems that can be used separately
- **Cross-platform**: Uses winit for window management (Windows, Linux, macOS, Web via WASM)

## Future Enhancements

- World-space text (name tags, damage numbers) and text clipping
- Hardware-accelerated rendering (wgpu migration)
- More physics features (rotation, polygons, continuous collision detection)
- Scene management
- Particle system
- Tiled: external tilesets, several tilesets per map, base64/compressed layers, infinite maps, animated tiles, tile flipping
- More UI elements (sliders, text inputs, scroll views)
- Animation events (e.g. footstep callbacks), blending and easing; Aseprite/atlas JSON import

## License

MIT

The built-in font data is the public-domain `font8x8` (Daniel Hepper), taken from the MIT-licensed `font8x8` crate (Copyright (c) 2017 Joaquin Rosales). See `engine-graphics/src/font.rs`.
