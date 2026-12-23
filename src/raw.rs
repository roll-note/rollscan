//! A camera's RAW file, read as the sensor measured it.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::imgop::sensor::xtrans::markesteijn::XTransMarkesteijnDemosaic;
use rawler::imgop::sensor::{Demosaic, SensorType};
use rawler::pixarray::{PixF32, RgbF32};
use rawler::rawimage::RawPhotometricInterpretation;
use rawler::{RawImage, RawImageData};

use crate::negative::Linear;
use crate::{Error, Result};

/// The picture in a RAW file, in linear light and in the camera's own colours: black
/// level taken off, scaled so that 1.0 is the sensor's ceiling, the three colours filled
/// in at every pixel, and nothing else. No white balance, no colour matrix, no curve.
pub fn load(path: &Path) -> Result<Linear> {
    let unreadable = |why: String| {
        let name = path.file_name().unwrap_or(path.as_os_str());
        Error::Invalid(format!(
            "Can't read {} as a RAW file: {why}",
            name.display()
        ))
    };
    let raw = rawler::decode_file(path).map_err(|e| unreadable(e.to_string()))?;
    let rgb = developed(raw).map_err(unreadable)?;
    Ok(Linear {
        w: rgb.width,
        h: rgb.height,
        px: rgb.data,
    })
}

/// The three colours at every pixel of a file decoded, or why not. The library panics on
/// sensors it decodes but can't develop (a black and white one, say): told like the rest.
fn developed(raw: RawImage) -> std::result::Result<RgbF32, String> {
    catch_unwind(AssertUnwindSafe(|| demosaiced(raw)))
        .unwrap_or_else(|_| Err("its kind of sensor is not one the app knows".into()))
}

fn demosaiced(mut raw: RawImage) -> std::result::Result<RgbF32, String> {
    let xtrans = matches!(&raw.photometric,
        RawPhotometricInterpretation::Cfa(config)
            if config.sensor == SensorType::Xtrans && config.cfa.is_rgb());
    if xtrans && raw.cpp == 1 {
        // Fujifilm's X-Trans: the library's own choice is a bilinear fill, which blurs.
        raw.apply_scaling().map_err(|e| e.to_string())?;
        let RawPhotometricInterpretation::Cfa(config) = &raw.photometric else {
            unreachable!("checked above")
        };
        // taken out, not copied: it weighs 160 MB at 40 megapixels
        let RawImageData::Float(data) = raw.data else {
            unreachable!("scaling makes it so")
        };
        let pixels = PixF32::new_with(data, raw.width, raw.height);
        let area = raw.active_area.unwrap_or(pixels.rect());
        return Ok(XTransMarkesteijnDemosaic::new_pass_1().demosaic(
            &pixels,
            &config.cfa,
            &config.colors,
            area,
        ));
    }
    let steps = [
        ProcessingStep::Rescale,
        ProcessingStep::Demosaic,
        ProcessingStep::CropActiveArea,
    ];
    match RawDevelop::new_with(&steps)
        .develop_intermediate(&raw)
        .map_err(|e| e.to_string())?
    {
        Intermediate::ThreeColor(rgb) => Ok(rgb),
        _ => Err("its sensor is not a red, green and blue one".into()),
    }
}

#[cfg(test)]
mod tests {
    use rawler::decoders::Camera;
    use rawler::rawimage::WhiteLevel;

    use super::*;

    #[test]
    fn a_sensor_the_library_panics_on_is_told_not_fatal() {
        let black_and_white = RawImage::new_with_data(
            Camera::default(),
            RawImageData::Integer(vec![0; 4]),
            2,
            2,
            1,
            [1.0; 4],
            RawPhotometricInterpretation::BlackIsZero,
            None,
            Some(WhiteLevel::new_bits(16, 1)),
            false,
        );
        assert!(developed(black_and_white).is_err());
    }
}
