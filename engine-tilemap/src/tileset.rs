use engine_core::Color;
use engine_graphics::spritesheet::grid_cells;
use engine_graphics::Texture;
use std::path::Path;

/// Identifies a tile. `0` is empty; `1..=tile_count` are atlas tiles.
pub type TileId = u16;

/// The id meaning "no tile".
pub const EMPTY: TileId = 0;

/// An atlas image cut into a grid of equally sized tiles, plus per-tile
/// properties (currently: solid or not).
#[derive(Debug, Clone)]
pub struct Tileset {
    texture: Texture,
    tile_width: u32,
    tile_height: u32,
    margin: u32,
    spacing: u32,
    columns: u32,
    rows: u32,
    /// Indexed by tile id (index 0 = empty, never solid).
    solid: Vec<bool>,
}

impl Tileset {
    /// Cuts `texture` into `tile_width` x `tile_height` pixel tiles with no
    /// margin or spacing. A zero tile size yields a tileset with no tiles.
    pub fn new(texture: Texture, tile_width: u32, tile_height: u32) -> Self {
        let mut tileset = Self {
            texture,
            tile_width,
            tile_height,
            margin: 0,
            spacing: 0,
            columns: 0,
            rows: 0,
            solid: Vec::new(),
        };
        tileset.recompute_grid();
        tileset
    }

    /// Loads a PNG atlas from disk and cuts it into tiles.
    pub fn from_png<P: AsRef<Path>>(
        path: P,
        tile_width: u32,
        tile_height: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self::new(Texture::load_png(path)?, tile_width, tile_height))
    }

    /// Sets the border around the atlas (`margin`) and the gap between tiles
    /// (`spacing`), in pixels, as exported by tools like Tiled.
    pub fn with_margin_spacing(mut self, margin: u32, spacing: u32) -> Self {
        self.margin = margin;
        self.spacing = spacing;
        self.recompute_grid();
        self
    }

    fn recompute_grid(&mut self) {
        self.columns = grid_cells(self.texture.width, self.tile_width, self.margin, self.spacing);
        self.rows = grid_cells(self.texture.height, self.tile_height, self.margin, self.spacing);
        let count = self.tile_count() as usize;
        self.solid.resize(count + 1, false);
        self.solid.truncate(count + 1);
    }

    /// Number of tiles in the atlas (ids `1..=tile_count`).
    pub fn tile_count(&self) -> u32 {
        (self.columns as u64 * self.rows as u64).min(TileId::MAX as u64) as u32
    }

    pub fn columns(&self) -> u32 {
        self.columns
    }

    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// Size of one tile in atlas pixels.
    pub fn tile_size_px(&self) -> (u32, u32) {
        (self.tile_width, self.tile_height)
    }

    pub fn texture(&self) -> &Texture {
        &self.texture
    }

    /// Whether `id` refers to a real atlas tile (not empty, not out of range).
    pub fn is_valid_id(&self, id: TileId) -> bool {
        id != EMPTY && (id as u32) <= self.tile_count()
    }

    /// Marks a tile as solid (blocks movement) or not. Invalid ids are ignored.
    pub fn set_solid(&mut self, id: TileId, solid: bool) {
        if self.is_valid_id(id) {
            self.solid[id as usize] = solid;
        }
    }

    /// Builder form of [`set_solid`](Self::set_solid): marks every id in `ids` solid.
    pub fn with_solid(mut self, ids: &[TileId]) -> Self {
        for &id in ids {
            self.set_solid(id, true);
        }
        self
    }

    pub fn is_solid(&self, id: TileId) -> bool {
        self.solid.get(id as usize).copied().unwrap_or(false)
    }

    /// Reads the color at (`u`, `v`) inside tile `id`, where both run over
    /// `[0, 1)` (nearest-neighbour). Empty or invalid ids are transparent.
    pub fn sample(&self, id: TileId, u: f32, v: f32) -> Color {
        if !self.is_valid_id(id) {
            return Color::TRANSPARENT;
        }
        let index = id as u32 - 1;
        let col = index % self.columns;
        let row = index / self.columns;

        // `as u32` saturates (negative/NaN -> 0), so bad u/v can't escape the tile.
        let dx = ((u * self.tile_width as f32) as u32).min(self.tile_width - 1);
        let dy = ((v * self.tile_height as f32) as u32).min(self.tile_height - 1);

        let x = self.margin + col * (self.tile_width + self.spacing) + dx;
        let y = self.margin + row * (self.tile_height + self.spacing) + dy;
        self.texture.get_pixel(x, y).unwrap_or(Color::TRANSPARENT)
    }
}

#[cfg(test)]
pub(crate) fn test_tileset(colors: &[Color], tile: u32) -> Tileset {
    // A single row of `tile` x `tile` tiles, each filled with one color.
    let mut tex = Texture::new(tile * colors.len() as u32, tile);
    for (i, c) in colors.iter().enumerate() {
        for y in 0..tile {
            for x in 0..tile {
                tex.set_pixel(i as u32 * tile + x, y, *c);
            }
        }
    }
    Tileset::new(tex, tile, tile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_grid_dimensions() {
        let ts = Tileset::new(Texture::new(64, 32), 16, 16);
        assert_eq!((ts.columns(), ts.rows(), ts.tile_count()), (4, 2, 8));

        // 1px margin and 2px spacing: (64 - 2 - 16) / 18 + 1 = 3 columns
        let ts = Tileset::new(Texture::new(64, 32), 16, 16).with_margin_spacing(1, 2);
        assert_eq!(ts.columns(), 3);
        assert_eq!(ts.rows(), 1);
    }

    #[test]
    fn test_degenerate_tilesets_have_no_tiles() {
        assert_eq!(Tileset::new(Texture::new(64, 64), 0, 16).tile_count(), 0);
        assert_eq!(Tileset::new(Texture::new(8, 8), 16, 16).tile_count(), 0);
        assert_eq!(Tileset::new(Texture::new(0, 0), 16, 16).tile_count(), 0);
        let ts = Tileset::new(Texture::new(64, 64), 16, 16).with_margin_spacing(u32::MAX, u32::MAX);
        assert_eq!(ts.tile_count(), 0);
        assert_eq!(ts.sample(1, 0.5, 0.5), Color::TRANSPARENT);
    }

    #[test]
    fn test_sample_picks_the_right_tile() {
        let colors = [Color::RED, Color::GREEN, Color::BLUE];
        let ts = test_tileset(&colors, 4);
        assert_eq!(ts.sample(1, 0.5, 0.5), Color::RED);
        assert_eq!(ts.sample(2, 0.0, 0.0), Color::GREEN);
        assert_eq!(ts.sample(3, 0.99, 0.99), Color::BLUE);
    }

    #[test]
    fn test_sample_respects_margin_and_spacing() {
        // 2 tiles of 2x2 with 1px margin and 1px spacing -> width 1+2+1+2+1 = 7
        let mut tex = Texture::new(7, 4);
        tex.clear(Color::BLACK);
        for y in 1..3 {
            for x in 1..3 {
                tex.set_pixel(x, y, Color::RED);
            }
            for x in 4..6 {
                tex.set_pixel(x, y, Color::GREEN);
            }
        }
        let ts = Tileset::new(tex, 2, 2).with_margin_spacing(1, 1);
        assert_eq!(ts.tile_count(), 2);
        assert_eq!(ts.sample(1, 0.0, 0.0), Color::RED);
        assert_eq!(ts.sample(1, 0.99, 0.99), Color::RED);
        assert_eq!(ts.sample(2, 0.0, 0.0), Color::GREEN);
        assert_eq!(ts.sample(2, 0.99, 0.99), Color::GREEN);
    }

    #[test]
    fn test_sample_is_transparent_for_empty_and_invalid_and_clamps_uv() {
        let ts = test_tileset(&[Color::RED], 4);
        assert_eq!(ts.sample(EMPTY, 0.5, 0.5), Color::TRANSPARENT);
        assert_eq!(ts.sample(2, 0.5, 0.5), Color::TRANSPARENT);
        assert_eq!(ts.sample(u16::MAX, 0.5, 0.5), Color::TRANSPARENT);
        // out-of-range / NaN u,v stay inside the tile
        assert_eq!(ts.sample(1, -5.0, 9.0), Color::RED);
        assert_eq!(ts.sample(1, f32::NAN, f32::INFINITY), Color::RED);
    }

    #[test]
    fn test_solid_flags() {
        let mut ts = test_tileset(&[Color::RED, Color::GREEN, Color::BLUE], 2).with_solid(&[1, 3]);
        assert!(ts.is_solid(1) && !ts.is_solid(2) && ts.is_solid(3));
        assert!(!ts.is_solid(EMPTY));
        ts.set_solid(EMPTY, true); // ignored
        ts.set_solid(99, true); // ignored
        assert!(!ts.is_solid(EMPTY) && !ts.is_solid(99));
        ts.set_solid(1, false);
        assert!(!ts.is_solid(1));
    }
}
