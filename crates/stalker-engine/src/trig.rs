//! The recovered N70 inverse-trigonometry tables and interpolation.
//!
//! The original device had no `Math.asin`, so the game ships a 145-entry
//! sine lookup table with deliberately uneven spacing (dense near 0 and 90
//! degrees) and interpolates linearly between entries
//! (`PlatformUtil.java` — original `e.class` in `Stalker_ru_nokn70.jar`).
//! The quantization is observable gameplay behavior: whether an aim rests
//! inside an enemy, connection, or interactive window can differ between
//! the table result and a closed-form `acos` by a fraction of a degree,
//! which flips hostile/snap classification and therefore hits, travels,
//! and RNG draws. The faithful engine therefore reproduces the table math
//! exactly; closed-form trigonometry is **not** observationally equivalent
//! here.
//!
//! The constants are duplicated from the strict transliteration
//! (`stalker-game-xlat::platform_util`) because production crates must not
//! link the transliteration; the gameplay oracle's table-agreement test
//! pins the two copies together bit for bit.

/// Angles in degrees, paired index-for-index with [`SINE_VALUES`].
pub const SINE_ANGLES_DEGREES: [f32; 145] = [
    0.0, 0.001, 0.0025, 0.005, 0.0075, 0.01, 0.0125, 0.015, 0.0175, 0.02, 0.025, 0.05, 0.075, 0.1,
    0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0, 3.25, 3.5, 3.75, 4.0, 4.25,
    4.5, 5.0, 5.5, 6.0, 6.5, 7.0, 7.5, 8.0, 8.5, 9.0, 9.5, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
    16.0, 17.0, 18.0, 19.0, 20.0, 21.0, 22.0, 23.0, 24.0, 25.0, 26.0, 27.0, 28.0, 29.0, 30.0, 31.0,
    32.0, 33.0, 34.0, 35.0, 36.0, 37.0, 38.0, 39.0, 40.0, 41.0, 42.0, 43.0, 44.0, 45.0, 46.0, 47.0,
    48.0, 49.0, 50.0, 51.0, 52.0, 53.0, 54.0, 55.0, 56.0, 57.0, 58.0, 59.0, 60.0, 61.0, 62.0, 63.0,
    64.0, 65.0, 66.0, 67.0, 68.0, 69.0, 70.0, 71.0, 72.0, 73.0, 74.0, 75.0, 76.0, 77.0, 78.0, 79.0,
    80.0, 81.0, 81.25, 81.5, 81.75, 82.0, 82.25, 82.5, 82.75, 83.0, 83.25, 83.5, 83.75, 84.0,
    84.25, 84.5, 84.75, 85.0, 85.25, 85.5, 85.75, 86.0, 86.25, 86.5, 86.75, 87.0, 87.25, 87.5,
    87.75, 89.0, 89.25, 89.5, 89.75,
];

/// Sine of each entry of [`SINE_ANGLES_DEGREES`].
pub const SINE_VALUES: [f32; 145] = [
    0.0, 1.7E-5, 4.4E-5, 8.7E-5, 1.3E-4, 1.7E-4, 2.18E-4, 2.61E-4, 3.05E-4, 3.49E-4, 4.3E-4,
    8.7E-4, 0.0013, 0.0017, 0.0043, 0.0087, 0.013, 0.017, 0.022, 0.026, 0.03, 0.035, 0.039, 0.043,
    0.048, 0.052, 0.057, 0.061, 0.065, 0.069, 0.074, 0.078, 0.087, 0.095845, 0.1, 0.1132, 0.122,
    0.1305, 0.139, 0.1478, 0.156, 0.165, 0.17, 0.19, 0.21, 0.2249, 0.24, 0.26, 0.28, 0.292, 0.309,
    0.325, 0.34, 0.358, 0.37, 0.39, 0.41, 0.42, 0.44, 0.454, 0.47, 0.485, 0.5, 0.515, 0.52,
    0.544639, 0.56, 0.57, 0.59, 0.601815, 0.62, 0.62932, 0.64, 0.65606, 0.67, 0.681998, 0.7, 0.71,
    0.72, 0.73135, 0.73, 0.75471, 0.77, 0.777146, 0.788, 0.7986, 0.81, 0.81915, 0.83, 0.83867,
    0.85, 0.857161, 0.87, 0.8746, 0.88, 0.891, 0.89879, 0.9063, 0.91, 0.9205, 0.93, 0.93358, 0.94,
    0.9455, 0.95, 0.9563, 0.96, 0.9659, 0.97, 0.97437, 0.97814, 0.981627, 0.9848, 0.9877, 0.98836,
    0.989, 0.98965, 0.99, 0.99086, 0.99144, 0.992, 0.9925, 0.993, 0.99357, 0.994, 0.995, 0.994968,
    0.995396, 0.9958, 0.99619, 0.9969, 0.9969, 0.99725, 0.997, 0.99786, 0.99813, 0.998392, 0.9986,
    0.998848, 0.999048, 0.999229, 0.9998, 0.999914, 0.999962, 0.99999,
];

/// `findSineIndex(float)` — binary search over [`SINE_VALUES`], preserving
/// the original's exact index arithmetic.
fn find_sine_index(sine: f32) -> i32 {
    let mut low: i32 = 0;
    let mut length: i32 = SINE_VALUES.len() as i32 - 1;
    while low <= length {
        let high = (low + length) / 2;
        let remainder = sine - SINE_VALUES[high as usize];
        if remainder < 0.0 {
            length = high - 1;
        } else if remainder > 0.0 {
            low = high + 1;
        } else {
            return high;
        }
    }
    low - 1
}

/// `inverseSineDegrees(float)` — table interpolation; a negative input adds
/// 180 rather than negating, exactly as the original does.
fn inverse_sine_degrees(sine: f32) -> f32 {
    let negative = sine < 0.0;
    let magnitude = if sine >= 0.0 { sine } else { -sine };
    let index = find_sine_index(magnitude);
    if index == 144 {
        return 90.0;
    }
    let index = index as usize;
    let span = SINE_ANGLES_DEGREES[index + 1] - SINE_ANGLES_DEGREES[index];
    let fraction = magnitude - SINE_VALUES[index];
    let divisor = SINE_VALUES[index + 1] - SINE_VALUES[index];
    SINE_ANGLES_DEGREES[index] + ((span * fraction) / divisor) + if negative { 180.0 } else { 0.0 }
}

/// `acosDegrees(float)` — the subtraction is in `f32` and only the result
/// widens to `f64` for the original's `absDouble`.
pub fn acos_degrees(cosine: f32) -> f64 {
    let value = (90.0f32 - inverse_sine_degrees(cosine)) as f64;
    if value >= 0.0 {
        value
    } else {
        -value
    }
}

/// `distance2D(...)` — the sum of squares stays `f32`; the square root runs
/// in `f64` and narrows back, exactly as `Math.sqrt` forced the original to.
pub fn distance_2d(from_x: f32, from_y: f32, to_x: f32, to_y: f32) -> f32 {
    (((to_x - from_x) * (to_x - from_x) + (to_y - from_y) * (to_y - from_y)) as f64).sqrt() as f32
}

/// `distance3D(...)` — the same `f64` square root over `f32` sums.
pub fn distance_3d(from_x: f32, from_y: f32, from_z: f32, to_x: f32, to_y: f32, to_z: f32) -> f32 {
    (((to_x - from_x) * (to_x - from_x)
        + (to_y - from_y) * (to_y - from_y)
        + (to_z - from_z) * (to_z - from_z)) as f64)
        .sqrt() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_interpolation_matches_known_angles() {
        assert!((acos_degrees(0.5) - 60.0).abs() < 0.05);
        assert!((acos_degrees(1.0) - 0.0).abs() < 1e-6);
        assert!((acos_degrees(-0.5) - 120.0).abs() < 0.05);
        assert!((acos_degrees(0.0) - 90.0).abs() < 1e-6);
    }

    /// The recovered early return for the last table slot skips the
    /// negative adjustment, so `acosDegrees(-1)` is 0 — the reason
    /// `computeSectionFacingYaw` special-cases a -1 cosine.
    #[test]
    fn the_minus_one_cosine_keeps_the_recovered_defect() {
        assert_eq!(acos_degrees(-1.0), 0.0);
    }

    /// The quantization is the point: near a window edge the table answer
    /// differs from closed-form `acos`, and the engine must ship the table.
    #[test]
    fn the_table_is_not_closed_form() {
        let mut differed = false;
        for step in 1..100 {
            let cosine = step as f32 / 100.0;
            let table = acos_degrees(cosine);
            let closed = (cosine as f64).acos().to_degrees();
            if (table - closed).abs() > 0.01 {
                differed = true;
            }
        }
        assert!(differed, "the table quantization is observable");
    }

    #[test]
    fn out_of_range_cosines_saturate_like_the_original() {
        assert_eq!(acos_degrees(1.5), 0.0);
        assert_eq!(acos_degrees(-1.5), 0.0);
    }

    #[test]
    fn nan_stays_nan() {
        assert!(acos_degrees(f32::NAN).is_nan());
    }
}
