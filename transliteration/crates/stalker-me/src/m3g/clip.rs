//! Near-plane clipping, the stage between `Graphics3D.render` and the
//! rasteriser.
//!
//! JSR-184 draws a triangle that straddles the near plane by *clipping* it --
//! the part in front of the eye is drawn and the part behind is cut away.
//! [`super::fill_triangle`] cannot do that: it projects three vertices and
//! rejects the whole triangle if any of them is at or behind the eye, because
//! `1/w` for a vertex behind the eye is meaningless and interpolating through
//! it wraps the triangle inside out.
//!
//! Rejecting the whole triangle is the right thing for a *rasteriser* and the
//! wrong thing for a *renderer*. The floor of a level is a handful of very
//! large triangles reaching back past the player's feet; drop one and a
//! background-coloured wedge opens across the bottom of the screen, which
//! looks like a hole in the world rather than a missing clip stage. So the
//! clip lives here, on the path that walks the scene, exactly where
//! `Graphics3D::render` resolves the frustum.
//!
//! Only the near plane is clipped. The other five are handled for free: the
//! rasteriser's bounding box is clamped to the surface, and the device's
//! coverage rules leave depth unbounded on purpose.

use super::ClipVertex;

/// The near plane in clip space is `z + w = 0`.
///
/// A perspective projection maps view-space `z = -near` to `z_clip =
/// -w_clip`, so a vertex is in front of the near plane exactly when
/// `z + w > 0`. Testing `w > 0` alone would admit the sliver between the eye
/// and the near plane, where `1/w` explodes.
fn distance(vertex: &ClipVertex) -> f32 {
    vertex.position[2] + vertex.position[3]
}

/// One triangle's worth of output: nothing, itself, or two pieces.
///
/// A triangle clipped against one plane is a polygon with three or four
/// corners, so it is one or two triangles and never more. Returning a fixed
/// array keeps the hot path allocation-free.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClippedTriangles {
    triangles: [[ClipVertex; 3]; 2],
    count: usize,
}

impl ClippedTriangles {
    pub fn as_slice(&self) -> &[[ClipVertex; 3]] {
        &self.triangles[..self.count]
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

impl IntoIterator for ClippedTriangles {
    type Item = [ClipVertex; 3];
    type IntoIter = std::iter::Take<std::array::IntoIter<[ClipVertex; 3], 2>>;

    fn into_iter(self) -> Self::IntoIter {
        self.triangles.into_iter().take(self.count)
    }
}

/// Clips one clip-space triangle against the near plane.
///
/// Wholly-in-front triangles come back untouched, so the common case costs
/// three comparisons and nothing else -- and, importantly, is bit-identical to
/// not having clipped at all.
pub fn clip_near(triangle: [ClipVertex; 3]) -> ClippedTriangles {
    let distances = [
        distance(&triangle[0]),
        distance(&triangle[1]),
        distance(&triangle[2]),
    ];
    let inside = distances.iter().filter(|value| **value > 0.0).count();
    if inside == 3 {
        return ClippedTriangles {
            triangles: [triangle, triangle],
            count: 1,
        };
    }
    if inside == 0 {
        return ClippedTriangles {
            triangles: [triangle, triangle],
            count: 0,
        };
    }

    // Sutherland-Hodgman around the triangle: keep every vertex in front, and
    // emit the crossing point wherever an edge changes side.
    let mut polygon: [ClipVertex; 4] = [triangle[0]; 4];
    let mut corners = 0usize;
    for index in 0..3 {
        let current = triangle[index];
        let next = triangle[(index + 1) % 3];
        let current_distance = distances[index];
        let next_distance = distances[(index + 1) % 3];
        if current_distance > 0.0 {
            polygon[corners] = current;
            corners += 1;
        }
        if (current_distance > 0.0) != (next_distance > 0.0) {
            let denominator = current_distance - next_distance;
            // The two distances have opposite signs here, so the difference
            // cannot be zero; the guard is for a non-finite input rather than
            // for a real crossing.
            if denominator.abs() > 0.0 {
                polygon[corners] = interpolate(&current, &next, current_distance / denominator);
                corners += 1;
            }
        }
    }

    let mut triangles = [triangle; 2];
    let mut count = 0;
    // A fan from the first corner, which preserves the original winding.
    for index in 1..corners.saturating_sub(1) {
        if count == triangles.len() {
            break;
        }
        triangles[count] = [polygon[0], polygon[index], polygon[index + 1]];
        count += 1;
    }
    ClippedTriangles { triangles, count }
}

/// Linear interpolation in clip space, which is where it is correct.
///
/// Position and texture coordinates interpolate linearly before the divide;
/// so does the packed vertex colour, per 8-bit channel, matching the Gouraud
/// interpolation the rasteriser then applies across the clipped triangle.
fn interpolate(from: &ClipVertex, to: &ClipVertex, amount: f32) -> ClipVertex {
    let amount = amount.clamp(0.0, 1.0);
    let mix = |a: f32, b: f32| a + (b - a) * amount;
    let mut argb = 0u32;
    for shift in [24, 16, 8, 0] {
        let a = ((from.argb >> shift) & 0xFF) as f32;
        let b = ((to.argb >> shift) & 0xFF) as f32;
        argb |= (mix(a, b).round().clamp(0.0, 255.0) as u32) << shift;
    }
    ClipVertex {
        position: std::array::from_fn(|axis| mix(from.position[axis], to.position[axis])),
        argb,
        uv: std::array::from_fn(|axis| mix(from.uv[axis], to.uv[axis])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: f32, y: f32, z: f32, w: f32) -> ClipVertex {
        ClipVertex {
            position: [x, y, z, w],
            argb: 0xFFFF_FFFF,
            uv: [0.0, 0.0],
        }
    }

    /// A triangle entirely in front of the near plane comes back unchanged.
    #[test]
    fn a_triangle_in_front_is_untouched() {
        let triangle = [
            vertex(-1.0, -1.0, 0.0, 1.0),
            vertex(1.0, -1.0, 0.0, 1.0),
            vertex(0.0, 1.0, 0.0, 1.0),
        ];
        let clipped = clip_near(triangle);
        assert_eq!(clipped.len(), 1);
        assert_eq!(clipped.as_slice()[0], triangle);
    }

    /// One entirely behind is dropped.
    #[test]
    fn a_triangle_behind_is_dropped() {
        let triangle = [
            vertex(-1.0, -1.0, -2.0, 1.0),
            vertex(1.0, -1.0, -2.0, 1.0),
            vertex(0.0, 1.0, -2.0, 1.0),
        ];
        assert!(clip_near(triangle).is_empty());
    }

    /// One vertex behind leaves a quad, so two triangles -- and the whole
    /// result is in front of the plane.
    ///
    /// This is the case that matters: dropping the triangle instead opens a
    /// hole in the floor the size of the triangle.
    #[test]
    fn one_vertex_behind_becomes_two_triangles() {
        let triangle = [
            vertex(-1.0, -1.0, -2.0, 1.0),
            vertex(1.0, -1.0, 1.0, 1.0),
            vertex(0.0, 1.0, 1.0, 1.0),
        ];
        let clipped = clip_near(triangle);
        assert_eq!(clipped.len(), 2, "a quad is two triangles");
        for piece in clipped {
            for corner in piece {
                assert!(
                    distance(&corner) >= -1e-6,
                    "a clipped corner is still behind the plane: {corner:?}"
                );
            }
        }
    }

    /// Two vertices behind leaves a triangle.
    #[test]
    fn two_vertices_behind_leave_one_triangle() {
        let triangle = [
            vertex(-1.0, -1.0, -2.0, 1.0),
            vertex(1.0, -1.0, -2.0, 1.0),
            vertex(0.0, 1.0, 1.0, 1.0),
        ];
        let clipped = clip_near(triangle);
        assert_eq!(clipped.len(), 1);
        for corner in clipped.as_slice()[0] {
            assert!(distance(&corner) >= -1e-6);
        }
    }

    /// Clipping keeps the winding, so a front face stays a front face.
    ///
    /// Reversing it here would make every clipped floor triangle cull away,
    /// which looks exactly like not having clipped at all.
    #[test]
    fn clipping_preserves_the_winding() {
        // Screen-space signed area of the projected triangle, whose sign is
        // the facing the rasteriser tests.
        let area = |triangle: &[ClipVertex; 3]| {
            let point = |vertex: &ClipVertex| {
                [
                    vertex.position[0] / vertex.position[3],
                    vertex.position[1] / vertex.position[3],
                ]
            };
            let [a, b, c] = [
                point(&triangle[0]),
                point(&triangle[1]),
                point(&triangle[2]),
            ];
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };

        let original = [
            vertex(-1.0, -1.0, -2.0, 1.0),
            vertex(1.0, -1.0, 1.0, 1.0),
            vertex(0.0, 1.0, 1.0, 1.0),
        ];
        let reference = area(&[
            vertex(-1.0, -1.0, 1.0, 1.0),
            vertex(1.0, -1.0, 1.0, 1.0),
            vertex(0.0, 1.0, 1.0, 1.0),
        ]);
        for piece in clip_near(original) {
            assert_eq!(
                area(&piece).signum(),
                reference.signum(),
                "the clipped piece wound the other way"
            );
        }
    }

    /// A crossing vertex carries interpolated colour and texture coordinates,
    /// so a clipped floor keeps its texture rather than snapping to a corner.
    #[test]
    fn a_crossing_vertex_interpolates_its_attributes() {
        let mut behind = vertex(0.0, 0.0, -3.0, 1.0);
        behind.argb = 0xFF00_0000;
        behind.uv = [0.0, 0.0];
        let mut ahead = vertex(0.0, 0.0, 1.0, 1.0);
        ahead.argb = 0xFFFF_FFFF;
        ahead.uv = [1.0, 1.0];
        // The plane is at z = -1 for w = 1, which is half way.
        let middle = interpolate(&behind, &ahead, 0.5);
        assert_eq!(middle.position[2], -1.0);
        assert_eq!(middle.uv, [0.5, 0.5]);
        assert_eq!(middle.argb, 0xFF80_8080);
    }

    /// The clip is exact at the plane: a vertex sitting on it counts as
    /// outside, and the crossing it produces lands back on the vertex itself.
    ///
    /// The strict test is deliberate. Admitting `z + w == 0` would admit a
    /// vertex at the eye, where `w` is zero and the projection has nothing to
    /// divide by. The cost is a degenerate second piece, which the
    /// rasteriser's own zero-area test rejects before any divide.
    #[test]
    fn a_vertex_exactly_on_the_plane_is_outside() {
        let triangle = [
            vertex(0.0, 0.0, -1.0, 1.0),
            vertex(1.0, -1.0, 1.0, 1.0),
            vertex(0.0, 1.0, 1.0, 1.0),
        ];
        let clipped = clip_near(triangle);
        let mut corners = Vec::new();
        for piece in clipped {
            for corner in piece {
                assert!(corner.position[3] > 0.0, "w stayed positive");
                corners.push(corner);
            }
        }
        // The surviving geometry is the original triangle: every corner is one
        // of its three, so nothing was cut off and nothing invented.
        assert!(corners.iter().all(|corner| triangle.contains(corner)));
        assert!(triangle.iter().all(|corner| corners.contains(corner)));
    }
}
