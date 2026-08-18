//! The shared character rig's runtime-queried effect locators.
//!
//! `CharacterModelFactory.loadEnemyCharacterModel` duplicates `pers.m3g`'s
//! user id 50 into every enemy `Group` **with rendering disabled**, and
//! nothing ever enables it. It is a `Light`, but the recovered runtime never
//! reads its colour, its intensity, or its mode: `animateEnemyMovement` looks
//! it up with `Group.find(50)`, asks for `getTransformTo(sceneWorld)`, and
//! uses elements 3, 7 and 11 -- the translation column -- to place a separate
//! `Sprite3D`. The node is a *locator for the barrel tip*, and it is the only
//! thing in the file that says where an enemy's weapon muzzle is.
//!
//! So this module answers exactly one question, the one the original asks:
//! **where in the world is the muzzle of the enemy standing at `translation`,
//! yawed by `yaw_degrees`, posed at clip frame `pose_time_ms`?** The
//! composition is JSR-184's, reproduced rather than delegated to `glam`,
//! because the reference implementation the differential oracle compares
//! against composes `Transform`s in this order with these `f32` roundings and
//! a re-associated product would drift.
//!
//! **The locator animates.** `Group.animate(int)` walks the whole subtree, so
//! the duplicated light is posed by the same character clip as the body, and
//! the muzzle swings with the arms. Reading its authored translation instead
//! puts the flash a couple of centimetres off in every axis and a full seven
//! centimetres off in height -- which is exactly what the differential oracle
//! reported the first time this was wired up with a static offset.

use stalker_content::ContentDatabase;

/// `CharacterNodeId.MUZZLE_FLASH_LIGHT`: the `Object3D.setUserID` value
/// `Group.find(int)` matches inside `pers.m3g`.
pub const MUZZLE_FLASH_LIGHT_USER_ID: u32 = 50;
/// `CharacterNodeId.TARGET_ANCHOR_FIRST` and `TARGET_ANCHOR_SECOND`.
pub const TARGET_ANCHOR_USER_IDS: [u32; 2] = [30, 31];

/// The archive name of the shared character model every group duplicates.
pub const CHARACTER_MODEL_ASSET: &str = "pers.m3g";

/// A 4x4 row-major matrix, the layout `Transform.get(float[16])` hands back
/// and the layout the recovered code indexes (3, 7, 11 is the translation
/// column).
type Matrix = [f32; 16];

const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Row-major `left * right`, in `Transform.postMultiply`'s accumulation
/// order.
fn multiply(left: &Matrix, right: &Matrix) -> Matrix {
    let mut out = [0.0f32; 16];
    for row in 0..4 {
        for column in 0..4 {
            let mut sum = 0.0f32;
            for k in 0..4 {
                sum += left[row * 4 + k] * right[k * 4 + column];
            }
            out[row * 4 + column] = sum;
        }
    }
    out
}

fn translation_matrix(x: f32, y: f32, z: f32) -> Matrix {
    let mut m = IDENTITY;
    m[3] = x;
    m[7] = y;
    m[11] = z;
    m
}

fn scaling_matrix(x: f32, y: f32, z: f32) -> Matrix {
    let mut m = IDENTITY;
    m[0] = x;
    m[5] = y;
    m[10] = z;
    m
}

/// A quaternion in JSR-184 order (x, y, z, w) as a rotation matrix.
fn from_quaternion(x: f32, y: f32, z: f32, w: f32) -> Matrix {
    let length_squared = x * x + y * y + z * z + w * w;
    if length_squared == 0.0 {
        return IDENTITY;
    }
    let scale = 2.0 / length_squared;
    let (xs, ys, zs) = (x * scale, y * scale, z * scale);
    let (wx, wy, wz) = (w * xs, w * ys, w * zs);
    let (xx, xy, xz) = (x * xs, x * ys, x * zs);
    let (yy, yz, zz) = (y * ys, y * zs, z * zs);
    let mut m = IDENTITY;
    m[0] = 1.0 - (yy + zz);
    m[1] = xy - wz;
    m[2] = xz + wy;
    m[4] = xy + wz;
    m[5] = 1.0 - (xx + zz);
    m[6] = yz - wx;
    m[8] = xz - wy;
    m[9] = yz + wx;
    m[10] = 1.0 - (xx + yy);
    m
}

/// `Node.setOrientation(angle, x, y, z)`'s axis-angle to quaternion step.
fn axis_angle_to_quaternion(angle_degrees: f32, x: f32, y: f32, z: f32) -> [f32; 4] {
    let length_squared = x * x + y * y + z * z;
    if length_squared == 0.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let length = length_squared.sqrt();
    let half = angle_degrees * (std::f32::consts::PI / 360.0);
    let sine = half.sin();
    [
        x / length * sine,
        y / length * sine,
        z / length * sine,
        half.cos(),
    ]
}

/// The JSR-184 composite transform of one node: translation, then
/// orientation, then scale, then the generic matrix.
fn composite(translation: [f32; 3], orientation: [f32; 4], scale: [f32; 3]) -> Matrix {
    let mut transform = translation_matrix(translation[0], translation[1], translation[2]);
    transform = multiply(
        &transform,
        &from_quaternion(
            orientation[0],
            orientation[1],
            orientation[2],
            orientation[3],
        ),
    );
    transform = multiply(&transform, &scaling_matrix(scale[0], scale[1], scale[2]));
    transform
}

/// The recovered character rig's runtime-queried geometry.
///
/// One node: the muzzle-flash locator. `loadEnemyCharacterModel` adds the
/// duplicated light as a direct child of a freshly constructed identity
/// `Group`, so the world transform the original asks for is
/// `group_composite * light_composite` and nothing stands between them.
///
/// This is content, not campaign state: `GameSession` re-reads it from the
/// archive it is playing and installs it into every `GameplayState` it builds
/// or restores, so it is deliberately left out of the save record rather than
/// pinned into it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CharacterRig {
    /// The duplicated light's own component transform, animation channels
    /// included. `None` when the archive carries no character model or the
    /// model carries no user id 50 -- neither is true of any recovered M3G
    /// build, and a caller in that state simply has no flash to place rather
    /// than a reason to guess one.
    muzzle_flash: Option<stalker_scene::NodeTransform>,
    target_anchors: [Option<stalker_scene::NodeTransform>; 2],
}

impl CharacterRig {
    /// Reads the locator out of the shipped `pers.m3g`.
    pub fn from_content(content: &ContentDatabase) -> Option<Self> {
        let bytes = content.asset(CHARACTER_MODEL_ASSET)?.bytes();
        let scene = stalker_scene::from_m3g(bytes).ok()?;
        let light = scene
            .lights
            .iter()
            .find(|light| light.user_id == MUZZLE_FLASH_LIGHT_USER_ID)?;
        let target_anchors = TARGET_ANCHOR_USER_IDS.map(|user_id| {
            scene
                .primitives
                .iter()
                .find(|primitive| primitive.source_user_id == Some(user_id))
                .map(|primitive| primitive.transform.clone())
        });
        Some(Self {
            muzzle_flash: Some(light.transform.clone()),
            target_anchors,
        })
    }

    /// Builds a rig from one already-decoded node transform, for tests and
    /// for a host that has the character scene in hand.
    pub fn from_muzzle_flash_transform(transform: stalker_scene::NodeTransform) -> Self {
        Self {
            muzzle_flash: Some(transform),
            ..Self::default()
        }
    }

    /// Builds a rig carrying the two target-marker anchors for focused tests.
    pub fn from_target_anchor_transforms(
        first: stalker_scene::NodeTransform,
        second: stalker_scene::NodeTransform,
    ) -> Self {
        Self {
            target_anchors: [Some(first), Some(second)],
            ..Self::default()
        }
    }

    /// Whether the rig actually carries a locator.
    pub fn has_muzzle_flash(&self) -> bool {
        self.muzzle_flash.is_some()
    }

    /// The locator's own composite transform at clip time `pose_time_ms`,
    /// row-major.
    fn locator_composite(
        transform: Option<&stalker_scene::NodeTransform>,
        pose_time_ms: f32,
    ) -> Matrix {
        let Some(transform) = transform else {
            return IDENTITY;
        };
        let translation = transform
            .translation_animation
            .as_ref()
            .and_then(|channel| channel.sample(pose_time_ms))
            .map(|value| [value[0], value[1], value[2]])
            .unwrap_or(transform.translation);
        let orientation = transform
            .orientation_animation
            .as_ref()
            .and_then(|channel| channel.sample(pose_time_ms))
            .map(normalize_quaternion)
            .unwrap_or(transform.orientation);
        let mut local = composite(translation, orientation, transform.scale);
        // `NodeTransform::general_matrix` is column-major; the JSR-184
        // composite applies it last.
        let general = transform.general_matrix;
        let general_row_major: Matrix = std::array::from_fn(|index| {
            let (row, column) = (index / 4, index % 4);
            general[column * 4 + row]
        });
        local = multiply(&local, &general_row_major);
        local
    }

    /// `find(MUZZLE_FLASH_LIGHT).getTransformTo(sceneWorld)`'s translation
    /// column, for a character group standing at `group_translation`, yawed
    /// by `yaw_degrees` about +Y -- the only orientation
    /// `initializeEnemyRuntime` ever gives an enemy group -- and posed at
    /// `pose_time_ms` of the shared clip.
    pub fn muzzle_flash_world_position(
        &self,
        yaw_degrees: f32,
        group_translation: [f32; 3],
        pose_time_ms: f32,
    ) -> [f32; 3] {
        let local = Self::locator_composite(self.muzzle_flash.as_ref(), pose_time_ms);
        self.locator_world_position(local, yaw_degrees, group_translation)
    }

    /// `updateEnemyTargetMarker`'s selected anchor translation.
    pub fn target_anchor_world_position(
        &self,
        low_anchor: bool,
        yaw_degrees: f32,
        group_translation: [f32; 3],
        pose_time_ms: f32,
    ) -> [f32; 3] {
        let slot = usize::from(!low_anchor);
        let local = Self::locator_composite(self.target_anchors[slot].as_ref(), pose_time_ms);
        self.locator_world_position(local, yaw_degrees, group_translation)
    }

    fn locator_world_position(
        &self,
        local: Matrix,
        yaw_degrees: f32,
        group_translation: [f32; 3],
    ) -> [f32; 3] {
        let [x, y, z, w] = axis_angle_to_quaternion(yaw_degrees, 0.0, 1.0, 0.0);
        let mut group = translation_matrix(
            group_translation[0],
            group_translation[1],
            group_translation[2],
        );
        group = multiply(&group, &from_quaternion(x, y, z, w));
        let world = multiply(&group, &local);
        [world[3], world[7], world[11]]
    }
}

/// The reference runtime normalises an animated quaternion before using it.
fn normalize_quaternion(value: [f32; 4]) -> [f32; 4] {
    let length =
        (value[0] * value[0] + value[1] * value[1] + value[2] * value[2] + value[3] * value[3])
            .sqrt();
    if length == 0.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    [
        value[0] / length,
        value[1] / length,
        value[2] / length,
        value[3] / length,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> CharacterRig {
        CharacterRig::from_muzzle_flash_transform(stalker_scene::NodeTransform {
            translation: [0.1, 1.4, 0.717],
            ..Default::default()
        })
    }

    /// An unrotated group puts the flash at its own translation plus the
    /// rig-local offset, and the offset is ahead of the body along +Z --
    /// the rig's authored forward.
    #[test]
    fn an_unrotated_group_offsets_the_flash_along_the_rigs_forward() {
        let position = rig().muzzle_flash_world_position(0.0, [5.0, 0.0, -3.0], 0.0);
        assert!((position[0] - 5.1).abs() < 1e-5, "{position:?}");
        assert!((position[1] - 1.4).abs() < 1e-5, "{position:?}");
        assert!((position[2] + 2.283).abs() < 1e-5, "{position:?}");
    }

    /// Yaw turns the offset about +Y and leaves the height alone; ninety
    /// degrees sends the rig's forward (+Z) to +X.
    #[test]
    fn the_yaw_turns_the_offset_about_the_up_axis() {
        let rig = rig();
        let half = rig.muzzle_flash_world_position(180.0, [0.0; 3], 0.0);
        assert!((half[0] + 0.1).abs() < 1e-5, "{half:?}");
        assert!((half[1] - 1.4).abs() < 1e-6, "{half:?}");
        assert!((half[2] + 0.717).abs() < 1e-5, "{half:?}");

        let quarter = rig.muzzle_flash_world_position(90.0, [0.0; 3], 0.0);
        assert!((quarter[0] - 0.717).abs() < 1e-5, "{quarter:?}");
        assert!((quarter[2] + 0.1).abs() < 1e-5, "{quarter:?}");
    }

    /// A rig with no locator answers with the group's own origin rather than
    /// a guess.
    #[test]
    fn a_rig_without_a_locator_answers_with_the_group_origin() {
        let rig = CharacterRig::default();
        assert!(!rig.has_muzzle_flash());
        assert_eq!(
            rig.muzzle_flash_world_position(45.0, [3.0, 1.0, -2.0], 900.0),
            [3.0, 1.0, -2.0]
        );
    }

    #[test]
    fn target_marker_selects_the_stance_anchor_and_follows_the_group() {
        let rig = CharacterRig::from_target_anchor_transforms(
            stalker_scene::NodeTransform {
                translation: [0.0, 0.6, 0.2],
                ..Default::default()
            },
            stalker_scene::NodeTransform {
                translation: [0.0, 1.4, 0.2],
                ..Default::default()
            },
        );
        assert_eq!(
            rig.target_anchor_world_position(true, 0.0, [2.0, 0.0, 3.0], 0.0),
            [2.0, 0.6, 3.2]
        );
        assert_eq!(
            rig.target_anchor_world_position(false, 0.0, [2.0, 0.0, 3.0], 0.0),
            [2.0, 1.4, 3.2]
        );
    }

    /// The composition is JSR-184's own, so it must agree with the shared
    /// scene crate's `glam` reading of the same node to within float noise.
    /// The two are deliberately separate implementations -- this port keeps
    /// the reference's association order -- and this test is what stops them
    /// becoming *different*.
    #[test]
    fn the_jsr184_composition_agrees_with_the_scene_crates_reading() {
        let transform = stalker_scene::NodeTransform {
            translation: [0.13, 1.42, 0.717],
            orientation: axis_angle_to_quaternion(37.0, 0.3, 1.0, -0.2),
            scale: [1.0, 1.0, 1.0],
            ..Default::default()
        };
        let mine = composite(
            transform.translation,
            transform.orientation,
            transform.scale,
        );
        let theirs = transform.static_matrix().to_cols_array();
        for row in 0..4 {
            for column in 0..4 {
                let expected = theirs[column * 4 + row];
                let actual = mine[row * 4 + column];
                assert!(
                    (expected - actual).abs() < 1e-5,
                    "row {row} column {column}: {actual} vs {expected}"
                );
            }
        }
    }
}
