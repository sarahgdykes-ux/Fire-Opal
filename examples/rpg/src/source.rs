//! Where the game's map and data files come from. Normally they are inside
//! the program, so it runs on its own. While developing they are read from
//! the assets folder instead, so edits show up without rebuilding (and the
//! game reloads them while it runs, see `hot_reload.rs`).
//!
//! The assets folder is `FIRE_OPAL_ASSETS` if that is set, otherwise (in debug
//! builds only) `examples/rpg/assets` or `assets` if one is found in the
//! folder the game is started from.

use std::path::PathBuf;
#[cfg(not(test))]
use std::sync::OnceLock;

/// Names the assets folder to read from (also works with release builds).
#[cfg_attr(test, allow(dead_code))]
pub(crate) const ENV_VAR: &str = "FIRE_OPAL_ASSETS";

/// The data files, relative to the assets folder.
pub(crate) const DATA_FILES: [&str; 8] = [
    "data/crops.json",
    "data/enemies.json",
    "data/items.json",
    "data/quests.json",
    "data/recipes.json",
    "data/shops.json",
    "data/skills.json",
    "data/species.json",
];

#[cfg(not(test))]
fn detect() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(ENV_VAR) {
        let dir = PathBuf::from(dir);
        return dir.is_dir().then_some(dir);
    }
    if cfg!(debug_assertions) {
        for candidate in ["examples/rpg/assets", "assets"] {
            let dir = PathBuf::from(candidate);
            if dir.join("village.json").is_file() {
                return Some(dir);
            }
        }
    }
    None
}

// Tests never look at the real folder; each test thread can point at its own.
#[cfg(test)]
thread_local! {
    static OVERRIDE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_root_for_test(root: Option<PathBuf>) {
    OVERRIDE.with(|o| *o.borrow_mut() = root);
}

/// The assets folder to read from, or `None` to use what is inside the program.
pub(crate) fn root() -> Option<PathBuf> {
    #[cfg(test)]
    {
        OVERRIDE.with(|o| o.borrow().clone())
    }
    #[cfg(not(test))]
    {
        static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
        ROOT.get_or_init(detect).clone()
    }
}

/// The text of the file `rel` (like `"data/items.json"`): from the assets
/// folder when there is one (an unreadable file is an error saying which),
/// otherwise the copy inside the program.
pub(crate) fn text(rel: &str, embedded: &'static str) -> Result<String, String> {
    match root() {
        Some(root) => {
            let path = root.join(rel);
            std::fs::read_to_string(&path).map_err(|e| format!("can't read {}: {e}", path.display()))
        }
        None => Ok(embedded.to_string()),
    }
}
