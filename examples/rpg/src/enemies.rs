//! The kinds of enemy: their stats and their pictures. Both come from
//! `assets/data/enemies.json` (the pictures are text art, like the rest of
//! the example's graphics). How easily one can be tamed comes from the
//! species of the same id in `species.json`; enemies without a species
//! can't be tamed.

use std::sync::RwLock;

use engine::Texture;
use engine_core::{Color, Rect, Vec2};
use engine_graphics::Renderer;
use engine_rpg::Stats;

#[derive(Debug)]
pub struct EnemyKind {
    pub id: &'static str,
    pub name: &'static str,
    pub max_hp: u32,
    pub attack: u32,
    pub defense: u32,
    pub speed: u32,
    /// XP awarded for defeating one.
    pub xp: u32,
    /// How easily it can be tamed, 0.0 (not at all) to 1.0. Taken from the species with the same id.
    pub tameness: f32,
    /// Square rows of text; `.` is empty, the rest are palette colours (see `colour`).
    pub art: Vec<&'static str>,
}

impl EnemyKind {
    pub fn stats(&self) -> Stats {
        Stats::new(self.max_hp, self.attack, self.defense, self.speed)
    }
}

struct Registry {
    kinds: Vec<EnemyKind>,
    palette: Vec<(char, Color)>,
}

/// Reads the enemy data (once, then again whenever [`replace`] is called).
/// A broken data file stops the game at startup with a message saying where.
fn registry() -> &'static Registry {
    if let Some(current) = *REGISTRY.read().unwrap_or_else(|e| e.into_inner()) {
        return current;
    }
    let loaded: &'static Registry = Box::leak(Box::new(try_registry().unwrap_or_else(|e| panic!("{e}"))));
    let mut slot = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    // Someone may have filled it in the meantime; keep theirs.
    *slot.get_or_insert(loaded)
}

/// The kinds currently in use. Old ones stay valid after a reload (they are
/// never freed), so anything still holding one keeps working.
static REGISTRY: RwLock<Option<&'static Registry>> = RwLock::new(None);

fn try_registry() -> Result<Registry, String> {
    let text = crate::source::text("data/enemies.json", include_str!("../assets/data/enemies.json"))?;
    let data = engine_rpg::parse_enemies(&text).map_err(|e| e.to_string())?;
    let items = crate::items::try_item_db()?;
    let species = crate::creatures::try_species_db(&items)?;
    let leak = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    let kinds = data
        .enemies
        .iter()
        .map(|e| EnemyKind {
            id: leak(&e.id),
            name: leak(&e.name),
            max_hp: e.max_hp,
            attack: e.attack,
            defense: e.defense,
            speed: e.speed,
            xp: e.xp,
            tameness: species.get(&e.id).map_or(0.0, |s| s.tameness),
            art: e.art.iter().map(|row| leak(row)).collect(),
        })
        .collect();
    let palette = data.palette.iter().map(|&(c, [r, g, b])| (c, Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0))).collect();
    Ok(Registry { kinds, palette })
}

/// What [`replace`] swapped out, for [`restore`].
pub struct Previous(&'static Registry);

/// Reads `enemies.json` again and uses it from now on. Fails, changing
/// nothing, if the file is broken.
pub fn replace() -> Result<Previous, String> {
    let new: &'static Registry = Box::leak(Box::new(try_registry()?));
    let old = registry();
    *REGISTRY.write().unwrap_or_else(|e| e.into_inner()) = Some(new);
    Ok(Previous(old))
}

/// Puts back what [`replace`] swapped out.
pub fn restore(previous: Previous) {
    *REGISTRY.write().unwrap_or_else(|e| e.into_inner()) = Some(previous.0);
}

/// Every kind of enemy, in the order of the data file.
pub fn all() -> &'static [EnemyKind] {
    &registry().kinds
}

/// Width and height of every enemy's art in art pixels.
pub fn art_size() -> usize {
    all().first().map_or(0, |k| k.art.len())
}

pub fn kind(id: &str) -> Option<&'static EnemyKind> {
    all().iter().find(|k| k.id == id)
}

#[cfg(test)]
pub fn slime() -> &'static EnemyKind {
    kind("slime").expect("enemies.json defines 'slime'")
}

#[cfg(test)]
pub fn bat() -> &'static EnemyKind {
    kind("bat").expect("enemies.json defines 'bat'")
}

/// Splits a map's `kinds` property ("slime,bat") into kinds, 1 to
/// `engine_rpg::combat::MAX_ENEMIES` of them.
pub fn parse_kinds(text: &str) -> Result<Vec<&'static EnemyKind>, String> {
    let mut kinds = Vec::new();
    for id in text.split(',').map(str::trim) {
        kinds.push(kind(id).ok_or_else(|| format!("unknown enemy kind '{id}'"))?);
    }
    if kinds.is_empty() || kinds.len() > engine_rpg::combat::MAX_ENEMIES {
        return Err(format!("a group needs 1 to {} enemies", engine_rpg::combat::MAX_ENEMIES));
    }
    Ok(kinds)
}

fn colour(c: char) -> Option<Color> {
    registry().palette.iter().find(|(k, _)| *k == c).map(|(_, colour)| *colour)
}

/// The kind's picture as a texture, for drawing in the world.
pub fn make_texture(kind: &EnemyKind) -> Texture {
    let size = kind.art.len() as u32;
    let mut tex = Texture::new(size, size);
    for (y, row) in kind.art.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            if let Some(color) = colour(c) {
                tex.set_pixel(x as u32, y as u32, color);
            }
        }
    }
    tex
}

/// Draws the picture straight onto the screen with its top-left at `(x, y)`,
/// each art pixel `scale` screen pixels wide (used by the battle screen).
pub fn draw(renderer: &mut Renderer, kind: &EnemyKind, x: f32, y: f32, scale: f32) {
    for (row_i, row) in kind.art.iter().enumerate() {
        for (col_i, c) in row.chars().enumerate() {
            if let Some(color) = colour(c) {
                let min = Vec2::new(x + col_i as f32 * scale, y + row_i as f32 * scale);
                renderer.fill_rect(Rect::from_min_size(min, Vec2::splat(scale)), color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_square_art_and_sane_stats() {
        for k in all() {
            assert_eq!(k.art.len(), art_size());
            for row in k.art.iter() {
                assert_eq!(row.chars().count(), art_size(), "{}", k.id);
                assert!(row.chars().all(|c| c == '.' || colour(c).is_some()), "{}: unknown colour in {row}", k.id);
            }
            assert!(k.art.iter().any(|r| r.chars().any(|c| c != '.')), "{} is invisible", k.id);
            assert!(k.max_hp > 0 && k.attack > 0 && k.speed > 0 && k.xp > 0, "{}", k.id);
            assert_eq!(kind(k.id).unwrap().name, k.name);
        }
        let mut ids: Vec<_> = all().iter().map(|k| k.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all().len(), "ids are unique");
    }

    #[test]
    fn kinds_are_parsed_from_a_comma_list() {
        let k = parse_kinds("slime, bat,slime").unwrap();
        assert_eq!(k.iter().map(|k| k.id).collect::<Vec<_>>(), ["slime", "bat", "slime"]);
        assert!(parse_kinds("dragon").unwrap_err().contains("dragon"));
        assert!(parse_kinds("").is_err());
        assert!(parse_kinds("slime,slime,slime,slime,slime").is_err());
    }

    #[test]
    fn a_level_one_hero_beats_each_kind_nearly_always() {
        use engine_rpg::{Action, Battle, Hero, Outcome, Rng};
        for k in all().iter().filter(|k| k.id != "golem") {
            let mut wins = 0;
            for seed in 0..200 {
                let hero = Hero::new("Hero");
                let mut b = Battle::new("Hero", hero.stats(), vec![(k.name.to_string(), k.stats(), k.xp)], Rng::new(seed)).unwrap();
                while b.outcome().is_none() {
                    b.submit(Action::Attack { target: 0 }).unwrap();
                }
                wins += matches!(b.outcome(), Some(Outcome::Victory { .. })) as u32;
            }
            assert!(wins >= 190, "{}: only {wins}/200 wins", k.id);
        }
    }

    #[test]
    fn the_golem_is_a_boss_that_needs_gear_and_levels() {
        use engine_rpg::{Action, Battle, Bonus, Hero, Outcome, Rng};
        let golem = kind("golem").expect("the golem exists");
        for k in all().iter().filter(|k| k.id != "golem") {
            assert!(golem.stats().max_hp > k.stats().max_hp && golem.xp > k.xp, "{} should be weaker than the golem", k.id);
        }
        // Plain attacks only: a hero in the shop's best gear, at a few different experience levels.
        let wins = |xp: u32, gear: bool| {
            (0..200)
                .filter(|&seed| {
                    let mut hero = Hero::new("Hero");
                    hero.gain_xp(xp);
                    if gear {
                        hero.set_bonus(Bonus { max_hp: 10, attack: 7, defense: 6, speed: 0 });
                    }
                    hero.restore_full();
                    let mut b = Battle::new("Hero", hero.stats(), vec![(golem.name.to_string(), golem.stats(), golem.xp)], Rng::new(seed)).unwrap();
                    while b.outcome().is_none() {
                        b.submit(Action::Attack { target: 0 }).unwrap();
                    }
                    matches!(b.outcome(), Some(Outcome::Victory { .. }))
                })
                .count()
        };
        assert!(wins(0, false) < 10, "a bare level-1 hero should not beat the golem");
        assert!(wins(0, true) < 40, "gear alone is not enough");
        assert!(wins(200, true) >= 190, "a levelled hero in good gear wins even with plain attacks");
    }
}
