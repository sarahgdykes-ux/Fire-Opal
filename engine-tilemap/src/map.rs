use engine_core::{Rect, Vec2};

use crate::error::TileMapError;
use crate::layer::TileLayer;
use crate::tileset::{TileId, Tileset};

/// A tile map: one [`Tileset`] shared by one or more equally sized
/// [`TileLayer`]s, drawn at `tile_size` world units per tile.
///
/// The map occupies world space from `(0, 0)` (top-left) to
/// [`world_size`](Self::world_size); +y points down.
#[derive(Debug, Clone)]
pub struct TileMap {
    pub(crate) tileset: Tileset,
    pub(crate) tile_size: Vec2,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) layers: Vec<TileLayer>,
    /// If `true` (the default) everything outside the map counts as solid, so
    /// entities can't walk off the edge. If `false`, outside is open space.
    pub out_of_bounds_solid: bool,
}

impl TileMap {
    /// Creates a map of `width` x `height` tiles. `tile_size` is the size of
    /// one tile in world units; a non-positive or non-finite component falls
    /// back to the tileset's pixel size (1 world unit per pixel).
    pub fn new(tileset: Tileset, tile_size: Vec2, width: u32, height: u32) -> Self {
        let (px_w, px_h) = tileset.tile_size_px();
        let valid = |v: f32, fallback: u32| {
            if v.is_finite() && v > 0.0 {
                v
            } else {
                (fallback as f32).max(1.0)
            }
        };
        let tile_size = Vec2::new(valid(tile_size.x, px_w), valid(tile_size.y, px_h));
        Self {
            tileset,
            tile_size,
            width,
            height,
            layers: Vec::new(),
            out_of_bounds_solid: true,
        }
    }

    /// Adds a layer drawn on top of the existing ones. Returns its index.
    /// The layer must match the map's tile dimensions.
    pub fn add_layer(&mut self, layer: TileLayer) -> Result<usize, TileMapError> {
        if layer.width() != self.width || layer.height() != self.height {
            return Err(TileMapError::new(format!(
                "layer '{}' is {}x{} but the map is {}x{}",
                layer.name,
                layer.width(),
                layer.height(),
                self.width,
                self.height
            )));
        }
        self.layers.push(layer);
        Ok(self.layers.len() - 1)
    }

    /// Adds an empty layer sized to the map. Returns its index.
    pub fn add_empty_layer(&mut self, name: impl Into<String>) -> Result<usize, TileMapError> {
        let layer = TileLayer::new(name, self.width, self.height)?;
        self.add_layer(layer)
    }

    pub fn tileset(&self) -> &Tileset {
        &self.tileset
    }

    pub fn tileset_mut(&mut self) -> &mut Tileset {
        &mut self.tileset
    }

    pub fn layers(&self) -> &[TileLayer] {
        &self.layers
    }

    pub fn layer(&self, index: usize) -> Option<&TileLayer> {
        self.layers.get(index)
    }

    pub fn layer_mut(&mut self, index: usize) -> Option<&mut TileLayer> {
        self.layers.get_mut(index)
    }

    /// Index of the first layer called `name`.
    pub fn layer_index(&self, name: &str) -> Option<usize> {
        self.layers.iter().position(|l| l.name == name)
    }

    /// Width in tiles.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in tiles.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Size of one tile in world units.
    pub fn tile_size(&self) -> Vec2 {
        self.tile_size
    }

    /// Size of the whole map in world units.
    pub fn world_size(&self) -> Vec2 {
        Vec2::new(
            self.width as f32 * self.tile_size.x,
            self.height as f32 * self.tile_size.y,
        )
    }

    /// The map's extent in world space, from `(0, 0)`.
    pub fn world_bounds(&self) -> Rect {
        Rect::new(Vec2::ZERO, self.world_size())
    }

    /// The tile coordinates containing a world position (may be outside the map).
    pub fn world_to_tile(&self, pos: Vec2) -> (i32, i32) {
        (
            (pos.x / self.tile_size.x).floor() as i32,
            (pos.y / self.tile_size.y).floor() as i32,
        )
    }

    /// The world-space rectangle covered by tile (`tx`, `ty`).
    pub fn tile_rect(&self, tx: i32, ty: i32) -> Rect {
        Rect::new(
            Vec2::new(tx as f32 * self.tile_size.x, ty as f32 * self.tile_size.y),
            Vec2::new(
                (tx as f32 + 1.0) * self.tile_size.x,
                (ty as f32 + 1.0) * self.tile_size.y,
            ),
        )
    }

    /// The tile id at (`tx`, `ty`) on `layer`; `0` if the layer or position doesn't exist.
    pub fn tile(&self, layer: usize, tx: i32, ty: i32) -> TileId {
        self.layers.get(layer).map_or(0, |l| l.get(tx, ty))
    }

    /// Sets a tile on `layer`. Returns `false` if the layer or position doesn't exist.
    pub fn set_tile(&mut self, layer: usize, tx: i32, ty: i32, id: TileId) -> bool {
        self.layers
            .get_mut(layer)
            .map_or(false, |l| l.set(tx, ty, id))
    }

    /// Whether tile (`tx`, `ty`) blocks movement: true if any layer has a
    /// solid tile there. Outside the map this is `out_of_bounds_solid`.
    /// Hidden layers still collide.
    pub fn is_solid_tile(&self, tx: i32, ty: i32) -> bool {
        if tx < 0 || ty < 0 || tx as u32 >= self.width || ty as u32 >= self.height {
            return self.out_of_bounds_solid;
        }
        self.layers
            .iter()
            .any(|l| self.tileset.is_solid(l.get(tx, ty)))
    }

    /// Whether the world position lies inside a solid tile.
    pub fn is_solid_at(&self, pos: Vec2) -> bool {
        let (tx, ty) = self.world_to_tile(pos);
        self.is_solid_tile(tx, ty)
    }

    /// Whether `rect` overlaps any solid tile (touching an edge doesn't count).
    pub fn overlaps_solid(&self, rect: Rect) -> bool {
        const EPS: f32 = 1e-4;
        let (x0, y0) = self.world_to_tile(Vec2::new(rect.min.x + EPS, rect.min.y + EPS));
        let (x1, y1) = self.world_to_tile(Vec2::new(rect.max.x - EPS, rect.max.y - EPS));

        let (w, h) = (self.width as i32, self.height as i32);

        // Every tile outside the map has the same solidity, so one check covers them all.
        let touches_outside = x0 < 0 || y0 < 0 || x1 >= w || y1 >= h;
        if touches_outside && self.out_of_bounds_solid {
            return true;
        }

        // Only the part inside the map needs scanning (this also bounds huge rects).
        for ty in y0.max(0)..=y1.min(h - 1) {
            for tx in x0.max(0)..=x1.min(w - 1) {
                if self.is_solid_tile(tx, ty) {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
pub(crate) fn test_map(rows: &[&str], tile: f32) -> TileMap {
    // '#' = tile 1 (solid), '.' = empty, 'o' = tile 2 (not solid)
    use crate::tileset::test_tileset;
    use engine_core::Color;
    let tileset = test_tileset(&[Color::RED, Color::GREEN], 4).with_solid(&[1]);
    let layer = TileLayer::from_ascii("main", rows, |c| match c {
        '#' => 1,
        'o' => 2,
        _ => 0,
    })
    .unwrap();
    let mut map = TileMap::new(tileset, Vec2::new(tile, tile), layer.width(), layer.height());
    map.add_layer(layer).unwrap();
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sizes_and_conversions() {
        let map = test_map(&["....", "....", "...."], 16.0);
        assert_eq!((map.width(), map.height()), (4, 3));
        assert_eq!(map.world_size(), Vec2::new(64.0, 48.0));
        assert_eq!(map.world_bounds().max, Vec2::new(64.0, 48.0));
        assert_eq!(map.world_to_tile(Vec2::new(17.0, 0.0)), (1, 0));
        assert_eq!(map.world_to_tile(Vec2::new(-0.1, -16.1)), (-1, -2)); // floors, not truncates
        let r = map.tile_rect(2, 1);
        assert_eq!((r.min, r.max), (Vec2::new(32.0, 16.0), Vec2::new(48.0, 32.0)));
    }

    #[test]
    fn test_invalid_tile_size_falls_back() {
        let ts = crate::tileset::test_tileset(&[engine_core::Color::RED], 4);
        let map = TileMap::new(ts.clone(), Vec2::new(0.0, f32::NAN), 2, 2);
        assert_eq!(map.tile_size(), Vec2::new(4.0, 4.0));
        let map = TileMap::new(ts, Vec2::new(-3.0, f32::INFINITY), 2, 2);
        assert_eq!(map.tile_size(), Vec2::new(4.0, 4.0));
    }

    #[test]
    fn test_layer_management() {
        let mut map = test_map(&["..", ".."], 8.0);
        assert!(map.add_layer(TileLayer::new("bad", 3, 2).unwrap()).is_err());
        let top = map.add_empty_layer("top").unwrap();
        assert_eq!(top, 1);
        assert_eq!(map.layer_index("top"), Some(1));
        assert_eq!(map.layer_index("nope"), None);
        assert!(map.set_tile(top, 1, 1, 2));
        assert_eq!(map.tile(top, 1, 1), 2);
        assert!(!map.set_tile(9, 0, 0, 1)); // no such layer
        assert!(!map.set_tile(top, 5, 5, 1)); // out of range
        assert_eq!(map.tile(9, 0, 0), 0);
    }

    #[test]
    fn test_solidity_uses_tileset_flags_across_layers() {
        let mut map = test_map(&["#o.", "..."], 10.0);
        assert!(map.is_solid_tile(0, 0));
        assert!(!map.is_solid_tile(1, 0)); // tile 2 is decoration
        assert!(!map.is_solid_tile(2, 0));

        let top = map.add_empty_layer("top").unwrap();
        map.set_tile(top, 2, 1, 1); // solid tile on a second layer
        assert!(map.is_solid_tile(2, 1));

        map.layer_mut(top).unwrap().visible = false;
        assert!(map.is_solid_tile(2, 1), "hidden layers still collide");

        assert!(map.is_solid_at(Vec2::new(5.0, 5.0)));
        assert!(!map.is_solid_at(Vec2::new(15.0, 5.0)));
    }

    #[test]
    fn test_out_of_bounds_solidity() {
        let mut map = test_map(&["..", ".."], 10.0);
        assert!(map.is_solid_tile(-1, 0) && map.is_solid_tile(0, 2) && map.is_solid_tile(99, 99));
        map.out_of_bounds_solid = false;
        assert!(!map.is_solid_tile(-1, 0) && !map.is_solid_tile(i32::MAX, i32::MIN));
    }

    #[test]
    fn test_overlaps_solid() {
        let mut map = test_map(&["....", "..#.", "...."], 10.0);
        // inside the solid tile
        assert!(map.overlaps_solid(Rect::from_min_size(Vec2::new(21.0, 11.0), Vec2::new(5.0, 5.0))));
        // merely touching its edge is not an overlap
        assert!(!map.overlaps_solid(Rect::from_min_size(Vec2::new(11.0, 11.0), Vec2::new(9.0, 9.0))));
        // sticking outside the map overlaps the solid border...
        assert!(map.overlaps_solid(Rect::from_min_size(Vec2::new(-1.0, 0.0), Vec2::new(5.0, 5.0))));
        assert!(map.overlaps_solid(Rect::from_min_size(Vec2::new(1.0e9, 1.0e9), Vec2::new(5.0, 5.0))));
        // ...unless the outside is open
        map.out_of_bounds_solid = false;
        assert!(!map.overlaps_solid(Rect::from_min_size(Vec2::new(-1.0, 0.0), Vec2::new(5.0, 5.0))));
        // a huge rect covering the whole map reaches the solid tile; must not hang
        assert!(map.overlaps_solid(Rect::from_min_size(Vec2::new(-1.0e9, -1.0e9), Vec2::new(2.0e9, 2.0e9))));
    }
}
