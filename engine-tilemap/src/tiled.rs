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

#[cfg(test)]
mod tests {
    use super::*;
    use engine_graphics::Texture;

    const MAP: &str = r#"{
      "width":3,"height":2,"tilewidth":16,"tileheight":16,
      "tilesets":[{"firstgid":1,"name":"t","tilewidth":16,"tileheight":16,"columns":2,"tilecount":2,
        "tiles":[{"id":1,"properties":[{"name":"solid","type":"bool","value":true}]}]}],
      "layers":[
        {"type":"tilelayer","name":"ground","data":[1,1,1, 1,2,1]},
        {"type":"tilelayer","name":"detail","visible":false,"data":[0,0,0, 0,0,2]}
      ]}"#;

    fn tileset() -> Tileset {
        Tileset::new(Texture::new(32, 16), 16, 16)
    }

    #[test]
    fn builds_layers_in_order_with_tiles_and_visibility() {
        let tiled = TiledMap::from_json_str(MAP).unwrap();
        let map = TileMap::from_tiled(&tiled, tileset(), 2.0).unwrap();
        assert_eq!((map.width(), map.height()), (3, 2));
        assert_eq!(map.tile_size(), Vec2::new(32.0, 32.0));
        assert_eq!(map.layers().len(), 2);
        let ground = map.layer_index("ground").unwrap();
        assert_eq!(map.tile(ground, 1, 1), 2);
        assert_eq!(map.tile(ground, 0, 0), 1);
        let detail = map.layer_index("detail").unwrap();
        assert!(map.layer(ground).unwrap().visible);
        assert!(!map.layer(detail).unwrap().visible);
        assert_eq!(map.tile(detail, 2, 1), 2);
    }

    #[test]
    fn solid_tiles_from_the_map_block_movement_even_on_hidden_layers() {
        let tiled = TiledMap::from_json_str(MAP).unwrap();
        let tileset = tileset().with_solid(&tiled.solid_tile_ids());
        let map = TileMap::from_tiled(&tiled, tileset, 1.0).unwrap();
        assert_eq!(tiled.solid_tile_ids(), vec![2]);
        // Tile (1, 1) is id 2 (solid); tile (0, 0) is id 1 (open).
        assert!(map.is_solid_tile(1, 1));
        assert!(!map.is_solid_tile(0, 0));
        assert!(map.is_solid_tile(2, 1), "the hidden layer's solid tile still collides");
    }

    #[test]
    fn rejects_bad_scales() {
        let tiled = TiledMap::from_json_str(MAP).unwrap();
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(TileMap::from_tiled(&tiled, tileset(), scale).is_err(), "scale {scale}");
        }
    }
}
