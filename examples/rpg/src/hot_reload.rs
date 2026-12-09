//! Reloading maps and data files while the game runs, so edits to
//! `assets/*.json` and `assets/data/*.json` show up without restarting.
//! Only active when the files are read from disk (see `source.rs`).
//!
//! A file with a mistake never replaces what is loaded: the game keeps going
//! with the old data and shows what is wrong.

use super::*;

/// Seconds between looks at the files.
pub(crate) const WATCH_INTERVAL: f32 = 0.5;

/// Every file worth watching, relative to the assets folder.
pub(crate) fn watched_files() -> Vec<String> {
    MAPS.iter().map(|(name, _)| format!("{name}.json")).chain(source::DATA_FILES.iter().map(|f| f.to_string())).collect()
}

/// A watcher over the assets folder, or `None` when the files come from inside the program.
pub(crate) fn make_watcher() -> Option<FileWatcher> {
    let root = source::root()?;
    Some(FileWatcher::new(watched_files().into_iter().map(|rel| {
        let path = root.join(&rel);
        (rel, path)
    })))
}

/// A short form of an error for the on-screen message.
fn brief(error: &str) -> String {
    let line = error.lines().next().unwrap_or("").trim();
    if line.chars().count() > 70 {
        format!("{}...", line.chars().take(67).collect::<String>())
    } else {
        line.to_string()
    }
}

impl RpgGame {
    /// Looks at the files every [`WATCH_INTERVAL`] seconds and reloads what
    /// changed (waiting until a battle is over).
    pub(crate) fn poll_assets(&mut self, dt: f32) {
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };
        self.watch_timer += dt;
        if self.watch_timer >= WATCH_INTERVAL {
            self.watch_timer = 0.0;
            for name in watcher.poll() {
                if !self.pending_reload.contains(&name) {
                    self.pending_reload.push(name);
                }
            }
        }
        if self.battle.is_none() && !self.pending_reload.is_empty() {
            let changed = std::mem::take(&mut self.pending_reload);
            self.apply_changes(&changed);
        }
    }

    /// Reloads what the changed files (named relative to the assets folder)
    /// affect and says how it went. A map that isn't the current one is read
    /// afresh whenever the player next enters it, so it needs nothing now.
    pub(crate) fn apply_changes(&mut self, changed: &[String]) {
        let data = changed.iter().any(|c| c.starts_with("data/"));
        let current_map = format!("{}.json", self.area.name);
        let map = changed.iter().any(|c| *c == current_map);
        let outcome = if data {
            self.reload_data().map(|()| "Data reloaded".to_string())
        } else if map {
            self.reload_area().map(|()| format!("Map {} reloaded", self.area.name))
        } else {
            return;
        };
        match outcome {
            Ok(message) => self.show_toast(message),
            Err(e) => {
                eprintln!("fire-opal: reload failed: {e}");
                self.show_toast(format!("Reload failed: {}", brief(&e)));
            }
        }
    }

    /// Reads the current map's file again, keeping the player where they are
    /// and what they have done (items taken, enemies beaten, doors opened).
    pub(crate) fn reload_area(&mut self) -> Result<(), String> {
        let area = load_area(&self.area.name, &self.assets, &self.picked, &self.defeated, &self.opened)?;
        self.area = area;
        self.prompt_npc = None;
        self.prompt_bed = false;
        self.prompt_barn = false;
        self.prompt_chest = false;
        self.prompt_station = false;
        Ok(())
    }

    /// Reads every data file again. All or nothing: if any of them is broken
    /// the game keeps all the old data and says which file is wrong.
    pub(crate) fn reload_data(&mut self) -> Result<(), String> {
        let items = items::try_item_db()?;
        let species = creatures::try_species_db(&items)?;
        let crops = farming::try_crop_db()?;
        let skill_db = progression::try_skill_db()?;
        shops::try_shop_db(&items)?;
        // The enemy kinds are shared by everything, so put the new ones in
        // place for the checks that follow and take them back out on failure.
        let previous = enemies::replace()?;
        let assets = match Assets::try_load() {
            Ok(assets) => assets,
            Err(e) => {
                enemies::restore(previous);
                return Err(e);
            }
        };
        self.assets = assets;
        self.crops = crops;
        self.skill_db = skill_db;
        self.species = species;
        // Enemies on the map hold the old kinds, so build the map again.
        self.reload_area()
    }
}
