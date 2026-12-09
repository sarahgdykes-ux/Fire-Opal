//! Tests: shops.

use super::*;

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

pub(super) fn press_battle(game: &mut RpgGame, keys: Keys) {
    game.update_battle(0.0, keys);
}

pub(super) const CONFIRM_KEY: Keys = Keys { confirm: true, back: false, up: false, down: false };
pub(super) const DOWN_KEY: Keys = Keys { confirm: false, back: false, up: false, down: true };

/// Fights the lone slime with treats until it joins or the treats run out.
pub(super) fn tame_the_slime(seed: u64, treats: u32) -> RpgGame {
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
