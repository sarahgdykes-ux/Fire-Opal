use engine_core::Vec2;
use engine_graphics::{Camera, Renderer};

use crate::map::TileMap;

impl TileMap {
    /// Draws every visible layer, bottom to top, as seen by `camera`.
    pub fn render(&self, renderer: &mut Renderer, camera: &Camera) {
        for index in 0..self.layers.len() {
            self.render_layer(index, renderer, camera);
        }
    }

    /// Draws a single layer. Use this to put game objects between layers,
    /// e.g. draw the ground, then the player, then a foreground layer.
    ///
    /// Each covered screen pixel is mapped back into the world and looked up
    /// in the tileset, so zoom and rotation just work, tiles never show seams,
    /// and only pixels on screen are ever touched, however large the map is.
    /// Transparent tile pixels let whatever is underneath show through.
    pub fn render_layer(&self, index: usize, renderer: &mut Renderer, camera: &Camera) {
        let Some(layer) = self.layers.get(index) else {
            return;
        };
        if !layer.visible {
            return;
        }

        // The part of the map the camera can see, as a screen-space bounding box.
        let Some(visible) = camera.world_bounds().intersection(self.world_bounds()) else {
            return;
        };
        let corners = [
            camera.world_to_screen(visible.min),
            camera.world_to_screen(Vec2::new(visible.max.x, visible.min.y)),
            camera.world_to_screen(visible.max),
            camera.world_to_screen(Vec2::new(visible.min.x, visible.max.y)),
        ];
        let mut lo = corners[0];
        let mut hi = corners[0];
        for c in &corners[1..] {
            lo = Vec2::new(lo.x.min(c.x), lo.y.min(c.y));
            hi = Vec2::new(hi.x.max(c.x), hi.y.max(c.y));
        }
        if !(lo.x.is_finite() && lo.y.is_finite() && hi.x.is_finite() && hi.y.is_finite()) {
            return;
        }

        let x0 = lo.x.floor().max(0.0) as u32;
        let y0 = lo.y.floor().max(0.0) as u32;
        let x1 = (hi.x.ceil().max(0.0) as u32).min(renderer.width());
        let y1 = (hi.y.ceil().max(0.0) as u32).min(renderer.height());

        let inv = camera.view_matrix().inverse();
        let (tw, th) = (self.tile_size.x, self.tile_size.y);

        for y in y0..y1 {
            for x in x0..x1 {
                // Pixel centre -> world -> tile coordinates.
                let world = inv.transform_point(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
                let fx = world.x / tw;
                let fy = world.y / th;
                let (tx, ty) = (fx.floor(), fy.floor());

                let id = layer.get(tx as i32, ty as i32);
                if id == 0 {
                    continue;
                }
                let color = self.tileset.sample(id, fx - tx, fy - ty);
                if color.a > 0.0 {
                    renderer.set_pixel(x as i32, y as i32, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::TileLayer;
    use crate::map::test_map;
    use crate::tileset::test_tileset;
    use engine_core::{Color, Rect};

    // 4x4 map, 16 world units per tile (64x64 world). Tile 1 = RED, 2 = GREEN.
    fn map_with(rows: &[&str]) -> TileMap {
        test_map(rows, 16.0)
    }

    fn view(zoom: f32, rotation: f32) -> (Renderer, Camera) {
        let mut renderer = Renderer::new(64, 64);
        renderer.set_clear_color(Color::BLACK);
        renderer.clear();
        let mut cam = Camera::new(64.0, 64.0);
        cam.set_position(Vec2::new(32.0, 32.0)); // centre of the map
        cam.set_zoom(zoom);
        cam.set_rotation(rotation);
        (renderer, cam)
    }

    fn px(r: &Renderer, x: u32, y: u32) -> Color {
        r.framebuffer().get_pixel(x, y).unwrap()
    }

    fn count(r: &Renderer, color: Color) -> usize {
        r.framebuffer().data.iter().filter(|p| **p == color).count()
    }

    #[test]
    fn test_tiles_land_where_the_map_says() {
        let map = map_with(&["#...", ".o..", "....", "...#"]);
        let (mut r, cam) = view(1.0, 0.0);
        map.render(&mut r, &cam);

        assert_eq!(px(&r, 8, 8), Color::RED); // tile (0,0)
        assert_eq!(px(&r, 24, 24), Color::GREEN); // tile (1,1)
        assert_eq!(px(&r, 56, 56), Color::RED); // tile (3,3)
        assert_eq!(px(&r, 40, 8), Color::BLACK); // empty tile
        assert_eq!(count(&r, Color::RED), 2 * 16 * 16);
        assert_eq!(count(&r, Color::GREEN), 16 * 16);
    }

    #[test]
    fn test_tile_edges_are_exact_with_no_seams() {
        let map = map_with(&["##..", "....", "....", "...."]);
        let (mut r, cam) = view(1.0, 0.0);
        map.render(&mut r, &cam);
        for x in 0..32 {
            assert_eq!(px(&r, x, 0), Color::RED, "gap at x={x}");
            assert_eq!(px(&r, x, 15), Color::RED, "gap at x={x}, y=15");
        }
        assert_eq!(px(&r, 32, 0), Color::BLACK);
        assert_eq!(px(&r, 0, 16), Color::BLACK);
    }

    #[test]
    fn test_zoom_scales_tiles() {
        let map = map_with(&["....", ".#..", "....", "...."]);
        let mut cam = Camera::new(64.0, 64.0);
        cam.set_position(Vec2::new(24.0, 24.0)); // centre of tile (1,1)
        cam.set_zoom(2.0);
        let mut r = Renderer::new(64, 64);
        r.clear();
        map.render(&mut r, &cam);
        // a 16x16 tile at zoom 2 covers 32x32 pixels, centred on the screen
        assert_eq!(count(&r, Color::RED), 32 * 32);
        assert_eq!(px(&r, 32, 32), Color::RED);
        assert_eq!(px(&r, 15, 32), Color::BLACK);
    }

    #[test]
    fn test_camera_position_scrolls_the_map() {
        let map = map_with(&["#...", "....", "....", "...."]);
        let mut r = Renderer::new(64, 64);

        // Screen centre is (32, 32). Camera at world (18, 8): tile (0,0) covers
        // world x 0..16, y 0..16 -> screen x 14..30, y 24..40.
        let mut cam = Camera::new(64.0, 64.0);
        cam.set_position(Vec2::new(18.0, 8.0));
        r.clear();
        map.render(&mut r, &cam);
        assert_eq!(count(&r, Color::RED), 16 * 16);
        assert_eq!(px(&r, 14, 24), Color::RED);
        assert_eq!(px(&r, 29, 39), Color::RED);
        assert_eq!(px(&r, 13, 30), Color::BLACK);
        assert_eq!(px(&r, 30, 30), Color::BLACK);

        // Camera at (30, 8): the tile slides left to screen x 2..18.
        cam.set_position(Vec2::new(30.0, 8.0));
        r.clear();
        map.render(&mut r, &cam);
        assert_eq!(px(&r, 2, 32), Color::RED);
        assert_eq!(px(&r, 17, 32), Color::RED);
        assert_eq!(px(&r, 18, 32), Color::BLACK);

        // Camera far enough right that the tile is completely off screen.
        cam.set_position(Vec2::new(60.0, 8.0));
        r.clear();
        map.render(&mut r, &cam);
        assert_eq!(count(&r, Color::RED), 0);
    }

    #[test]
    fn test_rotation_keeps_tile_area_and_orientation() {
        let map = map_with(&["....", "....", "....", "...#"]);
        let (mut r, cam) = view(1.0, std::f32::consts::FRAC_PI_2);
        map.render(&mut r, &cam);
        // a quarter turn moves the bottom-right tile to another corner, area unchanged
        assert_eq!(count(&r, Color::RED), 16 * 16);
        assert_ne!(px(&r, 56, 56), Color::RED);

        let (mut r45, cam45) = view(1.0, std::f32::consts::FRAC_PI_4);
        let map2 = map_with(&["####", "####", "####", "####"]);
        map2.render(&mut r45, &cam45);
        assert_eq!(px(&r45, 32, 32), Color::RED);
        // a 45 degree view of a 64x64 square leaves the screen corners empty
        assert_eq!(px(&r45, 0, 0), Color::BLACK);
    }

    #[test]
    fn test_layers_stack_and_transparency_shows_through() {
        // tile 1: fully opaque red; tile 2: half transparent via a custom tileset
        let mut tex = engine_graphics::Texture::new(8, 4);
        for y in 0..4 {
            for x in 0..4 {
                tex.set_pixel(x, y, Color::RED);
                tex.set_pixel(x + 4, y, Color::TRANSPARENT);
            }
        }
        tex.set_pixel(4, 0, Color::GREEN); // one opaque pixel in tile 2
        let tileset = crate::tileset::Tileset::new(tex, 4, 4);
        let mut map = TileMap::new(tileset, Vec2::new(4.0, 4.0), 2, 2);
        map.add_layer(TileLayer::from_ascii("a", &["11", "11"], |c| if c == '1' { 1 } else { 0 }).unwrap())
            .unwrap();
        map.add_layer(TileLayer::from_ascii("b", &["22", "22"], |c| if c == '2' { 2 } else { 0 }).unwrap())
            .unwrap();

        let mut cam = Camera::new(8.0, 8.0);
        cam.set_position(Vec2::new(4.0, 4.0));
        let mut r = Renderer::new(8, 8);
        r.clear();
        map.render(&mut r, &cam);
        assert_eq!(px(&r, 0, 0), Color::GREEN); // opaque pixel of the top layer
        assert_eq!(px(&r, 1, 1), Color::RED); // transparent: bottom layer shows through
        assert_eq!(count(&r, Color::GREEN), 4); // one per tile
    }

    #[test]
    fn test_hidden_and_missing_layers_draw_nothing() {
        let mut map = map_with(&["####", "####", "####", "####"]);
        let (mut r, cam) = view(1.0, 0.0);
        map.layer_mut(0).unwrap().visible = false;
        map.render(&mut r, &cam);
        map.render_layer(7, &mut r, &cam);
        assert_eq!(count(&r, Color::RED), 0);
    }

    #[test]
    fn test_render_layer_allows_drawing_between_layers() {
        let mut map = map_with(&["....", "....", "....", "...."]);
        let top = map.add_empty_layer("fg").unwrap();
        map.set_tile(0, 0, 0, 1); // ground layer: red tile at (0,0)
        map.set_tile(top, 0, 0, 2); // foreground: green tile over it
        let (mut r, cam) = view(1.0, 0.0);

        map.render_layer(0, &mut r, &cam);
        r.fill_rect(Rect::from_min_size(Vec2::new(0.0, 0.0), Vec2::new(64.0, 64.0)), Color::BLUE); // "entities"
        map.render_layer(top, &mut r, &cam);
        assert_eq!(px(&r, 8, 8), Color::GREEN);
        assert_eq!(px(&r, 40, 40), Color::BLUE);
    }

    #[test]
    fn test_culling_and_extreme_cameras_are_safe() {
        let map = map_with(&["####", "####", "####", "####"]);
        let mut r = Renderer::new(64, 64);
        r.clear();

        let mut far = Camera::new(64.0, 64.0);
        far.set_position(Vec2::new(1.0e9, -1.0e9));
        map.render(&mut r, &far);
        assert_eq!(count(&r, Color::RED), 0);

        let mut nan = Camera::new(64.0, 64.0);
        nan.set_position(Vec2::new(f32::NAN, 0.0));
        map.render(&mut r, &nan);

        let mut tiny = Camera::new(64.0, 64.0);
        tiny.set_position(Vec2::new(32.0, 32.0));
        tiny.set_zoom(1.0e6); // zoomed in far beyond a single texel
        map.render(&mut r, &tiny);
        assert_eq!(px(&r, 32, 32), Color::RED);

        // a map wider than any screen only touches visible pixels (cheap + no panic)
        let big_tileset = test_tileset(&[Color::RED], 4).with_solid(&[1]);
        let mut big = TileMap::new(big_tileset, Vec2::new(16.0, 16.0), 4096, 4096);
        big.add_layer(TileLayer::from_vec("l", 4096, 4096, vec![1; 4096 * 4096]).unwrap())
            .unwrap();
        let mut cam = Camera::new(64.0, 64.0);
        cam.set_position(Vec2::new(30000.0, 30000.0));
        r.clear();
        big.render(&mut r, &cam);
        assert_eq!(count(&r, Color::RED), 64 * 64);
    }
}
