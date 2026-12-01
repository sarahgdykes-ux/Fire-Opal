use engine_core::Vec2;

use crate::direction::Direction;

/// Below this squared distance a character counts as standing still.
const MOVED_EPS_SQ: f32 = 1e-6;

/// Four-way walking state for a top-down character: turns raw input into a
/// velocity, remembers which way the character faces, and names the matching
/// animation clip (`idle_down`, `walk_left`, ...).
///
/// Per fixed step: call [`steer`](Self::steer), move the body (e.g. with
/// `TileMap::move_rect`), then report what actually happened with
/// [`report_motion`](Self::report_motion) so walking against a wall plays the
/// idle clip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopDownMover {
    /// Walking speed in world units per second.
    pub speed: f32,
    facing: Direction,
    walking: bool,
}

impl TopDownMover {
    pub fn new(speed: f32) -> Self {
        Self { speed, facing: Direction::Down, walking: false }
    }

    pub fn with_facing(mut self, facing: Direction) -> Self {
        self.facing = facing;
        self
    }

    pub fn facing(&self) -> Direction {
        self.facing
    }

    pub fn is_walking(&self) -> bool {
        self.walking
    }

    /// Turns a raw input vector (each axis -1..=1) into a velocity. Diagonals
    /// are normalised so they are no faster than straight moves, and input
    /// longer than 1 is clamped. Updates the facing; with no input the facing
    /// is kept. On a diagonal the character keeps facing its current direction
    /// if that is still one of the pressed ones, so it doesn't flicker.
    pub fn steer(&mut self, input: Vec2) -> Vec2 {
        if !input.x.is_finite() || !input.y.is_finite() || input.length_squared() == 0.0 {
            return Vec2::ZERO;
        }
        let dir = if input.length() > 1.0 { input.normalize() } else { input };
        if self.facing.to_vector().dot(dir) <= 0.0 {
            if let Some(d) = Direction::from_vector(dir) {
                self.facing = d;
            }
        }
        dir * self.speed
    }

    /// Records how far the body really moved this step. Walking is true only
    /// if it moved, so pushing into a wall shows the idle clip.
    pub fn report_motion(&mut self, moved: Vec2) {
        self.walking = moved.length_squared() > MOVED_EPS_SQ;
    }

    /// The animation clip for the current state.
    pub fn clip(&self) -> &'static str {
        match (self.walking, self.facing) {
            (false, Direction::Down) => "idle_down",
            (false, Direction::Up) => "idle_up",
            (false, Direction::Left) => "idle_left",
            (false, Direction::Right) => "idle_right",
            (true, Direction::Down) => "walk_down",
            (true, Direction::Up) => "walk_up",
            (true, Direction::Left) => "walk_left",
            (true, Direction::Right) => "walk_right",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_idle_facing_down() {
        let m = TopDownMover::new(100.0);
        assert_eq!(m.facing(), Direction::Down);
        assert_eq!(m.clip(), "idle_down");
    }

    #[test]
    fn steer_scales_by_speed_and_turns() {
        let mut m = TopDownMover::new(120.0);
        assert_eq!(m.steer(Vec2::new(1.0, 0.0)), Vec2::new(120.0, 0.0));
        assert_eq!(m.facing(), Direction::Right);
        assert_eq!(m.steer(Vec2::new(0.0, -1.0)), Vec2::new(0.0, -120.0));
        assert_eq!(m.facing(), Direction::Up);
    }

    #[test]
    fn diagonals_are_not_faster() {
        let mut m = TopDownMover::new(100.0);
        let v = m.steer(Vec2::new(1.0, 1.0));
        assert!((v.length() - 100.0).abs() < 1e-3, "{}", v.length());
        let v = m.steer(Vec2::new(5.0, 0.0));
        assert!((v.length() - 100.0).abs() < 1e-3, "over-long input is clamped");
    }

    #[test]
    fn no_input_keeps_facing_and_returns_zero() {
        let mut m = TopDownMover::new(100.0);
        m.steer(Vec2::new(-1.0, 0.0));
        assert_eq!(m.steer(Vec2::ZERO), Vec2::ZERO);
        assert_eq!(m.facing(), Direction::Left);
        assert_eq!(m.steer(Vec2::new(f32::NAN, 0.0)), Vec2::ZERO);
        assert_eq!(m.facing(), Direction::Left);
    }

    #[test]
    fn diagonal_keeps_a_still_pressed_facing() {
        let mut m = TopDownMover::new(100.0);
        m.steer(Vec2::new(1.0, 0.0)); // facing right
        m.steer(Vec2::new(1.0, 1.0)); // right + down: stay right
        assert_eq!(m.facing(), Direction::Right);
        m.steer(Vec2::new(-1.0, 1.0)); // left + down: right no longer pressed
        assert_ne!(m.facing(), Direction::Right);
    }

    #[test]
    fn walking_follows_actual_motion_so_walls_show_idle() {
        let mut m = TopDownMover::new(100.0);
        m.steer(Vec2::new(0.0, 1.0));
        m.report_motion(Vec2::new(0.0, 1.5));
        assert_eq!(m.clip(), "walk_down");
        m.report_motion(Vec2::ZERO); // blocked by a wall
        assert_eq!(m.clip(), "idle_down");
    }

    #[test]
    fn every_state_has_a_distinct_clip() {
        let mut names = std::collections::HashSet::new();
        for walking in [false, true] {
            for d in Direction::ALL {
                let mut m = TopDownMover::new(1.0).with_facing(d);
                m.report_motion(if walking { Vec2::new(1.0, 0.0) } else { Vec2::ZERO });
                let clip = m.clip();
                assert!(clip.ends_with(d.name()));
                assert!(names.insert(clip));
            }
        }
        assert_eq!(names.len(), 8);
    }
}
