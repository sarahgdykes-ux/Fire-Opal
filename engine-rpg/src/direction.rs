use engine_core::Vec2;

/// One of the four directions a top-down character can face. +y is down,
/// matching the rest of the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Down,
    Up,
    Left,
    Right,
}

impl Direction {
    pub const ALL: [Direction; 4] = [Direction::Down, Direction::Up, Direction::Left, Direction::Right];

    /// The unit vector this direction points along.
    pub fn to_vector(self) -> Vec2 {
        match self {
            Direction::Down => Vec2::new(0.0, 1.0),
            Direction::Up => Vec2::new(0.0, -1.0),
            Direction::Left => Vec2::new(-1.0, 0.0),
            Direction::Right => Vec2::new(1.0, 0.0),
        }
    }

    /// The direction a vector mostly points along, or `None` for a zero or
    /// non-finite vector. A perfect diagonal resolves to the horizontal axis.
    pub fn from_vector(v: Vec2) -> Option<Direction> {
        if !v.x.is_finite() || !v.y.is_finite() || (v.x == 0.0 && v.y == 0.0) {
            return None;
        }
        Some(if v.x.abs() >= v.y.abs() {
            if v.x < 0.0 { Direction::Left } else { Direction::Right }
        } else if v.y < 0.0 {
            Direction::Up
        } else {
            Direction::Down
        })
    }

    pub fn opposite(self) -> Direction {
        match self {
            Direction::Down => Direction::Up,
            Direction::Up => Direction::Down,
            Direction::Left => Direction::Right,
            Direction::Right => Direction::Left,
        }
    }

    /// The direction called `name` (as returned by [`name`](Self::name)).
    pub fn from_name(name: &str) -> Option<Direction> {
        Direction::ALL.into_iter().find(|d| d.name() == name)
    }

    /// Lower-case name, handy for building animation clip names.
    pub fn name(self) -> &'static str {
        match self {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::Left => "left",
            Direction::Right => "right",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors_round_trip() {
        for d in Direction::ALL {
            assert_eq!(Direction::from_vector(d.to_vector()), Some(d));
            assert_eq!(d.opposite().opposite(), d);
            assert_eq!(d.opposite().to_vector(), -d.to_vector());
        }
    }

    #[test]
    fn names_round_trip() {
        for d in Direction::ALL {
            assert_eq!(Direction::from_name(d.name()), Some(d));
        }
        assert_eq!(Direction::from_name("Up"), None);
        assert_eq!(Direction::from_name(""), None);
    }

    #[test]
    fn dominant_axis_wins_and_ties_go_horizontal() {
        assert_eq!(Direction::from_vector(Vec2::new(0.3, 0.9)), Some(Direction::Down));
        assert_eq!(Direction::from_vector(Vec2::new(-0.9, -0.3)), Some(Direction::Left));
        assert_eq!(Direction::from_vector(Vec2::new(1.0, -1.0)), Some(Direction::Right));
    }

    #[test]
    fn zero_and_non_finite_have_no_direction() {
        assert_eq!(Direction::from_vector(Vec2::ZERO), None);
        assert_eq!(Direction::from_vector(Vec2::new(f32::NAN, 1.0)), None);
        assert_eq!(Direction::from_vector(Vec2::new(f32::INFINITY, 0.0)), None);
    }
}
