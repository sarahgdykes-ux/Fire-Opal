use engine_core::{Rect, Vec2};

use crate::map::TileMap;

/// Distances smaller than this are treated as "touching", which makes
/// resting contact stable despite float rounding.
const EPS: f32 = 1e-4;

/// The outcome of [`TileMap::move_rect`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveResult {
    /// Where the rectangle ended up.
    pub rect: Rect,
    /// Blocked while moving left (-x).
    pub hit_left: bool,
    /// Blocked while moving right (+x).
    pub hit_right: bool,
    /// Blocked while moving up (-y), e.g. head against a ceiling.
    pub hit_up: bool,
    /// Blocked while moving down (+y), i.e. standing on something.
    pub hit_down: bool,
}

impl MoveResult {
    /// Hit something horizontally.
    pub fn blocked_x(&self) -> bool {
        self.hit_left || self.hit_right
    }

    /// Hit something vertically.
    pub fn blocked_y(&self) -> bool {
        self.hit_up || self.hit_down
    }
}

fn axis(v: Vec2, a: usize) -> f32 {
    if a == 0 {
        v.x
    } else {
        v.y
    }
}

impl TileMap {
    /// Moves `rect` by `motion`, stopping at solid tiles (x first, then y, so
    /// a body slides along walls and floors). The sweep is exact: it can't
    /// tunnel through a wall however large `motion` is.
    ///
    /// The rectangle must not already overlap solid tiles; if it does, the
    /// overlapped tiles are ignored so it can move out. Non-finite input
    /// returns the rectangle unchanged. +y is down.
    pub fn move_rect(&self, rect: Rect, motion: Vec2) -> MoveResult {
        let mut result = MoveResult {
            rect,
            hit_left: false,
            hit_right: false,
            hit_up: false,
            hit_down: false,
        };

        let finite = |v: Vec2| v.x.is_finite() && v.y.is_finite();
        if !finite(rect.min) || !finite(rect.max) || !finite(motion) {
            return result;
        }

        // Normalize so min <= max.
        let mut rect = Rect::new(
            Vec2::new(rect.min.x.min(rect.max.x), rect.min.y.min(rect.max.y)),
            Vec2::new(rect.min.x.max(rect.max.x), rect.min.y.max(rect.max.y)),
        );

        let (dx, hit_x) = self.sweep_axis(rect, motion.x, 0);
        rect = rect.offset(Vec2::new(dx, 0.0));
        result.hit_right = hit_x && motion.x > 0.0;
        result.hit_left = hit_x && motion.x < 0.0;

        let (dy, hit_y) = self.sweep_axis(rect, motion.y, 1);
        rect = rect.offset(Vec2::new(0.0, dy));
        result.hit_down = hit_y && motion.y > 0.0;
        result.hit_up = hit_y && motion.y < 0.0;

        result.rect = rect;
        result
    }

    /// Slides `rect` along one axis (0 = x, 1 = y) by up to `delta`.
    /// Returns the distance actually moved and whether a solid tile stopped it.
    fn sweep_axis(&self, rect: Rect, delta: f32, a: usize) -> (f32, bool) {
        if delta == 0.0 {
            return (0.0, false);
        }
        let other = 1 - a;
        let ts = axis(self.tile_size, a);
        let ots = axis(self.tile_size, other);
        let dim = if a == 0 { self.width } else { self.height } as i32;
        let odim = if a == 0 { self.height } else { self.width } as i32;

        // Tiles along the other axis that the rectangle spans.
        let mut o_first = ((axis(rect.min, other) + EPS) / ots).floor() as i32;
        let mut o_last = (((axis(rect.max, other) - EPS) / ots).ceil() as i32 - 1).max(o_first);
        if !self.out_of_bounds_solid {
            // Nothing outside the map blocks, so don't scan out there.
            o_first = o_first.max(0);
            o_last = o_last.min(odim - 1);
        }

        let blocked = |k: i32| -> bool {
            (o_first..=o_last).any(|o| {
                if a == 0 {
                    self.is_solid_tile(k, o)
                } else {
                    self.is_solid_tile(o, k)
                }
            })
        };

        if delta > 0.0 {
            let edge = axis(rect.max, a);
            let mut k_start = ((edge - EPS) / ts).ceil() as i32;
            let mut k_end = ((edge + delta - EPS) / ts).ceil() as i32 - 1;
            if !self.out_of_bounds_solid {
                k_start = k_start.max(0);
                k_end = k_end.min(dim - 1);
            }
            for k in k_start..=k_end {
                if blocked(k) {
                    return ((k as f32 * ts - edge).max(0.0), true);
                }
            }
            (delta, false)
        } else {
            let edge = axis(rect.min, a);
            // Boundaries j*ts that the leading edge crosses, nearest first;
            // the tile behind boundary j is j - 1.
            let mut j_start = ((edge + EPS) / ts).floor() as i32;
            let mut j_end = ((edge + delta + EPS) / ts).floor() as i32 + 1;
            if !self.out_of_bounds_solid {
                j_start = j_start.min(dim);
                j_end = j_end.max(1);
            }
            let mut j = j_start;
            while j >= j_end {
                if blocked(j - 1) {
                    return ((j as f32 * ts - edge).min(0.0), true);
                }
                j -= 1;
            }
            (delta, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::test_map;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(Vec2::new(x, y), Vec2::new(w, h))
    }

    // 8 wide x 5 tall, 10 units per tile. Floor on row 4, wall at column 6 (rows 1-3).
    fn level() -> TileMap {
        test_map(
            &[
                "........",
                "......#.",
                "......#.",
                "......#.",
                "########",
            ],
            10.0,
        )
    }

    #[test]
    fn test_falls_onto_floor_and_stops_exactly() {
        let map = level();
        let r = map.move_rect(rect(10.0, 5.0, 8.0, 8.0), Vec2::new(0.0, 100.0));
        assert!(r.hit_down && !r.hit_up && !r.blocked_x());
        assert_eq!(r.rect.max.y, 40.0); // top of the floor row
        assert_eq!(r.rect.min.x, 10.0); // x untouched
    }

    #[test]
    fn test_cannot_tunnel_at_any_speed() {
        let map = level();
        let r = map.move_rect(rect(10.0, 5.0, 8.0, 8.0), Vec2::new(0.0, 1.0e7));
        assert!(r.hit_down);
        assert_eq!(r.rect.max.y, 40.0);

        let r = map.move_rect(rect(10.0, 15.0, 8.0, 8.0), Vec2::new(1.0e7, 0.0));
        assert!(r.hit_right);
        assert_eq!(r.rect.max.x, 60.0); // left face of the wall
    }

    #[test]
    fn test_walls_left_and_right() {
        let map = level();
        // moving right into the wall at x = 60
        let r = map.move_rect(rect(45.0, 15.0, 10.0, 10.0), Vec2::new(20.0, 0.0));
        assert!(r.hit_right && !r.hit_left);
        assert_eq!(r.rect.max.x, 60.0);

        // moving left into the wall from its right side (wall spans x 60..70)
        let r = map.move_rect(rect(72.0, 15.0, 6.0, 10.0), Vec2::new(-20.0, 0.0));
        assert!(r.hit_left && !r.hit_right);
        assert_eq!(r.rect.min.x, 70.0);
    }

    #[test]
    fn test_ceiling() {
        let map = test_map(&["#####", ".....", "....."], 10.0);
        let r = map.move_rect(rect(20.0, 12.0, 6.0, 6.0), Vec2::new(0.0, -30.0));
        assert!(r.hit_up && !r.hit_down);
        assert_eq!(r.rect.min.y, 10.0); // underside of the ceiling row
    }

    #[test]
    fn test_slides_along_floor_when_moving_diagonally() {
        let map = level();
        let r = map.move_rect(rect(10.0, 31.0, 8.0, 8.0), Vec2::new(15.0, 20.0));
        assert!(r.hit_down && !r.blocked_x());
        assert_eq!(r.rect.min.x, 25.0); // full horizontal motion kept
        assert_eq!(r.rect.max.y, 40.0);
    }

    #[test]
    fn test_resting_on_floor_can_walk_and_is_not_blocked_by_it() {
        let map = level();
        // standing exactly on the floor (max.y == 40)
        let standing = rect(10.0, 32.0, 8.0, 8.0);
        let r = map.move_rect(standing, Vec2::new(5.0, 0.0));
        assert!(!r.blocked_x() && !r.blocked_y());
        assert_eq!(r.rect.min.x, 15.0);

        // gravity-sized step down while resting still reports ground contact
        let r = map.move_rect(standing, Vec2::new(0.0, 0.2));
        assert!(r.hit_down);
        assert_eq!(r.rect.max.y, 40.0);
    }

    #[test]
    fn test_touching_a_wall_does_not_block_moving_away() {
        let map = level();
        let at_wall = rect(52.0, 15.0, 8.0, 8.0); // right face exactly at x = 60
        let r = map.move_rect(at_wall, Vec2::new(-5.0, 0.0));
        assert!(!r.blocked_x());
        assert_eq!(r.rect.min.x, 47.0);
        let r = map.move_rect(at_wall, Vec2::new(5.0, 0.0));
        assert!(r.hit_right);
        assert_eq!(r.rect.min.x, 52.0); // didn't move
    }

    #[test]
    fn test_map_edges_block_when_out_of_bounds_is_solid() {
        let map = level();
        let r = map.move_rect(rect(5.0, 15.0, 8.0, 8.0), Vec2::new(-500.0, 0.0));
        assert!(r.hit_left);
        assert_eq!(r.rect.min.x, 0.0);

        let r = map.move_rect(rect(65.0, 5.0, 8.0, 8.0), Vec2::new(500.0, 0.0));
        assert!(r.hit_right);
        assert_eq!(r.rect.max.x, 80.0);

        let r = map.move_rect(rect(10.0, 5.0, 8.0, 8.0), Vec2::new(0.0, -500.0));
        assert!(r.hit_up);
        assert_eq!(r.rect.min.y, 0.0);
    }

    #[test]
    fn test_open_outside_lets_bodies_leave_and_huge_motion_terminates() {
        let mut map = level();
        map.out_of_bounds_solid = false;
        let r = map.move_rect(rect(5.0, 15.0, 8.0, 8.0), Vec2::new(-500.0, 0.0));
        assert!(!r.blocked_x());
        assert_eq!(r.rect.min.x, -495.0);

        // must return promptly rather than scanning a billion empty tiles
        let r = map.move_rect(rect(5.0, 15.0, 8.0, 8.0), Vec2::new(-1.0e9, 0.0));
        assert!(!r.blocked_x());
        let r = map.move_rect(rect(5.0, 15.0, 8.0, 8.0), Vec2::new(0.0, 1.0e9));
        assert!(r.hit_down, "the floor is still in the way");
    }

    #[test]
    fn test_bad_input_is_ignored() {
        let map = level();
        let start = rect(10.0, 5.0, 8.0, 8.0);
        for motion in [
            Vec2::new(f32::NAN, 0.0),
            Vec2::new(0.0, f32::INFINITY),
            Vec2::new(f32::NEG_INFINITY, f32::NAN),
        ] {
            let r = map.move_rect(start, motion);
            assert_eq!(r.rect, start);
            assert!(!r.blocked_x() && !r.blocked_y());
        }
        let r = map.move_rect(rect(f32::NAN, 0.0, 8.0, 8.0), Vec2::new(1.0, 1.0));
        assert!(r.rect.min.x.is_nan() && !r.blocked_x());
    }

    #[test]
    fn test_inverted_rect_is_normalized() {
        let map = level();
        let inverted = Rect { min: Vec2::new(18.0, 13.0), max: Vec2::new(10.0, 5.0) };
        let r = map.move_rect(inverted, Vec2::new(0.0, 100.0));
        assert!(r.hit_down);
        assert_eq!(r.rect.max.y, 40.0);
    }

    #[test]
    fn test_starting_inside_a_solid_tile_does_not_hang_or_panic() {
        let map = level();
        let inside = rect(62.0, 12.0, 4.0, 4.0); // inside the wall
        let r = map.move_rect(inside, Vec2::new(-30.0, 0.0));
        assert!(r.rect.min.x < 62.0); // allowed to move out
        let _ = map.move_rect(inside, Vec2::new(0.0, 30.0));
    }

    /// Simulated falling with gravity at awkward (non power-of-two) tile sizes
    /// must settle on the floor without ever sinking into it.
    #[test]
    fn test_gravity_settles_without_sinking_for_awkward_tile_sizes() {
        for &ts in &[10.0f32, 10.5, 7.3, 0.1, 33.333] {
            let map = test_map(&["....", "....", "....", "####"], ts);
            let floor_top = 3.0 * ts;
            let size = ts * 0.7;
            let mut r = rect(ts, 0.0, size, size);
            let mut vy = 0.0f32;
            let mut grounded_steps = 0;
            for _ in 0..600 {
                vy += 900.0 / 60.0 * (ts / 10.0);
                let res = map.move_rect(r, Vec2::new(0.0, vy / 60.0));
                if res.hit_down {
                    vy = 0.0;
                    grounded_steps += 1;
                }
                r = res.rect;
                assert!(r.max.y <= floor_top + 1e-3, "ts {ts}: sank to {}", r.max.y);
                assert!(!map.overlaps_solid(r), "ts {ts}: overlaps solid at {:?}", r);
            }
            assert!(grounded_steps > 400, "ts {ts}: only {grounded_steps} grounded steps");
        }
    }

    /// Randomised property test: starting from a free position, no sequence of
    /// moves may ever leave the rectangle overlapping a solid tile.
    #[test]
    fn test_random_moves_never_penetrate_solid_tiles() {
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f32 / (1u64 << 53) as f32 // [0, 1)
        };

        for &ts in &[16.0f32, 10.5, 9.1] {
            let w = 14usize;
            let h = 10usize;
            let mut rows: Vec<String> = Vec::new();
            for y in 0..h {
                let mut row = String::new();
                for x in 0..w {
                    let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                    row.push(if border || rnd() < 0.2 { '#' } else { '.' });
                }
                rows.push(row);
            }
            let row_refs: Vec<&str> = rows.iter().map(|r| r.as_str()).collect();
            let map = test_map(&row_refs, ts);

            // find a free starting spot
            let size = ts * (0.3 + 0.5 * rnd());
            let mut pos = None;
            'search: for ty in 1..h as i32 - 1 {
                for tx in 1..w as i32 - 1 {
                    let cand = rect(tx as f32 * ts + 0.1, ty as f32 * ts + 0.1, size, size);
                    if !map.overlaps_solid(cand) {
                        pos = Some(cand);
                        break 'search;
                    }
                }
            }
            let mut r = pos.expect("level should have a free spot");

            let mut hits = 0;
            for step in 0..4000 {
                let big = rnd() < 0.1;
                let scale = if big { ts * 20.0 } else { ts * 0.6 };
                let motion = Vec2::new((rnd() - 0.5) * scale, (rnd() - 0.5) * scale);
                let res = map.move_rect(r, motion);
                if res.blocked_x() || res.blocked_y() {
                    hits += 1;
                }
                r = res.rect;
                assert!(
                    !map.overlaps_solid(r),
                    "ts {ts} step {step}: {:?} overlaps solid after moving {:?}",
                    r,
                    motion
                );
                // size must be preserved (no float drift)
                assert!((r.width() - size).abs() < 1e-2 && (r.height() - size).abs() < 1e-2);
            }
            assert!(hits > 1000, "ts {ts}: only {hits} collisions, the test is too weak");
        }
    }
}
