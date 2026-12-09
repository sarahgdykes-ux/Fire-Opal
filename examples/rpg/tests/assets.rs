//! Checks the bundled Tiled maps are consistent with each other. These only
//! read the JSON, so they catch a bad edit in Tiled without opening a window.

use engine_core::{Rect, Vec2};
use engine_rpg::MapObjects;
use engine_tiled::TiledMap;

const SCALE: f32 = 2.0;
const PLAYER_BOX: f32 = 20.0; // keep in step with src/main.rs
const FEET_OFFSET: f32 = PLAYER_BOX / 2.0;

const MAPS: [(&str, &str); 6] = [
    ("village", include_str!("../assets/village.json")),
    ("cabin", include_str!("../assets/cabin.json")),
    ("forest", include_str!("../assets/forest.json")),
    ("town", include_str!("../assets/town.json")),
    ("hollow", include_str!("../assets/hollow.json")),
    ("hollow2", include_str!("../assets/hollow2.json")),
];

fn load(name: &str) -> (TiledMap, MapObjects) {
    let text = MAPS.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no map {name}")).1;
    let tiled = TiledMap::from_json_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
    let objects = MapObjects::from_tiled(&tiled, SCALE).unwrap_or_else(|e| panic!("{name}: {e}"));
    (tiled, objects)
}

fn body_rect(feet: Vec2) -> Rect {
    Rect::from_center(Vec2::new(feet.x, feet.y - FEET_OFFSET), Vec2::new(PLAYER_BOX, PLAYER_BOX))
}

/// Whether any solid tile overlaps `rect` (world units), like the engine's own check.
fn overlaps_solid(tiled: &TiledMap, rect: Rect) -> bool {
    let solid = tiled.solid_tile_ids();
    let (tw, th) = (tiled.tile_width as f32 * SCALE, tiled.tile_height as f32 * SCALE);
    let (x0, x1) = ((rect.min.x / tw).floor() as i32, ((rect.max.x - 1e-3) / tw).floor() as i32);
    let (y0, y1) = ((rect.min.y / th).floor() as i32, ((rect.max.y - 1e-3) / th).floor() as i32);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let outside = x < 0 || y < 0 || x >= tiled.width as i32 || y >= tiled.height as i32;
            if outside {
                return true; // the map edge is solid
            }
            let i = y as usize * tiled.width as usize + x as usize;
            if tiled.tile_layers.iter().any(|l| solid.contains(&l.tiles[i])) {
                return true;
            }
        }
    }
    false
}

#[test]
fn solid_tiles_are_stone_and_water() {
    for (name, _) in MAPS {
        assert_eq!(load(name).0.solid_tile_ids(), vec![3, 4], "{name}");
    }
}

#[test]
fn every_warp_leads_to_a_real_map_and_spawn() {
    for (name, _) in MAPS {
        let (_, objects) = load(name);
        assert!(!objects.warps.is_empty(), "{name} has no way out");
        for warp in &objects.warps {
            assert!(MAPS.iter().any(|(n, _)| *n == warp.map), "{name}: warp to missing map '{}'", warp.map);
            let (_, target) = load(&warp.map);
            assert!(target.spawn(&warp.spawn).is_some(), "{name}: '{}' has no spawn '{}'", warp.map, warp.spawn);
        }
    }
}

#[test]
fn spawns_are_on_open_ground_and_clear_of_every_warp() {
    // Arriving on a warp would send the player straight back.
    for (name, _) in MAPS {
        let (tiled, objects) = load(name);
        assert!(!objects.spawns.is_empty(), "{name} has no spawns");
        for spawn in &objects.spawns {
            let body = body_rect(spawn.pos);
            assert!(!overlaps_solid(&tiled, body), "{name}: spawn '{}' is inside a wall", spawn.name);
            assert!(objects.warp_at(body).is_none(), "{name}: spawn '{}' is on a warp", spawn.name);
        }
    }
}

#[test]
fn warps_sit_on_walkable_tiles() {
    for (name, _) in MAPS {
        let (tiled, objects) = load(name);
        for warp in &objects.warps {
            let probe = Rect::from_center(warp.rect.center(), Vec2::new(4.0, 4.0));
            assert!(!overlaps_solid(&tiled, probe), "{name}: a warp to '{}' is inside a wall", warp.map);
        }
    }
}

#[test]
fn trees_stand_on_open_ground() {
    for (name, count) in [("village", 9), ("cabin", 0), ("forest", 19), ("town", 9), ("hollow", 0), ("hollow2", 0)] {
        let (tiled, objects) = load(name);
        assert_eq!(objects.props_of("tree").count(), count, "{name}");
        for tree in objects.props_of("tree") {
            let probe = Rect::from_center(Vec2::new(tree.pos.x, tree.pos.y - 8.0), Vec2::new(14.0, 16.0));
            assert!(!overlaps_solid(&tiled, probe), "{name}: a tree at {:?} is in a wall", tree.pos);
        }
    }
}

#[test]
fn npcs_stand_on_open_ground_clear_of_spawns_and_have_something_to_say() {
    let mut found = 0;
    for (name, _) in MAPS {
        let (tiled, objects) = load(name);
        for npc in objects.props_of("npc") {
            found += 1;
            let rect = Rect::from_center(Vec2::new(npc.pos.x, npc.pos.y - 7.0), Vec2::new(20.0, 14.0));
            assert!(!overlaps_solid(&tiled, rect), "{name}: '{}' stands in a wall", npc.name);
            for spawn in &objects.spawns {
                assert!(!rect.intersects(body_rect(spawn.pos)), "{name}: '{}' is on spawn '{}'", npc.name, spawn.name);
            }
            for warp in &objects.warps {
                assert!(!rect.intersects(warp.rect), "{name}: '{}' blocks a warp", npc.name);
            }
            let text = npc.properties.get_str("text");
            let script = npc.properties.get_str("script");
            assert!(text.is_some() != script.is_some(), "{name}: '{}' needs exactly one of 'text' / 'script'", npc.name);
            if let Some(text) = text {
                engine_rpg::Script::from_pages(&npc.name, text).unwrap_or_else(|e| panic!("{name}: {e}"));
            }
        }
    }
    assert_eq!(found, 7, "the Elder, the Merchant, the Hermit and the Forager; the Blacksmith, the Trader and the Mayor");
}

#[test]
fn pickups_lie_on_open_ground_with_unique_valid_names() {
    let mut found = 0;
    for (name, _) in MAPS {
        let (tiled, objects) = load(name);
        let mut names = std::collections::HashSet::new();
        for pickup in objects.props_of("pickup") {
            found += 1;
            let label = &pickup.name;
            assert!(
                !label.is_empty() && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'),
                "{name}: pickup name '{label}' must be lowercase letters, digits, '_' or '-'"
            );
            assert!(names.insert(label.clone()), "{name}: two pickups are named '{label}'");
            let rect = Rect::from_center(pickup.pos, Vec2::new(24.0, 24.0));
            assert!(!overlaps_solid(&tiled, rect), "{name}: pickup '{label}' is in a wall");
            assert!(pickup.properties.get_str("item").is_some(), "{name}: '{label}' needs an 'item'");
            assert!(pickup.properties.get_f64("qty").map_or(true, |q| q >= 1.0 && q.fract() == 0.0), "{name}: '{label}' has a bad qty");
            for spawn in &objects.spawns {
                assert!(!rect.intersects(body_rect(spawn.pos)), "{name}: '{label}' lies on spawn '{}'", spawn.name);
            }
        }
    }
    assert_eq!(found, 28, "8 in the village and cabin, 6 in the forest, 2 in the town, 7 in the hollow, 5 below it");
}

#[test]
fn enemies_stand_on_open_ground_away_from_arrivals_with_valid_groups() {
    let kinds_known: Vec<String> = engine_rpg::parse_enemies(include_str!("../assets/data/enemies.json")).expect("enemies.json is valid").enemies.into_iter().map(|e| e.id).collect();
    let mut found = 0;
    for (name, _) in MAPS {
        let (tiled, objects) = load(name);
        let mut names = std::collections::HashSet::new();
        for foe in objects.props_of("enemy") {
            found += 1;
            let label = &foe.name;
            assert!(
                !label.is_empty() && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'),
                "{name}: enemy name '{label}' must be lowercase letters, digits, '_' or '-'"
            );
            assert!(names.insert(label.clone()), "{name}: two enemies are named '{label}'");
            let kinds = foe.properties.get_str("kinds").unwrap_or_else(|| panic!("{name}: '{label}' needs 'kinds'"));
            let list: Vec<&str> = kinds.split(',').map(str::trim).collect();
            assert!((1..=4).contains(&list.len()), "{name}: '{label}' needs 1 to 4 kinds");
            assert!(list.iter().all(|k| kinds_known.iter().any(|known| known == k)), "{name}: '{label}' has an unknown kind in '{kinds}'");

            let rect = Rect::from_center(Vec2::new(foe.pos.x, foe.pos.y - 8.0), Vec2::new(28.0, 20.0));
            assert!(!overlaps_solid(&tiled, rect), "{name}: '{label}' stands in a wall");
            // Arriving or respawning must not start a fight at once.
            let zone = rect.expand(Vec2::splat(24.0));
            for spawn in &objects.spawns {
                assert!(!zone.intersects(body_rect(spawn.pos)), "{name}: '{label}' is too close to spawn '{}'", spawn.name);
            }
            for warp in &objects.warps {
                assert!(!zone.intersects(warp.rect), "{name}: '{label}' is too close to a warp");
            }
        }
    }
    assert_eq!(found, 20, "3 in the village, 4 in the forest, 3 in the town, 6 in the hollow, 4 below it");
}

#[test]
fn fields_are_whole_tiles_of_open_ground_clear_of_everything_else() {
    let (tiled, objects) = load("village");
    let fields: Vec<_> = objects.props_of("field").collect();
    assert_eq!(fields.len(), 1);
    let tile = tiled.tile_width as f32 * SCALE;
    for field in fields {
        let r = field.rect;
        assert!(r.size().x > 0.0 && r.size().y > 0.0, "a field needs a box");
        for v in [r.min.x, r.min.y, r.size().x, r.size().y] {
            assert!((v / tile - (v / tile).round()).abs() < 1e-4, "field '{}' should line up with whole tiles", field.name);
        }
        assert!(!overlaps_solid(&tiled, r), "field '{}' touches a wall or water", field.name);
        for tree in objects.props_of("tree") {
            let trunk = Rect::from_center(Vec2::new(tree.pos.x, tree.pos.y - 8.0), Vec2::new(14.0, 16.0));
            assert!(!r.intersects(trunk), "a tree stands in the field");
        }
        for npc in objects.props_of("npc") {
            assert!(!r.contains(npc.pos), "an NPC stands in the field");
        }
        for pickup in objects.props_of("pickup") {
            assert!(!r.expand(Vec2::splat(12.0)).contains(pickup.pos), "pickup '{}' lies in the field", pickup.name);
        }
        for foe in objects.props_of("enemy") {
            assert!(!r.expand(Vec2::splat(30.0)).contains(foe.pos), "enemy '{}' is too near the field", foe.name);
        }
        for spawn in &objects.spawns {
            assert!(!r.intersects(body_rect(spawn.pos)), "spawn '{}' is in the field", spawn.name);
        }
        for warp in &objects.warps {
            assert!(!r.intersects(warp.rect), "the field covers a warp");
        }
    }
}

#[test]
fn the_cabin_has_a_bed_on_the_floor_clear_of_the_door_and_people() {
    let (tiled, objects) = load("cabin");
    let beds: Vec<_> = objects.props_of("bed").collect();
    assert_eq!(beds.len(), 1);
    let bed = beds[0].rect;
    assert!(bed.size().x > 0.0 && bed.size().y > 0.0);
    assert!(!overlaps_solid(&tiled, bed), "the bed is in a wall");
    // Room to stand in front of it.
    let front = Rect::from_center(Vec2::new(bed.center().x, bed.max.y + 16.0), Vec2::new(20.0, 20.0));
    assert!(!overlaps_solid(&tiled, front), "nowhere to stand in front of the bed");
    for npc in objects.props_of("npc") {
        assert!(!bed.expand(Vec2::splat(20.0)).contains(npc.pos), "'{}' is on the bed", npc.name);
    }
    for pickup in objects.props_of("pickup") {
        assert!(!bed.contains(pickup.pos), "pickup '{}' is under the bed", pickup.name);
    }
    for spawn in &objects.spawns {
        assert!(!bed.intersects(body_rect(spawn.pos)), "spawn '{}' is inside the bed", spawn.name);
    }
    for warp in &objects.warps {
        assert!(!bed.intersects(warp.rect));
    }
}

#[test]
fn forage_marks_are_booleans_on_pickups() {
    let (_, objects) = load("village");
    let foraged: Vec<_> = objects.props_of("pickup").filter(|p| p.properties.get_bool("forage") == Some(true)).collect();
    assert_eq!(foraged.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["apple1", "apple2", "apple3"]);
    let (_, forest) = load("forest");
    let foraged: Vec<_> = forest.props_of("pickup").filter(|p| p.properties.get_bool("forage") == Some(true)).collect();
    assert_eq!(foraged.len(), 6, "every forest pickup regrows");
    for (name, _) in MAPS {
        let (_, objects) = load(name);
        for p in objects.props_of("pickup") {
            if p.properties.get("forage").is_some() {
                assert!(p.properties.get_bool("forage").is_some(), "{name}: '{}' has a 'forage' that is not true/false", p.name);
            }
        }
    }
}

#[test]
fn the_village_has_a_barn_with_room_in_front_and_clear_surroundings() {
    let (tiled, objects) = load("village");
    let barns: Vec<_> = objects.props_of("barn").collect();
    assert_eq!(barns.len(), 1);
    let barn = barns[0].rect;
    assert!(barn.size().x > 0.0 && barn.size().y > 0.0, "a barn needs a box");
    assert!(!overlaps_solid(&tiled, barn), "the barn is on a wall or water");
    let front = Rect::from_center(Vec2::new(barn.center().x, barn.max.y + 16.0), Vec2::new(20.0, 20.0));
    assert!(!overlaps_solid(&tiled, front), "nowhere to stand in front of the barn");
    let margin = barn.expand(Vec2::splat(24.0));
    for tree in objects.props_of("tree") {
        let trunk = Rect::from_center(Vec2::new(tree.pos.x, tree.pos.y - 8.0), Vec2::new(14.0, 16.0));
        assert!(!margin.intersects(trunk), "a tree crowds the barn");
    }
    for kind in ["npc", "pickup", "enemy"] {
        for p in objects.props_of(kind) {
            assert!(!margin.contains(p.pos), "{kind} '{}' is at the barn", p.name);
        }
    }
    for field in objects.props_of("field") {
        assert!(!margin.intersects(field.rect), "the barn is on the field");
    }
    for spawn in &objects.spawns {
        assert!(!margin.intersects(body_rect(spawn.pos)), "spawn '{}' is at the barn", spawn.name);
    }
    for warp in &objects.warps {
        assert!(!margin.intersects(warp.rect), "the barn blocks a warp");
    }
    assert_eq!(objects.props_of("barn").count() + load("cabin").1.props_of("barn").count(), 1, "only the village has a barn");
}

#[test]
fn the_forest_is_joined_to_the_village_and_its_shop_and_items_exist() {
    let (_, village) = load("village");
    let (_, forest) = load("forest");
    assert!(village.warps.iter().any(|w| w.map == "forest" && w.spawn == "gate"), "the village needs a way into the forest");
    assert!(forest.warps.iter().any(|w| w.map == "village" && w.spawn == "forest_gate"), "the forest needs a way home");
    for kind in ["field", "bed", "barn"] {
        assert_eq!(forest.props_of(kind).count(), 0, "the forest has no {kind}");
    }
    let items = engine_rpg::parse_items(include_str!("../assets/data/items.json")).expect("items.json is valid");
    for p in forest.props_of("pickup") {
        let id = p.properties.get_str("item").unwrap();
        assert!(items.get(id).is_some(), "forest pickup '{}' gives unknown item '{id}'", p.name);
    }
    let shops = engine_rpg::parse_shops(include_str!("../assets/data/shops.json"), &items).expect("shops.json is valid");
    for npc in forest.props_of("npc") {
        if let Some(id) = npc.properties.get_str("shop") {
            assert!(shops.get(id).is_some(), "'{}' runs unknown shop '{id}'", npc.name);
        }
    }
}

#[test]
fn the_town_is_joined_to_the_forest_and_its_shops_quests_and_items_exist() {
    let (_, forest) = load("forest");
    let (_, town) = load("town");
    assert!(forest.warps.iter().any(|w| w.map == "town" && w.spawn == "west_gate"), "the forest needs a way to the town");
    assert!(town.warps.iter().any(|w| w.map == "forest" && w.spawn == "east_gate"), "the town needs a way back");
    for kind in ["field", "bed", "barn"] {
        assert_eq!(town.props_of(kind).count(), 0, "the town has no {kind}");
    }
    let items = engine_rpg::parse_items(include_str!("../assets/data/items.json")).expect("items.json is valid");
    for p in town.props_of("pickup") {
        let id = p.properties.get_str("item").unwrap();
        assert!(items.get(id).is_some(), "town pickup '{}' gives unknown item '{id}'", p.name);
    }
    let shops = engine_rpg::parse_shops(include_str!("../assets/data/shops.json"), &items).expect("shops.json is valid");
    let mut sellers = 0;
    for npc in town.props_of("npc") {
        if let Some(id) = npc.properties.get_str("shop") {
            sellers += 1;
            assert!(shops.get(id).is_some(), "'{}' runs unknown shop '{id}'", npc.name);
        }
    }
    assert_eq!(sellers, 2, "the Blacksmith and the Trader");
}

#[test]
fn the_hollow_is_joined_to_the_town_and_guarded_by_a_golem() {
    let (_, town) = load("town");
    let (_, hollow) = load("hollow");
    assert!(town.warps.iter().any(|w| w.map == "hollow" && w.spawn == "door"), "the town needs a way into the cave");
    assert!(hollow.warps.iter().any(|w| w.map == "town" && w.spawn == "mine_door"), "the cave needs a way out");
    for kind in ["field", "bed", "barn", "npc", "tree"] {
        assert_eq!(hollow.props_of(kind).count(), 0, "the hollow has no {kind}");
    }
    let golems = hollow.props_of("enemy").filter(|f| f.properties.get_str("kinds") == Some("golem")).count();
    assert_eq!(golems, 1, "one golem guards the deepest room");
    let items = engine_rpg::parse_items(include_str!("../assets/data/items.json")).expect("items.json is valid");
    for p in hollow.props_of("pickup") {
        let id = p.properties.get_str("item").unwrap();
        assert!(items.get(id).is_some(), "hollow pickup '{}' gives unknown item '{id}'", p.name);
    }
}

#[test]
fn the_second_floor_is_joined_to_the_first_and_its_vault_door_can_be_opened() {
    let (_, hollow) = load("hollow");
    let (tiled, below) = load("hollow2");
    assert!(hollow.warps.iter().any(|w| w.map == "hollow2" && w.spawn == "up_stairs"), "the first floor needs stairs down");
    assert!(below.warps.iter().any(|w| w.map == "hollow" && w.spawn == "stairs_up"), "the second floor needs stairs up");
    for kind in ["field", "bed", "barn", "npc", "tree"] {
        assert_eq!(below.props_of(kind).count(), 0, "the second floor has no {kind}");
    }
    let items = engine_rpg::parse_items(include_str!("../assets/data/items.json")).expect("items.json is valid");
    // Every door names a real key, and that key lies somewhere in the dungeon.
    let doors: Vec<_> = below.props_of("door").collect();
    assert_eq!(doors.len(), 1, "the vault door");
    for door in &doors {
        let key = door.properties.get_str("key").expect("a door needs a key");
        assert!(items.get(key).is_some(), "door '{}' needs unknown item '{key}'", door.name);
        let lying_about = ["hollow", "hollow2"].iter().any(|m| load(m).1.props_of("pickup").any(|p| p.properties.get_str("item") == Some(key)));
        assert!(lying_about, "the key '{key}' for '{}' can't be found in the dungeon", door.name);
        assert!(door.rect.size().x > 0.0 && door.rect.size().y > 0.0, "a door needs a box");
        // The door shuts a corridor: the tiles on both of its short sides are floor, so the rest of the map is reachable only through it.
        assert!(!overlaps_solid(&tiled, Rect::from_center(door.rect.center(), Vec2::new(4.0, 4.0))), "the door sits in a wall");
    }
    for p in below.props_of("pickup") {
        let id = p.properties.get_str("item").unwrap();
        assert!(items.get(id).is_some(), "pickup '{}' gives unknown item '{id}'", p.name);
        for d in &doors {
            assert!(!d.rect.expand(Vec2::splat(12.0)).contains(p.pos), "pickup '{}' lies in the doorway", p.name);
        }
    }
    // The vault treasure is behind the door: north of the doorway's row.
    for name in ["vault_sword", "vault_potions", "vault_moss"] {
        let p = below.props_of("pickup").find(|p| p.name == name).expect(name);
        assert!(p.pos.y < doors[0].rect.min.y, "'{name}' is not behind the door");
    }
}

#[test]
fn the_cabin_has_a_storage_chest_with_room_to_stand_clear_of_everything() {
    let (tiled, objects) = load("cabin");
    let chests: Vec<_> = objects.props_of("chest").collect();
    assert_eq!(chests.len(), 1);
    let chest = chests[0].rect;
    assert!(chest.size().x > 0.0 && chest.size().y > 0.0, "a chest needs a box");
    assert!(!overlaps_solid(&tiled, chest), "the chest is in a wall");
    let front = Rect::from_center(Vec2::new(chest.center().x, chest.max.y + 16.0), Vec2::new(20.0, 20.0));
    assert!(!overlaps_solid(&tiled, front), "nowhere to stand in front of the chest");
    let margin = chest.expand(Vec2::splat(12.0));
    for npc in objects.props_of("npc") {
        assert!(!margin.contains(npc.pos), "'{}' is on the chest", npc.name);
    }
    for pickup in objects.props_of("pickup") {
        assert!(!chest.contains(pickup.pos), "pickup '{}' is under the chest", pickup.name);
    }
    for bed in objects.props_of("bed") {
        assert!(!chest.intersects(bed.rect), "the chest is on the bed");
    }
    for spawn in &objects.spawns {
        assert!(!chest.intersects(body_rect(spawn.pos)), "spawn '{}' is inside the chest", spawn.name);
    }
    for warp in &objects.warps {
        assert!(!chest.intersects(warp.rect), "the chest blocks a warp");
    }
}

#[test]
fn crafting_stations_stand_on_open_ground_with_room_in_front_and_a_known_station() {
    let recipes = engine_rpg::parse_recipes(include_str!("../assets/data/recipes.json"), &engine_rpg::parse_items(include_str!("../assets/data/items.json")).unwrap()).expect("recipes.json is valid");
    let mut found = Vec::new();
    for (name, _) in MAPS {
        let (tiled, objects) = load(name);
        for bench in objects.props_of("workbench") {
            let station = bench.properties.get_str("station").unwrap_or_else(|| panic!("{name}: '{}' needs a 'station'", bench.name));
            assert!(recipes.for_station(station).count() > 0, "{name}: '{}' offers no recipes ('{station}')", bench.name);
            found.push(station.to_string());
            let r = bench.rect;
            assert!(r.size().x > 0.0 && r.size().y > 0.0, "a station needs a box");
            assert!(!overlaps_solid(&tiled, r), "{name}: '{}' is in a wall", bench.name);
            let front = Rect::from_center(Vec2::new(r.center().x, r.max.y + 16.0), Vec2::new(20.0, 20.0));
            assert!(!overlaps_solid(&tiled, front), "{name}: nowhere to stand in front of '{}'", bench.name);
            let margin = r.expand(Vec2::splat(12.0));
            for npc in objects.props_of("npc") {
                assert!(!margin.contains(npc.pos), "{name}: '{}' is on '{}'", npc.name, bench.name);
            }
            for pickup in objects.props_of("pickup") {
                assert!(!r.contains(pickup.pos), "{name}: pickup '{}' is under '{}'", pickup.name, bench.name);
            }
            for other in ["bed", "chest", "barn", "field"] {
                for o in objects.props_of(other) {
                    assert!(!r.intersects(o.rect), "{name}: '{}' overlaps a {other}", bench.name);
                }
            }
            for spawn in &objects.spawns {
                assert!(!r.intersects(body_rect(spawn.pos)), "{name}: spawn '{}' is inside '{}'", spawn.name, bench.name);
            }
            for warp in &objects.warps {
                assert!(!r.intersects(warp.rect), "{name}: '{}' blocks a warp", bench.name);
            }
        }
    }
    found.sort();
    assert_eq!(found, ["anvil", "workbench"], "a workbench in the cabin and an anvil in the town");
}
