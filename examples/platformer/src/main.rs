use engine::{
    AnimationPlayMode, Animator, Button, Engine, Game, InputAction, Label, Panel, Sprite,
    SpriteSheet, Texture, TileLayer, TileMap, Tileset, UIElementId,
};
use engine_core::{Color, Rect, Vec2};

const TILE: f32 = 32.0; // world units per tile (the art is 16px, so it is drawn at 2x)
const PLAYER_W: f32 = 24.0;
const PLAYER_H: f32 = 32.0;
const GRAVITY: f32 = 800.0;
const MOVE_SPEED: f32 = 200.0;
const JUMP_SPEED: f32 = -400.0;
const SKY: Color = Color { r: 0.45, g: 0.70, b: 0.95, a: 1.0 };

// G = grass, D = dirt, B = brick, . = empty (all of G, D and B are solid).
const LEVEL: [&str; 20] = [
    "............................................................",
    "............................................................",
    "............................................................",
    "............................................................",
    "............................................................",
    "............................................................",
    "............................................................",
    "............................................................",
    "............................................................",
    "............................................................",
    "......................................................BBB...",
    "......................................................BBB...",
    "............................................BBBBBBB...BBB...",
    "....................BBBBBB.................BB.........BBB...",
    "......BBBB................................BBB.........BBB...",
    "...............BBB..........BBBBBBB......BBBB.........BBB...",
    "........................................BBBBB.........BBB...",
    "GGGGGGGGGGGG..GGGGGGGGGGGGGGGG...GGGGGGGGGGGGGGGGGGGGGGGGGGG",
    "DDDDDDDDDDDD..DDDDDDDDDDDDDDDD...DDDDDDDDDDDDDDDDDDDDDDDDDDD",
    "DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD"
];

// ---------------------------------------------------------------------------
// Tile art. A real game would load a PNG with `Tileset::from_png("tiles.png", 16, 16)`;
// here the four 16x16 tiles are drawn in code so the example needs no asset files.
// Tile ids: 1 = grass, 2 = dirt, 3 = brick, 4 = flower (decoration, not solid).
// ---------------------------------------------------------------------------

fn noise(x: u32, y: u32, seed: u32) -> u32 {
    (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ seed.wrapping_mul(83_492_791)) % 100
}

fn rgb(r: f32, g: f32, b: f32, shade: f32) -> Color {
    Color::new((r * shade).min(1.0), (g * shade).min(1.0), (b * shade).min(1.0), 1.0)
}

fn dirt_pixel(x: u32, y: u32) -> Color {
    let n = noise(x, y, 2);
    let shade = if n < 12 { 0.78 } else if n > 90 { 1.15 } else { 1.0 };
    rgb(0.55, 0.38, 0.22, shade)
}

fn grass_pixel(x: u32, y: u32) -> Color {
    if y < 4 {
        let shade = if y == 3 { 0.75 } else if noise(x, y, 1) < 20 { 0.9 } else { 1.0 };
        rgb(0.30, 0.70, 0.25, shade)
    } else {
        dirt_pixel(x, y)
    }
}

fn brick_pixel(x: u32, y: u32) -> Color {
    let offset = if (y / 8) % 2 == 1 { 4 } else { 0 };
    if y % 8 == 0 || (x + offset) % 8 == 0 {
        rgb(0.75, 0.72, 0.68, 1.0) // mortar
    } else {
        let shade = 0.92 + noise(x, y, 3) as f32 / 600.0;
        rgb(0.70, 0.30, 0.25, shade)
    }
}

fn flower_pixel(x: u32, y: u32) -> Color {
    let (dx, dy) = (x as f32 - 7.5, y as f32 - 5.5);
    let dist2 = dx * dx + dy * dy;
    if dist2 <= 1.5 {
        Color::new(1.0, 0.85, 0.2, 1.0) // centre
    } else if dist2 <= 9.0 {
        Color::new(0.95, 0.45, 0.65, 1.0) // petals
    } else if (7..9).contains(&x) && y >= 8 {
        Color::new(0.2, 0.6, 0.2, 1.0) // stem
    } else {
        Color::TRANSPARENT
    }
}

fn make_tileset() -> Tileset {
    let mut atlas = Texture::new(64, 16);
    for y in 0..16 {
        for x in 0..16 {
            atlas.set_pixel(x, y, grass_pixel(x, y));
            atlas.set_pixel(16 + x, y, dirt_pixel(x, y));
            atlas.set_pixel(32 + x, y, brick_pixel(x, y));
            atlas.set_pixel(48 + x, y, flower_pixel(x, y));
        }
    }
    Tileset::new(atlas, 16, 16).with_solid(&[1, 2, 3])
}

// ---------------------------------------------------------------------------
// Character art: an 8-frame sprite sheet of 16x16 frames, also drawn in code.
// Frames: 0-1 idle, 2-5 run, 6 jump, 7 fall. The character faces right and its
// feet touch the bottom row, so a bottom-centre pivot puts them on the ground.
// ---------------------------------------------------------------------------

const FRAME: u32 = 16;
const IDLE: [usize; 2] = [0, 1];
const RUN: [usize; 4] = [2, 3, 4, 5];
const JUMP: [usize; 1] = [6];
const FALL: [usize; 1] = [7];

fn fill(tex: &mut Texture, frame: usize, x: i32, y: i32, w: i32, h: i32, color: Color) {
    for yy in y..y + h {
        for xx in x..x + w {
            if (0..FRAME as i32).contains(&xx) && (0..FRAME as i32).contains(&yy) {
                tex.set_pixel(frame as u32 * FRAME + xx as u32, yy as u32, color);
            }
        }
    }
}

fn draw_player_frame(tex: &mut Texture, frame: usize) {
    let skin = Color::new(0.96, 0.76, 0.60, 1.0);
    let hair = Color::new(0.35, 0.20, 0.10, 1.0);
    let shirt = Color::new(0.85, 0.20, 0.20, 1.0);
    let pants = Color::new(0.20, 0.30, 0.70, 1.0);
    let shoes = Color::new(0.15, 0.10, 0.10, 1.0);

    // Per-frame pose: head/body bob, arm swing (y offset of the front arm), and
    // each leg's (x offset, lifted off the ground).
    let (bob, arm, left_leg, right_leg): (i32, i32, (i32, bool), (i32, bool)) = match frame {
        0 => (0, 0, (0, false), (0, false)),
        1 => (1, 0, (0, false), (0, false)),
        2 => (0, -1, (2, false), (-2, true)),
        3 => (1, 0, (1, true), (-1, false)),
        4 => (0, 1, (-2, true), (2, false)),
        5 => (1, 0, (-1, false), (1, true)),
        6 => (0, -4, (0, true), (1, true)), // jump: arms up, legs tucked
        _ => (0, -1, (-1, false), (2, false)), // fall: arms out, legs apart
    };

    // legs and shoes (a lifted leg is one pixel shorter and its shoe is raised)
    for (base_x, (dx, lifted)) in [(5, left_leg), (8, right_leg)] {
        let leg_h = if lifted { 2 } else { 3 };
        fill(tex, frame, base_x + dx, 12, 2, leg_h, pants);
        let shoe_y = if lifted { 14 } else { 15 };
        fill(tex, frame, base_x + dx - 1, shoe_y, 3, 1, shoes);
    }
    // body, arms, head
    fill(tex, frame, 5, 7 + bob, 6, 5 - bob, shirt);
    fill(tex, frame, 3, 7 + bob, 2, 4, skin); // back arm
    let arm_x = if arm <= -4 { 12 } else { 11 }; // a raised arm sits clear of the head
    fill(tex, frame, arm_x, 7 + bob + arm, 2, 4, skin); // front arm
    fill(tex, frame, 5, 2 + bob, 6, 5, skin);
    fill(tex, frame, 5, 1 + bob, 6, 2, hair);
    fill(tex, frame, 9, 4 + bob, 1, 1, Color::WHITE); // eye (the character faces right)
    fill(tex, frame, 10, 4 + bob, 1, 1, Color::BLACK);
}

fn make_player_sheet() -> SpriteSheet {
    let mut tex = Texture::new(FRAME * 8, FRAME);
    for frame in 0..8 {
        draw_player_frame(&mut tex, frame);
    }
    SpriteSheet::new(tex, FRAME, FRAME)
}

fn make_player_animator(sheet: &SpriteSheet) -> Animator {
    let mut animator = Animator::new();
    animator
        .add("idle", sheet.animation(IDLE, 2.0, AnimationPlayMode::Loop))
        .add("run", sheet.animation(RUN, 12.0, AnimationPlayMode::Loop))
        .add("jump", sheet.animation(JUMP, 1.0, AnimationPlayMode::Loop))
        .add("fall", sheet.animation(FALL, 1.0, AnimationPlayMode::Loop));
    animator.play("idle");
    animator
}

/// Which animation fits what the player is doing.
fn clip_for(on_ground: bool, velocity: Vec2, blocked_x: bool) -> &'static str {
    if !on_ground {
        if velocity.y < 0.0 {
            "jump"
        } else {
            "fall"
        }
    } else if velocity.x != 0.0 && !blocked_x {
        "run"
    } else {
        "idle"
    }
}

fn build_map() -> TileMap {
    let terrain = TileLayer::from_ascii("terrain", &LEVEL, |c| match c {
        'G' => 1,
        'D' => 2,
        'B' => 3,
        _ => 0,
    })
    .expect("LEVEL rows must all have the same length");

    let (w, h) = (terrain.width(), terrain.height());

    // A decoration layer: flowers on some grass tiles. Not solid, so you walk through them.
    let mut decor = TileLayer::new("decor", w, h).expect("valid size");
    for x in 0..w as i32 {
        for y in 1..h as i32 {
            if terrain.get(x, y) == 1 && terrain.get(x, y - 1) == 0 && (x * 7 + 3) % 5 == 0 {
                decor.set(x, y - 1, 4);
            }
        }
    }

    let mut map = TileMap::new(make_tileset(), Vec2::new(TILE, TILE), w, h);
    map.add_layer(terrain).expect("layer matches map size");
    map.add_layer(decor).expect("layer matches map size");
    map
}

struct PlatformerGame {
    map: TileMap,
    player_pos: Vec2, // centre of the player's collision box
    prev_player_pos: Vec2, // position before the last fixed step, for smooth rendering
    player_velocity: Vec2,
    on_ground: bool,
    blocked_x: bool, // pushing against a wall
    facing_left: bool,
    sprite: Sprite,
    animator: Animator,
    jump_button_id: Option<UIElementId>,
    score: i32,
    score_label_id: Option<UIElementId>,
}

impl PlatformerGame {
    fn new() -> Self {
        let sheet = make_player_sheet();
        // Feet-centre pivot, drawn at 2x like the tiles.
        let sprite = sheet
            .sprite(0)
            .expect("sheet has frame 0")
            .with_pivot(Vec2::new(0.5, 1.0))
            .with_scale(Vec2::new(2.0, 2.0));
        let start = Vec2::new(2.5 * TILE, 15.0 * TILE);
        Self {
            map: build_map(),
            player_pos: start,
            prev_player_pos: start,
            player_velocity: Vec2::ZERO,
            on_ground: false,
            blocked_x: false,
            facing_left: false,
            sprite,
            animator: make_player_animator(&sheet),
            jump_button_id: None,
            score: 0,
            score_label_id: None,
        }
    }

    fn player_rect(&self) -> Rect {
        Rect::from_center(self.player_pos, Vec2::new(PLAYER_W, PLAYER_H))
    }

    /// Advances the player by one fixed step of `dt` seconds.
    fn step(&mut self, dt: f32) {
        self.prev_player_pos = self.player_pos;
        self.player_velocity.y += GRAVITY * dt;

        // The tilemap resolves the move: it stops the player at solid tiles
        // and tells us which sides were blocked.
        let motion = self.player_velocity * dt;
        let result = self.map.move_rect(self.player_rect(), motion);
        self.player_pos = result.rect.center();

        if result.hit_down || result.hit_up {
            self.player_velocity.y = 0.0; // landed, or bumped a ceiling
        }
        self.on_ground = result.hit_down;
        self.blocked_x = result.blocked_x();
    }

    /// Where to draw the player: between the last two fixed steps, so motion
    /// stays smooth when the display rate isn't a multiple of the physics rate.
    fn render_pos(&self, alpha: f32) -> Vec2 {
        let alpha = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 1.0 };
        self.prev_player_pos.lerp(self.player_pos, alpha)
    }

    /// Picks the animation, advances it and points the sprite at the player's feet.
    fn animate(&mut self, dt: f32, alpha: f32) {
        if self.player_velocity.x < 0.0 {
            self.facing_left = true;
        } else if self.player_velocity.x > 0.0 {
            self.facing_left = false;
        }

        let clip = clip_for(self.on_ground, self.player_velocity, self.blocked_x);
        self.animator.play(clip);
        self.animator.update(dt);
        self.animator.apply(&mut self.sprite);
        self.sprite.flip_x = self.facing_left;

        let pos = self.render_pos(alpha);
        self.sprite.position = Vec2::new(pos.x, pos.y + PLAYER_H / 2.0); // feet
    }

    /// Starts a jump if the player is standing on something. Returns whether it jumped.
    fn try_jump(&mut self) -> bool {
        if !self.on_ground {
            return false;
        }
        self.player_velocity.y = JUMP_SPEED;
        self.on_ground = false;
        self.score += 10;
        true
    }

    fn setup(&mut self, engine: &mut Engine) {
        // Start the camera on the player instead of swooping in from the origin.
        let bounds = self.map.world_bounds();
        let camera = engine.camera_mut();
        camera.set_position(self.player_pos);
        camera.clamp_to(bounds);

        let ui = engine.ui_mut();

        // Create HUD panel
        let hud_panel = Panel::new(Rect::from_min_size(Vec2::new(10.0, 10.0), Vec2::new(200.0, 80.0)));
        ui.add_panel(hud_panel);

        // Create score label
        let score_label = Label::new(
            Rect::from_min_size(Vec2::new(20.0, 20.0), Vec2::new(180.0, 30.0)),
            format!("Score: {}", self.score),
        );
        self.score_label_id = Some(ui.add_label(score_label));

        // Create jump button
        let jump_button = Button::new(
            Rect::from_min_size(Vec2::new(20.0, 50.0), Vec2::new(100.0, 30.0)),
            "Jump",
        );
        self.jump_button_id = Some(ui.add_button(jump_button));
    }
}

impl Game for PlatformerGame {
    fn fixed_update(&mut self, _engine: &mut Engine, dt: f32) {
        self.step(dt);
    }

    fn update(&mut self, engine: &mut Engine) {
        // Setup on first frame
        if self.jump_button_id.is_none() {
            self.setup(engine);
        }

        let keyboard = engine.keyboard();
        let input_map = engine.input_map();

        // Keyboard movement
        if input_map.is_action_pressed(InputAction::MoveLeft, keyboard, engine.mouse()) {
            self.player_velocity.x = -MOVE_SPEED;
        } else if input_map.is_action_pressed(InputAction::MoveRight, keyboard, engine.mouse()) {
            self.player_velocity.x = MOVE_SPEED;
        } else {
            self.player_velocity.x = 0.0;
        }

        // Jump via keyboard or UI button, only while standing on something
        let jump_triggered = input_map.is_action_just_pressed(InputAction::Jump, keyboard, engine.mouse())
            || engine.ui().is_button_clicked(self.jump_button_id.unwrap_or(UIElementId(0)));

        if jump_triggered && self.try_jump() {
            // Update score label
            if let Some(label_id) = self.score_label_id {
                if let Some(label) = engine.ui_mut().get_label_mut(label_id) {
                    label.set_text(format!("Score: {}", self.score));
                }
            }
        }

        let dt = engine.delta_time();
        let alpha = engine.alpha();
        self.animate(dt, alpha);

        // Smooth, frame-rate independent camera follow, kept inside the level
        let target = self.render_pos(alpha);
        let bounds = self.map.world_bounds();
        let camera = engine.camera_mut();
        camera.follow_smooth(target, 8.0, dt);
        camera.clamp_to(bounds);
    }

    fn render(&mut self, engine: &mut Engine) {
        if let Some((camera, renderer)) = engine.camera_and_renderer() {
            renderer.set_clear_color(SKY);
            renderer.clear();

            // Tile layers (ground, then flowers), then the player sprite on top.
            self.map.render(renderer, camera);
            renderer.draw_sprite(camera, &self.sprite);

            let y = renderer.height() as i32 - 18;
            renderer.draw_text(10, y, "A/D: move   Space: jump", Color::WHITE, 1);
        }

        // Screen-space UI (panel, score text, Jump button) on top of the world.
        engine.render_ui();
    }
}

fn main() {
    let game = PlatformerGame::new();
    engine::run(game);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const GROUND_TOP: f32 = 17.0 * TILE; // surface of the grass row

    fn game_at(x: f32, y: f32) -> PlatformerGame {
        let mut game = PlatformerGame::new();
        game.player_pos = Vec2::new(x, y);
        game
    }

    fn settle(game: &mut PlatformerGame) {
        for _ in 0..240 {
            game.step(DT);
        }
    }

    fn feet(game: &PlatformerGame) -> f32 {
        game.player_rect().max.y
    }

    #[test]
    fn test_level_is_valid_and_spawn_is_free() {
        let game = PlatformerGame::new();
        assert_eq!(game.map.width(), 60);
        assert_eq!(game.map.height(), 20);
        assert!(!game.map.overlaps_solid(game.player_rect()), "player spawns inside a wall");
    }

    #[test]
    fn test_player_falls_and_rests_on_the_ground() {
        let mut game = PlatformerGame::new();
        settle(&mut game);
        assert!(game.on_ground);
        assert!((feet(&game) - GROUND_TOP).abs() < 1e-3, "feet at {}", feet(&game));
        assert_eq!(game.player_velocity.y, 0.0);
    }

    #[test]
    fn test_huge_time_steps_cannot_tunnel_through_the_floor() {
        let mut game = PlatformerGame::new();
        for _ in 0..10 {
            game.step(1.0); // one whole second per step
            assert!(!game.map.overlaps_solid(game.player_rect()));
        }
        assert!((feet(&game) - GROUND_TOP).abs() < 1e-3);
    }

    #[test]
    fn test_cannot_jump_in_mid_air() {
        let mut game = PlatformerGame::new();
        assert!(!game.try_jump(), "spawned in the air");
        settle(&mut game);
        assert!(game.try_jump());
        game.step(DT);
        assert!(!game.try_jump(), "already airborne");
        assert_eq!(game.score, 10);
    }

    #[test]
    fn test_jump_height_is_about_three_tiles() {
        // Open ground with nothing overhead (columns 33-39).
        let mut game = game_at(36.5 * TILE, 15.0 * TILE);
        settle(&mut game);
        let start = feet(&game);
        game.try_jump();
        let mut highest = start;
        for _ in 0..120 {
            game.step(DT);
            highest = highest.min(feet(&game));
        }
        let height = start - highest;
        assert!(height > 90.0 && height < 105.0, "jump height {height}");
    }

    #[test]
    fn test_head_bumps_the_overhang() {
        // Brick overhang at columns 6-9, row 14 (underside at y = 15 * 32 = 480).
        let mut game = game_at(7.5 * TILE, 15.0 * TILE);
        settle(&mut game);
        game.try_jump();
        let mut bumped = false;
        for _ in 0..60 {
            let vy_before = game.player_velocity.y;
            game.step(DT);
            if vy_before < 0.0 && game.player_velocity.y == 0.0 {
                bumped = true;
            }
            assert!(game.player_rect().min.y >= 15.0 * TILE - 1e-3, "went through the ceiling");
        }
        assert!(bumped, "never hit the ceiling");
    }

    #[test]
    fn test_can_hop_onto_the_stepping_stone() {
        // Stone at columns 15-17, row 15 (top at y = 480). Start just left of it.
        let mut game = game_at(14.5 * TILE, 15.0 * TILE);
        settle(&mut game);
        game.try_jump();
        game.player_velocity.x = MOVE_SPEED;
        let mut landed = false;
        for _ in 0..90 {
            game.step(DT);
            if game.on_ground && (feet(&game) - 15.0 * TILE).abs() < 1e-3 {
                landed = true; // stop here, or we'd run off the far end of the stone
                break;
            }
        }
        assert!(landed, "never landed on the stone, ended at {:?}", game.player_pos);
        assert!(game.player_pos.x > 15.0 * TILE);
    }

    #[test]
    fn test_can_climb_out_of_a_pit() {
        // Pit at columns 12-13: two tiles deep, so a 3-tile jump clears it.
        let mut game = game_at(12.5 * TILE + 8.0, 18.0 * TILE);
        settle(&mut game);
        assert!(feet(&game) > GROUND_TOP + 30.0, "should start inside the pit");

        game.player_velocity.x = MOVE_SPEED;
        let mut out = false;
        for _ in 0..300 {
            game.try_jump();
            game.step(DT);
            if game.on_ground && (feet(&game) - GROUND_TOP).abs() < 1e-3 && game.player_pos.x > 14.0 * TILE {
                out = true;
                break;
            }
        }
        assert!(out, "stuck in the pit at {:?}", game.player_pos);
    }

    #[test]
    fn test_can_climb_the_staircase_to_the_top_platform() {
        let mut game = game_at(39.0 * TILE, 15.0 * TILE);
        game.player_velocity.x = MOVE_SPEED;
        let top = 12.0 * TILE; // surface of the high platform
        let mut reached = false;
        for _ in 0..600 {
            game.try_jump();
            game.step(DT);
            if game.on_ground && (feet(&game) - top).abs() < 1e-3 {
                reached = true;
                break;
            }
        }
        assert!(reached, "never reached the top, ended at {:?}", game.player_pos);
    }

    #[test]
    fn test_walls_and_map_edges_hold_the_player_in() {
        let mut game = PlatformerGame::new();
        settle(&mut game);
        game.player_velocity.x = -MOVE_SPEED;
        for _ in 0..600 {
            game.step(DT);
        }
        assert!((game.player_rect().min.x - 0.0).abs() < 1e-3, "left edge at {}", game.player_rect().min.x);

        // run right: the tower at column 54 stops the player
        game.player_velocity.x = MOVE_SPEED;
        for _ in 0..1200 {
            game.step(DT);
            assert!(!game.map.overlaps_solid(game.player_rect()));
        }
        assert!(game.player_rect().max.x <= 54.0 * TILE + 1e-3 || game.player_pos.y < 17.0 * TILE);
    }

    #[test]
    fn test_flowers_are_decoration_only() {
        let game = PlatformerGame::new();
        let decor = game.map.layer_index("decor").expect("decor layer");
        let mut flowers = 0;
        for x in 0..game.map.width() as i32 {
            for y in 0..game.map.height() as i32 {
                if game.map.tile(decor, x, y) == 4 {
                    flowers += 1;
                    assert!(!game.map.is_solid_tile(x, y), "flower at ({x}, {y}) blocks movement");
                }
            }
        }
        assert!(flowers > 3, "expected some flowers, got {flowers}");
    }

    // ---- sprite and animation ----

    /// Bounding box (x0, y0, x1, y1), in texels, of the opaque pixels of sheet frame `index`.
    fn opaque_bounds(sheet: &SpriteSheet, index: usize) -> Option<(u32, u32, u32, u32)> {
        let rect = sheet.frame_rect(index)?;
        let (ox, oy) = (rect.min.x as u32, rect.min.y as u32);
        let mut b: Option<(u32, u32, u32, u32)> = None;
        for y in 0..FRAME {
            for x in 0..FRAME {
                if sheet.texture().get_pixel(ox + x, oy + y).map_or(false, |c| c.a > 0.0) {
                    b = Some(match b {
                        None => (x, y, x, y),
                        Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                    });
                }
            }
        }
        b
    }

    #[test]
    fn test_player_art_is_complete_and_stays_inside_its_frame() {
        let sheet = make_player_sheet();
        assert_eq!(sheet.frame_count(), 8);
        let mut seen = Vec::new();
        for frame in 0..8 {
            let (x0, y0, x1, y1) = opaque_bounds(&sheet, frame).expect("frame is blank");
            // narrow enough to fit the 12-texel-wide (24 world unit) collision box
            assert!(x0 >= 2 && x1 <= 13, "frame {frame} spans x {x0}..={x1}");
            // feet at or just above the bottom row, head not cut off at the top
            assert!(y1 >= 14, "frame {frame} floats: lowest pixel at row {y1}");
            assert!(y0 >= 1, "frame {frame} touches the top edge");
            let rect = sheet.frame_rect(frame).unwrap();
            let pixels: Vec<_> = (0..FRAME * FRAME)
                .map(|i| {
                    sheet
                        .texture()
                        .get_pixel(rect.min.x as u32 + i % FRAME, rect.min.y as u32 + i / FRAME)
                        .unwrap()
                })
                .collect();
            assert!(!seen.contains(&pixels), "frame {frame} duplicates an earlier frame");
            seen.push(pixels);
        }
    }

    #[test]
    fn test_clip_choice_follows_the_player_state() {
        let v = |x, y| Vec2::new(x, y);
        assert_eq!(clip_for(true, v(0.0, 0.0), false), "idle");
        assert_eq!(clip_for(true, v(200.0, 0.0), false), "run");
        assert_eq!(clip_for(true, v(-200.0, 0.0), false), "run");
        assert_eq!(clip_for(true, v(200.0, 0.0), true), "idle", "pushing a wall isn't running");
        assert_eq!(clip_for(false, v(0.0, -300.0), false), "jump");
        assert_eq!(clip_for(false, v(200.0, 120.0), false), "fall");
        assert_eq!(clip_for(false, v(0.0, 0.0), false), "fall"); // apex
    }

    #[test]
    fn test_every_clip_exists_and_has_frames() {
        let game = PlatformerGame::new();
        for name in ["idle", "run", "jump", "fall"] {
            assert!(game.animator.has(name), "missing clip {name}");
        }
        assert_eq!(game.animator.current_name(), Some("idle"));
    }

    #[test]
    fn test_sprite_stands_on_the_collision_box() {
        let mut game = PlatformerGame::new();
        settle(&mut game);
        game.animate(DT, 1.0);

        let body = game.player_rect();
        let art = game.sprite.bounds(); // the full 32x32 frame, in world units
        assert!((art.max.y - body.max.y).abs() < 1e-3, "feet {} vs box bottom {}", art.max.y, body.max.y);
        assert!(((art.min.x + art.max.x) / 2.0 - game.player_pos.x).abs() < 1e-3, "not centred");
        assert_eq!(art.width(), 32.0);
        assert_eq!(art.height(), 32.0);
    }

    #[test]
    fn test_animation_follows_movement_and_facing_is_remembered() {
        let mut game = PlatformerGame::new();
        settle(&mut game);
        game.animate(DT, 1.0);
        assert_eq!(game.animator.current_name(), Some("idle"));
        assert!(!game.sprite.flip_x);

        game.player_velocity.x = -MOVE_SPEED;
        game.step(DT);
        game.animate(DT, 1.0);
        assert_eq!(game.animator.current_name(), Some("run"));
        assert!(game.sprite.flip_x, "running left should mirror the sprite");

        // stop: still facing left, back to idle
        game.player_velocity.x = 0.0;
        game.step(DT);
        game.animate(DT, 1.0);
        assert_eq!(game.animator.current_name(), Some("idle"));
        assert!(game.sprite.flip_x);

        game.player_velocity.x = MOVE_SPEED;
        game.animate(DT, 1.0);
        assert!(!game.sprite.flip_x);

        game.try_jump();
        game.animate(DT, 1.0);
        assert_eq!(game.animator.current_name(), Some("jump"));
    }

    #[test]
    fn test_run_cycle_advances_through_its_frames() {
        let mut game = PlatformerGame::new();
        settle(&mut game);
        game.player_velocity.x = MOVE_SPEED;
        let mut sources = Vec::new();
        for _ in 0..30 {
            game.animate(DT, 1.0); // half a second of running
            let src = game.sprite.source_pixels().unwrap().0;
            if sources.last() != Some(&src) {
                sources.push(src);
            }
        }
        // frames 2..=5 live at texel x 32, 48, 64, 80; the cycle must visit all of them
        for expected in [32, 48, 64, 80] {
            assert!(sources.contains(&expected), "run cycle never showed x={expected}: {sources:?}");
        }
    }

    #[test]
    fn test_render_position_interpolates_between_steps() {
        let mut game = PlatformerGame::new();
        game.prev_player_pos = Vec2::new(100.0, 200.0);
        game.player_pos = Vec2::new(110.0, 180.0);
        assert_eq!(game.render_pos(0.0), Vec2::new(100.0, 200.0));
        assert_eq!(game.render_pos(0.5), Vec2::new(105.0, 190.0));
        assert_eq!(game.render_pos(1.0), Vec2::new(110.0, 180.0));
        assert_eq!(game.render_pos(5.0), Vec2::new(110.0, 180.0)); // clamped
        assert_eq!(game.render_pos(f32::NAN), Vec2::new(110.0, 180.0)); // bad alpha: current position
    }

    #[test]
    fn test_step_records_the_previous_position() {
        let mut game = PlatformerGame::new();
        let before = game.player_pos;
        game.step(DT);
        assert_eq!(game.prev_player_pos, before);
        assert_ne!(game.player_pos, before, "gravity should have moved the player");
    }
}
