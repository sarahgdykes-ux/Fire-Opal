use engine_core::Vec2;
use engine_tiled::TiledMap;

use crate::error::TileMapError;
use crate::layer::TileLayer;
use crate::map::TileMap;
use crate::tileset::Tileset;

impl TileMap {
    /// Builds a map from a parsed Tiled map (see the `engine-tiled` crate).
    ///
    /// Every Tiled tile layer becomes a layer, in order; layers hidden in
    /// Tiled stay hidden when rendering but still collide, so a hidden
    /// "collision" layer works. `tileset` supplies the art (e.g.
    /// `Tileset::from_png`); mark which tiles block movement either in code or
    /// from the map's own `solid` tile properties:
    ///
    /// ```ignore
    /// let tiled = TiledMap::from_json_str(&text)?;
    /// let tileset = Tileset::from_png("tiles.png", 16, 16)?.with_solid(&tiled.solid_tile_ids());
    /// let map = TileMap::from_tiled(&tiled, tileset, 2.0)?;
    /// ```
    ///
    /// `scale` is world units per Tiled pixel: 1.0 draws tiles at their pixel
    /// size, 2.0 draws 16px art at 32 units per tile.
    pub fn from_tiled(tiled: &TiledMap, tileset: Tileset, scale: f32) -> Result<TileMap, TileMapError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(TileMapError::new(format!("scale must be positive, got {scale}")));
        }
        let tile_size = Vec2::new(tiled.tile_width as f32 * scale, tiled.tile_height as f32 * scale);
        let mut map = TileMap::new(tileset, tile_size, tiled.width, tiled.height);
        for data in &tiled.tile_layers {
            let mut layer = TileLayer::from_vec(data.name.clone(), tiled.width, tiled.height, data.tiles.clone())?;
            layer.visible = data.visible;
            map.add_layer(layer)?;
        }
        Ok(map)
    }
}
