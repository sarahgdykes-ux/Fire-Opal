//! Reader for maps saved from the [Tiled](https://www.mapeditor.org/) editor
//! as JSON (`.tmj` / `.json`). It has no dependencies and knows nothing about
//! rendering: it turns the file into plain data ([`TiledMap`]) that other
//! crates turn into tile maps, spawn points, warps and so on.
//!
//! Supported: finite orthogonal maps, CSV-encoded tile layers, object layers
//! (points, rectangles, custom properties), one embedded tileset.
//! Not supported (reported as [`TiledError::Unsupported`], never ignored
//! silently): infinite maps, base64/compressed layer data, external tilesets
//! (`.tsx`), more than one tileset. Group and image layers are skipped. Tile
//! flip/rotate flags are stripped and ignored.

pub mod error;
pub mod json;
pub mod map;
pub mod properties;

pub use error::TiledError;
pub use map::{ObjectLayer, MapObject, TileLayerData, TiledMap, TilesetInfo};
pub use properties::{Properties, PropertyValue};
