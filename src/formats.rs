//! Film formats: how far to advance per frame, in motor steps.

pub const SPROCKET: f64 = 2038.0 / 47.5; // steps per mm, 35mm sprocket (10 teeth x 4.75 mm)
pub const ROLLER: f64 = 2038.0 / 47.1; // steps per mm, 120 O-ring roller (15 mm across the O-rings)

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    pub name: &'static str,
    pub pitch_mm: f64, // advance per frame; the scanner refines it as it learns the camera
    pub steps_per_mm: f64,
    pub frame_mm: f64, // picture width along the film (cameras vary by a millimetre or so)
    pub height_mm: f64, // picture height across the film: what the pressure frame's window shows
}

impl Format {
    pub fn pitch_steps(&self) -> i64 {
        (self.pitch_mm * self.steps_per_mm).round_ties_even() as i64
    }
}

const fn format(
    name: &'static str,
    pitch_mm: f64,
    steps_per_mm: f64,
    frame_mm: f64,
    height_mm: f64,
) -> Format {
    Format {
        name,
        pitch_mm,
        steps_per_mm,
        frame_mm,
        height_mm,
    }
}

pub const FORMATS: [Format; 6] = [
    format("35mm", 38.0, SPROCKET, 36.0, 24.0),
    format("pano", 69.0, SPROCKET, 65.0, 24.0),
    format("6x45", 46.0, ROLLER, 41.5, 56.0),
    format("6x6", 62.0, ROLLER, 56.0, 56.0),
    format("6x7", 75.0, ROLLER, 69.5, 56.0),
    format("6x9", 90.0, ROLLER, 84.0, 56.0),
];

pub fn by_name(name: &str) -> Option<&'static Format> {
    FORMATS.iter().find(|f| f.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_of_35mm_is_1630() {
        assert_eq!(by_name("35mm").unwrap().pitch_steps(), 1630);
    }

    #[test]
    fn six_by_six_uses_the_roller() {
        assert_eq!(by_name("6x6").unwrap().steps_per_mm, 2038.0 / 47.1);
    }

    #[test]
    fn each_format_has_its_own_shape() {
        let shape = |name| {
            let f = by_name(name).unwrap();
            f.frame_mm / f.height_mm
        };
        assert_eq!(shape("35mm"), 1.5);
        assert!((shape("pano") - 65.0 / 24.0).abs() < 1e-9); // same film, a longer frame
        assert_eq!(shape("6x6"), 1.0);
        assert!(shape("6x45") < 1.0 && shape("6x9") == 1.5);
    }

    #[test]
    fn all_formats_present() {
        let names: Vec<_> = FORMATS.iter().map(|f| f.name).collect();
        assert_eq!(names, ["35mm", "pano", "6x45", "6x6", "6x7", "6x9"]);
        assert!(by_name("8x10").is_none());
    }
}
