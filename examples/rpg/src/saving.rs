//! Save slots, the title screen, saving and loading games, and the controls settings file.

use super::*;

impl RpgGame {
    pub(crate) fn settings_path(&self) -> PathBuf {
        self.save_dir.join(SETTINGS_FILE)
    }

    pub(crate) fn save_settings(&mut self) {
        if let Err(e) = self.controls.to_save().save_to_file(self.settings_path()) {
            self.show_toast(format!("Couldn't save the controls: {e}"));
        }
    }

    /// Reads the settings file if there is one. A damaged file is ignored (the
    /// standard keys are used) and the player is told.
    pub(crate) fn load_settings(&mut self) {
        let path = self.settings_path();
        if !path.exists() {
            return;
        }
        match SaveData::load_from_file(&path).and_then(|d| Controls::from_save(&d)) {
            Ok(controls) => self.controls = controls,
            Err(e) => self.show_toast(format!("Controls file ignored: {e}")),
        }
    }

    /// The first key of `control`, for on-screen hints.
    pub(crate) fn key_hint(&self, control: Control) -> &'static str {
        self.controls.keys(control).iter().flatten().next().copied().unwrap_or("-")
    }

    /// The save file of slot `slot` (counting from 0).
    pub(crate) fn slot_path(&self, slot: usize) -> PathBuf {
        self.save_dir.join(SAVE_SLOTS[slot])
    }

    /// Puts the title screen up, looking at what each slot holds right now.
    pub(crate) fn show_title(&mut self) {
        let slots = (0..SAVE_SLOTS.len()).map(|i| SlotState::from_file(self.slot_path(i))).collect();
        self.title = Some(TitleScreen::new(slots));
    }

    /// One frame of the title screen.
    pub(crate) fn update_title(&mut self, keys: TitleKeys) {
        let action = match self.title.as_mut() {
            Some(title) => title.update(keys),
            None => return,
        };
        match action {
            TitleAction::Nothing => {}
            TitleAction::New(slot) => self.start_new_game(slot),
            TitleAction::Continue(slot) => {
                let path = self.slot_path(slot);
                match self.load_game(&path) {
                    Ok(()) => {
                        self.save_path = path;
                        self.title = None;
                        self.show_toast("Game loaded".to_string());
                    }
                    Err(e) => {
                        if let Some(title) = self.title.as_mut() {
                            title.notice = e.to_string();
                        }
                    }
                }
            }
            TitleAction::Erase(slot) => {
                let path = self.slot_path(slot);
                let result = match std::fs::remove_file(&path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("couldn't erase '{}': {e}", path.display())),
                    _ => Ok(()),
                };
                if let Some(title) = self.title.as_mut() {
                    match result {
                        Ok(()) => title.set_slot(slot, SlotState::from_file(&path)),
                        Err(message) => title.notice = message,
                    }
                }
            }
        }
    }

    /// Starts a fresh game that saves to `slot`. The player's sound settings
    /// carry over.
    pub(crate) fn start_new_game(&mut self, slot: usize) {
        let mut fresh = RpgGame::new();
        fresh.save_dir = self.save_dir.clone();
        fresh.save_path = self.slot_path(slot);
        fresh.sfx = std::mem::take(&mut self.sfx);
        fresh.muted = self.muted;
        fresh.volume = self.volume;
        fresh.controls = self.controls.clone();
        fresh.volume_dirty = true;
        fresh.sounds_loaded = self.sounds_loaded;
        fresh.music_now = self.music_now;
        fresh.music_handle = self.music_handle.take();
        *self = fresh;
        self.show_toast("New game".to_string());
    }

    /// Everything worth keeping, as save data.
    pub(crate) fn to_save(&self) -> Result<SaveData, SaveError> {
        let mut data = SaveData::new();
        data.set("map", &self.area.name)?;
        data.set("pos.x", self.pos.x)?;
        data.set("pos.y", self.pos.y)?;
        data.set("facing", self.mover.facing().name())?;
        data.set("tips", self.tips)?;
        self.inventory.save_into(&mut data)?;
        self.chest.save_under(&mut data, "chest")?;
        self.hero.save_into(&mut data)?;
        self.calendar.save_into(&mut data)?;
        self.farm.save_into(&mut data)?;
        self.skills.save_into(&mut data)?;
        self.gold.save_into(&mut data)?;
        self.ranch.save_into(&mut data)?;
        self.volume.save_into(&mut data)?;
        self.quests.save_into(&mut data)?;
        self.equipment.save_into(&mut data)?;
        let mut defeated: Vec<&String> = self.defeated.iter().collect();
        defeated.sort();
        for key in defeated {
            data.set(&format!("defeated.{key}"), true)?;
        }
        let mut picked: Vec<&String> = self.picked.iter().collect();
        picked.sort(); // the same game always writes the same file
        for key in picked {
            data.set(&format!("picked.{key}"), true)?;
        }
        let mut opened: Vec<&String> = self.opened.iter().collect();
        opened.sort();
        for key in opened {
            data.set(&format!("opened.{key}"), true)?;
        }
        Ok(data)
    }

    /// Restores a game from save data. Everything is checked first; if
    /// anything is wrong the game is left exactly as it was.
    pub(crate) fn apply_save(&mut self, data: &SaveData) -> Result<(), SaveError> {
        let map = data.require("map")?.to_string();
        let pos = Vec2::new(data.require_f32("pos.x")?, data.require_f32("pos.y")?);
        let facing = Direction::from_name(data.require("facing")?)
            .ok_or_else(|| SaveError("'facing' is not a direction".into()))?;
        let tips = data.require_u32("tips")?;
        let inventory = Inventory::load_from(data, &self.assets.db)?;
        // Older saves have no chest: an empty one.
        let chest = if data.get("chest.size").is_some() {
            Inventory::load_under(data, &self.assets.db, "chest")?
        } else {
            Inventory::new(chest_screen::CHEST_SLOTS)
        };
        let picked: HashSet<String> =
            data.keys_with_prefix("picked.").map(|k| k["picked.".len()..].to_string()).collect();
        // Older saves have no opened doors.
        let opened: HashSet<String> =
            data.keys_with_prefix("opened.").map(|k| k["opened.".len()..].to_string()).collect();

        // Saves from before combat have no hero: start fresh rather than refuse them.
        // Older saves wear nothing.
        let equipment = Equipment::load_from(data, &self.assets.db)?;
        let bonus = equipment.bonus(&self.assets.db);
        let hero = if data.get("hero.level").is_some() {
            Hero::load_from_with(data, HERO_NAME, bonus)?
        } else {
            let mut hero = Hero::new(HERO_NAME);
            hero.set_bonus(bonus);
            hero.restore_full();
            hero
        };
        if hero.hp() == 0 {
            return Err(SaveError("'hero.hp' must be at least 1".into()));
        }
        let defeated: HashSet<String> =
            data.keys_with_prefix("defeated.").map(|k| k["defeated.".len()..].to_string()).collect();
        // Older saves have no calendar or farm: start the clock fresh and the fields empty.
        let calendar = if data.get("calendar.day").is_some() { Calendar::load_from(data)? } else { Calendar::new() };
        let farm = Farm::load_from(data, &self.crops)?;
        let skills = Skills::load_from(data, &self.skill_db)?;
        // Older saves have no purse: start with the usual pocket money.
        let ranch = Ranch::load_from(data, &self.species, creatures::RANCH_CAPACITY)?;
        let gold = if data.get("gold").is_some() { Wallet::load_from(data)? } else { Wallet::new(START_GOLD) };

        // Older saves have no volume: keep the setting the player has now.
        let volume = Volume::load_from(data)?;
        // Older saves have no quests: an empty log.
        let quests = QuestLog::load_from(data, &self.assets.quests)?;

        let area = load_area(&map, &self.assets, &picked, &defeated, &opened).map_err(SaveError)?;
        let body = Self::player_rect_at(pos);
        if area.map.overlaps_solid(body) || Self::area_blocks(&area, body) {
            return Err(SaveError("the saved position is inside a wall or object".into()));
        }

        self.area = area;
        self.pos = pos;
        self.prev_pos = pos;
        self.mover = TopDownMover::new(WALK_SPEED).with_facing(facing);
        self.tips = tips;
        self.inventory = inventory;
        self.chest = chest;
        self.picked = picked;
        self.opened = opened;
        self.hero = hero;
        self.calendar = calendar;
        self.farm = farm;
        self.skills = skills;
        self.gold = gold;
        self.ranch = ranch;
        self.quests = quests;
        self.equipment = equipment;
        if let Some(volume) = volume {
            self.volume = volume;
            self.volume_dirty = true;
        }
        self.reset_follower();
        self.ranch_screen = None;
        self.prompt_barn = false;
        self.chest_screen = None;
        self.prompt_chest = false;
        self.craft_screen = None;
        self.prompt_station = false;
        self.shop = None;
        self.talk_shop = None;
        self.prompt_bed = false;
        self.defeated = defeated;
        self.battle = None;
        self.battle_foe = None;
        self.flee_cooldown = FLEE_COOLDOWN; // a moment to look around after loading
        self.talk = None;
        self.pause = None;
        self.prompt_npc = None;
        self.camera_ready = false;
        Ok(())
    }

    pub(crate) fn save_game(&self, path: &Path) -> Result<(), SaveError> {
        self.to_save()?.save_to_file(path)
    }

    pub(crate) fn load_game(&mut self, path: &Path) -> Result<(), SaveError> {
        let data = SaveData::load_from_file(path)?;
        self.apply_save(&data)
    }
}
