//! Tests: hot reload.

use super::*;
use std::time::{Duration, SystemTime};

const DATA_TEXT: [(&str, &str); 8] = [
    ("data/crops.json", include_str!("../../assets/data/crops.json")),
    ("data/enemies.json", include_str!("../../assets/data/enemies.json")),
    ("data/items.json", include_str!("../../assets/data/items.json")),
    ("data/quests.json", include_str!("../../assets/data/quests.json")),
    ("data/recipes.json", include_str!("../../assets/data/recipes.json")),
    ("data/shops.json", include_str!("../../assets/data/shops.json")),
    ("data/skills.json", include_str!("../../assets/data/skills.json")),
    ("data/species.json", include_str!("../../assets/data/species.json")),
];

/// An assets folder holding a copy of every bundled file, which this test's
/// game reads from.
fn dev_assets(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fire_opal_rpg_assets_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data")).unwrap();
    for (name, text) in MAPS {
        std::fs::write(dir.join(format!("{name}.json")), text).unwrap();
    }
    for (rel, text) in DATA_TEXT {
        std::fs::write(dir.join(rel), text).unwrap();
    }
    source::set_root_for_test(Some(dir.clone()));
    dir
}

/// Replaces a file's text, moving its modified time on so a watcher notices.
fn edit(dir: &Path, rel: &str, text: &str, seconds: u64) {
    let path = dir.join(rel);
    std::fs::write(&path, text).unwrap();
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000 + seconds)).unwrap();
}

fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

fn finish(dir: &Path, game: &RpgGame) {
    source::set_root_for_test(None);
    let _ = std::fs::remove_dir_all(dir);
    cleanup(game);
}

fn first_foe_kind(game: &RpgGame) -> &'static str {
    game.area.foes[0].kinds[0].id
}

#[test]
fn without_an_assets_folder_nothing_is_watched() {
    source::set_root_for_test(None);
    let game = game_with_save_file("hot_none");
    assert!(game.watcher.is_none());
    let mut game = game;
    game.poll_assets(10.0);
    assert!(game.toast.is_none());
    cleanup(&game);
}

#[test]
fn the_watcher_covers_every_map_and_data_file() {
    let dir = dev_assets("hot_cover");
    let game = game_with_save_file("hot_cover");
    assert_eq!(game.watcher.as_ref().unwrap().len(), MAPS.len() + source::DATA_FILES.len());
    assert_eq!(hot_reload::watched_files().len(), MAPS.len() + source::DATA_FILES.len());
    finish(&dir, &game);
}

#[test]
fn editing_the_current_map_reloads_it_and_keeps_the_player_and_progress() {
    let dir = dev_assets("hot_map");
    let mut game = game_with_save_file("hot_map");
    assert_eq!(first_foe_kind(&game), "slime");
    game.picked.insert("village/some_pickup".to_string());
    game.pos = Vec2::new(300.0, 300.0);
    let text = read(&dir, "village.json").replacen("\"value\": \"slime\"", "\"value\": \"bat\"", 1);
    edit(&dir, "village.json", &text, 1);
    game.apply_changes(&["village.json".to_string()]);
    assert_eq!(first_foe_kind(&game), "bat");
    assert_eq!(game.pos, Vec2::new(300.0, 300.0));
    assert!(game.picked.contains("village/some_pickup"));
    assert_eq!(game.toast.as_ref().map(|t| t.0.as_str()), Some("Map village reloaded"));
    finish(&dir, &game);
}

#[test]
fn a_broken_map_keeps_the_old_one_and_says_so() {
    let dir = dev_assets("hot_badmap");
    let mut game = game_with_save_file("hot_badmap");
    edit(&dir, "village.json", "{ this is not json", 1);
    game.apply_changes(&["village.json".to_string()]);
    assert_eq!(first_foe_kind(&game), "slime");
    assert!(game.toast.as_ref().is_some_and(|t| t.0.starts_with("Reload failed")), "{:?}", game.toast);
    // Fixing the file brings the reload through.
    edit(&dir, "village.json", &read_embedded_village(), 2);
    game.apply_changes(&["village.json".to_string()]);
    assert_eq!(game.toast.as_ref().map(|t| t.0.as_str()), Some("Map village reloaded"));
    finish(&dir, &game);
}

fn read_embedded_village() -> String {
    MAPS.iter().find(|(n, _)| *n == "village").unwrap().1.to_string()
}

#[test]
fn a_change_to_another_map_waits_until_the_player_goes_there() {
    let dir = dev_assets("hot_other");
    let mut game = game_with_save_file("hot_other");
    edit(&dir, "forest.json", "{ broken", 1);
    game.apply_changes(&["forest.json".to_string()]);
    assert!(game.toast.is_none(), "nothing to do while the player is elsewhere");
    assert!(game.enter("forest", "from_village").unwrap_err().starts_with("forest"), "the broken file is noticed on entry");
    assert_eq!(game.area.name, "village");
    finish(&dir, &game);
}

#[test]
fn editing_data_reloads_it_everywhere_and_rebuilds_the_map() {
    let dir = dev_assets("hot_data");
    let mut game = game_with_save_file("hot_data");
    assert_eq!(game.assets.db.get("apple").unwrap().name, "Apple");
    let items = read(&dir, "data/items.json").replacen("\"name\": \"Apple\"", "\"name\": \"Crisp Apple\"", 1);
    edit(&dir, "data/items.json", &items, 1);
    game.apply_changes(&["data/items.json".to_string()]);
    assert_eq!(game.assets.db.get("apple").unwrap().name, "Crisp Apple");
    assert_eq!(game.toast.as_ref().map(|t| t.0.as_str()), Some("Data reloaded"));
    // A new enemy stat shows up in the enemies already standing in the map.
    let before = enemies::kind("slime").unwrap().max_hp;
    let enemies_json = read(&dir, "data/enemies.json");
    assert!(enemies_json.contains(&format!("\"hp\": {before}")) || enemies_json.contains(&format!("\"max_hp\": {before}")), "enemies.json names a slime hp of {before}");
    let key = if enemies_json.contains("\"max_hp\"") { "max_hp" } else { "hp" };
    let changed = enemies_json.replacen(&format!("\"{key}\": {before}"), &format!("\"{key}\": {}", before + 7), 1);
    edit(&dir, "data/enemies.json", &changed, 2);
    game.apply_changes(&["data/enemies.json".to_string()]);
    assert_eq!(enemies::kind("slime").unwrap().max_hp, before + 7);
    assert_eq!(game.area.foes[0].kinds[0].max_hp, before + 7, "the map was rebuilt with the new kinds");
    // Put it back so other tests (which share the enemy list) see the original.
    edit(&dir, "data/enemies.json", &enemies_json, 3);
    game.apply_changes(&["data/enemies.json".to_string()]);
    assert_eq!(enemies::kind("slime").unwrap().max_hp, before);
    finish(&dir, &game);
}

#[test]
fn a_broken_data_file_changes_nothing_and_says_which() {
    let dir = dev_assets("hot_baddata");
    let mut game = game_with_save_file("hot_baddata");
    let kinds = enemies::all().len();
    let apple = game.assets.db.get("apple").unwrap().name.clone();
    // A good change to items plus a broken quests file: nothing may be taken.
    let items = read(&dir, "data/items.json").replacen("\"name\": \"Apple\"", "\"name\": \"Odd Apple\"", 1);
    edit(&dir, "data/items.json", &items, 1);
    edit(&dir, "data/quests.json", "{ nope", 1);
    game.apply_changes(&["data/items.json".to_string(), "data/quests.json".to_string()]);
    assert_eq!(game.assets.db.get("apple").unwrap().name, apple, "all or nothing");
    assert_eq!(enemies::all().len(), kinds);
    let toast = game.toast.as_ref().unwrap().0.clone();
    assert!(toast.starts_with("Reload failed"), "{toast}");
    assert!(toast.chars().count() <= 90, "the message fits on screen: {toast}");
    // Fix it and the good change arrives with it.
    edit(&dir, "data/quests.json", DATA_TEXT[3].1, 2);
    game.apply_changes(&["data/quests.json".to_string()]);
    assert_eq!(game.assets.db.get("apple").unwrap().name, "Odd Apple");
    finish(&dir, &game);
}

#[test]
fn a_missing_data_file_is_an_error_not_a_crash() {
    let dir = dev_assets("hot_missing");
    let mut game = game_with_save_file("hot_missing");
    std::fs::remove_file(dir.join("data/skills.json")).unwrap();
    game.apply_changes(&["data/skills.json".to_string()]);
    assert!(game.toast.as_ref().is_some_and(|t| t.0.starts_with("Reload failed")));
    finish(&dir, &game);
}

#[test]
fn polling_notices_a_changed_file_after_the_interval_and_not_before() {
    let dir = dev_assets("hot_poll");
    let mut game = game_with_save_file("hot_poll");
    let text = read(&dir, "village.json").replacen("\"value\": \"slime\"", "\"value\": \"bat\"", 1);
    edit(&dir, "village.json", &text, 1);
    game.poll_assets(hot_reload::WATCH_INTERVAL / 2.0);
    assert_eq!(first_foe_kind(&game), "slime", "too soon to look");
    game.poll_assets(hot_reload::WATCH_INTERVAL / 2.0);
    assert_eq!(first_foe_kind(&game), "bat");
    game.toast = None;
    game.poll_assets(hot_reload::WATCH_INTERVAL);
    assert!(game.toast.is_none(), "a change is applied once");
    finish(&dir, &game);
}

#[test]
fn changes_wait_for_a_battle_to_end() {
    let dir = dev_assets("hot_battle");
    let mut game = game_with_save_file("hot_battle");
    let text = read(&dir, "village.json").replacen("\"value\": \"slime\"", "\"value\": \"bat\"", 1);
    edit(&dir, "village.json", &text, 1);
    game.start_battle(0);
    assert!(game.battle.is_some());
    game.poll_assets(hot_reload::WATCH_INTERVAL);
    assert_eq!(game.pending_reload, ["village.json"]);
    game.battle = None;
    game.poll_assets(0.0);
    assert!(game.pending_reload.is_empty());
    assert_eq!(first_foe_kind(&game), "bat");
    finish(&dir, &game);
}
