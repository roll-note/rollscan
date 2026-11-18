//! A camera's RAW file, read as the sensor measured it.
use std::path::Path;

use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::imgop::sensor::xtrans::markesteijn::XTransMarkesteijnDemosaic;
use rawler::imgop::sensor::{Demosaic, SensorType};
use rawler::pixarray::PixF32;
use rawler::rawimage::RawPhotometricInterpretation;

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
    let mut raw = rawler::decode_file(path).map_err(|e| unreadable(e.to_string()))?;
    let xtrans = matches!(&raw.photometric,
        RawPhotometricInterpretation::Cfa(config)
            if config.sensor == SensorType::Xtrans && config.cfa.is_rgb());
    let rgb = if xtrans && raw.cpp == 1 {
        // Fujifilm's X-Trans: the library's own choice is a bilinear fill, which blurs.
        raw.apply_scaling().map_err(|e| unreadable(e.to_string()))?;
        let RawPhotometricInterpretation::Cfa(config) = &raw.photometric else {
            unreachable!("checked above")
        };
        let pixels = PixF32::new_with(raw.data.as_f32().into_owned(), raw.width, raw.height);
        let area = raw.active_area.unwrap_or(pixels.rect());
        XTransMarkesteijnDemosaic::new_pass_1().demosaic(&pixels, &config.cfa, &config.colors, area)
    } else {
        let steps = [
            ProcessingStep::Rescale,
            ProcessingStep::Demosaic,
            ProcessingStep::CropActiveArea,
        ];
        match RawDevelop::new_with(&steps)
            .develop_intermediate(&raw)
            .map_err(|e| unreadable(e.to_string()))?
        {
            Intermediate::ThreeColor(rgb) => rgb,
            _ => {
                return Err(unreadable(
                    "its sensor is not a red, green and blue one".into(),
                ));
            }
        }
    };
    Ok(Linear {
        w: rgb.width,
        h: rgb.height,
        px: rgb.data,
    })
}
