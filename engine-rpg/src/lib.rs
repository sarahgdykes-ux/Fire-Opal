//! Building blocks for top-down 2D RPGs: four-way facing, walk/idle clip
//! selection, Y-sorting, and spawn points / warps read from Tiled maps.
//! Everything here is plain logic (no window, no rendering), so it is easy to
//! test and to reuse from any game loop.

pub mod direction;
pub mod mover;
pub mod objects;
pub mod ysort;

pub use direction::Direction;
pub use mover::TopDownMover;
pub use objects::{MapObjects, ObjectError, Prop, Spawn, Warp};
pub use ysort::y_sort;
