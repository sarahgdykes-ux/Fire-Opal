//! Tests: controls.

use super::*;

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
