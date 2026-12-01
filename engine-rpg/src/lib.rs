//! Building blocks for top-down 2D RPGs: four-way facing, walk/idle clip
//! selection, Y-sorting, spawn points / warps read from Tiled maps, text
//! wrapping, branching dialogue, "talk to the thing in front of me", items and
//! inventory, list menus, save files, and turn-based combat with levelling.
//! Everything here is plain logic (no window, no rendering), so it is easy to
//! test and to reuse from any game loop.

pub mod combat;
pub mod dialogue;
pub mod direction;
pub mod hero;
pub mod interaction;
pub mod inventory;
pub mod menu;
pub mod mover;
pub mod objects;
pub mod rng;
pub mod save;
pub mod text;
pub mod ysort;

pub use combat::{roll_damage, Action, Battle, CombatError, Event, EventKind, Fighter, Outcome, Stats};
pub use dialogue::{Choice, Conversation, DialogueError, Node, Script};
pub use direction::Direction;
pub use hero::Hero;
pub use interaction::{find_interaction, interaction_probe};
pub use inventory::{Inventory, InventoryError, ItemDb, ItemDef, Slot};
pub use menu::ListMenu;
pub use rng::Rng;
pub use save::{SaveData, SaveError};
pub use mover::TopDownMover;
pub use objects::{MapObjects, ObjectError, Prop, Spawn, Warp};
pub use text::{char_count, reveal, wrap_text};
pub use ysort::y_sort;
