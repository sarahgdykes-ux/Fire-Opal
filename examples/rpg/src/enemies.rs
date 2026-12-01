//! The kinds of enemy: their stats and their pictures (drawn from text art,
//! like the rest of the example's graphics).

use engine::Texture;
use engine_core::{Color, Rect, Vec2};
use engine_graphics::Renderer;
use engine_rpg::Stats;

pub const ART_SIZE: usize = 16;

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
    /// How easily it can be tamed, 0.0 (not at all) to 1.0. Its id is also its species.
    pub tameness: f32,
    /// 16 rows of 16 characters; `.` is empty, the rest are colours (see `colour`).
    pub art: [&'static str; ART_SIZE],
}

impl EnemyKind {
    pub fn stats(&self) -> Stats {
        Stats::new(self.max_hp, self.attack, self.defense, self.speed)
    }
}

pub const SLIME: EnemyKind = EnemyKind {
    id: "slime",
    name: "Slime",
    max_hp: 10,
    attack: 4,
    defense: 0,
    speed: 3,
    xp: 6,
    tameness: 0.7,
    art: [
        "................",
        "................",
        "................",
        "................",
        ".....gggggg.....",
        "....gggggggg....",
        "...gggggggggg...",
        "..ggwwggggwwgg..",
        "..ggwkggggwkgg..",
        ".gggggggggggggg.",
        ".ggggggkkgggggg.",
        ".GGGGGGGGGGGGGG.",
        "...GGGGGGGGGG...",
        "................",
        "................",
        "................",
    ],
};

pub const BAT: EnemyKind = EnemyKind {
    id: "bat",
    name: "Bat",
    max_hp: 8,
    attack: 5,
    defense: 0,
    speed: 8,
    xp: 8,
    tameness: 0.45,
    art: [
        "................",
        "................",
        "................",
        "..p..P....P..p..",
        "..pp.PP..PP.pp..",
        "..pppPPPPPPppp..",
        "..pppPrPPrPppp..",
        "..ppppPPPPpppp..",
        "..pppp.PP.pppp..",
        "..p....PP....p..",
        "................",
        "................",
        "................",
        "................",
        "................",
        "................",
    ],
};

pub const ALL: [&EnemyKind; 2] = [&SLIME, &BAT];

pub fn kind(id: &str) -> Option<&'static EnemyKind> {
    ALL.iter().copied().find(|k| k.id == id)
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
    Some(match c {
        'g' => Color::new(0.35, 0.80, 0.35, 1.0),
        'G' => Color::new(0.20, 0.50, 0.25, 1.0),
        'p' => Color::new(0.55, 0.35, 0.70, 1.0),
        'P' => Color::new(0.35, 0.20, 0.50, 1.0),
        'w' => Color::WHITE,
        'k' => Color::new(0.05, 0.05, 0.08, 1.0),
        'r' => Color::new(0.95, 0.20, 0.20, 1.0),
        _ => return None,
    })
}

/// The kind's picture as a texture, for drawing in the world.
pub fn make_texture(kind: &EnemyKind) -> Texture {
    let mut tex = Texture::new(ART_SIZE as u32, ART_SIZE as u32);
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
        for k in ALL {
            assert_eq!(k.art.len(), ART_SIZE);
            for row in k.art.iter() {
                assert_eq!(row.chars().count(), ART_SIZE, "{}", k.id);
                assert!(row.chars().all(|c| c == '.' || colour(c).is_some()), "{}: unknown colour in {row}", k.id);
            }
            assert!(k.art.iter().any(|r| r.chars().any(|c| c != '.')), "{} is invisible", k.id);
            assert!(k.max_hp > 0 && k.attack > 0 && k.speed > 0 && k.xp > 0, "{}", k.id);
            assert_eq!(kind(k.id).unwrap().name, k.name);
        }
        let mut ids: Vec<_> = ALL.iter().map(|k| k.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ALL.len(), "ids are unique");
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
        for k in ALL {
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
}
