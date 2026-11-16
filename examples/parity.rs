//! The Rust half of tools/parity.py: runs the cases that script wrote to a folder and
//! writes what it found next to them, for the script to compare with the Python app.
//!
//!     cargo run --release --example parity -- <folder>
use std::path::Path;

use film_scanner::Gray;
use film_scanner::detect::{Detection, Polarity, detect_frame, measure_shift};
use film_scanner::image::{Luma, load_gray, load_shot, resize_bicubic};
use serde_json::{Value, json};

fn read_gray(path: &Path, w: usize, h: usize) -> Gray {
    let bytes = std::fs::read(path).unwrap();
    let px: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    assert_eq!(px.len(), w * h, "{}", path.display());
    Gray { w, h, px }
}

fn write_gray(path: &Path, img: &Gray) {
    let bytes: Vec<u8> = img.px.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(path, bytes).unwrap();
}

fn detection(case: &Value, img: &Gray) -> Value {
    let polarity = if case["polarity"] == "positive" {
        Polarity::Positive
    } else {
        Polarity::Negative
    };
    let Detection {
        status,
        offset_px,
        frame_width_px,
        gaps,
    } = detect_frame(
        img,
        polarity,
        case["expected_width"].as_f64(),
        case["gap"].as_f64(),
    );
    json!({ "status": status.as_str(), "offset_px": offset_px, "frame_width_px": frame_width_px, "gaps": gaps })
}

fn main() {
    let dir = std::env::args().nth(1).expect("usage: parity <folder>");
    let dir = Path::new(&dir);
    let manifest: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    let file = |case: &Value, key: &str| dir.join(case[key].as_str().unwrap());
    let size = |case: &Value, key: &str| case[key].as_u64().unwrap() as usize;

    let results: Vec<Value> = manifest
        .iter()
        .map(|case| {
            let name = case["name"].as_str().unwrap();
            let out = dir.join(format!("{name}.rust"));
            match case["kind"].as_str().unwrap() {
                "detect" => detection(
                    case,
                    &read_gray(&file(case, "file"), size(case, "w"), size(case, "h")),
                ),
                "shift" => {
                    let (w, h) = (size(case, "w"), size(case, "h"));
                    let (a, b) = (
                        read_gray(&file(case, "a"), w, h),
                        read_gray(&file(case, "b"), w, h),
                    );
                    json!({ "shift": measure_shift(&a, &b) })
                }
                "resize" => {
                    let (w, h) = (size(case, "w"), size(case, "h"));
                    let src = Luma {
                        w,
                        h,
                        px: std::fs::read(file(case, "file")).unwrap(),
                    };
                    let resized = resize_bicubic(&src, size(case, "out_w"), size(case, "out_h"));
                    std::fs::write(&out, resized.px).unwrap();
                    json!({})
                }
                kind @ ("shot" | "preview") => {
                    let jpeg = file(case, "jpeg");
                    let img = if kind == "shot" {
                        load_shot(&jpeg, 1024)
                    } else {
                        load_gray(&jpeg)
                    }
                    .unwrap();
                    write_gray(&out, &img);
                    let mut result = detection(case, &img);
                    result["w"] = json!(img.w);
                    result["h"] = json!(img.h);
                    result
                }
                other => panic!("unknown case kind {other}"),
            }
        })
        .collect();
    std::fs::write(
        dir.join("results.json"),
        serde_json::to_string(&results).unwrap(),
    )
    .unwrap();
}
