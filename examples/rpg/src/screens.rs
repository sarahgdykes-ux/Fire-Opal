//! Opening and running the chest, crafting, ranch, controls and battle screens.

use super::*;

impl RpgGame {
    /// One frame of the chest screen. Closes it when the player leaves.
    pub(crate) fn update_chest(&mut self, keys: chest_screen::Keys) {
        let Some(screen) = self.chest_screen.as_mut() else {
            return;
        };
        if screen.update(keys, &self.assets.db, &mut self.inventory, &mut self.chest) {
            self.chest_screen = None;
        }
    }

    /// One frame of the crafting screen: crafts, pays out experience, closes on leaving.
    pub(crate) fn update_craft(&mut self, keys: craft_screen::Keys) {
        let Some(screen) = self.craft_screen.as_mut() else {
            return;
        };
        let level = self.skills.level(progression::CRAFTING);
        let bonus = progression::craft_bonus(&self.skill_db, level);
        let db = &self.assets.db;
        // Food and potions get the perk bonus; gear never does.
        let extra_for = |r: &engine_rpg::Recipe| if db.get(&r.output).map_or(false, |d| d.equip.is_none()) { bonus } else { 0 };
        let frame = screen.update(keys, &self.assets.recipes, &self.assets.db, &mut self.inventory, &extra_for);
        if frame.leave {
            self.craft_screen = None;
            return;
        }
        if frame.crafted.is_some() {
            self.play(Sfx::Pickup);
            let xp = progression::xp(&self.skill_db, progression::CRAFTING, "craft");
            if let Some(line) = self.award(progression::CRAFTING, xp) {
                self.show_toast(line);
            }
        }
    }

    /// One frame of the ranch screen. Closes it when the player leaves.
    pub(crate) fn update_ranch(&mut self, keys: ranch_screen::Keys) {
        let Some(screen) = self.ranch_screen.as_mut() else {
            return;
        };
        if screen.update(keys, &self.species, &self.assets.db, &mut self.ranch, &mut self.inventory) {
            self.ranch_screen = None;
            self.reset_follower();
        }
    }

    /// One frame of the controls screen: saves the settings whenever a key changes.
    pub(crate) fn update_controls(&mut self, keys: controls_screen::Keys) {
        let Some(screen) = self.controls_screen.as_mut() else {
            return;
        };
        let frame = screen.update(keys, &mut self.controls);
        if frame.changed {
            self.save_settings();
        }
        if frame.leave {
            self.controls_screen = None;
        }
    }

    /// Begins a battle with the enemies of `foe` (an index into this map's foes).
    pub(crate) fn start_battle(&mut self, foe: usize) {
        let kinds = self.area.foes[foe].kinds.clone();
        let seed = self.rng.next_u64();
        match BattleScreen::new(&self.hero, kinds, seed) {
            Ok(mut screen) => {
                screen.set_ranch_room(self.ranch.capacity() - self.ranch.len());
                if let Some((def, stats)) = self.ranch.companion_fighter(&self.species) {
                    if let Some(kind) = enemies::kind(&def.id) {
                        screen = match screen.with_ally(kind, stats) {
                            Ok(with) => with,
                            Err(e) => return eprintln!("the companion could not join: {e}"),
                        };
                        if let Some(ability) = self.ranch.companion_ability(&self.species) {
                            screen = match screen.with_ability(ability) {
                                Ok(with) => with,
                                Err(e) => return eprintln!("the companion's ability could not be used: {e}"),
                            };
                        }
                    }
                }
                self.battle = Some(screen);
                self.battle_foe = Some(self.area.foes[foe].key.clone());
                self.prompt_npc = None;
            }
            Err(e) => {
                eprintln!("battle could not start: {e}");
                self.flee_cooldown = FLEE_COOLDOWN; // don't retry every frame
            }
        }
    }

    /// One frame of a battle. When it ends, its result is applied to the game.
    pub(crate) fn update_battle(&mut self, dt: f32, keys: Keys) {
        let Some(screen) = self.battle.as_mut() else {
            return;
        };
        let finish = screen.update(dt, keys, &mut self.inventory, &self.assets.db);
        for sound in screen.take_sounds() {
            self.play(sound);
        }
        let Some(finish) = finish else {
            return;
        };
        let mut tamed: Vec<&'static str> = Vec::new();
        if let Some(screen) = self.battle.take() {
            self.hero = screen.hero().clone();
            if finish == Finish::Victory && screen.ally_standing() {
                self.ranch.companion_won();
            }
            // Anything tamed joins the ranch, however the fight ended.
            for kind in screen.tamed_kinds() {
                if let Err(e) = self.ranch.add(&self.species, kind.id) {
                    eprintln!("could not add a tamed {}: {e}", kind.id);
                }
                tamed.push(kind.id);
            }
        }
        let foe = self.battle_foe.take();
        // Quests count what was tamed, and on a win what was beaten (the
        // tamed ones don't count as beaten).
        let mut beaten: Vec<&'static str> = Vec::new();
        if finish == Finish::Victory {
            if let Some(f) = foe.as_ref().and_then(|key| self.area.foes.iter().find(|f| &f.key == key)) {
                beaten = f.kinds.iter().map(|k| k.id).collect();
                for id in &tamed {
                    if let Some(at) = beaten.iter().position(|b| b == id) {
                        beaten.remove(at);
                    }
                }
            }
        }
        let mut quest_lines: Vec<String> = Vec::new();
        for id in &tamed {
            quest_lines.extend(self.record_quest(ObjectiveKind::Tame, id, 1));
        }
        for id in &beaten {
            quest_lines.extend(self.record_quest(ObjectiveKind::Defeat, id, 1));
        }
        match finish {
            Finish::Victory => {
                if let Some(key) = foe {
                    self.area.foes.retain(|f| f.key != key);
                    self.defeated.insert(key);
                }
            }
            Finish::Fled => self.flee_cooldown = FLEE_COOLDOWN,
            Finish::Defeat => {
                self.hero.restore_full();
                if let Err(message) = self.enter(START_MAP, START_SPAWN) {
                    eprintln!("could not return to the village: {message}");
                }
                self.flee_cooldown = FLEE_COOLDOWN;
                self.show_toast("You wake up back in the village".to_string());
            }
        }
        if !quest_lines.is_empty() && finish != Finish::Defeat {
            self.show_toast(quest_lines.join("  "));
        }
    }
}
