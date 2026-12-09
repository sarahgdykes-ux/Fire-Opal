//! Drawing the weather over the world: a dim sky, falling rain or snow, and
//! the odd flash of lightning. All of it is a function of the weather and a
//! running time, so it needs no state and is easy to test.

use engine_core::{Color, Rect, Vec2};
use engine_graphics::Renderer;
use engine_rpg::Weather;

/// A cheap, repeatable scramble of `n`.
fn hash(n: u32) -> u32 {
    let mut h = n.wrapping_mul(2_654_435_761);
    h ^= h >> 15;
    h = h.wrapping_mul(2_246_822_519);
    h ^ (h >> 13)
}

/// How many specks to draw: more on bigger screens.
fn count(base: usize, w: f32, h: f32) -> usize {
    ((base as f32 * (w * h) / (1280.0 * 720.0)) as usize).clamp(40, 700)
}

/// Whether a lightning flash is on at time `t`, and how bright (0 to 1).
pub fn lightning(t: f32) -> f32 {
    let slot = (t / 6.0).floor() as u32;
    let into = t / 6.0 - slot as f32;
    if hash(slot) % 3 == 0 && into < 0.03 {
        1.0 - into / 0.03
    } else {
        0.0
    }
}

/// Draws `weather` over the whole screen at animation time `t` (seconds).
pub fn draw(renderer: &mut Renderer, weather: Weather, t: f32) {
    let (w, h) = (renderer.width() as f32, renderer.height() as f32);
    let dim = weather.darkness();
    if dim > 0.0 {
        renderer.fill_rect(Rect::from_min_size(Vec2::ZERO, Vec2::new(w, h)), Color::new(0.08, 0.10, 0.18, dim));
    }
    match weather {
        Weather::Rainy | Weather::Stormy => {
            let stormy = weather == Weather::Stormy;
            let streaks = count(if stormy { 320 } else { 190 }, w, h);
            for i in 0..streaks as u32 {
                let k = hash(i + 1);
                let speed = 420.0 + (k >> 8) as f32 % 160.0 + if stormy { 160.0 } else { 0.0 };
                let x = (k % w as u32) as f32;
                let y = (((k >> 12) % h as u32) as f32 + t * speed) % h;
                let len = if stormy { 14.0 } else { 10.0 };
                renderer.fill_rect(Rect::from_min_size(Vec2::new(x, y), Vec2::new(1.0, len)), Color::new(0.72, 0.82, 1.0, 0.55));
            }
            let flash = if stormy { lightning(t) } else { 0.0 };
            if flash > 0.0 {
                renderer.fill_rect(Rect::from_min_size(Vec2::ZERO, Vec2::new(w, h)), Color::new(1.0, 1.0, 1.0, 0.4 * flash));
            }
        }
        Weather::Snowy => {
            for i in 0..count(110, w, h) as u32 {
                let k = hash(i + 7);
                let sway = ((t * 0.9 + i as f32).sin()) * 14.0;
                let x = ((k % w as u32) as f32 + sway).rem_euclid(w);
                let y = (((k >> 12) % h as u32) as f32 + t * (36.0 + (k >> 8) as f32 % 30.0)) % h;
                renderer.fill_rect(Rect::from_min_size(Vec2::new(x, y), Vec2::new(3.0, 3.0)), Color::new(1.0, 1.0, 1.0, 0.85));
            }
        }
        Weather::Sunny | Weather::Cloudy => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(weather: Weather, t: f32) -> usize {
        let mut renderer = Renderer::new(640, 360);
        renderer.set_clear_color(Color::BLACK);
        renderer.clear();
        draw(&mut renderer, weather, t);
        (0..360).flat_map(|y| (0..640).map(move |x| (x, y))).filter(|&(x, y)| renderer.framebuffer().get_pixel(x, y) != Some(Color::BLACK)).count()
    }

    #[test]
    fn sunny_skies_draw_nothing_and_the_rest_draw_something() {
        assert_eq!(lit(Weather::Sunny, 1.0), 0);
        for w in [Weather::Cloudy, Weather::Rainy, Weather::Stormy, Weather::Snowy] {
            assert!(lit(w, 1.0) > 0, "{w:?}");
        }
    }

    #[test]
    fn the_weather_moves() {
        let frame = |w, t| {
            let mut renderer = Renderer::new(320, 200);
            renderer.set_clear_color(Color::BLACK);
            renderer.clear();
            draw(&mut renderer, w, t);
            (0..200).flat_map(|y| (0..320).map(move |x| (x, y))).map(|(x, y)| renderer.framebuffer().get_pixel(x, y)).collect::<Vec<_>>()
        };
        assert_ne!(frame(Weather::Rainy, 1.0), frame(Weather::Rainy, 1.1));
        assert_ne!(frame(Weather::Snowy, 1.0), frame(Weather::Snowy, 2.0));
    }

    #[test]
    fn lightning_flashes_briefly_and_only_sometimes() {
        let samples: Vec<f32> = (0..6000).map(|i| lightning(i as f32 * 0.01)).collect();
        let on = samples.iter().filter(|&&f| f > 0.0).count();
        assert!(on > 0, "some lightning in a minute");
        assert!(on < 600, "mostly dark skies, not constant flashing: {on}");
        assert!(samples.iter().all(|f| (0.0..=1.0).contains(f)));
    }

    #[test]
    fn odd_screen_sizes_are_fine() {
        for (w, h) in [(1, 1), (50, 30), (2560, 1440)] {
            let mut renderer = Renderer::new(w, h);
            for weather in Weather::ALL {
                draw(&mut renderer, weather, 12.3);
            }
        }
    }
}
