//! The game's pictures, drawn in code: tiles, characters and trees.

use super::*;

pub(crate) fn noise(x: u32, y: u32, seed: u32) -> u32 {
    (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ seed.wrapping_mul(83_492_791)) % 100
}

pub(crate) fn shade(r: f32, g: f32, b: f32, s: f32) -> Color {
    Color::new((r * s).min(1.0), (g * s).min(1.0), (b * s).min(1.0), 1.0)
}

pub(crate) fn make_tileset() -> Tileset {
    let mut atlas = Texture::new(80, 16);
    for y in 0..16 {
        for x in 0..16 {
            let n = noise(x, y, 1);
            let g = if n < 15 { 0.85 } else if n > 88 { 1.12 } else { 1.0 };
            atlas.set_pixel(x, y, shade(0.30, 0.65, 0.28, g));

            let n = noise(x, y, 2);
            let d = if n < 20 { 0.88 } else { 1.0 };
            atlas.set_pixel(16 + x, y, shade(0.72, 0.60, 0.40, d));

            let offset = if (y / 8) % 2 == 1 { 4 } else { 0 };
            let stone = if y % 8 == 0 || (x + offset) % 8 == 0 {
                shade(0.55, 0.55, 0.58, 1.0)
            } else {
                shade(0.42, 0.42, 0.46, 0.95 + noise(x, y, 3) as f32 / 800.0)
            };
            atlas.set_pixel(32 + x, y, stone);

            let wave = if (x + y * 2) % 7 == 0 { 1.15 } else { 1.0 };
            atlas.set_pixel(48 + x, y, shade(0.20, 0.45, 0.80, wave));

            let plank = if x % 8 == 0 { 0.8 } else { 1.0 } * if noise(x, y, 4) < 12 { 0.92 } else { 1.0 };
            atlas.set_pixel(64 + x, y, shade(0.62, 0.42, 0.22, plank));
        }
    }
    Tileset::new(atlas, 16, 16) // which tiles are solid comes from the map file
}

// ---------------------------------------------------------------------------
// Character art: a 12-frame sheet of 16x16 frames drawn in code. Frame index =
// direction * 3 + pose, with directions in `Direction::ALL` order (down, up,
// left, right) and poses 0 = standing, 1 and 2 = the two walking steps.
// ---------------------------------------------------------------------------

pub(crate) const FRAME: u32 = 16;

pub(crate) fn dir_index(dir: Direction) -> usize {
    Direction::ALL.iter().position(|d| *d == dir).expect("every direction is in ALL")
}

pub(crate) fn fill(tex: &mut Texture, frame: usize, x: i32, y: i32, w: i32, h: i32, color: Color) {
    for yy in y..y + h {
        for xx in x..x + w {
            if (0..FRAME as i32).contains(&xx) && (0..FRAME as i32).contains(&yy) {
                tex.set_pixel(frame as u32 * FRAME + xx as u32, yy as u32, color);
            }
        }
    }
}

pub(crate) fn draw_character_frame(tex: &mut Texture, dir: Direction, pose: usize, shirt: Color) {
    let frame = dir_index(dir) * 3 + pose;
    let skin = Color::new(0.96, 0.76, 0.60, 1.0);
    let hair = Color::new(0.35, 0.20, 0.10, 1.0);
    let pants = Color::new(0.20, 0.30, 0.70, 1.0);
    let shoes = Color::new(0.15, 0.10, 0.10, 1.0);

    // In a walking pose one leg is lifted a pixel.
    let (lift_a, lift_b) = match pose {
        1 => (1, 0),
        2 => (0, 1),
        _ => (0, 0),
    };

    // Legs and shoes (the feet end on the bottom row).
    let (ax, bx, leg_w) = match dir {
        Direction::Left | Direction::Right => (5, 8, 3),
        _ => (5, 9, 3),
    };
    fill(tex, frame, ax, 10, leg_w, 4 - lift_a, pants);
    fill(tex, frame, bx, 10, leg_w, 4 - lift_b, pants);
    fill(tex, frame, ax, 14 - lift_a, leg_w, 2 - 0, shoes);
    fill(tex, frame, bx, 14 - lift_b, leg_w, 2 - 0, shoes);
    // Torso and head.
    fill(tex, frame, 4, 6, 8, 5, shirt);
    fill(tex, frame, 5, 1, 6, 6, skin);
    match dir {
        Direction::Down => {
            fill(tex, frame, 5, 1, 6, 2, hair);
            fill(tex, frame, 6, 4, 1, 1, Color::BLACK);
            fill(tex, frame, 9, 4, 1, 1, Color::BLACK);
        }
        Direction::Up => fill(tex, frame, 5, 1, 6, 5, hair), // back of the head
        Direction::Left => {
            fill(tex, frame, 5, 1, 6, 2, hair);
            fill(tex, frame, 8, 1, 3, 4, hair);
            fill(tex, frame, 5, 4, 1, 1, Color::BLACK);
        }
        Direction::Right => {
            fill(tex, frame, 5, 1, 6, 2, hair);
            fill(tex, frame, 5, 1, 3, 4, hair);
            fill(tex, frame, 10, 4, 1, 1, Color::BLACK);
        }
    }
}

pub(crate) const PLAYER_SHIRT: Color = Color { r: 0.85, g: 0.20, b: 0.20, a: 1.0 };

pub(crate) const NPC_SHIRT: Color = Color { r: 0.25, g: 0.60, b: 0.35, a: 1.0 };

pub(crate) fn make_character_sheet(shirt: Color) -> SpriteSheet {
    let mut tex = Texture::new(FRAME * 12, FRAME);
    for dir in Direction::ALL {
        for pose in 0..3 {
            draw_character_frame(&mut tex, dir, pose, shirt);
        }
    }
    SpriteSheet::new(tex, FRAME, FRAME)
}

pub(crate) fn make_player_animator(sheet: &SpriteSheet) -> Animator {
    let mut animator = Animator::new();
    for dir in Direction::ALL {
        let base = dir_index(dir) * 3;
        // Static strings keep `TopDownMover::clip` allocation-free, so the names are spelled out.
        let (idle, walk) = match dir {
            Direction::Down => ("idle_down", "walk_down"),
            Direction::Up => ("idle_up", "walk_up"),
            Direction::Left => ("idle_left", "walk_left"),
            Direction::Right => ("idle_right", "walk_right"),
        };
        animator
            .add(idle, sheet.animation([base], 1.0, AnimationPlayMode::Loop))
            .add(walk, sheet.animation([base + 1, base, base + 2, base], 8.0, AnimationPlayMode::Loop));
    }
    animator.play("idle_down");
    animator
}

pub(crate) fn make_tree_texture() -> Texture {
    let mut tex = Texture::new(16, 24);
    for y in 0..24u32 {
        for x in 0..16u32 {
            let (dx, dy) = (x as f32 - 7.5, y as f32 - 8.0);
            if dx * dx + dy * dy <= 49.0 {
                let s = if noise(x, y, 5) < 25 { 0.8 } else { 1.0 };
                tex.set_pixel(x, y, shade(0.15, 0.50, 0.18, s));
            } else if (6..10).contains(&x) && y >= 15 {
                tex.set_pixel(x, y, shade(0.45, 0.30, 0.15, 1.0));
            }
        }
    }
    tex
}
