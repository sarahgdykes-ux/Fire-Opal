//! Tests: quests.

use super::*;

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
pub(super) fn wear(game: &mut RpgGame, item: &str) -> String {
    let slot = game.inventory.slots().iter().position(|s| s.item == item).expect("the item is in the bag");
    if game.pause.is_none() {
        game.open_pause();
    }
    game.use_item(slot);
    game.pause.as_ref().unwrap().notice.clone()
}
