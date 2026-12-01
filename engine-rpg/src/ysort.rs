/// Sorts drawables so things lower on the screen draw later (in front).
/// `feet_y` returns the world y of an item's feet (its ground contact point).
/// The sort is stable and tolerates NaN (it sorts last), so equal or invalid
/// keys never reorder or panic.
pub fn y_sort<T>(items: &mut [T], feet_y: impl Fn(&T) -> f32) {
    items.sort_by(|a, b| feet_y(a).total_cmp(&feet_y(b)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_feet_draw_later() {
        let mut v = vec![("npc", 90.0), ("tree", 40.0), ("player", 65.0)];
        y_sort(&mut v, |i| i.1);
        assert_eq!(v.iter().map(|i| i.0).collect::<Vec<_>>(), ["tree", "player", "npc"]);
    }

    #[test]
    fn equal_keys_keep_their_order() {
        let mut v = vec![("a", 10.0), ("b", 10.0), ("c", 10.0)];
        y_sort(&mut v, |i| i.1);
        assert_eq!(v.iter().map(|i| i.0).collect::<Vec<_>>(), ["a", "b", "c"]);
    }

    #[test]
    fn nan_does_not_panic() {
        let mut v = vec![f32::NAN, 1.0, 0.0];
        y_sort(&mut v, |i| *i);
        assert_eq!(v[0], 0.0);
        assert_eq!(v[1], 1.0);
    }
}
