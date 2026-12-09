//! What the player does with tools and beds: farming, sleeping, skill experience.

use super::*;

impl RpgGame {
    /// Starts the next day: crops grow overnight. Returns a line about it.
    pub(crate) fn begin_day(&mut self) -> String {
        self.calendar.sleep();
        // Wild enemies return overnight, so a quest can always be finished.
        self.defeated.clear();
        let season = self.calendar.season();
        let report = self.farm.new_day(&self.crops, season);
        let weather = self.weather();
        let watered = if weather.waters_crops() { self.farm.water_all() } else { 0 };
        let mut line = self.calendar.date_text();
        line.push_str(&format!("  Today: {}.", weather.name().to_lowercase()));
        if watered > 0 {
            line.push_str(" The rain waters your crops.");
        }
        if self.calendar.day_of_season() == 1 {
            line = format!("A new season begins: {season}! {line}");
        }
        if report.withered > 0 {
            line.push_str(&format!("  {} crop(s) withered.", report.withered));
        } else if report.ripe > 0 {
            line.push_str(&format!("  {} crop(s) are ripe!", report.ripe));
        }
        let ranch = self.ranch.begin_day(&self.species);
        if ranch.produced > 0 {
            line.push_str(&format!("  {} goods waiting at the barn.", ranch.produced));
        }
        if !ranch.hungry.is_empty() {
            line.push_str(&format!("  {} went hungry.", ranch.hungry.join(", ")));
        }
        line
    }

    /// Sleeps in the bed: full health and a new day.
    pub(crate) fn sleep_in_bed(&mut self) {
        self.hero.restore_full();
        let line = self.begin_day();
        self.show_toast(format!("Good morning! {line}"));
    }

    /// The hero collapses at bedtime: half health at least, and wakes up in the cabin.
    pub(crate) fn pass_out(&mut self) {
        let half = self.hero.max_hp() / 2;
        if self.hero.hp() < half {
            self.hero.set_hp(half);
        }
        if let Err(message) = self.enter("cabin", "door") {
            eprintln!("could not wake up in the cabin: {message}");
        }
        let line = self.begin_day();
        self.show_toast(format!("You passed out. {line}"));
    }

    /// Wants to sleep? Only when facing the bed.
    pub(crate) fn try_sleep(&mut self) -> bool {
        if self.bed_in_front().is_none() {
            return false;
        }
        self.sleep_in_bed();
        true
    }

    /// The tile just in front of the player.
    pub(crate) fn target_tile(&self) -> (i32, i32) {
        let ahead = self.pos + self.mover.facing().to_vector() * (PLAYER_BOX / 2.0 + 12.0);
        self.area.map.world_to_tile(ahead)
    }

    /// Whether `tile` is inside one of the map's fields.
    pub(crate) fn in_field(&self, tile: (i32, i32)) -> bool {
        let middle = self.area.map.tile_rect(tile.0, tile.1).center();
        self.area.fields.iter().any(|f| f.contains(middle))
    }

    /// Picks a tool; picking Seeds again switches to the next kind of seed.
    pub(crate) fn select_tool(&mut self, tool: Tool) {
        if tool == Tool::Seeds && self.tool == Tool::Seeds && !self.crops.is_empty() {
            self.seed_choice = (self.seed_choice + 1) % self.crops.len();
        }
        self.tool = tool;
    }

    /// The seeds the Seeds tool would plant: (crop name, seed item, how many are in the bag).
    pub(crate) fn seed_in_hand(&self) -> Option<(String, String, u32)> {
        let def = self.crops.iter().nth(self.seed_choice)?;
        Some((def.name.clone(), def.seed_item.clone(), self.inventory.count(&def.seed_item)))
    }

    /// Gives experience in `skill`. If that reaches a new level, returns a
    /// line to add to the message ("Farming level 3! Now +1 per harvest!").
    pub(crate) fn award(&mut self, skill: &str, xp: u32) -> Option<String> {
        let levels = self.skills.gain(skill, xp).ok()?;
        let reached = *levels.last()?;
        self.play(Sfx::LevelUp);
        let def = self.skill_db.get(skill);
        let name = def.map_or(skill, |d| d.name.as_str());
        let mut line = format!("{name} level {reached}!");
        for level in levels {
            if let Some(unlock) = def.and_then(|d| d.unlock_text(level)) {
                line.push(' ');
                line.push_str(&unlock);
            }
        }
        Some(line)
    }

    /// `message` plus a level-up line if `xp` in `skill` earned one.
    pub(crate) fn with_xp(&mut self, message: String, skill: &str, xp: u32) -> String {
        match self.award(skill, xp) {
            Some(level_up) => format!("{message} {level_up}"),
            None => message,
        }
    }

    /// Uses the held tool (the F key): shows what happened and plays its sound,
    /// or a "no" sound with the reason.
    pub(crate) fn use_held_tool(&mut self) {
        let tool = self.tool;
        match self.use_tool() {
            Ok(message) => {
                self.play(match tool {
                    Tool::Hoe => Sfx::Till,
                    Tool::WateringCan => Sfx::Water,
                    Tool::Seeds => Sfx::Plant,
                    Tool::Hand => Sfx::Harvest,
                });
                self.show_toast(message);
            }
            Err(message) => {
                self.play(Sfx::Deny);
                self.show_toast(message);
            }
        }
    }

    /// Uses the held tool on the tile in front. Returns what happened, or why not.
    pub(crate) fn use_tool(&mut self) -> Result<String, String> {
        let tile = self.target_tile();
        if !self.in_field(tile) {
            return Err("You can't farm here.".to_string());
        }
        let map = self.area.name.clone();
        match self.tool {
            Tool::Hoe => {
                self.farm.till(&map, tile).map_err(|e| e.0)?;
                if self.weather().waters_crops() {
                    let _ = self.farm.water(&map, tile); // rain falls on new soil too
                }
                let xp = progression::xp(&self.skill_db, progression::FARMING, "till");
                Ok(self.with_xp("Tilled the soil.".to_string(), progression::FARMING, xp))
            }
            Tool::WateringCan => {
                let has_crop = self.farm.plot(&map, tile).is_some_and(|p| p.crop.is_some());
                self.farm.water(&map, tile).map_err(|e| e.0)?;
                let xp = if has_crop { progression::xp(&self.skill_db, progression::FARMING, "water") } else { 0 };
                Ok(self.with_xp("Watered.".to_string(), progression::FARMING, xp))
            }
            Tool::Seeds => {
                let def = self.crops.iter().nth(self.seed_choice).ok_or("There are no seeds.")?.clone();
                if !self.inventory.has(&def.seed_item, 1) {
                    return Err(format!("You have no {} seeds.", def.name));
                }
                self.farm.plant(&self.crops, &map, tile, &def.id, self.calendar.season()).map_err(|e| e.0)?;
                self.inventory.remove(&def.seed_item, 1);
                let xp = progression::xp(&self.skill_db, progression::FARMING, "plant");
                Ok(self.with_xp(format!("Planted {}.", def.name), progression::FARMING, xp))
            }
            Tool::Hand => {
                let Some((item, qty)) = self.farm.ripe_yield(&self.crops, &map, tile) else {
                    // Not ripe or nothing there: harvesting says which.
                    return Err(self.farm.harvest(&self.crops, &map, tile).err().map_or_else(|| "Nothing happened.".to_string(), |e| e.0));
                };
                let qty = qty + progression::harvest_bonus(&self.skill_db, self.skills.level(progression::FARMING));
                let room = self.inventory.room_for(&self.assets.db, &item).map_err(|e| e.to_string())?;
                if room < qty {
                    return Err("Your bag is full.".to_string());
                }
                let days = self
                    .farm
                    .plot(&map, tile)
                    .and_then(|p| p.crop.as_ref())
                    .and_then(|c| self.crops.get(&c.id))
                    .map_or(0, |d| d.days_to_grow);
                self.farm.harvest(&self.crops, &map, tile).map_err(|e| e.0)?;
                self.inventory.add(&self.assets.db, &item, qty).map_err(|e| e.to_string())?;
                let name = self.assets.db.get(&item).map_or(item.clone(), |d| d.name.clone());
                let xp = progression::harvest_xp(&self.skill_db, days);
                let mut message = self.with_xp(format!("Harvested {name} x{qty}."), progression::FARMING, xp);
                if let Some(line) = self.record_quest(ObjectiveKind::Harvest, &item, 1) {
                    message.push_str(&format!("  {line}"));
                }
                Ok(message)
            }
        }
    }
}
