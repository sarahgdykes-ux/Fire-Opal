//! Building blocks for top-down 2D RPGs: four-way facing, walk/idle clip
//! selection, Y-sorting, spawn points / warps read from Tiled maps, text
//! wrapping, branching dialogue and "talk to the thing in front of me".
//! Everything here is plain logic (no window, no rendering), so it is easy to
//! test and to reuse from any game loop.

pub mod dialogue;
pub mod direction;
pub mod interaction;
pub mod mover;
pub mod objects;
pub mod text;
pub mod ysort;

pub use dialogue::{Choice, Conversation, DialogueError, Node, Script};
pub use direction::Direction;
pub use interaction::{find_interaction, interaction_probe};
pub use mover::TopDownMover;
pub use objects::{MapObjects, ObjectError, Prop, Spawn, Warp};
pub use text::{char_count, reveal, wrap_text};
pub use ysort::y_sort;
