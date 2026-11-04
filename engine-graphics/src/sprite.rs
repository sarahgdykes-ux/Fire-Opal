use std::sync::Arc;

use engine_core::{Mat3, Rect, Vec2, Color};

use crate::animation::AnimationFrame;
use crate::texture::Texture;

/// A textured quad placed in the world. Draw it with
/// [`Renderer::draw_sprite`](crate::Renderer::draw_sprite).
///
/// - The drawn size is the source region's size in texels times `scale`, so
///   `scale = 1` means one world unit per texel.
/// - `pivot` is the point of the sprite (as a fraction of its size, `(0,0)` =
///   top-left, `(1,1)` = bottom-right) that sits exactly on `position`, and
///   that `rotation` and `scale` pivot around. The default `(0.5, 0.5)` is the
///   centre; `(0.5, 1.0)` is bottom-centre, handy for characters standing on
///   the ground.
/// - `rotation` is in radians; positive turns clockwise on screen (y points down).
/// - `source` picks a sub-rectangle of the texture (in texels), e.g. one frame
///   of a sprite sheet. `None` draws the whole texture.
/// - `color` tints the texture (it is multiplied in); its alpha fades the sprite.
#[derive(Debug, Clone)]
pub struct Sprite {
    pub texture: Arc<Texture>,
    pub source: Option<Rect>,
    pub position: Vec2,
    pub scale: Vec2,
    pub rotation: f32,
    pub pivot: Vec2,
    /// Shifts the image inside the sprite, in texels (used by animation frames).
    pub offset: Vec2,
    pub flip_x: bool,
    pub flip_y: bool,
    pub color: Color,
    pub z_index: f32,
    pub visible: bool,
}

/// A sprite with its source region clamped to the texture and the
/// texel-to-world transform worked out. `None` if it can't be drawn.
pub(crate) struct ResolvedSprite {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub texel_to_world: Mat3,
}

impl Sprite {
    pub fn new(texture: impl Into<Arc<Texture>>) -> Self {
        Self {
            texture: texture.into(),
            source: None,
            position: Vec2::ZERO,
            scale: Vec2::ONE,
            rotation: 0.0,
            pivot: Vec2::new(0.5, 0.5),
            offset: Vec2::ZERO,
            flip_x: false,
            flip_y: false,
            color: Color::WHITE,
            z_index: 0.0,
            visible: true,
        }
    }

    pub fn with_position(mut self, position: Vec2) -> Self {
        self.position = position;
        self
    }

    pub fn with_scale(mut self, scale: Vec2) -> Self {
        self.scale = scale;
        self
    }

    pub fn with_pivot(mut self, pivot: Vec2) -> Self {
        self.pivot = pivot;
        self
    }

    pub fn with_source(mut self, source: Rect) -> Self {
        self.source = Some(source);
        self
    }

    /// The source region as whole texels `(x, y, width, height)`, clamped to
    /// the texture. `None` if it is empty, outside the texture or not finite.
    pub fn source_pixels(&self) -> Option<(u32, u32, u32, u32)> {
        let (tw, th) = (self.texture.width as f32, self.texture.height as f32);
        let r = self.source.unwrap_or_else(|| Rect::new(Vec2::ZERO, Vec2::new(tw, th)));
        let finite = [r.min.x, r.min.y, r.max.x, r.max.y].iter().all(|v| v.is_finite());
        if !finite {
            return None;
        }
        let x0 = r.min.x.min(r.max.x).floor().clamp(0.0, tw);
        let y0 = r.min.y.min(r.max.y).floor().clamp(0.0, th);
        let x1 = r.min.x.max(r.max.x).ceil().clamp(0.0, tw);
        let y1 = r.min.y.max(r.max.y).ceil().clamp(0.0, th);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some((x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
    }

    /// Size of the source region in texels (before `scale`), or zero if there is none.
    pub fn size(&self) -> Vec2 {
        self.source_pixels()
            .map_or(Vec2::ZERO, |(_, _, w, h)| Vec2::new(w as f32, h as f32))
    }

    pub(crate) fn resolve(&self) -> Option<ResolvedSprite> {
        let (x, y, width, height) = self.source_pixels()?;

        let sx = if self.flip_x { -self.scale.x } else { self.scale.x };
        let sy = if self.flip_y { -self.scale.y } else { self.scale.y };
        let usable = |v: f32| v.is_finite() && v.abs() > 1e-6;
        let finite = |v: Vec2| v.x.is_finite() && v.y.is_finite();
        if !usable(sx)
            || !usable(sy)
            || !finite(self.position)
            || !finite(self.pivot)
            || !finite(self.offset)
            || !self.rotation.is_finite()
        {
            return None;
        }

        // texel -> (shift so the pivot is the origin) -> scale -> rotate -> move to `position`
        let anchor = Vec2::new(
            self.pivot.x * width as f32 - self.offset.x,
            self.pivot.y * height as f32 - self.offset.y,
        );
        let texel_to_world = Mat3::translation(self.position)
            .mul(Mat3::rotation(self.rotation))
            .mul(Mat3::scale(Vec2::new(sx, sy)))
            .mul(Mat3::translation(Vec2::new(-anchor.x, -anchor.y)));

        Some(ResolvedSprite { x, y, width, height, texel_to_world })
    }

    /// Transform from texel coordinates of the source region (`(0,0)` = its
    /// top-left) to world space. Identity if the sprite can't be drawn.
    pub fn transform(&self) -> Mat3 {
        self.resolve().map_or(Mat3::IDENTITY, |r| r.texel_to_world)
    }

    /// World-space axis-aligned bounding box of the drawn quad (a zero-size
    /// rectangle at `position` if the sprite can't be drawn).
    pub fn bounds(&self) -> Rect {
        let Some(r) = self.resolve() else {
            return Rect::new(self.position, self.position);
        };
        let (w, h) = (r.width as f32, r.height as f32);
        let corners = [
            r.texel_to_world.transform_point(Vec2::new(0.0, 0.0)),
            r.texel_to_world.transform_point(Vec2::new(w, 0.0)),
            r.texel_to_world.transform_point(Vec2::new(w, h)),
            r.texel_to_world.transform_point(Vec2::new(0.0, h)),
        ];
        let mut min = corners[0];
        let mut max = corners[0];
        for c in &corners[1..] {
            min = Vec2::new(min.x.min(c.x), min.y.min(c.y));
            max = Vec2::new(max.x.max(c.x), max.y.max(c.y));
        }
        Rect::new(min, max)
    }

    /// Shows an animation frame: switches to its texture and region and
    /// applies its offset. Cheap when the texture is unchanged.
    pub fn apply_frame(&mut self, frame: &AnimationFrame) {
        if !Arc::ptr_eq(&self.texture, &frame.texture) {
            self.texture = frame.texture.clone();
        }
        self.source = frame.region;
        self.offset = frame.offset;
    }
}

#[derive(Debug, Clone, Default)]
pub struct SpriteBatch {
    sprites: Vec<Sprite>,
}

impl SpriteBatch {
    pub fn new() -> Self {
        Self {
            sprites: Vec::new(),
        }
    }

    pub fn add(&mut self, sprite: Sprite) {
        self.sprites.push(sprite);
    }

    pub fn remove(&mut self, index: usize) -> Option<Sprite> {
        if index < self.sprites.len() {
            Some(self.sprites.remove(index))
        } else {
            None
        }
    }

    pub fn get(&self, index: usize) -> Option<&Sprite> {
        self.sprites.get(index)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Sprite> {
        self.sprites.get_mut(index)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Sprite> {
        self.sprites.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Sprite> {
        self.sprites.iter_mut()
    }

    /// Sorts by `z_index` (lowest first). Sprites with equal z keep their
    /// order, and a NaN z-index can't panic.
    pub fn sort_by_z_index(&mut self) {
        self.sprites.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
    }

    pub fn len(&self) -> usize {
        self.sprites.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    pub fn clear(&mut self) {
        self.sprites.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sprite_creation() {
        let texture = Texture::new(32, 32);
        let sprite = Sprite::new(texture);

        assert_eq!(sprite.position, Vec2::ZERO);
        assert_eq!(sprite.scale, Vec2::ONE);
        assert_eq!(sprite.rotation, 0.0);
        assert_eq!(sprite.pivot, Vec2::new(0.5, 0.5));
        assert!(sprite.visible);
    }

    #[test]
    fn test_sprite_batch_add() {
        let mut batch = SpriteBatch::new();
        let texture = Texture::new(32, 32);
        let sprite = Sprite::new(texture);

        batch.add(sprite.clone());
        assert_eq!(batch.len(), 1);
    }

    #[test]
    fn test_sprite_batch_remove() {
        let mut batch = SpriteBatch::new();
        let texture = Texture::new(32, 32);
        let sprite = Sprite::new(texture);

        batch.add(sprite);
        let removed = batch.remove(0);
        assert!(removed.is_some());
        assert_eq!(batch.len(), 0);
    }

    #[test]
    fn test_sprite_batch_sort() {
        let mut batch = SpriteBatch::new();
        let texture = Arc::new(Texture::new(32, 32));

        let mut sprite1 = Sprite::new(texture.clone());
        sprite1.z_index = 2.0;

        let mut sprite2 = Sprite::new(texture.clone());
        sprite2.z_index = 1.0;

        let mut sprite3 = Sprite::new(texture);
        sprite3.z_index = 3.0;

        batch.add(sprite1);
        batch.add(sprite2);
        batch.add(sprite3);

        batch.sort_by_z_index();

        assert_eq!(batch.sprites[0].z_index, 1.0);
        assert_eq!(batch.sprites[1].z_index, 2.0);
        assert_eq!(batch.sprites[2].z_index, 3.0);
    }

    #[test]
    fn test_sort_with_nan_z_does_not_panic() {
        let tex = Arc::new(Texture::new(2, 2));
        let mut batch = SpriteBatch::new();
        for z in [1.0, f32::NAN, 0.0] {
            let mut s = Sprite::new(tex.clone());
            s.z_index = z;
            batch.add(s);
        }
        batch.sort_by_z_index();
        assert_eq!(batch.len(), 3);
    }

    #[test]
    fn test_clones_share_the_texture() {
        let a = Sprite::new(Texture::new(64, 64));
        let b = a.clone();
        assert!(Arc::ptr_eq(&a.texture, &b.texture));
    }

    #[test]
    fn test_size_and_source_clamping() {
        let mut s = Sprite::new(Texture::new(32, 16));
        assert_eq!(s.size(), Vec2::new(32.0, 16.0));

        s.source = Some(Rect::from_min_size(Vec2::new(8.0, 4.0), Vec2::new(8.0, 8.0)));
        assert_eq!(s.source_pixels(), Some((8, 4, 8, 8)));

        // partly outside: clamped to the texture
        s.source = Some(Rect::from_min_size(Vec2::new(28.0, 12.0), Vec2::new(10.0, 10.0)));
        assert_eq!(s.source_pixels(), Some((28, 12, 4, 4)));

        // fractional edges grow outward to whole texels
        s.source = Some(Rect::new(Vec2::new(1.5, 1.5), Vec2::new(3.2, 3.2)));
        assert_eq!(s.source_pixels(), Some((1, 1, 3, 3)));

        // unusable regions
        for bad in [
            Rect::from_min_size(Vec2::new(100.0, 0.0), Vec2::new(5.0, 5.0)),
            Rect::from_min_size(Vec2::new(0.0, 0.0), Vec2::new(0.0, 5.0)),
            Rect::from_min_size(Vec2::new(f32::NAN, 0.0), Vec2::new(5.0, 5.0)),
        ] {
            s.source = Some(bad);
            assert_eq!(s.source_pixels(), None);
            assert_eq!(s.size(), Vec2::ZERO);
        }
        // an inverted rect is normalized
        s.source = Some(Rect { min: Vec2::new(8.0, 8.0), max: Vec2::new(0.0, 0.0) });
        assert_eq!(s.source_pixels(), Some((0, 0, 8, 8)));
    }

    fn approx(a: Vec2, b: Vec2) -> bool {
        (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3
    }

    #[test]
    fn test_pivot_decides_what_sits_on_position() {
        let mut s = Sprite::new(Texture::new(10, 20)).with_position(Vec2::new(100.0, 50.0));
        // centre pivot: texel (5, 10) lands on the position
        assert!(approx(s.transform().transform_point(Vec2::new(5.0, 10.0)), Vec2::new(100.0, 50.0)));
        assert_eq!(s.bounds().min, Vec2::new(95.0, 40.0));
        assert_eq!(s.bounds().max, Vec2::new(105.0, 60.0));

        // bottom-centre pivot: the sprite stands on the position
        s.pivot = Vec2::new(0.5, 1.0);
        assert_eq!(s.bounds().min, Vec2::new(95.0, 30.0));
        assert_eq!(s.bounds().max, Vec2::new(105.0, 50.0));

        // scale grows it around the pivot
        s.scale = Vec2::new(2.0, 2.0);
        assert_eq!(s.bounds().min, Vec2::new(90.0, 10.0));
        assert_eq!(s.bounds().max, Vec2::new(110.0, 50.0));
    }

    #[test]
    fn test_rotation_turns_about_the_pivot_clockwise() {
        let mut s = Sprite::new(Texture::new(10, 10)).with_pivot(Vec2::new(0.0, 0.0));
        s.rotation = std::f32::consts::FRAC_PI_2;
        // the texel at (10, 0) (top-right) swings clockwise to below the pivot
        assert!(approx(s.transform().transform_point(Vec2::new(10.0, 0.0)), Vec2::new(0.0, 10.0)));
        let b = s.bounds();
        assert!(approx(b.min, Vec2::new(-10.0, 0.0)) && approx(b.max, Vec2::new(0.0, 10.0)));
    }

    #[test]
    fn test_flip_mirrors_about_the_pivot() {
        let mut s = Sprite::new(Texture::new(10, 10)).with_position(Vec2::new(50.0, 50.0));
        let before = s.bounds();
        s.flip_x = true; // centre pivot: same footprint
        assert!(approx(s.bounds().min, before.min) && approx(s.bounds().max, before.max));

        s.pivot = Vec2::new(0.0, 0.5); // left-edge pivot: flipping swings it to the left
        assert!(approx(s.bounds().min, Vec2::new(40.0, 45.0)));
        assert!(approx(s.bounds().max, Vec2::new(50.0, 55.0)));
    }

    #[test]
    fn test_undrawable_sprites_resolve_to_nothing() {
        let base = Sprite::new(Texture::new(8, 8));
        let mut zero = base.clone();
        zero.scale = Vec2::new(0.0, 1.0);
        let mut nan = base.clone();
        nan.position = Vec2::new(f32::NAN, 0.0);
        let mut rot = base.clone();
        rot.rotation = f32::INFINITY;
        let empty = Sprite::new(Texture::new(0, 0));
        for s in [zero, nan, rot, empty] {
            assert!(s.resolve().is_none());
            assert_eq!(s.transform(), Mat3::IDENTITY);
            let b = s.bounds(); // zero-sized (written so a NaN position also passes)
            assert!(!(b.width() > 0.0) && !(b.height() > 0.0));
        }
    }

    #[test]
    fn test_apply_frame() {
        use crate::animation::AnimationFrame;
        let tex = Arc::new(Texture::new(32, 16));
        let mut s = Sprite::new(tex.clone());
        let frame = AnimationFrame::from_region(
            tex.clone(),
            Rect::from_min_size(Vec2::new(16.0, 0.0), Vec2::new(16.0, 16.0)),
            0.1,
        )
        .with_offset(Vec2::new(2.0, 0.0));
        s.apply_frame(&frame);
        assert_eq!(s.source_pixels(), Some((16, 0, 16, 16)));
        assert_eq!(s.offset, Vec2::new(2.0, 0.0));
        assert!(Arc::ptr_eq(&s.texture, &tex));

        // a frame from another texture swaps it in
        let other = AnimationFrame::new(Texture::new(4, 4), 0.1);
        s.apply_frame(&other);
        assert_eq!(s.source, None);
        assert_eq!(s.size(), Vec2::new(4.0, 4.0));
    }
}
