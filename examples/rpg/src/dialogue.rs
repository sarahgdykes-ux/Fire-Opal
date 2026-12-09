//! Talking to people: conversations, quests handed out and in, and shops opened from them.

use super::*;

impl RpgGame {
    /// Starts talking to the NPC in front of the player. Returns whether anyone was there.
    pub(crate) fn start_talk(&mut self, window_width: f32) -> bool {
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
    pub(crate) fn update_talk(&mut self, dt: f32, confirm: bool, up: bool, down: bool) {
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
    pub(crate) fn accept_quest(&mut self, id: &str) {
        if self.quests.accept(&self.assets.quests, id).is_ok() {
            let name = self.assets.quests.get(id).map_or(id, |q| q.name.as_str());
            self.show_toast(format!("Quest started: {name}"));
            self.play(Sfx::Pickup);
        }
    }

    /// Hands in quest `id`: takes what it asks you to bring and gives the
    /// reward. Does nothing unless the quest is really ready and the bag has
    /// room (the giver checks both before saying so).
    pub(crate) fn complete_quest(&mut self, id: &str) {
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
    pub(crate) fn record_quest(&mut self, kind: ObjectiveKind, target: &str, count: u32) -> Option<String> {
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
    pub(crate) fn open_shop(&mut self, id: &str) {
        if let Some(shop) = shops::shop(&self.assets.db, id) {
            self.shop = Some(ShopScreen::new(shop, self.calendar.season(), &self.assets.db, &self.inventory));
        }
    }

    /// Runs one frame of an open shop. Closes it when the player leaves.
    pub(crate) fn update_shop(&mut self, keys: shop_screen::Keys) {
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
}
