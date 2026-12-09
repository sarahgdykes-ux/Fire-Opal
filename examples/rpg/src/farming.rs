//! The farm's crops, the tools used on it, and how plots are drawn.

use engine_core::{Color, Rect, Vec2};
use engine_graphics::{Camera, Renderer};
use engine_rpg::{CropDb, Plot};

/// What the player is holding. Keys 1 to 4 pick one; F uses it on the tile in front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Hoe,
    WateringCan,
    Seeds,
    Hand,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Hoe => "Hoe",
            Tool::WateringCan => "Watering Can",
            Tool::Seeds => "Seeds",
            Tool::Hand => "Hand",
        }
    }
}

/// The crops, read from `assets/data/crops.json`.
pub fn crop_db() -> CropDb {
    try_crop_db().unwrap_or_else(|e| panic!("{e}"))
}

/// Like [`crop_db`], but says what is wrong instead of stopping the game.
pub fn try_crop_db() -> Result<CropDb, String> {
    let text = crate::source::text("data/crops.json", include_str!("../assets/data/crops.json"))?;
    engine_rpg::parse_crops(&text).map_err(|e| e.to_string())
}

/// The colour of a ripe crop in the field.
fn ripe_color(crop: &str) -> Color {
    match crop {
        "turnip" => Color::new(0.85, 0.75, 0.9, 1.0),
        "tomato" => Color::new(0.9, 0.15, 0.1, 1.0),
        "pumpkin" => Color::new(0.95, 0.5, 0.1, 1.0),
        _ => Color::WHITE,
    }
}

const SOIL_DRY: Color = Color { r: 0.48, g: 0.33, b: 0.20, a: 1.0 };
const SOIL_WET: Color = Color { r: 0.30, g: 0.20, b: 0.12, a: 1.0 };
const GREEN: Color = Color { r: 0.25, g: 0.65, b: 0.25, a: 1.0 };

fn boxed(center_x: f32, bottom: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(Vec2::new(center_x - w / 2.0, bottom - h), Vec2::new(w, h))
}

/// Draws one tilled tile (`tile` is its world rectangle) and whatever grows in it.
pub fn draw_plot(renderer: &mut Renderer, camera: &Camera, tile: Rect, plot: &Plot, db: &CropDb) {
    renderer.fill_rect_world(camera, tile.expand(Vec2::splat(-1.0)), if plot.watered { SOIL_WET } else { SOIL_DRY });
    let Some(stage) = plot.stage(db) else {
        return;
    };
    let (x, bottom) = (tile.center().x, tile.max.y - 4.0);
    match stage {
        0 => renderer.fill_rect_world(camera, boxed(x, bottom - 4.0, 4.0, 4.0), Color::new(0.35, 0.25, 0.1, 1.0)),
        1 => renderer.fill_rect_world(camera, boxed(x, bottom, 4.0, 9.0), GREEN),
        2 => {
            renderer.fill_rect_world(camera, boxed(x, bottom, 4.0, 16.0), GREEN);
            renderer.fill_rect_world(camera, boxed(x, bottom - 8.0, 14.0, 4.0), GREEN);
        }
        _ => {
            let id = plot.crop.as_ref().map_or("", |c| c.id.as_str());
            renderer.fill_rect_world(camera, boxed(x, bottom, 4.0, 18.0), GREEN);
            renderer.fill_rect_world(camera, boxed(x, bottom, 14.0, 12.0), ripe_color(id));
            renderer.fill_rect_world(camera, boxed(x - 2.0, bottom - 6.0, 4.0, 3.0), Color::new(1.0, 1.0, 1.0, 0.5));
        }
    }
}

/// A 2x2-tile bed with a pillow and a blanket.
pub fn draw_bed(renderer: &mut Renderer, camera: &Camera, rect: Rect) {
    let (w, h) = (rect.size().x, rect.size().y);
    let at = |dx: f32, dy: f32, bw: f32, bh: f32| Rect::from_min_size(rect.min + Vec2::new(dx, dy), Vec2::new(bw, bh));
    renderer.fill_rect_world(camera, rect, Color::new(0.45, 0.30, 0.15, 1.0));
    renderer.fill_rect_world(camera, at(4.0, 4.0, w - 8.0, h - 8.0), Color::new(0.88, 0.88, 0.92, 1.0));
    renderer.fill_rect_world(camera, at(8.0, 8.0, w - 16.0, 14.0), Color::WHITE);
    renderer.fill_rect_world(camera, at(4.0, h * 0.4, w - 8.0, h * 0.6 - 4.0), Color::new(0.30, 0.40, 0.75, 1.0));
}

/// A little barn: red walls, a dark roof and a big door.
pub fn draw_barn(renderer: &mut Renderer, camera: &Camera, rect: Rect) {
    let (w, h) = (rect.size().x, rect.size().y);
    let at = |dx: f32, dy: f32, bw: f32, bh: f32| Rect::from_min_size(rect.min + Vec2::new(dx, dy), Vec2::new(bw, bh));
    renderer.fill_rect_world(camera, rect, Color::new(0.65, 0.2, 0.15, 1.0));
    renderer.fill_rect_world(camera, at(0.0, 0.0, w, h * 0.35), Color::new(0.3, 0.2, 0.18, 1.0));
    renderer.fill_rect_world(camera, at(w * 0.3, h * 0.45, w * 0.4, h * 0.55), Color::new(0.4, 0.12, 0.1, 1.0));
    renderer.draw_rect_world(camera, at(w * 0.3, h * 0.45, w * 0.4, h * 0.55), Color::new(0.9, 0.85, 0.8, 1.0));
    renderer.draw_rect_world(camera, rect, Color::new(0.2, 0.1, 0.08, 1.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_rpg::Season;

    #[test]
    fn every_crop_has_a_colour_and_a_seed_and_harvest_item_in_the_item_list() {
        let items = crate::items::item_db();
        for crop in crop_db().iter() {
            assert_ne!(ripe_color(&crop.id), Color::WHITE, "{} needs a colour", crop.id);
            assert!(items.get(&crop.seed_item).is_some(), "{}: no item '{}'", crop.id, crop.seed_item);
            assert!(items.get(&crop.harvest_item).is_some(), "{}: no item '{}'", crop.id, crop.harvest_item);
        }
    }

    #[test]
    fn there_is_a_crop_for_every_growing_season_but_winter() {
        let db = crop_db();
        for season in [Season::Spring, Season::Summer, Season::Autumn] {
            assert!(db.iter().any(|c| c.seasons.contains(&season)), "{season}");
        }
        assert!(!db.iter().any(|c| c.seasons.contains(&Season::Winter)));
    }

    #[test]
    fn drawing_every_stage_does_not_panic() {
        use engine_rpg::Farm;
        let db = crop_db();
        let mut farm = Farm::new();
        let mut renderer = Renderer::new(200, 200);
        let camera = Camera::new(200.0, 200.0);
        farm.till("m", (0, 0)).unwrap();
        for crop in db.iter() {
            farm.plant(&db, "m", (0, 0), &crop.id, crop.seasons[0]).unwrap();
            for _ in 0..=crop.days_to_grow {
                farm.water("m", (0, 0)).unwrap();
                farm.new_day(&db, crop.seasons[0]);
                let plot = farm.plot("m", (0, 0)).unwrap();
                draw_plot(&mut renderer, &camera, Rect::from_min_size(Vec2::new(50.0, 50.0), Vec2::splat(32.0)), plot, &db);
            }
            farm.clear_crop("m", (0, 0)).unwrap();
        }
        draw_bed(&mut renderer, &camera, Rect::from_min_size(Vec2::new(10.0, 10.0), Vec2::splat(64.0)));
    }
}

/// A locked wooden door with iron bands and a keyhole.
pub fn draw_door(renderer: &mut Renderer, camera: &Camera, rect: Rect) {
    let (w, h) = (rect.size().x, rect.size().y);
    let at = |dx: f32, dy: f32, bw: f32, bh: f32| Rect::from_min_size(rect.min + Vec2::new(dx, dy), Vec2::new(bw, bh));
    renderer.fill_rect_world(camera, rect, Color::new(0.45, 0.28, 0.12, 1.0));
    renderer.fill_rect_world(camera, at(0.0, h * 0.2, w, 4.0), Color::new(0.3, 0.3, 0.35, 1.0));
    renderer.fill_rect_world(camera, at(0.0, h * 0.7, w, 4.0), Color::new(0.3, 0.3, 0.35, 1.0));
    renderer.fill_rect_world(camera, at(w * 0.5 - 3.0, h * 0.4, 6.0, 8.0), Color::new(0.95, 0.8, 0.2, 1.0));
}

/// Steps going down into the dark: a dark opening with lighter edges.
pub fn draw_stairs(renderer: &mut Renderer, camera: &Camera, rect: Rect) {
    let (w, h) = (rect.size().x, rect.size().y);
    let at = |dx: f32, dy: f32, bw: f32, bh: f32| Rect::from_min_size(rect.min + Vec2::new(dx, dy), Vec2::new(bw, bh));
    renderer.fill_rect_world(camera, rect, Color::new(0.08, 0.08, 0.12, 1.0));
    for i in 0..4 {
        let f = i as f32 / 4.0;
        renderer.fill_rect_world(camera, at(0.0, h * f, w, 3.0), Color::new(0.5 - f * 0.3, 0.5 - f * 0.3, 0.55 - f * 0.3, 1.0));
    }
}

/// A wooden storage chest with iron bands and a latch.
pub fn draw_chest(renderer: &mut Renderer, camera: &Camera, rect: Rect) {
    let (w, h) = (rect.size().x, rect.size().y);
    let at = |dx: f32, dy: f32, bw: f32, bh: f32| Rect::from_min_size(rect.min + Vec2::new(dx, dy), Vec2::new(bw, bh));
    renderer.fill_rect_world(camera, rect, Color::new(0.5, 0.3, 0.12, 1.0));
    renderer.fill_rect_world(camera, at(0.0, 0.0, w, h * 0.4), Color::new(0.62, 0.4, 0.18, 1.0));
    renderer.fill_rect_world(camera, at(0.0, h * 0.4 - 2.0, w, 4.0), Color::new(0.3, 0.3, 0.35, 1.0));
    renderer.fill_rect_world(camera, at(4.0, 0.0, 4.0, h), Color::new(0.3, 0.3, 0.35, 1.0));
    renderer.fill_rect_world(camera, at(w - 8.0, 0.0, 4.0, h), Color::new(0.3, 0.3, 0.35, 1.0));
    renderer.fill_rect_world(camera, at(w * 0.5 - 3.0, h * 0.4 - 3.0, 6.0, 8.0), Color::new(0.95, 0.8, 0.2, 1.0));
}

/// A crafting station: a workbench (planks, a vice and tools) or an anvil (dark iron on a block).
pub fn draw_station(renderer: &mut Renderer, camera: &Camera, rect: Rect, station: &str) {
    let (w, h) = (rect.size().x, rect.size().y);
    let at = |dx: f32, dy: f32, bw: f32, bh: f32| Rect::from_min_size(rect.min + Vec2::new(dx, dy), Vec2::new(bw, bh));
    if station == "anvil" {
        renderer.fill_rect_world(camera, at(w * 0.25, h * 0.55, w * 0.5, h * 0.45), Color::new(0.4, 0.28, 0.15, 1.0));
        renderer.fill_rect_world(camera, at(w * 0.1, h * 0.15, w * 0.8, h * 0.45), Color::new(0.22, 0.22, 0.27, 1.0));
        renderer.fill_rect_world(camera, at(w * 0.1, h * 0.15, w * 0.8, 3.0), Color::new(0.5, 0.5, 0.58, 1.0));
        renderer.fill_rect_world(camera, at(0.0, h * 0.28, w * 0.15, h * 0.18), Color::new(0.22, 0.22, 0.27, 1.0));
    } else {
        renderer.fill_rect_world(camera, rect, Color::new(0.5, 0.33, 0.16, 1.0));
        renderer.fill_rect_world(camera, at(0.0, 0.0, w, h * 0.3), Color::new(0.68, 0.48, 0.25, 1.0));
        renderer.fill_rect_world(camera, at(4.0, h * 0.3, 4.0, h * 0.7), Color::new(0.35, 0.22, 0.1, 1.0));
        renderer.fill_rect_world(camera, at(w - 8.0, h * 0.3, 4.0, h * 0.7), Color::new(0.35, 0.22, 0.1, 1.0));
        renderer.fill_rect_world(camera, at(w * 0.15, 3.0, 8.0, 6.0), Color::new(0.65, 0.65, 0.7, 1.0)); // a tool
        renderer.fill_rect_world(camera, at(w * 0.6, 3.0, 12.0, 4.0), Color::new(0.8, 0.3, 0.25, 1.0));
    }
}
