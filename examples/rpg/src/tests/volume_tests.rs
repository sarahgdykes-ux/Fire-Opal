//! Tests: volume.

use super::*;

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
pub(super) fn pause_select(game: &mut RpgGame, index: usize) {
    if game.pause.is_none() {
        game.open_pause();
    }
    let from = game.pause.as_ref().unwrap().main.selected().unwrap();
    for _ in from..index {
        game.update_pause(false, false, false, true);
    }
    game.update_pause(true, false, false, false);
}

pub(super) fn title_keys(confirm: bool, down: bool) -> TitleKeys {
    TitleKeys { confirm, back: false, up: false, down }
}
