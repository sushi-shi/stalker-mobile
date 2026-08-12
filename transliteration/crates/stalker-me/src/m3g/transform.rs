//! `javax.microedition.m3g.Transform`.
//!
//! A 4x4 single-precision matrix in **row-major** order, which is what
//! `Transform.get(float[16])` hands back and what the recovered code indexes:
//! `World.updateEnemyTargetMarker` reads elements 3, 7 and 11 as the
//! translation column.
//!
//! Everything is `f32` and the operation order is preserved, because the game's
//! camera maths is a chain of `preRotate`/`postRotate` calls whose result
//! depends on both.

/// A 4x4 row-major matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub m: [f32; 16],
}

impl Default for Transform {
    fn default() -> Self {
        Self::identity()
    }
}

impl Transform {
    pub const IDENTITY: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ];

    pub fn identity() -> Self {
        Self { m: Self::IDENTITY }
    }

    pub fn from_array(values: [f32; 16]) -> Self {
        Self { m: values }
    }

    /// `setIdentity()`.
    pub fn set_identity(&mut self) {
        self.m = Self::IDENTITY;
    }

    /// `get(float[16])`.
    pub fn get(&self) -> [f32; 16] {
        self.m
    }

    /// `set(float[16])`.
    pub fn set(&mut self, values: [f32; 16]) {
        self.m = values;
    }

    /// Row-major multiply: `self * other`.
    pub fn multiply(&self, other: &Transform) -> Transform {
        let mut out = [0.0f32; 16];
        for row in 0..4 {
            for column in 0..4 {
                let mut sum = 0.0f32;
                for k in 0..4 {
                    sum += self.m[row * 4 + k] * other.m[k * 4 + column];
                }
                out[row * 4 + column] = sum;
            }
        }
        Transform { m: out }
    }

    /// `postMultiply(Transform)` -- `this = this * other`.
    pub fn post_multiply(&mut self, other: &Transform) {
        *self = self.multiply(other);
    }

    /// `postTranslate(float, float, float)`.
    pub fn post_translate(&mut self, x: f32, y: f32, z: f32) {
        self.post_multiply(&Transform::translation(x, y, z));
    }

    /// `postScale(float, float, float)`.
    pub fn post_scale(&mut self, x: f32, y: f32, z: f32) {
        self.post_multiply(&Transform::scaling(x, y, z));
    }

    /// `postRotate(float, float, float, float)` -- angle in **degrees**.
    pub fn post_rotate(&mut self, angle_degrees: f32, x: f32, y: f32, z: f32) {
        self.post_multiply(&Transform::rotation(angle_degrees, x, y, z));
    }

    pub fn translation(x: f32, y: f32, z: f32) -> Transform {
        let mut m = Self::IDENTITY;
        m[3] = x;
        m[7] = y;
        m[11] = z;
        Transform { m }
    }

    pub fn scaling(x: f32, y: f32, z: f32) -> Transform {
        let mut m = Self::IDENTITY;
        m[0] = x;
        m[5] = y;
        m[10] = z;
        Transform { m }
    }

    /// Axis-angle rotation, angle in degrees.
    ///
    /// A zero-length axis yields the identity, matching JSR-184's treatment of
    /// a degenerate axis rather than producing NaNs.
    pub fn rotation(angle_degrees: f32, x: f32, y: f32, z: f32) -> Transform {
        let length_squared = x * x + y * y + z * z;
        if length_squared == 0.0 {
            return Transform::identity();
        }
        let length = length_squared.sqrt();
        let (ax, ay, az) = (x / length, y / length, z / length);
        let radians = angle_degrees * (std::f32::consts::PI / 180.0);
        let sine = radians.sin();
        let cosine = radians.cos();
        let one_minus = 1.0 - cosine;

        let mut m = Self::IDENTITY;
        m[0] = ax * ax * one_minus + cosine;
        m[1] = ax * ay * one_minus - az * sine;
        m[2] = ax * az * one_minus + ay * sine;

        m[4] = ay * ax * one_minus + az * sine;
        m[5] = ay * ay * one_minus + cosine;
        m[6] = ay * az * one_minus - ax * sine;

        m[8] = az * ax * one_minus - ay * sine;
        m[9] = az * ay * one_minus + ax * sine;
        m[10] = az * az * one_minus + cosine;
        Transform { m }
    }

    /// Quaternion in JSR-184 component order: x, y, z, w.
    pub fn from_quaternion(x: f32, y: f32, z: f32, w: f32) -> Transform {
        let length_squared = x * x + y * y + z * z + w * w;
        if length_squared == 0.0 {
            return Transform::identity();
        }
        let scale = 2.0 / length_squared;
        let (xs, ys, zs) = (x * scale, y * scale, z * scale);
        let (wx, wy, wz) = (w * xs, w * ys, w * zs);
        let (xx, xy, xz) = (x * xs, x * ys, x * zs);
        let (yy, yz, zz) = (y * ys, y * zs, z * zs);

        let mut m = Self::IDENTITY;
        m[0] = 1.0 - (yy + zz);
        m[1] = xy - wz;
        m[2] = xz + wy;
        m[4] = xy + wz;
        m[5] = 1.0 - (xx + zz);
        m[6] = yz - wx;
        m[8] = xz - wy;
        m[9] = yz + wx;
        m[10] = 1.0 - (xx + yy);
        Transform { m }
    }

    /// `transform(float[4])` -- applies to a homogeneous point.
    pub fn transform_point(&self, point: [f32; 4]) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        for (row, slot) in out.iter_mut().enumerate() {
            *slot = self.m[row * 4] * point[0]
                + self.m[row * 4 + 1] * point[1]
                + self.m[row * 4 + 2] * point[2]
                + self.m[row * 4 + 3] * point[3];
        }
        out
    }

    /// The translation column: elements 3, 7 and 11.
    ///
    /// This is exactly how `World.updateEnemyTargetMarker` extracts a node's
    /// world position after `getTransformTo`.
    pub fn translation_column(&self) -> [f32; 3] {
        [self.m[3], self.m[7], self.m[11]]
    }

    /// General 4x4 inverse by Gauss-Jordan elimination.
    ///
    /// Returns `None` for a singular matrix; JSR-184 throws `ArithmeticException`
    /// there, and the caller decides which it needs.
    pub fn invert(&self) -> Option<Transform> {
        let mut augmented = [[0.0f32; 8]; 4];
        for (row, slot) in augmented.iter_mut().enumerate() {
            slot[..4].copy_from_slice(&self.m[row * 4..row * 4 + 4]);
            slot[4 + row] = 1.0;
        }

        for pivot in 0..4 {
            // Partial pivoting keeps a zero on the diagonal from aborting an
            // otherwise invertible matrix.
            let mut best = pivot;
            for row in pivot + 1..4 {
                if augmented[row][pivot].abs() > augmented[best][pivot].abs() {
                    best = row;
                }
            }
            if augmented[best][pivot].abs() < 1e-12 {
                return None;
            }
            augmented.swap(pivot, best);

            let divisor = augmented[pivot][pivot];
            for value in augmented[pivot].iter_mut() {
                *value /= divisor;
            }
            let normalised = augmented[pivot];
            for (row, slot) in augmented.iter_mut().enumerate() {
                if row == pivot {
                    continue;
                }
                let factor = slot[pivot];
                if factor == 0.0 {
                    continue;
                }
                for (value, reference) in slot.iter_mut().zip(normalised.iter()) {
                    *value -= factor * reference;
                }
            }
        }

        let mut m = [0.0f32; 16];
        for (row, slot) in augmented.iter().enumerate() {
            m[row * 4..row * 4 + 4].copy_from_slice(&slot[4..8]);
        }
        Some(Transform { m })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(left: &Transform, right: &Transform, tolerance: f32) -> bool {
        left.m
            .iter()
            .zip(right.m.iter())
            .all(|(a, b)| (a - b).abs() < tolerance)
    }

    #[test]
    fn identity_is_the_multiplicative_unit() {
        let translation = Transform::translation(1.0, 2.0, 3.0);
        assert_eq!(translation.multiply(&Transform::identity()), translation);
        assert_eq!(Transform::identity().multiply(&translation), translation);
    }

    #[test]
    fn translation_lands_in_the_row_major_column() {
        let transform = Transform::translation(4.0, 5.0, 6.0);
        assert_eq!(transform.translation_column(), [4.0, 5.0, 6.0]);
        // Elements 3, 7, 11 -- the indices World reads directly.
        assert_eq!(
            (transform.m[3], transform.m[7], transform.m[11]),
            (4.0, 5.0, 6.0)
        );
    }

    #[test]
    fn a_point_is_translated_then_rotated_in_order() {
        let mut transform = Transform::identity();
        transform.post_translate(10.0, 0.0, 0.0);
        transform.post_rotate(90.0, 0.0, 1.0, 0.0);
        // Rotate first (the point is on +Z), then translate.
        let moved = transform.transform_point([0.0, 0.0, 1.0, 1.0]);
        assert!((moved[0] - 11.0).abs() < 1e-5, "got {moved:?}");
        assert!(moved[2].abs() < 1e-5, "got {moved:?}");
    }

    #[test]
    fn rotation_order_matters() {
        let mut first = Transform::identity();
        first.post_rotate(90.0, 1.0, 0.0, 0.0);
        first.post_rotate(90.0, 0.0, 1.0, 0.0);

        let mut second = Transform::identity();
        second.post_rotate(90.0, 0.0, 1.0, 0.0);
        second.post_rotate(90.0, 1.0, 0.0, 0.0);

        assert!(!close(&first, &second, 1e-4), "order must be observable");
    }

    #[test]
    fn a_degenerate_axis_yields_identity_not_nan() {
        let rotation = Transform::rotation(45.0, 0.0, 0.0, 0.0);
        assert_eq!(rotation, Transform::identity());
        assert!(rotation.m.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn quaternion_identity_matches_the_identity_matrix() {
        assert_eq!(
            Transform::from_quaternion(0.0, 0.0, 0.0, 1.0),
            Transform::identity()
        );
    }

    #[test]
    fn a_quarter_turn_quaternion_matches_the_axis_angle_form() {
        let half = (std::f32::consts::FRAC_PI_4).sin();
        let quaternion = Transform::from_quaternion(0.0, half, 0.0, half);
        let axis_angle = Transform::rotation(90.0, 0.0, 1.0, 0.0);
        assert!(close(&quaternion, &axis_angle, 1e-5));
    }

    #[test]
    fn inverse_round_trips() {
        let mut transform = Transform::translation(3.0, -4.0, 5.0);
        transform.post_rotate(37.0, 0.3, 0.5, 0.8);
        transform.post_scale(2.0, 2.0, 2.0);

        let inverse = transform.invert().expect("invertible");
        assert!(close(
            &transform.multiply(&inverse),
            &Transform::identity(),
            1e-4
        ));
    }

    #[test]
    fn a_singular_matrix_reports_none() {
        let singular = Transform::scaling(1.0, 0.0, 1.0);
        assert!(singular.invert().is_none());
    }
}
