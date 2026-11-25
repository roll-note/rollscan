//! Pictures made into something the window can draw: GPUI takes them as BGRA, kept on the
//! graphics card until the window is told to let them go.
use std::sync::Arc;

use gpui_kit::{RenderImage, Window};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// A picture to draw, and its size in its own pixels.
#[derive(Clone)]
pub struct Picture {
    pub image: Arc<RenderImage>,
    pub w: u32,
    pub h: u32,
}

impl Picture {
    /// From BGRA bytes, four per pixel, rows top to bottom.
    pub fn from_bgra(w: u32, h: u32, bgra: Vec<u8>) -> Picture {
        let buffer = image::RgbaImage::from_raw(w, h, bgra).expect("four bytes per pixel");
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
        Picture { image, w, h }
    }

    /// From RGB bytes, three per pixel.
    pub fn from_rgb(w: u32, h: u32, rgb: &[u8]) -> Picture {
        let bgra = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [b, g, r, 255])
            .collect();
        Picture::from_bgra(w, h, bgra)
    }

    /// A JPEG file's content, as the camera's live view and the shots checked send them:
    /// in colour, or grey (the simulated scanner's).
    pub fn from_jpeg(jpeg: &[u8]) -> Result<Picture, String> {
        let unreadable = |e| format!("unreadable picture: {e:?}");
        let decoder = |out| {
            let options = DecoderOptions::default().jpeg_set_out_colorspace(out);
            JpegDecoder::new_with_options(ZCursor::new(jpeg), options)
        };
        let mut decoder_bgra = decoder(ColorSpace::BGRA);
        decoder_bgra.decode_headers().map_err(unreadable)?;
        let grey = decoder_bgra.input_colorspace() == Some(ColorSpace::Luma);
        let mut decoder = if grey {
            decoder(ColorSpace::Luma)
        } else {
            decoder_bgra
        };
        let decoded = decoder.decode().map_err(unreadable)?;
        let (w, h) = decoder
            .dimensions()
            .ok_or_else(|| "unreadable picture: no size".to_string())?;
        let bgra = if grey {
            decoded.iter().flat_map(|&v| [v, v, v, 255]).collect()
        } else {
            decoded
        };
        Ok(Picture::from_bgra(w as u32, h as u32, bgra))
    }
}

/// Puts `new` in `slot`, and lets the window forget the picture it replaces: pictures that
/// change many times a second (the live view, a positive following a slider) would fill
/// the graphics card otherwise.
pub fn replace(slot: &mut Option<Picture>, new: Option<Picture>, window: &mut Window) {
    if let Some(old) = std::mem::replace(slot, new) {
        let _ = window.drop_image(old.image);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operations::Rgb;

    #[test]
    fn a_jpeg_comes_out_blue_green_red_and_the_size_it_was() {
        let red = Rgb {
            w: 16,
            h: 8,
            px: [250u8, 0, 0].repeat(16 * 8),
        };
        let picture = Picture::from_jpeg(&red.to_jpeg(95).unwrap()).unwrap();
        assert_eq!((picture.w, picture.h), (16, 8));
        let [b, g, r, a] = picture.image.as_bytes(0).unwrap()[..4] else {
            unreachable!()
        };
        assert!(r > 200 && g < 40 && b < 40 && a == 255, "{b} {g} {r} {a}");
        assert!(Picture::from_jpeg(b"not a picture").is_err());
    }

    #[test]
    fn a_grey_jpeg_comes_out_grey() {
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 95)
            .encode(&[128u8; 8 * 4], 8, 4, jpeg_encoder::ColorType::Luma)
            .unwrap();
        let picture = Picture::from_jpeg(&jpeg).unwrap();
        assert_eq!((picture.w, picture.h), (8, 4));
        let [b, g, r, a] = picture.image.as_bytes(0).unwrap()[..4] else {
            unreachable!()
        };
        assert!(
            b == g && g == r && r.abs_diff(128) < 4 && a == 255,
            "{b} {g} {r} {a}"
        );
    }

    #[test]
    fn rgb_is_turned_into_bgra() {
        let picture = Picture::from_rgb(2, 1, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(
            picture.image.as_bytes(0).unwrap(),
            [3, 2, 1, 255, 6, 5, 4, 255]
        );
    }
}
