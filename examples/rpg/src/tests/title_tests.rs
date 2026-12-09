//! Tests: title.

use super::*;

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
pub(super) fn talk_to(game: &mut RpgGame, name: &str) {
    game.calendar = Calendar::at(0, 6 * 60);
    stand_below(game, name);
    assert!(game.start_talk(800.0), "{name} has something to say");
    talk_through(game);
}

/// Accepts and finishes `id` outright (no rewards), for tests that need it done.
pub(super) fn finish_quest(game: &mut RpgGame, id: &str) {
    game.quests.accept(&game.assets.quests, id).unwrap();
    let def = game.assets.quests.get(id).unwrap().clone();
    for o in &def.objectives {
        if o.kind != ObjectiveKind::Bring {
            game.quests.record(&game.assets.quests, o.kind, &o.target, o.count);
        }
    }
    game.quests.complete(&game.assets.quests, id, |_| 99).unwrap();
}
