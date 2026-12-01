//! Top-down RPG starter: four-way walking with directional animation, tile
//! and tree collision, a following camera, and Y-sorting so the player walks
//! behind and in front of trees.

use engine::{
    AnimationPlayMode, Animator, Engine, Game, InputAction, Sprite, SpriteSheet, Texture,
    TileLayer, TileMap, Tileset,
};
use engine_core::{Color, Rect, Vec2};
use engine_rpg::{y_sort, Direction, TopDownMover};

const TILE: f32 = 32.0; // world units per tile (16px art drawn at 2x)
const MAP_W: u32 = 40;
const MAP_H: u32 = 30;
const WALK_SPEED: f32 = 140.0;
const PLAYER_BOX: f32 = 20.0; // collision box is a square around the body centre
const FEET_OFFSET: f32 = PLAYER_BOX / 2.0; // box centre to the ground contact point

// Tile ids: 1 = grass, 2 = path, 3 = stone wall (solid), 4 = water (solid).
const GRASS: u32 = 1;
const PATH: u32 = 2;
const STONE: u32 = 3;
const WATER: u32 = 4;

// Trees stand on these tiles (the sprite's feet are at the tile's bottom edge).
const TREES: [(i32, i32); 9] = [
    (6, 6), (7, 9), (12, 4), (30, 14), (33, 18), (24, 22), (9, 21), (14, 24), (36, 8),
];

fn noise(x: u32, y: u32, seed: u32) -> u32 {
    (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ seed.wrapping_mul(83_492_791)) % 100
}

fn shade(r: f32, g: f32, b: f32, s: f32) -> Color {
    Color::new((r * s).min(1.0), (g * s).min(1.0), (b * s).min(1.0), 1.0)
}

fn make_tileset() -> Tileset {
    let mut atlas = Texture::new(64, 16);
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
        }
    }
    Tileset::new(atlas, 16, 16).with_solid(&[STONE, WATER])
}

fn build_map() -> TileMap {
    let mut ground = TileLayer::new("ground", MAP_W, MAP_H).expect("valid size");
    for y in 0..MAP_H as i32 {
        for x in 0..MAP_W as i32 {
            let border = x == 0 || y == 0 || x == MAP_W as i32 - 1 || y == MAP_H as i32 - 1;
            let pond = (25..31).contains(&x) && (5..10).contains(&y);
            let path = (x - 20).abs() <= 1 || (y - 15).abs() <= 1;
            ground.set(x, y, if border { STONE } else if pond { WATER } else if path { PATH } else { GRASS });
        }
    }
    let mut map = TileMap::new(make_tileset(), Vec2::new(TILE, TILE), MAP_W, MAP_H);
    map.add_layer(ground).expect("layer matches map size");
    map
}

// ---------------------------------------------------------------------------
// Character art: a 12-frame sheet of 16x16 frames drawn in code. Frame index =
// direction * 3 + pose, with directions in `Direction::ALL` order (down, up,
// left, right) and poses 0 = standing, 1 and 2 = the two walking steps.
// ---------------------------------------------------------------------------

const FRAME: u32 = 16;

fn dir_index(dir: Direction) -> usize {
    Direction::ALL.iter().position(|d| *d == dir).expect("every direction is in ALL")
}

fn fill(tex: &mut Texture, frame: usize, x: i32, y: i32, w: i32, h: i32, color: Color) {
    for yy in y..y + h {
        for xx in x..x + w {
            if (0..FRAME as i32).contains(&xx) && (0..FRAME as i32).contains(&yy) {
                tex.set_pixel(frame as u32 * FRAME + xx as u32, yy as u32, color);
            }
        }
    }
}

fn draw_character_frame(tex: &mut Texture, dir: Direction, pose: usize) {
    let frame = dir_index(dir) * 3 + pose;
    let skin = Color::new(0.96, 0.76, 0.60, 1.0);
    let hair = Color::new(0.35, 0.20, 0.10, 1.0);
    let shirt = Color::new(0.85, 0.20, 0.20, 1.0);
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

fn make_player_sheet() -> SpriteSheet {
    let mut tex = Texture::new(FRAME * 12, FRAME);
    for dir in Direction::ALL {
        for pose in 0..3 {
            draw_character_frame(&mut tex, dir, pose);
        }
    }
    SpriteSheet::new(tex, FRAME, FRAME)
}

fn make_player_animator(sheet: &SpriteSheet) -> Animator {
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

fn make_tree_texture() -> Texture {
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

struct RpgGame {
    map: TileMap,
    pos: Vec2,      // centre of the player's collision box
    prev_pos: Vec2, // position before the last fixed step, for smooth rendering
    input: Vec2,
    mover: TopDownMover,
    sprite: Sprite,
    animator: Animator,
    trees: Vec<Sprite>,
    trunks: Vec<Rect>, // tree trunks block movement; the foliage does not
    camera_ready: bool,
}

impl RpgGame {
    fn new() -> Self {
        let sheet = make_player_sheet();
        let sprite = sheet
            .sprite(0)
            .expect("frame 0 exists")
            .with_pivot(Vec2::new(0.5, 1.0)) // bottom-centre: position is the feet
            .with_scale(Vec2::new(2.0, 2.0));

        let tree_tex = std::sync::Arc::new(make_tree_texture());
        let mut trees = Vec::new();
        let mut trunks = Vec::new();
        for (tx, ty) in TREES {
            let feet = Vec2::new((tx as f32 + 0.5) * TILE, (ty as f32 + 1.0) * TILE);
            trees.push(
                Sprite::new(tree_tex.clone())
                    .with_pivot(Vec2::new(0.5, 1.0))
                    .with_scale(Vec2::new(2.0, 2.0))
                    .with_position(feet),
            );
            trunks.push(Rect::from_center(Vec2::new(feet.x, feet.y - 8.0), Vec2::new(14.0, 16.0)));
        }

        let pos = Vec2::new(20.5 * TILE, 15.5 * TILE);
        Self {
            map: build_map(),
            pos,
            prev_pos: pos,
            input: Vec2::ZERO,
            mover: TopDownMover::new(WALK_SPEED),
            sprite,
            animator: make_player_animator(&sheet),
            trees,
            trunks,
            camera_ready: false,
        }
    }

    fn player_rect_at(center: Vec2) -> Rect {
        Rect::from_center(center, Vec2::new(PLAYER_BOX, PLAYER_BOX))
    }

    fn hits_trunk(&self, rect: Rect) -> bool {
        self.trunks.iter().any(|t| t.intersects(rect))
    }

    /// Advances the player by one fixed step of `dt` seconds. Each axis is
    /// resolved on its own so the player slides along walls and trunks.
    fn step(&mut self, dt: f32) {
        self.prev_pos = self.pos;
        let motion = self.mover.steer(self.input) * dt;

        let mut rect = Self::player_rect_at(self.pos);
        for part in [Vec2::new(motion.x, 0.0), Vec2::new(0.0, motion.y)] {
            let moved = self.map.move_rect(rect, part).rect;
            if !self.hits_trunk(moved) {
                rect = moved;
            }
        }

        let new_pos = rect.center();
        self.mover.report_motion(new_pos - self.pos);
        self.pos = new_pos;
    }

    fn render_pos(&self, alpha: f32) -> Vec2 {
        let alpha = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 1.0 };
        self.prev_pos.lerp(self.pos, alpha)
    }

    fn animate(&mut self, dt: f32, alpha: f32) {
        self.animator.play(self.mover.clip());
        self.animator.update(dt);
        self.animator.apply(&mut self.sprite);
        let p = self.render_pos(alpha);
        self.sprite.position = Vec2::new(p.x, p.y + FEET_OFFSET); // feet
    }
}

impl Game for RpgGame {
    fn fixed_update(&mut self, _engine: &mut Engine, dt: f32) {
        self.step(dt);
    }

    fn update(&mut self, engine: &mut Engine) {
        let keyboard = engine.keyboard();
        let input_map = engine.input_map();
        let mouse = engine.mouse();
        let mut input = Vec2::ZERO;
        if input_map.is_action_pressed(InputAction::MoveLeft, keyboard, mouse) {
            input.x -= 1.0;
        }
        if input_map.is_action_pressed(InputAction::MoveRight, keyboard, mouse) {
            input.x += 1.0;
        }
        if input_map.is_action_pressed(InputAction::MoveUp, keyboard, mouse) {
            input.y -= 1.0;
        }
        if input_map.is_action_pressed(InputAction::MoveDown, keyboard, mouse) {
            input.y += 1.0;
        }
        self.input = input;

        let dt = engine.delta_time();
        let alpha = engine.alpha();
        self.animate(dt, alpha);

        let target = self.render_pos(alpha);
        let bounds = self.map.world_bounds();
        let camera = engine.camera_mut();
        if !self.camera_ready {
            camera.set_position(target); // start on the player, not the origin
            self.camera_ready = true;
        } else {
            camera.follow_smooth(target, 8.0, dt);
        }
        camera.clamp_to(bounds);
    }

    fn render(&mut self, engine: &mut Engine) {
        if let Some((camera, renderer)) = engine.camera_and_renderer() {
            renderer.set_clear_color(Color::new(0.08, 0.10, 0.08, 1.0));
            renderer.clear();
            self.map.render(renderer, camera);

            // Trees and the player share one list sorted by feet, so lower
            // things draw in front of higher ones.
            let mut drawables: Vec<&Sprite> = self.trees.iter().collect();
            drawables.push(&self.sprite);
            y_sort(&mut drawables, |s| s.position.y);
            for sprite in drawables {
                renderer.draw_sprite(camera, sprite);
            }

            let y = renderer.height() as i32 - 18;
            renderer.draw_text(10, y, "WASD: walk", Color::WHITE, 1);
        }
    }
}

fn main() {
    engine::run(RpgGame::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(game: &mut RpgGame, input: Vec2, steps: usize) {
        game.input = input;
        for _ in 0..steps {
            game.step(1.0 / 60.0);
        }
    }

    #[test]
    fn spawn_is_free() {
        let game = RpgGame::new();
        let rect = RpgGame::player_rect_at(game.pos);
        assert!(!game.map.overlaps_solid(rect));
        assert!(!game.hits_trunk(rect));
    }

    #[test]
    fn trees_are_not_on_solid_ground_or_the_spawn() {
        let game = RpgGame::new();
        for (tx, ty) in TREES {
            assert!(!game.map.is_solid_tile(tx, ty), "tree at ({tx}, {ty}) is in a wall");
        }
        for trunk in &game.trunks {
            assert!(!trunk.intersects(RpgGame::player_rect_at(game.pos)));
        }
    }

    #[test]
    fn walking_moves_and_faces_the_right_way() {
        let mut game = RpgGame::new();
        let start = game.pos;
        settle(&mut game, Vec2::new(1.0, 0.0), 30);
        assert!(game.pos.x > start.x);
        assert_eq!(game.mover.facing(), Direction::Right);
        assert_eq!(game.mover.clip(), "walk_right");
    }

    #[test]
    fn diagonal_is_no_faster_than_straight() {
        let mut a = RpgGame::new();
        let mut b = RpgGame::new();
        settle(&mut a, Vec2::new(1.0, 0.0), 20);
        settle(&mut b, Vec2::new(1.0, 1.0), 20);
        let da = a.pos.distance(a.prev_pos);
        let db = b.pos.distance(b.prev_pos);
        assert!((da - db).abs() < 0.01, "{da} vs {db}");
    }

    #[test]
    fn the_border_wall_holds_the_player_and_shows_idle() {
        let mut game = RpgGame::new();
        settle(&mut game, Vec2::new(0.0, -1.0), 600); // walk up for 10 seconds
        assert!(!game.map.overlaps_solid(RpgGame::player_rect_at(game.pos)));
        assert!(game.pos.y > TILE, "should stop at the wall, not pass it");
        assert_eq!(game.mover.clip(), "idle_up");
    }

    #[test]
    fn tree_trunks_block_the_player() {
        let mut game = RpgGame::new();
        let (tx, ty) = TREES[3]; // (30, 14): on the open grass east of the path
        let trunk = game.trunks[3];
        game.pos = Vec2::new((tx as f32 - 3.0) * TILE, trunk.center().y);
        game.prev_pos = game.pos;
        settle(&mut game, Vec2::new(1.0, 0.0), 300);
        assert!(!game.hits_trunk(RpgGame::player_rect_at(game.pos)));
        assert!(game.pos.x < trunk.center().x, "walked through the trunk at row {ty}");
    }

    #[test]
    fn every_clip_the_mover_can_ask_for_exists() {
        for dir in Direction::ALL {
            for walking in [false, true] {
                let mut m = TopDownMover::new(1.0).with_facing(dir);
                m.report_motion(if walking { Vec2::new(1.0, 0.0) } else { Vec2::ZERO });
                let mut animator = make_player_animator(&make_player_sheet());
                assert!(animator.play(m.clip()), "missing clip {}", m.clip());
                assert_eq!(animator.current_name(), Some(m.clip()));
            }
        }
    }
}
