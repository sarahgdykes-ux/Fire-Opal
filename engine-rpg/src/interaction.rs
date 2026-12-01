use engine_core::{Rect, Vec2};

use crate::direction::Direction;

/// The strip of ground directly in front of a character that "reaches" things:
/// as wide as the body, `reach` units deep, starting at the body's edge.
pub fn interaction_probe(body: Rect, facing: Direction, reach: f32) -> Rect {
    let reach = if reach.is_finite() { reach.max(0.0) } else { 0.0 };
    match facing {
        Direction::Right => Rect::new(Vec2::new(body.max.x, body.min.y), Vec2::new(body.max.x + reach, body.max.y)),
        Direction::Left => Rect::new(Vec2::new(body.min.x - reach, body.min.y), Vec2::new(body.min.x, body.max.y)),
        Direction::Down => Rect::new(Vec2::new(body.min.x, body.max.y), Vec2::new(body.max.x, body.max.y + reach)),
        Direction::Up => Rect::new(Vec2::new(body.min.x, body.min.y - reach), Vec2::new(body.max.x, body.min.y)),
    }
}

/// Which of `targets` the character at `body`, facing `facing`, can interact
/// with: the one touching the probe whose centre is closest to the body's
/// centre. Returns its index in `targets`.
pub fn find_interaction(body: Rect, facing: Direction, reach: f32, targets: &[Rect]) -> Option<usize> {
    let probe = interaction_probe(body, facing, reach);
    let from = body.center();
    targets
        .iter()
        .enumerate()
        .filter(|(_, t)| t.intersects(probe))
        .min_by(|(_, a), (_, b)| {
            a.center().distance_squared(from).total_cmp(&b.center().distance_squared(from))
        })
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(cx: f32, cy: f32, w: f32, h: f32) -> Rect {
        Rect::from_center(Vec2::new(cx, cy), Vec2::new(w, h))
    }

    const BODY: fn() -> Rect = || rect(100.0, 100.0, 20.0, 20.0);

    #[test]
    fn probe_sits_just_outside_the_body_in_the_facing_direction() {
        let b = BODY();
        let p = interaction_probe(b, Direction::Right, 12.0);
        assert_eq!((p.min, p.max), (Vec2::new(110.0, 90.0), Vec2::new(122.0, 110.0)));
        let p = interaction_probe(b, Direction::Up, 12.0);
        assert_eq!((p.min, p.max), (Vec2::new(90.0, 78.0), Vec2::new(110.0, 90.0)));
        let p = interaction_probe(b, Direction::Left, 12.0);
        assert_eq!((p.min, p.max), (Vec2::new(78.0, 90.0), Vec2::new(90.0, 110.0)));
        let p = interaction_probe(b, Direction::Down, 12.0);
        assert_eq!((p.min, p.max), (Vec2::new(90.0, 110.0), Vec2::new(110.0, 122.0)));
    }

    #[test]
    fn only_things_in_front_and_in_reach_count() {
        let targets = [rect(125.0, 100.0, 20.0, 20.0)]; // 25 units right of the body centre; its left edge is 5 from the body's
        assert_eq!(find_interaction(BODY(), Direction::Right, 12.0, &targets), Some(0));
        assert_eq!(find_interaction(BODY(), Direction::Left, 12.0, &targets), None, "facing away");
        assert_eq!(find_interaction(BODY(), Direction::Up, 12.0, &targets), None, "facing sideways");
        let far = [rect(160.0, 100.0, 20.0, 20.0)];
        assert_eq!(find_interaction(BODY(), Direction::Right, 12.0, &far), None, "out of reach");
    }

    #[test]
    fn the_closest_target_wins() {
        let targets = [rect(135.0, 100.0, 40.0, 40.0), rect(122.0, 100.0, 10.0, 10.0)];
        assert_eq!(find_interaction(BODY(), Direction::Right, 20.0, &targets), Some(1));
        assert_eq!(find_interaction(BODY(), Direction::Right, 20.0, &[]), None);
    }

    #[test]
    fn bad_reach_is_treated_as_zero() {
        let targets = [rect(125.0, 100.0, 20.0, 20.0)];
        assert_eq!(find_interaction(BODY(), Direction::Right, f32::NAN, &targets), None);
        assert_eq!(find_interaction(BODY(), Direction::Right, -5.0, &targets), None);
    }
}
