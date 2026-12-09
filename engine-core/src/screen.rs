//! Showing a fixed-size canvas in a window of any size: where the canvas
//! lands in the window, how window positions (the mouse) map back onto the
//! canvas, and a nearest-neighbour copy that scales it up crisply.
//!
//! All plain arithmetic on sizes and `u32` pixel buffers, so it needs no
//! window to test.

use crate::math::Vec2;

/// How the canvas is scaled to fill the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScaleMode {
    /// As large as fits with the shape kept (black bars fill the rest). Pixels
    /// can be uneven when the scale isn't a whole number.
    #[default]
    Fit,
    /// Whole-number scales only (1x, 2x, 3x...) so every pixel is the same
    /// size; falls back to `Fit` when the window is smaller than the canvas.
    Integer,
}

/// The rectangle the canvas occupies inside the window, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Layout {
    /// Centres the biggest allowed copy of a `canvas`-sized picture in a
    /// `window`-sized area. `None` if either size has a zero side.
    pub fn compute(canvas: (u32, u32), window: (u32, u32), mode: ScaleMode) -> Option<Layout> {
        let ((cw, ch), (ww, wh)) = (canvas, window);
        if cw == 0 || ch == 0 || ww == 0 || wh == 0 {
            return None;
        }
        let (width, height) = match mode {
            ScaleMode::Integer if ww >= cw && wh >= ch => {
                let k = (ww / cw).min(wh / ch);
                (cw * k, ch * k)
            }
            _ => {
                // Compare ww/cw with wh/ch without fractions: the tighter side wins.
                if u64::from(ww) * u64::from(ch) <= u64::from(wh) * u64::from(cw) {
                    let h = (u64::from(ch) * u64::from(ww) / u64::from(cw)) as u32;
                    (ww, h.max(1))
                } else {
                    let w = (u64::from(cw) * u64::from(wh) / u64::from(ch)) as u32;
                    (w.max(1), wh)
                }
            }
        };
        Some(Layout { x: (ww - width) / 2, y: (wh - height) / 2, width, height })
    }

    /// Where a window position (the mouse) is on the canvas, in canvas
    /// pixels. Positions in the black bars land outside `0..canvas`.
    pub fn window_to_canvas(&self, canvas: (u32, u32), pos: Vec2) -> Vec2 {
        Vec2::new(
            (pos.x - self.x as f32) * canvas.0 as f32 / self.width as f32,
            (pos.y - self.y as f32) * canvas.1 as f32 / self.height as f32,
        )
    }
}

/// Copies `src` (a `canvas`-sized picture) into `dst` (a `window`-sized
/// buffer) at `layout`, enlarging by nearest neighbour; everything outside the
/// layout becomes black. Does nothing if either buffer is too small for its
/// size, so a mismatch can never write out of bounds.
pub fn scale_blit(src: &[u32], canvas: (u32, u32), dst: &mut [u32], window: (u32, u32), layout: &Layout) {
    let (cw, ch) = (canvas.0 as usize, canvas.1 as usize);
    let (ww, wh) = (window.0 as usize, window.1 as usize);
    let (lx, ly, lw, lh) = (layout.x as usize, layout.y as usize, layout.width as usize, layout.height as usize);
    if src.len() < cw * ch || dst.len() < ww * wh || lx + lw > ww || ly + lh > wh || lw == 0 || lh == 0 || cw == 0 || ch == 0 {
        return;
    }
    dst[..ww * wh].fill(0);
    // Which source column each destination column shows.
    let columns: Vec<usize> = (0..lw).map(|x| x * cw / lw).collect();
    let mut last_source_row = usize::MAX;
    let mut last_dest_row = 0;
    for y in 0..lh {
        let source_row = y * ch / lh;
        let dest_start = (ly + y) * ww + lx;
        if source_row == last_source_row {
            // Same picture row as the line above: copy that line.
            let from = last_dest_row * ww + lx;
            dst.copy_within(from..from + lw, dest_start);
        } else {
            let row = &src[source_row * cw..source_row * cw + cw];
            for (d, &c) in dst[dest_start..dest_start + lw].iter_mut().zip(&columns) {
                *d = row[c];
            }
            last_source_row = source_row;
            last_dest_row = ly + y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(canvas: (u32, u32), window: (u32, u32), mode: ScaleMode) -> Layout {
        Layout::compute(canvas, window, mode).unwrap()
    }

    #[test]
    fn fit_keeps_the_shape_and_centres() {
        // Same shape: fills the window.
        assert_eq!(layout((960, 540), (1920, 1080), ScaleMode::Fit), Layout { x: 0, y: 0, width: 1920, height: 1080 });
        // A wider window gets bars at the sides.
        assert_eq!(layout((960, 540), (2000, 1080), ScaleMode::Fit), Layout { x: 40, y: 0, width: 1920, height: 1080 });
        // A taller window gets bars above and below.
        assert_eq!(layout((960, 540), (960, 700), ScaleMode::Fit), Layout { x: 0, y: 80, width: 960, height: 540 });
        // Smaller than the canvas scales down.
        assert_eq!(layout((960, 540), (480, 270), ScaleMode::Fit), Layout { x: 0, y: 0, width: 480, height: 270 });
        // A window of 2560x1440 is 2.67x.
        assert_eq!(layout((960, 540), (2560, 1440), ScaleMode::Fit), Layout { x: 0, y: 0, width: 2560, height: 1440 });
    }

    #[test]
    fn integer_mode_only_uses_whole_scales() {
        assert_eq!(layout((960, 540), (2560, 1440), ScaleMode::Integer), Layout { x: 320, y: 180, width: 1920, height: 1080 });
        assert_eq!(layout((960, 540), (1900, 1000), ScaleMode::Integer), Layout { x: 470, y: 230, width: 960, height: 540 });
        // Smaller than the canvas falls back to fitting.
        assert_eq!(layout((960, 540), (480, 270), ScaleMode::Integer), layout((960, 540), (480, 270), ScaleMode::Fit));
    }

    #[test]
    fn zero_sizes_have_no_layout() {
        assert_eq!(Layout::compute((0, 10), (100, 100), ScaleMode::Fit), None);
        assert_eq!(Layout::compute((10, 10), (0, 100), ScaleMode::Fit), None);
        assert_eq!(Layout::compute((10, 10), (100, 0), ScaleMode::Integer), None);
    }

    #[test]
    fn a_layout_always_fits_inside_the_window() {
        for mode in [ScaleMode::Fit, ScaleMode::Integer] {
            for (ww, wh) in [(1, 1), (7, 3), (100, 900), (900, 100), (1280, 720), (3840, 2160), (959, 539)] {
                let l = layout((960, 540), (ww, wh), mode);
                assert!(l.width >= 1 && l.height >= 1);
                assert!(l.x + l.width <= ww && l.y + l.height <= wh, "{mode:?} {ww}x{wh}: {l:?}");
            }
        }
    }

    #[test]
    fn window_positions_map_back_onto_the_canvas() {
        let l = layout((960, 540), (2000, 1080), ScaleMode::Fit); // x offset 40, 2x
        assert_eq!(l.window_to_canvas((960, 540), Vec2::new(40.0, 0.0)), Vec2::new(0.0, 0.0));
        assert_eq!(l.window_to_canvas((960, 540), Vec2::new(1000.0, 540.0)), Vec2::new(480.0, 270.0));
        assert_eq!(l.window_to_canvas((960, 540), Vec2::new(1960.0, 1080.0)), Vec2::new(960.0, 540.0));
        // In the left bar: negative.
        assert!(l.window_to_canvas((960, 540), Vec2::new(10.0, 10.0)).x < 0.0);
    }

    #[test]
    fn scaling_up_repeats_each_pixel_and_blacks_out_the_bars() {
        // A 2x2 canvas shown 3x in a 8x6 window: 6x6 centred, 1 column of bars each side.
        let src = [1u32, 2, 3, 4];
        let mut dst = vec![9u32; 8 * 6];
        let l = layout((2, 2), (8, 6), ScaleMode::Integer);
        assert_eq!(l, Layout { x: 1, y: 0, width: 6, height: 6 });
        scale_blit(&src, (2, 2), &mut dst, (8, 6), &l);
        for y in 0..6 {
            let row = &dst[y * 8..y * 8 + 8];
            let (a, b) = if y < 3 { (1, 2) } else { (3, 4) };
            assert_eq!(row, &[0, a, a, a, b, b, b, 0], "row {y}");
        }
    }

    #[test]
    fn scaling_down_and_uneven_scales_stay_in_bounds() {
        let src: Vec<u32> = (0..16).collect(); // 4x4
        let mut dst = vec![7u32; 3 * 3];
        let l = layout((4, 4), (3, 3), ScaleMode::Fit);
        scale_blit(&src, (4, 4), &mut dst, (3, 3), &l);
        assert_eq!(dst, [0, 1, 2, 4, 5, 6, 8, 9, 10]);
        // 4x4 into 7x7: some source pixels appear twice, none are skipped over by more than one.
        let mut dst = vec![0u32; 49];
        let l = layout((4, 4), (7, 7), ScaleMode::Fit);
        scale_blit(&src, (4, 4), &mut dst, (7, 7), &l);
        assert_eq!(&dst[..7], &[0, 0, 1, 1, 2, 2, 3]);
    }

    #[test]
    fn mismatched_buffers_are_left_alone() {
        let src = [1u32; 4];
        let mut small = vec![5u32; 3];
        let l = Layout { x: 0, y: 0, width: 4, height: 4 };
        scale_blit(&src, (2, 2), &mut small, (4, 4), &l);
        assert_eq!(small, [5, 5, 5]);
        let mut dst = vec![5u32; 16];
        scale_blit(&src[..2], (2, 2), &mut dst, (4, 4), &l);
        assert!(dst.iter().all(|&p| p == 5));
        // A layout hanging outside the window is refused too.
        let bad = Layout { x: 3, y: 0, width: 4, height: 4 };
        scale_blit(&src, (2, 2), &mut dst, (4, 4), &bad);
        assert!(dst.iter().all(|&p| p == 5));
    }
}
