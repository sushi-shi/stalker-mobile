//! The JSR-184 coverage and fragment-test rules, in one place.
//!
//! Two software rasterisers in this workspace turn the same recovered
//! semantics into pixels:
//!
//! * [`super::fill_triangle`] -- the device path. `Graphics3D::render` hands it
//!   one transformed triangle at a time and it writes Gouraud ARGB. This is
//!   what the game draws through.
//! * `stalker-render` -- the deterministic reference renderer. It walks a whole
//!   `SceneV1`, samples textures, applies the museum's lighting model, and is
//!   locked by checked 320x240 baselines.
//!
//! They shade fragments completely differently and *should*: one reproduces a
//! handset, the other produces encyclopedia stills. But they must agree on
//! **which fragments exist at all** -- the viewport map, the edge function, the
//! degenerate and back-face decisions, the barycentric weights, the
//! interpolated depth, the depth comparison and the alpha cutoff. Those rules
//! are recovered facts, not implementation details, so they live here and both
//! callers call them.
//!
//! Where the two legitimately differ, the difference is a named field of
//! [`CoverageRules`] rather than a divergent line of arithmetic. Read
//! [`CoverageRules::DEVICE`] and [`CoverageRules::REFERENCE`] side by side:
//! that pair *is* the documentation of what is allowed to differ.

/// Half of one 8-bit UNORM step.
///
/// A decoded alpha of 255 must pass a source threshold of 255, while a decoded
/// 254 must not. Dropping this reintroduces the Room1 black stripes; see
/// docs/RENDERING_TESTS.md. `stalker-gpu` carries the same constant into WGSL.
pub const ALPHA_UNORM_TOLERANCE: f32 = 0.0019607843;

/// A clip-space vertex projected onto the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projected {
    /// `x` and `y` in pixels, `z` in normalised device coordinates.
    pub screen: [f32; 3],
    /// `1/w`, kept so a caller can interpolate attributes perspective-correctly
    /// without repeating the divide.
    pub reciprocal_w: f32,
}

/// Projects one clip-space vertex onto a `width` x `height` surface.
///
/// Returns `None` for a vertex at or behind the eye, which is how a triangle
/// straddling the near plane is rejected rather than wrapping around, and for
/// any non-finite coordinate.
///
/// The guard is `w <= f32::EPSILON` rather than `w <= 0.0`. Both reject
/// everything at or behind the eye; the epsilon additionally rejects the
/// denormal sliver in front of it, where `1/w` exceeds 8.4e6 and the projected
/// triangle is numerical noise. Verified to leave the checked baselines
/// byte-identical.
pub fn project(clip: [f32; 4], width: f32, height: f32) -> Option<Projected> {
    if !clip.iter().all(|component| component.is_finite()) || clip[3] <= f32::EPSILON {
        return None;
    }
    let reciprocal_w = clip[3].recip();
    let ndc_x = clip[0] * reciprocal_w;
    let ndc_y = clip[1] * reciprocal_w;
    let ndc_z = clip[2] * reciprocal_w;
    Some(Projected {
        screen: [
            (ndc_x * 0.5 + 0.5) * width,
            (0.5 - ndc_y * 0.5) * height,
            ndc_z,
        ],
        reciprocal_w,
    })
}

/// The edge function: twice the signed area of the triangle `a`, `b`, `point`.
///
/// Its sign is the winding, which is what back-face culling tests, and the same
/// function evaluated against each edge gives the barycentric weights.
pub fn edge(a: [f32; 2], b: [f32; 2], point: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0])
}

/// What a caller does with fragments outside the unit NDC depth range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepthClip {
    /// Reject fragments whose interpolated depth leaves `0.0..=1.0`.
    ///
    /// This is the reference renderer's near/far clip. Its projection is
    /// `Mat4::perspective_rh`, which maps the frustum to a `0..1` depth range,
    /// so anything outside it is beyond a clip plane.
    UnitRange,
    /// Keep every covered fragment regardless of depth.
    ///
    /// The device path clips before the rasteriser -- `Graphics3D::render`
    /// resolves the frustum -- and its own tests deliberately use NDC depths
    /// outside `0..1`. Imposing `UnitRange` here would silently discard them.
    Unbounded,
}

/// The rules a caller applies on top of the shared coverage arithmetic.
///
/// Everything the two rasterisers are *allowed* to disagree about at fragment
/// level is a field here, so the disagreement is legible in one place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverageRules {
    /// Barycentric slack, in weight units, admitted just outside an edge.
    ///
    /// Zero is the exact test: a fragment belongs to a triangle only when its
    /// centre is inside it. A positive bias widens every triangle slightly,
    /// which closes the hairline cracks between adjacent triangles at the cost
    /// of drawing shared edges twice.
    pub bias: f32,
    /// Whether the interpolated depth is clipped to the unit NDC range.
    pub depth_clip: DepthClip,
}

impl CoverageRules {
    /// The device rasteriser's rules.
    ///
    /// Exact coverage: a handset rasteriser owns each fragment once, and
    /// double-drawing a shared edge would brighten every `ALPHA_ADD` seam.
    /// Depth is unbounded because the caller has already clipped.
    pub const DEVICE: Self = Self {
        bias: 0.0,
        depth_clip: DepthClip::Unbounded,
    };

    /// The reference renderer's rules.
    ///
    /// The `1e-5` seam bias is **load-bearing and checked**: removing it
    /// changes four of the five baselines under
    /// `_reference/render-snapshots/`. It exists because a still image of a
    /// closed mesh must not show background through the seams between
    /// triangles. Do not "unify" it with [`Self::DEVICE`] to make a diff
    /// smaller -- that is a reviewed visual change, not a refactor.
    pub const REFERENCE: Self = Self {
        bias: 0.00001,
        depth_clip: DepthClip::UnitRange,
    };
}

/// One covered fragment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fragment {
    /// Barycentric weights against vertices 0, 1 and 2.
    pub weights: [f32; 3],
    /// Depth interpolated in screen space, in normalised device coordinates.
    pub depth: f32,
}

/// The pixel bounding box of a triangle, clamped to the surface.
///
/// `max_x` and `max_y` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelBounds {
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
}

/// A projected triangle that survived the degenerate and culling tests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    /// The three projected vertices, `x`/`y` in pixels and `z` in NDC.
    pub screen: [[f32; 3]; 3],
    /// Twice the signed screen-space area. Negative is front-facing.
    pub area: f32,
}

impl Triangle {
    /// Sets up an already-projected triangle, applying the shared rejections.
    ///
    /// Returns `None` when the triangle is degenerate, non-finite, or culled.
    ///
    /// The finiteness test comes first and is not redundant: a NaN area
    /// compares false against everything, so a bare `abs() <= EPSILON` would
    /// treat it as a *valid* triangle and then poison every barycentric weight
    /// it produces.
    pub fn new(screen: [[f32; 3]; 3], cull_back_faces: bool) -> Option<Self> {
        let area = edge(
            [screen[0][0], screen[0][1]],
            [screen[1][0], screen[1][1]],
            [screen[2][0], screen[2][1]],
        );
        if !area.is_finite() || area.abs() <= f32::EPSILON {
            return None;
        }
        // Front faces wind negative in this viewport, which flips `y`.
        if cull_back_faces && area > 0.0 {
            return None;
        }
        Some(Self { screen, area })
    }

    /// Projects three clip-space vertices and sets the triangle up.
    pub fn setup(
        clip: [[f32; 4]; 3],
        width: f32,
        height: f32,
        cull_back_faces: bool,
    ) -> Option<Self> {
        let screen = [
            project(clip[0], width, height)?.screen,
            project(clip[1], width, height)?.screen,
            project(clip[2], width, height)?.screen,
        ];
        Self::new(screen, cull_back_faces)
    }

    /// Whether the winding says this triangle faces away from the eye.
    ///
    /// Only meaningful when back faces were not culled; it selects the flipped
    /// normal for two-sided lighting.
    pub fn back_facing(&self) -> bool {
        self.area > 0.0
    }

    /// The pixel bounding box, clamped to a `width` x `height` surface.
    pub fn bounds(&self, width: i32, height: i32) -> PixelBounds {
        let span = |axis: usize, limit: i32| {
            let values = [
                self.screen[0][axis],
                self.screen[1][axis],
                self.screen[2][axis],
            ];
            let minimum = values.iter().copied().fold(f32::INFINITY, f32::min);
            let maximum = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            (
                minimum.floor().max(0.0) as i32,
                (maximum.ceil().min(limit as f32) as i32).max(0),
            )
        };
        let (min_x, max_x) = span(0, width);
        let (min_y, max_y) = span(1, height);
        PixelBounds {
            min_x,
            max_x,
            min_y,
            max_y,
        }
    }

    /// Tests the centre of pixel `x`, `y` and interpolates its depth.
    ///
    /// Returns `None` when the fragment is outside the triangle by more than
    /// `rules.bias`, or outside the depth range the rules impose.
    pub fn fragment(&self, x: i32, y: i32, rules: CoverageRules) -> Option<Fragment> {
        let point = [x as f32 + 0.5, y as f32 + 0.5];
        let corner = |index: usize| [self.screen[index][0], self.screen[index][1]];
        let weights = [
            edge(corner(1), corner(2), point) / self.area,
            edge(corner(2), corner(0), point) / self.area,
            edge(corner(0), corner(1), point) / self.area,
        ];
        if weights.iter().any(|weight| *weight < -rules.bias) {
            return None;
        }
        let depth = weights
            .iter()
            .enumerate()
            .map(|(index, weight)| self.screen[index][2] * weight)
            .sum::<f32>();
        if rules.depth_clip == DepthClip::UnitRange && !(0.0..=1.0).contains(&depth) {
            return None;
        }
        Some(Fragment { weights, depth })
    }
}

/// The depth comparison: strictly nearer wins, so a tie keeps what is already
/// there and coplanar surfaces do not fight.
pub fn depth_passes(depth: f32, stored: f32) -> bool {
    depth < stored
}

/// The alpha cutoff, tolerating half of one 8-bit UNORM step.
///
/// Both arguments are unit-range. A threshold of `0.0` admits everything, which
/// is how the corpus disables the test.
pub fn alpha_passes(alpha: f32, threshold: f32) -> bool {
    alpha + ALPHA_UNORM_TOLERANCE >= threshold
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(x: f32, y: f32, z: f32, w: f32) -> [f32; 4] {
        [x, y, z, w]
    }

    /// The viewport map puts NDC -1..1 across the surface, with `y` flipped.
    #[test]
    fn the_viewport_map_flips_y() {
        let centre = project(clip(0.0, 0.0, 0.0, 1.0), 320.0, 240.0).unwrap();
        assert_eq!(centre.screen, [160.0, 120.0, 0.0]);
        let top_left = project(clip(-1.0, 1.0, 0.0, 1.0), 320.0, 240.0).unwrap();
        assert_eq!(top_left.screen, [0.0, 0.0, 0.0]);
        let bottom_right = project(clip(1.0, -1.0, 0.0, 1.0), 320.0, 240.0).unwrap();
        assert_eq!(bottom_right.screen, [320.0, 240.0, 0.0]);
    }

    /// A vertex at or behind the eye is rejected, as is a non-finite one.
    #[test]
    fn vertices_at_or_behind_the_eye_are_rejected() {
        assert!(project(clip(0.0, 0.0, 0.0, 0.0), 8.0, 8.0).is_none());
        assert!(project(clip(0.0, 0.0, 0.0, -1.0), 8.0, 8.0).is_none());
        assert!(project(clip(0.0, 0.0, 0.0, f32::EPSILON), 8.0, 8.0).is_none());
        assert!(project(clip(f32::NAN, 0.0, 0.0, 1.0), 8.0, 8.0).is_none());
        assert!(project(clip(0.0, f32::INFINITY, 0.0, 1.0), 8.0, 8.0).is_none());
        assert!(project(clip(0.0, 0.0, 0.0, f32::NAN), 8.0, 8.0).is_none());
        // Just past the epsilon it survives.
        assert!(project(clip(0.0, 0.0, 0.0, 1.0e-6), 8.0, 8.0).is_some());
    }

    /// Reciprocal `w` is exposed so callers do not repeat the divide.
    #[test]
    fn the_reciprocal_of_w_comes_back_with_the_projection() {
        let projected = project(clip(1.0, 2.0, 3.0, 4.0), 8.0, 8.0).unwrap();
        assert_eq!(projected.reciprocal_w, 0.25);
        assert_eq!(projected.screen[2], 0.75);
    }

    fn screen_triangle() -> [[f32; 3]; 3] {
        // Wound so the signed area is negative, which is front-facing.
        [[1.0, 7.0, 0.0], [7.0, 7.0, 0.0], [4.0, 1.0, 0.0]]
    }

    /// Winding decides facing, and culling honours it.
    #[test]
    fn winding_decides_facing() {
        let front = Triangle::new(screen_triangle(), true).unwrap();
        assert!(front.area < 0.0);
        assert!(!front.back_facing());

        let mut reversed = screen_triangle();
        reversed.swap(0, 1);
        assert!(
            Triangle::new(reversed, true).is_none(),
            "a back face is culled"
        );
        let kept = Triangle::new(reversed, false).unwrap();
        assert!(kept.back_facing(), "CULL_NONE keeps it and reports facing");
    }

    /// Degenerate and non-finite triangles are rejected before any divide.
    #[test]
    fn degenerate_triangles_never_reach_the_divide() {
        let collinear = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        assert!(Triangle::new(collinear, false).is_none());

        // A NaN area must be rejected, not treated as a large triangle.
        let poisoned = [[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        assert!(Triangle::new(poisoned, false).is_none());

        let huge = [
            [-f32::MAX, -f32::MAX, 0.0],
            [f32::MAX, -f32::MAX, 0.0],
            [0.0, f32::MAX, 0.0],
        ];
        assert!(Triangle::new(huge, false).is_none(), "infinite area");
    }

    /// A pixel inside the triangle is covered; one outside is not.
    #[test]
    fn coverage_follows_the_barycentric_sign() {
        let triangle = Triangle::new(screen_triangle(), true).unwrap();
        assert!(triangle.fragment(4, 5, CoverageRules::DEVICE).is_some());
        assert!(triangle.fragment(0, 0, CoverageRules::DEVICE).is_none());

        let inside = triangle.fragment(4, 5, CoverageRules::DEVICE).unwrap();
        let total = inside.weights.iter().sum::<f32>();
        assert!((total - 1.0).abs() < 1e-5, "weights partition the triangle");
    }

    /// The seam bias admits fragments the exact rule rejects, and only those.
    ///
    /// This is the one coverage rule the two rasterisers deliberately differ
    /// on, so it gets a direct test rather than an incidental one.
    #[test]
    fn the_seam_bias_widens_the_triangle() {
        // The bias is in barycentric weight units, so a fragment falls in the
        // gap only when it is outside by a tiny *fraction of the triangle's
        // extent*. A sliver 100000 pixels tall puts the centre of pixel (0, 8)
        // one hundred-thousandth of a weight beyond its long edge.
        let triangle = Triangle::new(
            [[0.0, -100_000.0, 0.0], [0.0, 8.49, 0.0], [16.0, 8.49, 0.0]],
            false,
        )
        .unwrap();

        let outside = Triangle {
            screen: triangle.screen,
            area: triangle.area,
        };
        let weights = {
            let point = [0.5, 8.5];
            let corner = |index: usize| [outside.screen[index][0], outside.screen[index][1]];
            [
                edge(corner(1), corner(2), point) / outside.area,
                edge(corner(2), corner(0), point) / outside.area,
                edge(corner(0), corner(1), point) / outside.area,
            ]
        };
        let most_negative = weights.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(
            most_negative < 0.0 && most_negative > -CoverageRules::REFERENCE.bias,
            "the fixture must land in the gap between the two rules, got {most_negative}"
        );

        assert!(
            triangle.fragment(0, 8, CoverageRules::DEVICE).is_none(),
            "the exact rule keeps the fragment out"
        );
        assert!(
            triangle.fragment(0, 8, CoverageRules::REFERENCE).is_some(),
            "the seam bias lets it in"
        );
    }

    /// The reference rules clip depth to the unit range; the device rules do
    /// not, because the device path clips before the rasteriser.
    #[test]
    fn only_the_reference_rules_clip_depth() {
        let behind = [[1.0, 7.0, -0.5], [7.0, 7.0, -0.5], [4.0, 1.0, -0.5]];
        let triangle = Triangle::new(behind, true).unwrap();
        assert!(triangle.fragment(4, 5, CoverageRules::DEVICE).is_some());
        assert!(triangle.fragment(4, 5, CoverageRules::REFERENCE).is_none());

        let beyond = [[1.0, 7.0, 1.5], [7.0, 7.0, 1.5], [4.0, 1.0, 1.5]];
        let triangle = Triangle::new(beyond, true).unwrap();
        assert!(triangle.fragment(4, 5, CoverageRules::DEVICE).is_some());
        assert!(triangle.fragment(4, 5, CoverageRules::REFERENCE).is_none());
    }

    /// The bounding box covers the triangle and stops at the surface.
    #[test]
    fn bounds_clamp_to_the_surface() {
        let triangle = Triangle::new(screen_triangle(), true).unwrap();
        let bounds = triangle.bounds(8, 8);
        assert_eq!(
            bounds,
            PixelBounds {
                min_x: 1,
                max_x: 7,
                min_y: 1,
                max_y: 7,
            }
        );

        // Off the left/top edge the box starts at zero rather than going
        // negative, and a wholly off-surface triangle produces an empty range.
        let off = [
            [-40.0, -40.0, 0.0],
            [-30.0, -40.0, 0.0],
            [-35.0, -30.0, 0.0],
        ];
        let triangle = Triangle::new(off, false).unwrap();
        let bounds = triangle.bounds(8, 8);
        assert!(bounds.min_x >= bounds.max_x || bounds.min_y >= bounds.max_y);
    }

    /// Depth ties keep what is already there.
    #[test]
    fn depth_ties_do_not_overwrite() {
        assert!(depth_passes(0.4, 0.5));
        assert!(!depth_passes(0.5, 0.5));
        assert!(!depth_passes(0.6, 0.5));
        assert!(depth_passes(0.5, f32::INFINITY));
    }

    /// The alpha cutoff tolerates half a UNORM step in one direction only.
    #[test]
    fn the_alpha_cutoff_tolerates_half_a_unorm_step() {
        assert!(
            alpha_passes(1.0, 1.0),
            "decoded 255 passes a threshold of 255"
        );
        assert!(
            !alpha_passes(254.0 / 255.0, 1.0),
            "decoded 254 must not sneak through"
        );
        assert!(alpha_passes(0.0, 0.0), "a zero threshold admits everything");
        assert!(alpha_passes(0.5, 0.5));
        // Just under half a step below the threshold still passes.
        assert!(alpha_passes(0.5 - ALPHA_UNORM_TOLERANCE / 2.0, 0.5));
    }
}
