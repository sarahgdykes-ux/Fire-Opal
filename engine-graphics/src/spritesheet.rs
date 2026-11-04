use std::path::Path;
use std::sync::Arc;

use engine_core::{Rect, Vec2};

use crate::animation::{Animation, AnimationFrame, AnimationPlayMode};
use crate::sprite::Sprite;
use crate::texture::Texture;

/// How many `tile`-sized cells fit along an axis of `total` pixels, given a
/// `margin` around the image and `spacing` between cells. Never panics or
/// underflows, whatever the inputs.
pub fn grid_cells(total: u32, tile: u32, margin: u32, spacing: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    let usable = total.saturating_sub(margin.saturating_mul(2));
    if usable < tile {
        return 0;
    }
    (usable - tile) / tile.saturating_add(spacing) + 1
}

/// A texture cut into a grid of equally sized frames (a "sprite sheet").
/// Frame `0` is the top-left cell and numbering runs left to right, then down.
/// The texture is shared (`Arc`), so sprites and animations made from one
/// sheet don't copy the pixels.
#[derive(Debug, Clone)]
pub struct SpriteSheet {
    texture: Arc<Texture>,
    frame_width: u32,
    frame_height: u32,
    margin: u32,
    spacing: u32,
    columns: u32,
    rows: u32,
}

impl SpriteSheet {
    /// Cuts `texture` into `frame_width` x `frame_height` pixel frames. A zero
    /// frame size yields a sheet with no frames.
    pub fn new(texture: impl Into<Arc<Texture>>, frame_width: u32, frame_height: u32) -> Self {
        let mut sheet = Self {
            texture: texture.into(),
            frame_width,
            frame_height,
            margin: 0,
            spacing: 0,
            columns: 0,
            rows: 0,
        };
        sheet.recompute_grid();
        sheet
    }

    /// Loads a PNG sprite sheet from disk and cuts it into frames.
    pub fn from_png<P: AsRef<Path>>(
        path: P,
        frame_width: u32,
        frame_height: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self::new(Texture::load_png(path)?, frame_width, frame_height))
    }

    /// Sets the border around the sheet and the gap between frames, in pixels.
    pub fn with_margin_spacing(mut self, margin: u32, spacing: u32) -> Self {
        self.margin = margin;
        self.spacing = spacing;
        self.recompute_grid();
        self
    }

    fn recompute_grid(&mut self) {
        self.columns = grid_cells(self.texture.width, self.frame_width, self.margin, self.spacing);
        self.rows = grid_cells(self.texture.height, self.frame_height, self.margin, self.spacing);
    }

    pub fn texture(&self) -> &Arc<Texture> {
        &self.texture
    }

    pub fn frame_size(&self) -> (u32, u32) {
        (self.frame_width, self.frame_height)
    }

    pub fn columns(&self) -> u32 {
        self.columns
    }

    pub fn rows(&self) -> u32 {
        self.rows
    }

    pub fn frame_count(&self) -> usize {
        self.columns as usize * self.rows as usize
    }

    /// The pixel rectangle of frame `index` inside the texture, or `None` if
    /// there is no such frame.
    pub fn frame_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.frame_count() {
            return None;
        }
        let col = (index % self.columns as usize) as u32;
        let row = (index / self.columns as usize) as u32;
        let x = self.margin + col * (self.frame_width + self.spacing);
        let y = self.margin + row * (self.frame_height + self.spacing);
        Some(Rect::from_min_size(
            Vec2::new(x as f32, y as f32),
            Vec2::new(self.frame_width as f32, self.frame_height as f32),
        ))
    }

    /// A sprite showing frame `index`.
    pub fn sprite(&self, index: usize) -> Option<Sprite> {
        let mut sprite = Sprite::new(self.texture.clone());
        sprite.source = Some(self.frame_rect(index)?);
        Some(sprite)
    }

    /// An animation frame showing sheet frame `index` for `duration` seconds.
    pub fn animation_frame(&self, index: usize, duration: f32) -> Option<AnimationFrame> {
        Some(AnimationFrame::from_region(
            self.texture.clone(),
            self.frame_rect(index)?,
            duration,
        ))
    }

    /// Builds an animation from sheet frame indices played at `fps` frames per
    /// second. Indices that don't exist are skipped; a non-positive or
    /// non-finite `fps` falls back to 10.
    pub fn animation(
        &self,
        frames: impl IntoIterator<Item = usize>,
        fps: f32,
        mode: AnimationPlayMode,
    ) -> Animation {
        let fps = if fps.is_finite() && fps > 0.0 { fps } else { 10.0 };
        let duration = 1.0 / fps;
        let frames = frames
            .into_iter()
            .filter_map(|i| self.animation_frame(i, duration))
            .collect();
        Animation::new(frames, mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_grid_cells() {
        assert_eq!(grid_cells(64, 16, 0, 0), 4);
        assert_eq!(grid_cells(64, 16, 1, 2), 3);
        assert_eq!(grid_cells(8, 16, 0, 0), 0);
        assert_eq!(grid_cells(64, 0, 0, 0), 0);
        assert_eq!(grid_cells(64, 16, u32::MAX, u32::MAX), 0);
        assert_eq!(grid_cells(u32::MAX, 1, 0, u32::MAX), 1);
    }

    #[test]
    fn test_frame_layout() {
        let sheet = SpriteSheet::new(Texture::new(64, 32), 16, 16);
        assert_eq!((sheet.columns(), sheet.rows(), sheet.frame_count()), (4, 2, 8));

        let r = sheet.frame_rect(5).unwrap(); // second row, second column
        assert_eq!((r.min, r.max), (Vec2::new(16.0, 16.0), Vec2::new(32.0, 32.0)));
        assert!(sheet.frame_rect(8).is_none());
    }

    #[test]
    fn test_margin_and_spacing() {
        // 2 frames of 4x4 with 1px margin and 2px spacing: width 1+4+2+4+1 = 12
        let sheet = SpriteSheet::new(Texture::new(12, 6), 4, 4).with_margin_spacing(1, 2);
        assert_eq!(sheet.frame_count(), 2);
        assert_eq!(sheet.frame_rect(0).unwrap().min, Vec2::new(1.0, 1.0));
        assert_eq!(sheet.frame_rect(1).unwrap().min, Vec2::new(7.0, 1.0));
    }

    #[test]
    fn test_degenerate_sheets_have_no_frames() {
        assert_eq!(SpriteSheet::new(Texture::new(64, 64), 0, 16).frame_count(), 0);
        assert_eq!(SpriteSheet::new(Texture::new(8, 8), 16, 16).frame_count(), 0);
        assert!(SpriteSheet::new(Texture::new(8, 8), 16, 16).sprite(0).is_none());
    }

    #[test]
    fn test_sprites_and_animations_share_the_texture() {
        let sheet = SpriteSheet::new(Texture::new(64, 16), 16, 16);
        let sprite = sheet.sprite(2).unwrap();
        assert!(Arc::ptr_eq(&sprite.texture, sheet.texture()));
        assert_eq!(sprite.source.unwrap().min.x, 32.0);

        let anim = sheet.animation([0, 1, 99, 3], 10.0, AnimationPlayMode::Loop);
        assert_eq!(anim.frames.len(), 3, "the missing frame 99 is skipped");
        assert!((anim.frames[0].duration - 0.1).abs() < 1e-6);
        assert!(Arc::ptr_eq(&anim.frames[0].texture, sheet.texture()));
        assert_eq!(anim.frames[2].region.unwrap().min.x, 48.0);

        // bad fps falls back instead of producing zero/infinite durations
        for fps in [0.0, -5.0, f32::NAN, f32::INFINITY] {
            let a = sheet.animation([0], fps, AnimationPlayMode::Loop);
            assert!((a.frames[0].duration - 0.1).abs() < 1e-6, "fps {fps}");
        }
    }
}
