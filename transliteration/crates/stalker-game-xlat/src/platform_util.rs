//! Transliterated from `java/src/main/java/defpackage/PlatformUtil.java`
//! (original `e.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The device had no `Math.asin`, so the game ships a 145-entry lookup table
//! with deliberately uneven spacing: dense near 0 and near 90 degrees, coarse
//! in between. Reproducing the table verbatim, and the linear interpolation
//! between its entries, is the only way to match the original's aim maths.

use stalker_jvm::math::{iadd, idiv, imax, irem, isub, l2i, ldiv, lmul, lsub};
use stalker_jvm::{java_array_len, java_array_mut, java_array_ref, JavaResult, Random};
use stalker_platform::{Clock, ResourceSource};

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

/// The mutable statics of `PlatformUtil`.
#[derive(Debug, Clone)]
pub struct PlatformUtilState {
    pub random: Random,
    pub frames_since_sample: i32,
    pub fps_sample_start_millis: i64,
    pub frames_per_second: i32,
}

impl PlatformUtilState {
    /// `new Random(System.currentTimeMillis())`, and `framesPerSecond = 30`.
    pub fn new(clock: &dyn Clock) -> Self {
        Self {
            // These are two distinct `System.currentTimeMillis()` invocations
            // in `<clinit>`, separated by the framesSinceSample assignment.
            random: Random::new(clock.current_time_millis()),
            frames_since_sample: 0,
            fps_sample_start_millis: clock.current_time_millis(),
            frames_per_second: 30,
        }
    }
}

/// `randomInt(int)`.
///
/// Note this is *not* `Random.nextInt(bound)`: the original masks off the sign
/// bit and takes a remainder, which has a different (slightly biased)
/// distribution. Substituting `nextInt(bound)` would change every combat roll.
pub fn random_int(state: &mut PlatformUtilState, bound: i32) -> JavaResult<i32> {
    irem(state.random.next_int() & i32::MAX, bound)
}

/// `openResource(String)`.
pub fn open_resource<'a>(
    source: &'a dyn ResourceSource,
    resource_path: &str,
) -> JavaResult<stalker_jvm::DataInputStream<'a>> {
    source.open_stream(resource_path)
}

/// `openPackedPngStream(String)`.
///
/// Java also stores the returned stream in `packedPngInput`. Rust threads this
/// one stream through the synchronous decoder, so the returned value is the
/// sole owner rather than a local plus a static alias.
pub fn open_packed_png_stream<'a>(
    source: &'a dyn ResourceSource,
    resource_path: &str,
) -> JavaResult<stalker_jvm::DataInputStream<'a>> {
    source.open_stream(resource_path)
}

/// `closePackedPngStream()` for an in-memory classpath stream.
///
/// `ByteArrayInputStream.close()` cannot throw and has no effect. Consuming the
/// sole Rust stream ends its lifetime at the exact call position.
pub fn close_packed_png_stream(_input: stalker_jvm::DataInputStream<'_>) {
    // packedPngInput.close(): the in-memory classpath reader has no close
    // state, and consuming its sole Rust owner ends its lifetime here.
}

/// `findSineIndex(float)` -- binary search over [`SINE_VALUES`].
pub fn find_sine_index(sine: f32) -> i32 {
    let mut low: i32 = 0;
    let mut length: i32 = SINE_VALUES.len() as i32 - 1;
    while low <= length {
        let high = idiv(iadd(low, length), 2).expect("constant divisor");
        let remainder = sine - SINE_VALUES[high as usize];
        if remainder < 0.0 {
            length = isub(high, 1);
        } else if remainder > 0.0 {
            low = iadd(high, 1);
        } else {
            return high;
        }
    }
    isub(low, 1)
}

/// `inverseSineDegrees(float)`.
///
/// Adds 180 for a negative input rather than negating, which is what the
/// original does; the caller only ever feeds it a cosine via [`acos_degrees`].
pub fn inverse_sine_degrees(sine: f32) -> f32 {
    let negative = sine < 0.0;
    let magnitude = abs_float(sine);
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

/// `acosDegrees(float)`.
///
/// The subtraction is in **f32** -- `90.0f` and `inverseSineDegrees` are both
/// float -- and only the result widens to double for `absDouble(double)`.
/// Doing it in f64 changes the low bits of every returned angle.
pub fn acos_degrees(cosine: f32) -> f64 {
    abs_double((90.0f32 - inverse_sine_degrees(cosine)) as f64)
}

/// `distance2D(float, float, float, float)`.
pub fn distance_2d(from_x: f32, from_y: f32, to_x: f32, to_y: f32) -> f32 {
    (((to_x - from_x) * (to_x - from_x) + (to_y - from_y) * (to_y - from_y)) as f64).sqrt() as f32
}

/// `distance3D(float, float, float, float, float, float)`.
pub fn distance_3d(from_x: f32, from_y: f32, from_z: f32, to_x: f32, to_y: f32, to_z: f32) -> f32 {
    (((to_x - from_x) * (to_x - from_x)
        + (to_y - from_y) * (to_y - from_y)
        + (to_z - from_z) * (to_z - from_z)) as f64)
        .sqrt() as f32
}

/// `absInt(int)`.
pub fn abs_int(value: i32) -> i32 {
    if value >= 0 {
        value
    } else {
        value.wrapping_neg()
    }
}

fn abs_float(value: f32) -> f32 {
    if value >= 0.0 {
        value
    } else {
        -value
    }
}

fn abs_double(value: f64) -> f64 {
    if value >= 0.0 {
        value
    } else {
        -value
    }
}

/// `signum(int)`.
pub fn signum(value: i32) -> i32 {
    if value > 0 {
        1
    } else if value < 0 {
        -1
    } else {
        0
    }
}

/// `recordFrame()`.
///
/// **Preserved defect.** The rate is `frames * 1000 / elapsed_ms`, but the
/// original computes `frames * elapsed_ms / 1000`. The two agree only when the
/// sample window is exactly 1000 ms; since the loop samples just past 1000 ms
/// the error is small, but it grows with the window. Confirmed against
/// bytecode (`i2l lmul ldiv l2i`). Do not "fix" it: `World` branches on
/// `framesPerSecond`, so the value is observable.
pub fn record_frame(state: &mut PlatformUtilState, clock: &dyn Clock) {
    let now = clock.current_time_millis();
    let elapsed = lsub(now, state.fps_sample_start_millis);
    if elapsed <= 1000 {
        state.frames_since_sample = iadd(state.frames_since_sample, 1);
        return;
    }
    state.frames_per_second = imax(
        1,
        l2i(ldiv(lmul(state.frames_since_sample as i64, elapsed), 1000).expect("constant divisor")),
    );
    state.frames_since_sample = 0;
    state.fps_sample_start_millis = now;
}

/// `removeShortAt(short[], int)`.
///
/// Compacts in place then copies out. The original scans for the first `-1`
/// sentinel to find the new length rather than computing it, which matters
/// when the array already contained a `-1`.
pub fn remove_short_at(values: &mut [i16], remove_index: i32) -> JavaResult<Vec<i16>> {
    let length = values.len() as i32;
    let mut read_index = 0i32;
    if length == iadd(remove_index, 1) {
        let compacted_length = java_array_len(remove_index)?;
        // `System.arraycopy` validates the complete range before copying.
        if remove_index > length {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: remove_index,
                length,
            });
        }
        return Ok(values[..compacted_length].to_vec());
    }
    let mut write_index = remove_index;
    while write_index < isub(length, 1) {
        // Java evaluates the assignment LHS before its RHS array access.
        java_array_ref(values, write_index)?;
        let next = *java_array_ref(values, iadd(write_index, 1))?;
        *java_array_mut(values, write_index)? = next;
        *java_array_mut(values, iadd(write_index, 1))? = -1;
        write_index = iadd(write_index, 1);
    }
    // The original scans for the first sentinel rather than computing the
    // length, so an array that already contained a -1 truncates early. Kept as
    // a scan, not a `position` call, to stay recognisable against the Java.
    let mut live_count = 0i32;
    while live_count < length {
        if *java_array_ref(values, live_count)? == -1 {
            read_index = live_count;
            break;
        }
        live_count = iadd(live_count, 1);
    }
    let compacted_length = java_array_len(read_index)?;
    Ok(values[..compacted_length].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::VirtualClock;

    #[test]
    fn sine_tables_are_the_recovered_length() {
        assert_eq!(SINE_ANGLES_DEGREES.len(), 145);
        assert_eq!(SINE_VALUES.len(), 145);
        assert_eq!(SINE_ANGLES_DEGREES[0], 0.0);
        assert_eq!(SINE_VALUES[0], 0.0);
    }

    /// **Preserved data defect.** The shipped sine table is not sorted, even
    /// though `findSineIndex` binary-searches it. There are three inversions:
    ///
    /// | index | angle | sine | next angle | next sine |
    /// |---|---|---|---|---|
    /// | 79 → 80 | 47.0 | 0.73135 | 48.0 | 0.73 |
    /// | 125 → 126 | 84.0 | 0.995 | 84.25 | 0.994968 |
    /// | 132 → 133 | 85.75 | 0.99725 | 86.0 | 0.997 |
    ///
    /// Each is a larger angle paired with a smaller sine, so the table's own
    /// angle column is monotonic while its sine column is not -- these are
    /// authoring errors in the shipped data, not a decode artefact. Verified in
    /// the original bytecode as consecutive `fastore`s (`ldc 0.73135f` at
    /// offset 1453 then `ldc 0.73f` at 1459 in `e.<clinit>`).
    ///
    /// The consequence is that for a sine inside one of those three narrow
    /// bands the binary search can terminate on either side of the inversion,
    /// so `inverseSineDegrees` -- and `acosDegrees` and the aim maths above it
    /// -- may interpolate against the wrong segment. This test pins all three
    /// so a later "sort the table" cleanup cannot silently change aiming.
    #[test]
    fn sine_table_keeps_its_recovered_inversions() {
        let inversions: Vec<usize> = (1..SINE_VALUES.len())
            .filter(|&index| SINE_VALUES[index] < SINE_VALUES[index - 1])
            .collect();
        assert_eq!(
            inversions,
            vec![80, 126, 133],
            "the recovered table has exactly three inversions"
        );
        assert_eq!((SINE_VALUES[79], SINE_VALUES[80]), (0.73135, 0.73));
        assert_eq!((SINE_VALUES[125], SINE_VALUES[126]), (0.995, 0.994968));
        assert_eq!((SINE_VALUES[132], SINE_VALUES[133]), (0.99725, 0.997));

        // The angle column *is* monotonic, which is what makes these
        // authoring errors rather than a deliberately reordered table.
        for index in 1..SINE_ANGLES_DEGREES.len() {
            assert!(
                SINE_ANGLES_DEGREES[index] > SINE_ANGLES_DEGREES[index - 1],
                "angles must increase at index {index}"
            );
        }
    }

    #[test]
    fn inverse_sine_recovers_known_angles() {
        // 0.5 sits exactly on a table entry (30 degrees).
        assert!((inverse_sine_degrees(0.5) - 30.0).abs() < 0.01);
        assert_eq!(inverse_sine_degrees(1.0), 90.0);
        assert!((inverse_sine_degrees(0.0) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn acos_is_the_complement_of_the_inverse_sine() {
        assert!((acos_degrees(0.5) - 60.0).abs() < 0.05);
        assert!((acos_degrees(1.0) - 0.0).abs() < 0.05);
    }

    #[test]
    fn distances_match_the_float_pipeline() {
        assert_eq!(distance_2d(0.0, 0.0, 3.0, 4.0), 5.0);
        assert_eq!(distance_3d(0.0, 0.0, 0.0, 2.0, 3.0, 6.0), 7.0);
    }

    #[test]
    fn signum_and_abs_match_java() {
        assert_eq!(signum(5), 1);
        assert_eq!(signum(-5), -1);
        assert_eq!(signum(0), 0);
        // Math.abs(Integer.MIN_VALUE) is Integer.MIN_VALUE in Java.
        assert_eq!(abs_int(i32::MIN), i32::MIN);
    }

    /// Locks the recovered FPS defect in place so a later "cleanup" cannot
    /// silently correct it.
    #[test]
    fn record_frame_keeps_the_recovered_formula() {
        let clock = VirtualClock::new(0);
        let mut state = PlatformUtilState::new(&clock);
        state.fps_sample_start_millis = 0;

        for _ in 0..30 {
            record_frame(&mut state, &clock);
        }
        assert_eq!(state.frames_since_sample, 30);

        // Window of 2000 ms with 30 frames is really 15 fps, but the recovered
        // formula reports 30 * 2000 / 1000 == 60.
        clock.set(2000);
        record_frame(&mut state, &clock);
        assert_eq!(state.frames_per_second, 60, "the defect must survive");
        assert_eq!(state.frames_since_sample, 0);
    }

    #[test]
    fn random_int_uses_the_recovered_masked_remainder() {
        let clock = VirtualClock::new(42);
        let mut state = PlatformUtilState::new(&clock);
        let mut reference = Random::new(42);
        for _ in 0..16 {
            let expected = (reference.next_int() & i32::MAX) % 100;
            assert_eq!(random_int(&mut state, 100).unwrap(), expected);
        }
    }

    #[test]
    fn remove_short_at_compacts_to_the_first_sentinel() {
        let mut values = [10i16, 20, 30, 40];
        assert_eq!(remove_short_at(&mut values, 1).unwrap(), vec![10, 30, 40]);

        let mut tail = [10i16, 20, 30];
        assert_eq!(remove_short_at(&mut tail, 2).unwrap(), vec![10, 20]);
    }
}

/// PNG constants the packed-image reconstruction emits, as the original's raw
/// signed ints.
pub mod png {
    /// The 8-byte signature, written as two ints.
    pub const SIGNATURE_HIGH: i32 = -1991225785;
    pub const SIGNATURE_LOW: i32 = 218765834;
    pub const IHDR: i32 = 1229472850;
    pub const PLTE: i32 = 1347179589;
    pub const TRNS: i32 = 1951551059;
    pub const IDAT: i32 = 1229209940;
    pub const IEND: i32 = 1229278788;
    /// The IEND CRC, hardcoded rather than computed -- it is constant for a
    /// zero-length chunk.
    pub const IEND_CRC: i32 = -1371381630;
    /// Bytes of chunk type carried alongside the payload in the packed stream.
    pub const CHUNK_TYPE_BYTES: usize = 4;
}

/// `writePngChunk(DataInputStream, DataOutputStream, int)`.
///
/// A payload length of **-1 skips the chunk entirely** -- the method returns
/// without writing anything, which is how an image with no palette or no
/// transparency block is stored.
///
/// The original issues **one `read`** for the payload and ignores the returned
/// count, so a short read would silently emit zero bytes. Preserved.
fn write_png_chunk(
    input: &mut stalker_jvm::DataInputStream<'_>,
    output: &mut Vec<u8>,
    chunk_type: i32,
) -> stalker_jvm::JavaResult<()> {
    let payload_length = input.read_short()?;
    if payload_length == -1 {
        return Ok(());
    }
    let mut payload_and_crc =
        vec![0i8; java_array_len(iadd(payload_length as i32, png::CHUNK_TYPE_BYTES as i32,))?];
    input.read(&mut payload_and_crc)?;
    output.extend_from_slice(&(payload_length as i32).to_be_bytes());
    output.extend_from_slice(&chunk_type.to_be_bytes());
    output.extend(payload_and_crc.iter().map(|byte| *byte as u8));
    Ok(())
}

/// `readPackedPngImage()`.
///
/// Rebuilds a complete PNG from the stripped stream: signature, then IHDR,
/// PLTE, tRNS and IDAT in that fixed order, then a zero-length IEND with a
/// **hardcoded CRC**. Returns the reconstructed bytes rather than a decoded
/// image, so they can be compared byte for byte.
pub fn read_packed_png_image(
    input: &mut stalker_jvm::DataInputStream<'_>,
) -> stalker_jvm::JavaResult<Vec<u8>> {
    // ByteArrayOutputStream plus DataOutputStream are one owned Vec in Rust;
    // `toByteArray()` is the returned buffer and `size()` is its exact length.
    let mut output = Vec::new();
    output.extend_from_slice(&png::SIGNATURE_HIGH.to_be_bytes());
    output.extend_from_slice(&png::SIGNATURE_LOW.to_be_bytes());
    write_png_chunk(input, &mut output, png::IHDR)?;
    write_png_chunk(input, &mut output, png::PLTE)?;
    write_png_chunk(input, &mut output, png::TRNS)?;
    write_png_chunk(input, &mut output, png::IDAT)?;
    output.extend_from_slice(&0i32.to_be_bytes());
    output.extend_from_slice(&png::IEND.to_be_bytes());
    output.extend_from_slice(&png::IEND_CRC.to_be_bytes());
    // Image.createImage(output.toByteArray(), 0, output.size()) occurs before
    // Java returns. Validate now so malformed packed data cannot escape as a
    // successful byte vector and fail later, after a caller publishes state.
    let mut validation_store = stalker_me::lcdui::ImageStore::new();
    validation_store.create_from_byte_array(&output)?;
    Ok(output)
}
