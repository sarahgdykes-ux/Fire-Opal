//! Tile-based maps: a [`Tileset`] (atlas image), one or more [`TileLayer`]s
//! of tile ids, and a [`TileMap`] that ties them together with world-space
//! queries, AABB-vs-tile collision and camera-aware rendering.
//!
//! Conventions:
//! - Tile id `0` is "empty". Ids `1..=N` pick atlas tiles left-to-right,
//!   top-to-bottom (the same numbering Tiled uses for its `gid`s).
//! - The map's top-left corner is world position `(0, 0)`; +y points down.
//! - Whether a tile blocks movement is a per-tile property of the tileset
//!   (see [`Tileset::set_solid`]).

pub mod collision;
pub mod error;
pub mod layer;
pub mod map;
pub mod render;
pub mod tiled;
pub mod tileset;

pub use collision::MoveResult;
pub use error::TileMapError;
pub use layer::TileLayer;
pub use map::TileMap;
pub use tileset::{TileId, Tileset, EMPTY};
