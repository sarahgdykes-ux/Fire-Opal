//! Building blocks for top-down 2D RPGs: four-way facing, walk/idle clip
//! selection and Y-sorting. Everything here is plain logic (no window, no
//! rendering), so it is easy to test and to reuse from any game loop.

pub mod direction;
pub mod mover;
pub mod ysort;

pub use direction::Direction;
pub use mover::TopDownMover;
pub use ysort::y_sort;
