//! The shop screen: a Buy tab and a Sell tab. The rules (prices, stock, bag
//! room) live in `engine_rpg::shop`; this is only the menus and the picture.

use engine_core::{Color, Rect, Vec2};
use engine_graphics::Renderer;
use engine_rpg::{Inventory, ItemDb, ListMenu, Season, Shop, Wallet};

const ROWS: usize = 6;
const TEXT: u32 = 2;
const LINE: i32 = 24;
const GOLD: Color = Color { r: 1.0, g: 0.85, b: 0.3, a: 1.0 };

/// This frame's key presses, boiled down to what the shop cares about.
#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    /// Buy or sell one.
    pub confirm: bool,
    /// Buy as many as you can afford and carry, or sell the whole stack.
    pub all: bool,
    pub back: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Buy,
    Sell,
}

pub struct ShopScreen {
    shop: Shop,
    season: Season,
    tab: Tab,
    buy: ListMenu,
    sell: ListMenu,
    notice: String,
    notice_is_error: bool,
}

/// What can be sold from the bag: (item id, how many, gold each).
fn sellables(shop: &Shop, db: &ItemDb, inventory: &Inventory) -> Vec<(String, u32, u32)> {
    inventory
        .slots()
        .iter()
        .filter_map(|s| shop.sell_price(db, &s.item).map(|p| (s.item.clone(), inventory.count(&s.item), p)))
        .fold(Vec::new(), |mut acc, e| {
            if !acc.iter().any(|a: &(String, u32, u32)| a.0 == e.0) {
                acc.push(e);
            }
            acc
        })
}

/// "Open 8:00 AM to 8:00 PM, closed Sunday", or nothing for a shop that is always open.
fn hours_line(shop: &Shop) -> Option<String> {
    shop.hours().map(|h| format!("Open {}", h.text()))
}

fn name_of<'a>(db: &'a ItemDb, id: &'a str) -> &'a str {
    db.get(id).map_or(id, |d| d.name.as_str())
}

impl ShopScreen {
    pub fn new(shop: Shop, season: Season, db: &ItemDb, inventory: &Inventory) -> Self {
        let buy_len = shop.stock(season).len();
        let sell_len = sellables(&shop, db, inventory).len();
        Self {
            shop,
            season,
            tab: Tab::Buy,
            buy: ListMenu::new(buy_len, ROWS),
            sell: ListMenu::new(sell_len, ROWS),
            notice: String::new(),
            notice_is_error: false,
        }
    }

    #[cfg(test)]
    pub fn tab(&self) -> Tab {
        self.tab
    }

    #[cfg(test)]
    pub fn notice(&self) -> &str {
        &self.notice
    }

    fn say(&mut self, text: String, error: bool) {
        self.notice = text;
        self.notice_is_error = error;
    }

    /// Handles one frame of input. Returns true when the player leaves.
    pub fn update(&mut self, keys: Keys, db: &ItemDb, inventory: &mut Inventory, wallet: &mut Wallet) -> bool {
        if keys.back {
            return true;
        }
        if keys.left || keys.right {
            self.tab = if self.tab == Tab::Buy { Tab::Sell } else { Tab::Buy };
            self.notice.clear();
        }
        let menu = if self.tab == Tab::Buy { &mut self.buy } else { &mut self.sell };
        if keys.up {
            menu.prev();
        }
        if keys.down {
            menu.next();
        }
        if keys.confirm || keys.all {
            match self.tab {
                Tab::Buy => self.try_buy(keys.all, db, inventory, wallet),
                Tab::Sell => self.try_sell(keys.all, db, inventory, wallet),
            }
        }
        self.buy.set_len(self.shop.stock(self.season).len());
        self.sell.set_len(sellables(&self.shop, db, inventory).len());
        false
    }

    fn try_buy(&mut self, max: bool, db: &ItemDb, inventory: &mut Inventory, wallet: &mut Wallet) {
        let stock = self.shop.stock(self.season);
        let Some(listing) = self.buy.selected().and_then(|i| stock.get(i)) else { return };
        let (item, price) = (listing.item.clone(), listing.price);
        let mut qty = 1;
        if max {
            let carry = inventory.room_for(db, &item).unwrap_or(0);
            qty = (wallet.gold() / price).min(carry).max(1);
        }
        match self.shop.buy(db, inventory, wallet, self.season, &item, qty) {
            Ok(cost) => self.say(format!("Bought {qty} {} for {cost}g", name_of(db, &item)), false),
            Err(e) => self.say(e.0, true),
        }
    }

    fn try_sell(&mut self, all: bool, db: &ItemDb, inventory: &mut Inventory, wallet: &mut Wallet) {
        let list = sellables(&self.shop, db, inventory);
        let Some((item, count, _)) = self.sell.selected().and_then(|i| list.get(i)) else { return };
        let qty = if all { *count } else { 1 };
        match self.shop.sell(db, inventory, wallet, item, qty) {
            Ok(earned) => self.say(format!("Sold {qty} {} for {earned}g", name_of(db, item)), false),
            Err(e) => self.say(e.0, true),
        }
    }

    pub fn draw(&self, renderer: &mut Renderer, db: &ItemDb, inventory: &Inventory, wallet: &Wallet) {
        let (w, h) = (renderer.width() as f32, renderer.height() as f32);
        let (pw, ph) = (460.0_f32.min(w - 20.0), 330.0_f32.min(h - 20.0));
        let rect = Rect::from_min_size(Vec2::new((w - pw) / 2.0, (h - ph) / 2.0), Vec2::new(pw, ph));
        renderer.fill_rect(rect, Color::new(0.05, 0.05, 0.12, 1.0));
        renderer.draw_rect(rect, Color::WHITE);
        let x = (rect.min.x + 14.0) as i32;
        let mut y = (rect.min.y + 12.0) as i32;

        renderer.draw_text(x, y, &self.shop.name, GOLD, TEXT);
        let purse = format!("{}g", wallet.gold());
        renderer.draw_text(rect.max.x as i32 - 14 - purse.len() as i32 * 12, y, &purse, GOLD, TEXT);
        y += 28;
        if let Some(line) = hours_line(&self.shop) {
            renderer.draw_text(x, y, &line, Color::new(0.6, 0.6, 0.6, 1.0), 1);
            y += 14;
        }
        y += 2;
        for (tab, label) in [(Tab::Buy, "Buy"), (Tab::Sell, "Sell")] {
            let on = self.tab == tab;
            let text = if on { format!("[{label}]") } else { format!(" {label} ") };
            renderer.draw_text(x + if tab == Tab::Buy { 0 } else { 110 }, y, &text, if on { GOLD } else { Color::new(0.6, 0.6, 0.6, 1.0) }, TEXT);
        }
        y += 34;

        let rows: Vec<(String, u32)> = match self.tab {
            Tab::Buy => self.shop.stock(self.season).iter().map(|l| (name_of(db, &l.item).to_string(), l.price)).collect(),
            Tab::Sell => sellables(&self.shop, db, inventory)
                .into_iter()
                .map(|(id, count, price)| (format!("{} x{count}", name_of(db, &id)), price))
                .collect(),
        };
        let menu = if self.tab == Tab::Buy { &self.buy } else { &self.sell };
        if rows.is_empty() {
            let text = if self.tab == Tab::Buy { "(nothing in stock)" } else { "(nothing to sell)" };
            renderer.draw_text(x + 8, y, text, Color::WHITE, TEXT);
        }
        for i in menu.visible() {
            let Some((label, price)) = rows.get(i) else { break };
            let selected = menu.selected() == Some(i);
            let colour = if selected { GOLD } else { Color::WHITE };
            renderer.draw_text(x + 8, y, &format!("{} {label}", if selected { ">" } else { " " }), colour, TEXT);
            let price = format!("{price}g");
            renderer.draw_text(rect.max.x as i32 - 14 - price.len() as i32 * 12, y, &price, colour, TEXT);
            y += LINE;
        }
        if !self.notice.is_empty() {
            let colour = if self.notice_is_error { Color::new(1.0, 0.6, 0.6, 1.0) } else { Color::new(0.6, 1.0, 0.6, 1.0) };
            renderer.draw_text(x, (rect.max.y - 30.0) as i32, &self.notice, colour, 1);
        }
        let hint = "W/S: choose  E: one  F: max/all  A/D: Buy/Sell  Esc: leave";
        renderer.draw_text(x, (rect.max.y - 14.0) as i32, hint, Color::new(0.6, 0.6, 0.6, 1.0), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::item_db;
    use crate::shops::general_store;

    struct Rig {
        db: ItemDb,
        inv: Inventory,
        wallet: Wallet,
        screen: ShopScreen,
    }

    fn rig(gold: u32, season: Season) -> Rig {
        let db = item_db();
        let inv = Inventory::new(8);
        let screen = ShopScreen::new(general_store(&db), season, &db, &inv);
        Rig { db, inv, wallet: Wallet::new(gold), screen }
    }

    impl Rig {
        fn press(&mut self, keys: Keys) -> bool {
            self.screen.update(keys, &self.db, &mut self.inv, &mut self.wallet)
        }
        fn confirm(&mut self) {
            self.press(Keys { confirm: true, ..Keys::default() });
        }
        fn all(&mut self) {
            self.press(Keys { all: true, ..Keys::default() });
        }
        fn down(&mut self) {
            self.press(Keys { down: true, ..Keys::default() });
        }
        fn switch(&mut self) {
            self.press(Keys { right: true, ..Keys::default() });
        }
    }

    #[test]
    fn buying_one_takes_gold_and_gives_the_item() {
        let mut r = rig(100, Season::Spring);
        r.confirm(); // first listing in spring: turnip seeds at 20g
        assert_eq!((r.wallet.gold(), r.inv.count("turnip_seed")), (80, 1));
        assert!(r.screen.notice().starts_with("Bought 1 Turnip Seeds"));
    }

    #[test]
    fn buy_max_spends_what_it_can() {
        let mut r = rig(100, Season::Spring);
        r.all();
        assert_eq!((r.wallet.gold(), r.inv.count("turnip_seed")), (0, 5));
    }

    #[test]
    fn the_stock_changes_with_the_season() {
        let mut r = rig(1000, Season::Summer);
        r.confirm(); // first listing in summer: tomato seeds
        assert_eq!(r.inv.count("tomato_seed"), 1);
        assert_eq!(r.inv.count("turnip_seed"), 0);
    }

    #[test]
    fn cannot_afford_shows_a_message_and_changes_nothing() {
        let mut r = rig(5, Season::Spring);
        r.confirm();
        assert_eq!((r.wallet.gold(), r.inv.len()), (5, 0));
        assert_eq!(r.screen.notice(), "Not enough gold.");
        r.all(); // max with no money still just reports the problem
        assert_eq!(r.screen.notice(), "Not enough gold.");
    }

    #[test]
    fn selling_from_the_sell_tab() {
        let mut r = rig(0, Season::Spring);
        r.inv.add(&r.db, "turnip", 3).unwrap();
        r.inv.add(&r.db, "old_key", 1).unwrap();
        r.switch();
        assert_eq!(r.screen.tab(), Tab::Sell);
        r.confirm();
        assert_eq!((r.wallet.gold(), r.inv.count("turnip")), (45, 2));
        r.all();
        assert_eq!((r.wallet.gold(), r.inv.count("turnip")), (135, 0));
        assert_eq!(r.inv.count("old_key"), 1, "the key is not for sale");
        assert!(r.screen.notice().starts_with("Sold 2 Turnip"));
    }

    #[test]
    fn the_sell_list_shrinks_and_the_cursor_stays_valid() {
        let mut r = rig(0, Season::Spring);
        r.inv.add(&r.db, "apple", 1).unwrap();
        r.inv.add(&r.db, "potion", 1).unwrap();
        r.switch();
        r.down(); // on the potion
        r.confirm(); // sells it; only the apple is left
        assert_eq!(r.inv.count("potion"), 0);
        r.confirm(); // cursor must have moved onto something valid
        assert_eq!(r.wallet.gold(), 20 + 4);
        r.confirm(); // nothing left: harmless
        assert_eq!(r.wallet.gold(), 24);
    }

    #[test]
    fn the_bag_limit_is_reported() {
        let mut r = rig(10_000, Season::Spring);
        for i in 0..8 {
            // fill all 8 slots with different things that aren't turnip seeds
            let id = ["apple", "potion", "old_key", "tomato_seed", "pumpkin_seed", "turnip", "tomato", "pumpkin"][i];
            r.inv.add(&r.db, id, 1).unwrap();
        }
        r.confirm();
        assert_eq!(r.screen.notice(), "Your bag is full.");
        assert_eq!(r.wallet.gold(), 10_000);
    }

    #[test]
    fn tabs_back_and_leaving() {
        let mut r = rig(0, Season::Spring);
        r.switch();
        r.switch();
        assert_eq!(r.screen.tab(), Tab::Buy);
        assert!(!r.press(Keys::default()));
        assert!(r.press(Keys { back: true, ..Keys::default() }));
    }

    #[test]
    fn empty_tabs_do_not_panic() {
        let mut r = rig(0, Season::Winter);
        r.confirm();
        r.switch();
        r.confirm();
        r.all();
        r.down();
        let mut renderer = Renderer::new(640, 480);
        for _ in 0..2 {
            r.screen.draw(&mut renderer, &r.db, &r.inv, &r.wallet);
            r.switch();
        }
    }

    #[test]
    fn the_hours_line_shows_only_for_shops_with_hours() {
        let r = rig(0, Season::Spring);
        assert_eq!(hours_line(&r.screen.shop).as_deref(), Some("Open 8:00 AM to 8:00 PM, closed Sunday"), "the General Store's hours from shops.json");
        let always = Shop::new(&r.db, "Stall", vec![]).unwrap();
        assert_eq!(hours_line(&always), None);
        // Drawing works with and without the line.
        for shop in [always, r.screen.shop.clone()] {
            let screen = ShopScreen::new(shop, Season::Spring, &r.db, &r.inv);
            let mut renderer = Renderer::new(640, 480);
            renderer.set_clear_color(Color::BLACK);
            renderer.clear();
            screen.draw(&mut renderer, &r.db, &r.inv, &r.wallet);
        }
    }

    #[test]
    fn drawing_covers_the_panel() {
        let mut r = rig(123, Season::Spring);
        r.inv.add(&r.db, "turnip", 2).unwrap();
        let mut renderer = Renderer::new(640, 480);
        renderer.set_clear_color(Color::BLACK);
        renderer.clear();
        r.screen.draw(&mut renderer, &r.db, &r.inv, &r.wallet);
        let lit = (0..480).flat_map(|y| (0..640).map(move |x| (x, y))).filter(|&(x, y)| renderer.framebuffer().get_pixel(x, y) != Some(Color::BLACK)).count();
        assert!(lit > 5000, "panel should be drawn, lit pixels: {lit}");
    }
}
