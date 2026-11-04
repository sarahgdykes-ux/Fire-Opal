use engine_core::Color;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub data: Vec<Color>,
}

impl Texture {
    pub fn new(width: u32, height: u32) -> Self {
        let size = (width * height) as usize;
        Self {
            width,
            height,
            data: vec![Color::TRANSPARENT; size],
        }
    }

    pub fn from_pixels(width: u32, height: u32, pixels: Vec<Color>) -> Self {
        Self {
            width,
            height,
            data: pixels,
        }
    }

    pub fn get_pixel(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let index = (y * self.width + x) as usize;
        Some(self.data[index])
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, color: Color) {
        if x >= self.width || y >= self.height {
            return;
        }

        let index = (y * self.width + x) as usize;
        self.data[index] = color;
    }

    pub fn sample(&self, u: f32, v: f32) -> Color {
        let x = (u * self.width as f32).clamp(0.0, self.width as f32 - 1.0) as u32;
        let y = (v * self.height as f32).clamp(0.0, self.height as f32 - 1.0) as u32;
        self.get_pixel(x, y).unwrap_or(Color::TRANSPARENT)
    }

    /// Copies this texture into a packed `0xAARRGGBB` pixel buffer (e.g. a
    /// softbuffer surface) of size `dst_width` x `dst_height`.
    ///
    /// Only the overlapping region is copied, so a size mismatch (for example
    /// during a window resize) can never write out of bounds. Any destination
    /// pixels outside the texture are set to 0 (black).
    pub fn blit_to_u32(&self, dst: &mut [u32], dst_width: u32, dst_height: u32) {
        let dst_w = dst_width as usize;
        let dst_h = dst_height as usize;
        let src_w = self.width as usize;
        let copy_w = dst_w.min(src_w);
        let copy_h = dst_h.min(self.height as usize);

        for y in 0..dst_h {
            let row_start = y * dst_w;
            let Some(row) = dst.get_mut(row_start..row_start + dst_w) else {
                break;
            };
            if y < copy_h {
                let src_row = &self.data[y * src_w..y * src_w + copy_w];
                for (d, s) in row[..copy_w].iter_mut().zip(src_row) {
                    *d = s.to_u32();
                }
                row[copy_w..].fill(0);
            } else {
                row.fill(0);
            }
        }
    }

    pub fn clear(&mut self, color: Color) {
        for pixel in &mut self.data {
            *pixel = color;
        }
    }

    /// Loads a PNG file. Indexed, 16-bit and low-bit-depth images are all
    /// converted to 8-bit RGBA internally, so every valid PNG loads correctly.
    pub fn load_png<P: AsRef<Path>>(path: P) -> Result<Self, Box<dyn std::error::Error>> {
        Self::from_png_reader(std::fs::File::open(path)?)
    }

    /// Decodes a PNG from memory, e.g. `Texture::from_png_bytes(include_bytes!("tiles.png"))`.
    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        Self::from_png_reader(std::io::Cursor::new(bytes))
    }

    fn from_png_reader<R: std::io::Read>(reader: R) -> Result<Self, Box<dyn std::error::Error>> {
        let mut decoder = png::Decoder::new(reader);
        // EXPAND: palette -> RGB(A), tRNS -> alpha, 1/2/4-bit gray -> 8-bit.
        // STRIP_16: 16-bit channels -> 8-bit. After this only 8-bit
        // Gray / GrayAlpha / Rgb / Rgba can come out.
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info()?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf)?;
        let buf = &buf[..info.buffer_size()];

        let expected = info.width as usize * info.height as usize;
        let mut pixels = Vec::with_capacity(expected);

        match info.color_type {
            png::ColorType::Rgb => {
                for chunk in buf.chunks_exact(3) {
                    pixels.push(Color::from_rgba_u8(chunk[0], chunk[1], chunk[2], 255));
                }
            }
            png::ColorType::Rgba => {
                for chunk in buf.chunks_exact(4) {
                    pixels.push(Color::from_rgba_u8(chunk[0], chunk[1], chunk[2], chunk[3]));
                }
            }
            png::ColorType::Grayscale => {
                for &v in buf {
                    pixels.push(Color::from_rgba_u8(v, v, v, 255));
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for chunk in buf.chunks_exact(2) {
                    pixels.push(Color::from_rgba_u8(chunk[0], chunk[0], chunk[0], chunk[1]));
                }
            }
            png::ColorType::Indexed => return Err("indexed PNG was not expanded".into()),
        }

        if pixels.len() != expected {
            return Err(format!(
                "PNG decoded to {} pixels, expected {}",
                pixels.len(),
                expected
            )
            .into());
        }

        Ok(Self::from_pixels(info.width, info.height, pixels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_texture_creation() {
        let texture = Texture::new(10, 10);
        assert_eq!(texture.width, 10);
        assert_eq!(texture.height, 10);
        assert_eq!(texture.data.len(), 100);
    }

    #[test]
    fn test_texture_set_get_pixel() {
        let mut texture = Texture::new(10, 10);
        texture.set_pixel(5, 5, Color::RED);

        let pixel = texture.get_pixel(5, 5);
        assert!(pixel.is_some());
        assert_eq!(pixel.unwrap(), Color::RED);
    }

    #[test]
    fn test_texture_clear() {
        let mut texture = Texture::new(10, 10);
        texture.clear(Color::BLUE);

        for i in 0..100 {
            assert_eq!(texture.data[i], Color::BLUE);
        }
    }

    #[test]
    fn test_texture_sample() {
        let mut texture = Texture::new(10, 10);
        texture.set_pixel(5, 5, Color::GREEN);

        let sampled = texture.sample(0.5, 0.5);
        assert_eq!(sampled, Color::GREEN);
    }

    #[test]
    fn test_blit_to_u32_packs_argb() {
        let mut tex = Texture::new(2, 1);
        tex.set_pixel(0, 0, Color::RED);
        tex.set_pixel(1, 0, Color::BLUE);
        let mut dst = [0u32; 2];
        tex.blit_to_u32(&mut dst, 2, 1);
        assert_eq!(dst[0] & 0x00FF_FFFF, 0x00FF_0000);
        assert_eq!(dst[1] & 0x00FF_FFFF, 0x0000_00FF);
    }

    #[test]
    fn test_blit_to_u32_handles_size_mismatch() {
        let mut tex = Texture::new(4, 4);
        tex.clear(Color::WHITE);

        // destination larger than the texture: extra area is black
        let mut big = vec![0xDEAD_BEEFu32; 6 * 5];
        tex.blit_to_u32(&mut big, 6, 5);
        assert_eq!(big[0] & 0x00FF_FFFF, 0x00FF_FFFF);
        assert_eq!(big[5], 0); // x=5 is outside the texture
        assert_eq!(big[4 * 6], 0); // y=4 is outside the texture

        // destination smaller than the texture: no panic, no overrun
        let mut small = vec![0u32; 2 * 3];
        tex.blit_to_u32(&mut small, 2, 3);
        assert!(small.iter().all(|p| p & 0x00FF_FFFF == 0x00FF_FFFF));

        // destination slice shorter than claimed: must not panic
        let mut short = vec![0u32; 3];
        tex.blit_to_u32(&mut short, 4, 4);
    }

    // ---- PNG decoding ----

    fn encode_png(
        w: u32,
        h: u32,
        color: png::ColorType,
        depth: png::BitDepth,
        palette: Option<Vec<u8>>,
        trns: Option<Vec<u8>>,
        data: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(color);
            enc.set_depth(depth);
            if let Some(p) = palette {
                enc.set_palette(p);
            }
            if let Some(t) = trns {
                enc.set_trns(t);
            }
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(data).unwrap();
        }
        out
    }

    #[test]
    fn test_png_rgba8_round_trip() {
        let bytes = encode_png(
            2, 1, png::ColorType::Rgba, png::BitDepth::Eight, None, None,
            &[255, 0, 0, 255, 0, 255, 0, 128],
        );
        let tex = Texture::from_png_bytes(&bytes).unwrap();
        assert_eq!((tex.width, tex.height), (2, 1));
        assert_eq!(tex.get_pixel(0, 0), Some(Color::from_rgba_u8(255, 0, 0, 255)));
        assert_eq!(tex.get_pixel(1, 0), Some(Color::from_rgba_u8(0, 255, 0, 128)));
    }

    #[test]
    fn test_png_indexed_with_transparency() {
        let bytes = encode_png(
            2, 1, png::ColorType::Indexed, png::BitDepth::Eight,
            Some(vec![255, 0, 0, 0, 0, 255]),
            Some(vec![255, 0]), // palette entry 1 is fully transparent
            &[0, 1],
        );
        let tex = Texture::from_png_bytes(&bytes).unwrap();
        assert_eq!(tex.data.len(), 2);
        assert_eq!(tex.get_pixel(0, 0), Some(Color::from_rgba_u8(255, 0, 0, 255)));
        assert_eq!(tex.get_pixel(1, 0).unwrap().a, 0.0);
    }

    #[test]
    fn test_png_16_bit_is_downconverted() {
        let bytes = encode_png(
            2, 1, png::ColorType::Rgba, png::BitDepth::Sixteen, None, None,
            &[255, 255, 0, 0, 0, 0, 255, 255, 0, 0, 0, 0, 255, 255, 255, 255],
        );
        let tex = Texture::from_png_bytes(&bytes).unwrap();
        assert_eq!(tex.data.len(), 2);
        assert_eq!(tex.get_pixel(0, 0), Some(Color::from_rgba_u8(255, 0, 0, 255))); // red
        assert_eq!(tex.get_pixel(1, 0), Some(Color::from_rgba_u8(0, 0, 255, 255))); // blue
    }

    #[test]
    fn test_png_one_bit_gray_has_full_pixel_count() {
        let bytes = encode_png(
            8, 1, png::ColorType::Grayscale, png::BitDepth::One, None, None,
            &[0b1010_0000],
        );
        let tex = Texture::from_png_bytes(&bytes).unwrap();
        assert_eq!(tex.data.len(), 8);
        assert_eq!(tex.get_pixel(0, 0), Some(Color::WHITE));
        assert_eq!(tex.get_pixel(1, 0), Some(Color::BLACK));
        assert_eq!(tex.get_pixel(2, 0), Some(Color::WHITE));
        assert!(tex.get_pixel(7, 0).is_some());
    }

    #[test]
    fn test_png_garbage_is_an_error_not_a_panic() {
        assert!(Texture::from_png_bytes(&[]).is_err());
        assert!(Texture::from_png_bytes(b"not a png at all").is_err());
        let good = encode_png(2, 1, png::ColorType::Rgba, png::BitDepth::Eight, None, None, &[0; 8]);
        assert!(Texture::from_png_bytes(&good[..good.len() / 2]).is_err());
    }
}
