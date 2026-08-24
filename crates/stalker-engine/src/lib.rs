//! Platform-neutral modern game and museum runtime.
//!
//! ECS is an implementation detail. Public callers exchange stable content
//! IDs, commands, events, and immutable snapshots; no `bevy_ecs::Entity`
//! escapes this crate.

pub mod data;
mod dialogue;
pub mod encounter;
pub mod enemy_pose;
mod gameplay;
pub mod items;
mod level;
pub mod locations;
mod random;
pub mod rig;
pub mod trig;

pub use dialogue::{
    DialogueContext, DialogueItemOperation, DialogueMachine, DialogueRuntimeError, DialogueView,
    VisibleChoice,
};
pub use enemy_pose::{
    stance_animation_window, stance_cycle_pose_time_ms, stance_death_pose_time_ms,
    stance_death_window, stance_target_anchor_index, DEATH_STANCE_SELECTOR, ENEMY_CORPSE_POSE_MS,
    ENEMY_DEATH_FALL_MILLIS,
};
pub use gameplay::{
    available_map_journal, carried_weight_tenths, has_alternative_map_location,
    is_map_location_available, nearby_usable_connection_index, secret_trader_interactive_index,
    secret_trader_unlocked, whistler_entity, whistler_interactive_index, whistler_refused_dead,
    whistler_retired_to_camp, AimState, ConnectionState, EncounterState, EndingState,
    GameplayCameraPose, GameplayPlayerPose, GameplayScenePose, GameplayState, InteractiveState,
    MuzzleFlash, PlayMode, PlayerCombat, ShopScreen, ShopState, TargetMarker, TransitionState,
    TravelState, DAMAGE_VIBRATION_MILLIS, DEATH_MODE_MILLIS, ENDING_MODE_MILLIS,
    ENEMY_MOVEMENT_CYCLE_MILLIS, ENEMY_SPAWN_STANCE, MAX_SECTIONS, SECRET_TRADER_SITE,
    WHISTLER_CAMP_SITE, WHISTLER_RESCUE_FLAG, WHISTLER_SITE,
};
pub use level::{HostileSlot, LevelWorld};
pub use random::JavaRandom;
pub use rig::{
    CharacterRig, CHARACTER_MODEL_ASSET, MUZZLE_FLASH_LIGHT_USER_ID, TARGET_ANCHOR_USER_IDS,
};

use gameplay::{FrameEffects, FrameInput, TravelDeparture};

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};
use stalker_content::{
    ContentDatabase, ContentFingerprint, DialogueId, EntityId, LevelId, TextKey,
};
use stalker_scene::LevelMap;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::Arc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehaviorProfile {
    FaithfulN70,
}

/// The authored environmental hazard presented by the current room.
///
/// The recovered damage routine collapses both hazards into one damage class,
/// but the level scene still distinguishes an anomaly by placing the
/// `GreenAcid1` object. A damaging room without that object is radiation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum AudibleHazard {
    Anomaly,
    Radiation { class: i32 },
}

/// The four recovered directional aim keys (`InputState`'s NAV_LEFT/RIGHT/
/// UP/DOWN, which digits 4/6/2/8 alias onto the same hold timestamps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AimKey {
    Left,
    Right,
    Up,
    Down,
}

impl AimKey {
    const ALL: [AimKey; 4] = [AimKey::Left, AimKey::Right, AimKey::Up, AimKey::Down];

    fn index(self) -> usize {
        match self {
            AimKey::Left => 0,
            AimKey::Right => 1,
            AimKey::Up => 2,
            AimKey::Down => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum InputCommand {
    Move {
        right: f32,
        forward: f32,
    },
    /// A host-computed aim delta in degrees, applied whole on the frame it
    /// arrives. This is the pointer/mouse path and the oracle's explicit
    /// steering; the recovered *key* model is [`InputCommand::AimKey`],
    /// which the engine steps on its own clock.
    Aim {
        yaw_delta: f32,
        pitch_delta: f32,
    },
    /// A directional aim key went down or came up. The host reports only the
    /// edge; the engine owns the recovered hold timestamps, the 200 ms
    /// acceleration threshold, the 2/8/10-degree steps, and the paint-frame
    /// cadence or continuous modern interpolation they run on.
    AimKey {
        key: AimKey,
        pressed: bool,
    },
    Fire,
    Activate,
    Reload,
    UseFirstAid,
    DialogueChoice {
        index: usize,
    },
    /// Closes a mounted dialogue without advancing its recovered graph.
    /// Presentation-owned optional conversations use this after their final
    /// line so the underlying campaign phase and rewards remain untouched.
    DismissDialogue,
    Pause {
        paused: bool,
    },
    /// The right soft key's map arm: opens the world map when it is
    /// available; on the map screen the same key confirms the selection.
    OpenMap,
    /// Left/up on the map screen: the next available location.
    MapNext,
    /// Right/down on the map screen: the previous available location.
    MapPrevious,
    /// LEFT on a merchant/transfer screen: the previous item of the active
    /// carousel.
    ShopPrevious,
    /// RIGHT on a merchant/transfer screen: the next item of the active
    /// carousel.
    ShopNext,
    /// UP/DOWN on a merchant/transfer screen: switch the active panel.
    ShopSwitchPanel,
    /// Modern wheel/down navigation through counterparty stock, then player
    /// inventory, as one ordered exchange list.
    ShopBrowseNext,
    /// Modern wheel/up navigation through that combined list in reverse.
    ShopBrowsePrevious,
    /// FIRE / left soft on a merchant/transfer screen: buy, sell, take, or
    /// give the selected item.
    ShopConfirm,
    /// Right soft on a merchant/transfer screen: leave it.
    ShopClose,
    /// Dismiss the opening narrative: the recovered right-soft skip, or the
    /// paint side reporting the scroll ran out
    /// (`Hud.openingNarrativeFinished`).
    DismissNarrative,
    /// The recovered digit-0 arm: `tryEnterAdjacentLevel` on the connection
    /// the player is standing on — the only way back through a door whose
    /// own aim window is degenerate because the camera stands in it.
    EnterCurrentConnection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum HostCommand {
    PlayAudio { asset: String, volume: f32 },
    StopAudio,
    Vibrate { milliseconds: u32 },
    OpenUrl { url: String },
    PersistSave,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum GameEvent {
    Activated {
        entity: EntityId,
    },
    Fired,
    Paused {
        paused: bool,
    },
    DialogueAdvanced {
        choice: usize,
    },
    DialogueStarted {
        dialogue: DialogueId,
    },
    EnemyDefeated {
        enemy: usize,
    },
    PlayerDamaged {
        amount: i32,
    },
    PlayerDied,
    GameOver,
    SectionEntered {
        section: usize,
    },
    /// A location load finished: map travel or the kobold finale jump
    /// arrived and the destination level is live.
    LocationLoaded {
        location: i32,
    },
    /// Ghost's final line fired `trigger_ending`: the campaign is in the
    /// timed ENDING mode and the host must erase the continue profile
    /// (`playerCount = 0`).
    EndingTriggered,
    /// The ENDING deadline expired; the reference returns to the menu.
    CampaignCompleted,
    /// A merchant trigger (codes 1..=3) opened the trade screen with this
    /// stock list.
    MerchantOpened {
        stock: Vec<items::ItemId>,
    },
    /// An interactive opened the item-transfer screen offering these items.
    TransferOpened {
        items: Vec<items::ItemId>,
    },
    /// The merchant or transfer screen closed back into play.
    ShopClosed,
    /// The retail continue route restored the saved campaign and opened the
    /// world map over an unloaded world; confirming the current location
    /// reloads it.
    ContinueOpened {
        location: i32,
    },
    /// A money pickup self-activated: `GameState.moneyNotificationAmount`
    /// plus `Hud.startMoneyNotification()`. The lifetime is presentation
    /// state — the original counts paint frames against the measured FPS.
    MoneyNotification {
        amount: i32,
    },
    /// **Accepted port addition.** An item landed in the inventory.
    ///
    /// The recovered game announces money and nothing else, so a rifle picked
    /// off a body arrives with no more feedback than the body closing. This is
    /// the same announcement for the same event.
    ItemNotification {
        item: items::ItemId,
    },
    /// **Accepted port addition.** Experience crossed a character-level
    /// threshold. Presentation queues this with item announcements so neither
    /// can overwrite the other on a kill that also grants loot.
    LevelNotification {
        level: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameEvents {
    pub elapsed_milliseconds: u32,
    pub game: Vec<GameEvent>,
    pub host: Vec<HostCommand>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Player,
    Npc,
    Enemy,
    Pickup,
    Interactive,
    Trigger,
    Projectile,
    Effect,
}

#[derive(Component, Debug, Clone, PartialEq, Eq)]
struct StableEntity(EntityId);

#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorldTransform {
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
}

impl Default for WorldTransform {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            yaw_degrees: 0.0,
            pitch_degrees: 0.0,
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq)]
struct Velocity([f32; 3]);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    pub current: i32,
    pub maximum: i32,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct Actor(ActorKind);

#[derive(Resource, Debug, Clone)]
struct ClockState {
    now_milliseconds: u64,
    elapsed_milliseconds: u32,
    initialized: bool,
}

#[derive(Resource, Debug, Clone, Default)]
struct PendingInput(Vec<InputCommand>);

/// The wall-clock length of one recovered paint frame, in milliseconds.
///
/// The original has no timer: `GameplayScreen.render` runs
/// `GameState.update` and then asks for the next repaint, so the whole
/// gameplay update — including the one aim step a held direction key is
/// worth — advances once per *painted device frame* at whatever rate the
/// handset managed. Nothing in the corpus names that rate, so a port that
/// wants the same rotation for the same hold has to declare one instead of
/// inheriting the display's refresh.
///
/// 100 ms is the declared value. It is the cadence every differential and
/// coverage harness in this repository already steps at (the gameplay
/// oracle, `chrome_coverage`, `native_play`, the engine's twin-session
/// test), and it agrees with the one recovered frame-rate number in the
/// code: `RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL = 10`, the rate below
/// which the game considers the device unable to keep up. It is a
/// presentation constant with one owner, not a recovered constant; the
/// evidence bounds it rather than fixing it.
pub const RECOVERED_PAINT_FRAME_MILLIS: u32 = 100;

/// `GameState.handleGameplayInput`'s `>= 200` hold test.
const ACCELERATION_THRESHOLD_MILLIS: u64 = 200;

/// The calibrated modern slow-start rate. The recovered 20 degrees/second
/// felt sluggish before its acceleration arm on a keyboard; 40 preserves a
/// clear ramp without making the first 200 ms feel unresponsive.
const MODERN_INITIAL_AIM_DEGREES_PER_SECOND: f32 = 40.0;

/// The recovered held-direction aim model, moved off the host's frame loop.
///
/// `GameCanvas.keyPressed`/`keyReleased` only set level flags and stamp
/// `InputState.*PressedAtMillis`; MIDP `keyRepeated` is never overridden, so
/// a held key produces no further events. `GameState.handleGameplayInput`
/// then recomputes `*HeldPastAccelerationThreshold` and calls
/// `World.rotateAim*` once per painted frame. This reproduces that: the host
/// reports press and release edges, and the engine replays one recovered
/// step per [`RECOVERED_PAINT_FRAME_MILLIS`] of its own clock.
#[derive(Debug, Clone, Default)]
struct KeyAimState {
    /// `InputState.leftPressedAtMillis` and its three siblings, in
    /// [`AimKey::ALL`] order; `None` is the recovered `-1`.
    pressed_at_millis: [Option<u64>; 4],
    /// Milliseconds carried toward the next recovered paint frame. Keeping
    /// the remainder is what makes the total rotation depend on elapsed time
    /// alone: any partition of the same interval into host frames yields the
    /// same steps at the same instants.
    carry_millis: u32,
}

impl KeyAimState {
    /// `InputState.setRawKeyPressed`: a press stamps the clock, a release
    /// clears it.
    fn edge(&mut self, key: AimKey, pressed: bool, now_milliseconds: u64) {
        self.pressed_at_millis[key.index()] = pressed.then_some(now_milliseconds);
    }

    /// The recovered `hideNotify` arm the hosts share: losing the canvas
    /// drops the held flags.
    fn release_all(&mut self) {
        self.pressed_at_millis = [None; 4];
    }

    /// The aim delta owed for the recovered paint frames that fell inside
    /// this host frame, as (yaw, pitch) degrees.
    ///
    /// `frame_end_millis` is the engine clock after the host frame and
    /// `elapsed_millis` is the clamped delta the clock reported, so
    /// `frame_end - elapsed` is where this host frame began. The i-th
    /// recovered frame inside it lands at
    /// `start + i * PERIOD - carry_before`, which telescopes to the same
    /// absolute instant no matter how the interval was cut up.
    fn take_paint_frames(&mut self, frame_end_millis: u64, elapsed_millis: u32) -> (f32, f32) {
        let period = RECOVERED_PAINT_FRAME_MILLIS;
        let carry_before = self.carry_millis;
        let total = carry_before + elapsed_millis;
        let frames = total / period;
        self.carry_millis = total % period;
        if frames == 0 {
            return (0.0, 0.0);
        }
        let frame_start = frame_end_millis.saturating_sub(u64::from(elapsed_millis));
        let mut yaw = 0.0f32;
        let mut pitch = 0.0f32;
        for index in 1..=frames {
            let at = frame_start + u64::from(index * period - carry_before);
            for key in AimKey::ALL {
                let Some(pressed_at) = self.pressed_at_millis[key.index()] else {
                    continue;
                };
                // `System.currentTimeMillis() - leftPressedAtMillis >= 200`.
                let accelerated = at.saturating_sub(pressed_at) >= ACCELERATION_THRESHOLD_MILLIS;
                match key {
                    // `rotateAimLeft` / `rotateAimRight` / `rotateAimUp`
                    // step 8 accelerated; `rotateAimDown` alone steps 10.
                    AimKey::Left => yaw += if accelerated { 8.0 } else { 2.0 },
                    AimKey::Right => yaw -= if accelerated { 8.0 } else { 2.0 },
                    AimKey::Up => pitch += if accelerated { 8.0 } else { 2.0 },
                    AimKey::Down => pitch -= if accelerated { 10.0 } else { 2.0 },
                }
            }
        }
        (yaw, pitch)
    }

    /// Continuous modern counterpart of [`Self::take_paint_frames`].
    ///
    /// The recovered slow and accelerated steps become rates over their
    /// declared 100 ms paint period, with a calibrated 40 degrees/second
    /// initial rate while the key has been
    /// held for less than 200 ms, then 80 degrees/second (100 for down).
    /// Integrating the authoritative gameplay aim on every host frame keeps
    /// rendering, target selection, and firing on one state while removing
    /// the handset's visibly discrete 10 Hz camera motion.
    fn take_continuous(&mut self, frame_end_millis: u64, elapsed_millis: u32) -> (f32, f32) {
        self.carry_millis = (self.carry_millis + elapsed_millis) % RECOVERED_PAINT_FRAME_MILLIS;
        let frame_start = frame_end_millis.saturating_sub(u64::from(elapsed_millis));
        let mut yaw = 0.0f32;
        let mut pitch = 0.0f32;
        for key in AimKey::ALL {
            let Some(pressed_at) = self.pressed_at_millis[key.index()] else {
                continue;
            };
            let active_start = frame_start.max(pressed_at);
            if active_start >= frame_end_millis {
                continue;
            }
            let accelerated_at = pressed_at.saturating_add(ACCELERATION_THRESHOLD_MILLIS);
            let slow_end = frame_end_millis.min(accelerated_at);
            let slow_millis = slow_end.saturating_sub(active_start.min(slow_end));
            let fast_start = active_start.max(accelerated_at);
            let fast_millis = frame_end_millis.saturating_sub(fast_start);
            let slow = slow_millis as f32 * MODERN_INITIAL_AIM_DEGREES_PER_SECOND / 1_000.0;
            let fast_step = if key == AimKey::Down { 10.0 } else { 8.0 };
            let fast = fast_millis as f32 * fast_step / RECOVERED_PAINT_FRAME_MILLIS as f32;
            match key {
                AimKey::Left => yaw += slow + fast,
                AimKey::Right => yaw -= slow + fast,
                AimKey::Up => pitch += slow + fast,
                AimKey::Down => pitch -= slow + fast,
            }
        }
        (yaw, pitch)
    }
}

#[derive(Resource, Debug, Clone, Default)]
struct PendingEvents {
    game: Vec<GameEvent>,
    host: Vec<HostCommand>,
}

#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
struct CampaignState {
    paused: bool,
    flags: BTreeSet<String>,
    dialogue_phases: BTreeMap<String, i32>,
    money: i32,
    attributes: BTreeMap<String, i32>,
    entity_triggers: BTreeMap<String, String>,
    unlocked_locations: BTreeSet<String>,
    closed_locations: BTreeSet<String>,
    repeatable_locations: BTreeSet<String>,
    pending_travel_location: Option<String>,
    ending_triggered: bool,
}

/// The one deterministic random stream, matching the original's single
/// `PlatformUtil.random` (a `java.util.Random`) bit for bit.
#[derive(Resource, Debug, Clone, Copy)]
struct RandomState(JavaRandom);

#[derive(Debug, Clone)]
pub struct GameConfig {
    pub profile: BehaviorProfile,
    pub random_seed: u64,
    /// See [`GameplayState::slot_accurate_item_selection`], the deliberate
    /// divergence this seeds. The session installs it into every
    /// `GameplayState` it builds or restores, so a save can never carry a
    /// rule; the gameplay oracle constructs its candidate with it cleared.
    pub slot_accurate_item_selection: bool,
    /// See [`GameplayState::preserve_shop_selection`], the deliberate
    /// divergence this seeds. The shipped game keeps the cursor on the item
    /// just transacted; the gameplay oracle clears it to recover the Java
    /// relatch-to-zero behavior.
    pub preserve_shop_selection: bool,
    /// Open exchange screens on counterparty stock. The strict oracle clears
    /// this to retain the recovered player-first focus.
    pub counterparty_first_shop: bool,
    /// Keep loot in corpse/stash transfer screens when a pickup is refused,
    /// and move player-side gifts into that container. The strict oracle
    /// clears this to retain the recovered destructive transfer behavior.
    pub safe_transfer_pickups: bool,
    /// See [`GameplayState::corpse_clear_rewards`], the deliberate divergence
    /// this seeds: a cleared room's rewards wait on the enemy killed last
    /// instead of entering the inventory. The strict oracle clears it to
    /// retain the recovered automatic award.
    pub corpse_clear_rewards: bool,
    /// Integrate held direction keys on every host frame using rates derived
    /// from the recovered 2/8/10-degree-per-100-ms steps. The strict oracle
    /// clears this to retain the original discrete paint-frame behavior.
    pub continuous_key_aim: bool,
    /// See [`GameplayState::modern_reload_flow`], the deliberate
    /// divergence this seeds: an emptied pistol clip must be worked before
    /// the pistol fires again. The strict oracle clears it to recover the
    /// same-frame refill.
    pub modern_reload_flow: bool,
    /// Whether the recovered 300 ms enemy target snap is active. Faithful
    /// engine construction keeps it; modern hosts seed the user setting off.
    pub aim_assist: bool,
    /// See [`GameplayState::auto_reload`], the user setting this seeds:
    /// pulling the trigger on an empty magazine works the action. Off by
    /// default, like the setting the player toggles.
    pub auto_reload: bool,
    /// See [`GameplayState::auto_pickup`], the user setting this seeds: a
    /// cleared room's remaining items enter the inventory directly, each
    /// announced by its notification, instead of waiting on the searchable
    /// body. Off by default.
    pub auto_pickup: bool,
    /// See [`GameplayState::recoil_enabled`]: the recovered camera kick,
    /// on by default because it is what the original does.
    pub recoil_enabled: bool,
    /// See [`GameplayState::derived_accuracy_stats`], the deliberate
    /// divergence this seeds: the accuracy stat derives from the equipped
    /// weapon through upgrades and artifacts instead of being overwritten
    /// per shot. The strict oracle clears it to restore the recovered stat
    /// lifecycle. Data — tables, prices, graphs — is never selected by a
    /// flag; the content's definitions own it.
    pub derived_accuracy_stats: bool,
    /// See [`GameplayState::modern_armor_stats`], the deliberate divergence
    /// this seeds. The strict oracle clears it to restore the recovered
    /// armor-swap stat stacking.
    pub modern_armor_stats: bool,
    /// See [`GameplayState::single_mission_rewards`], the deliberate
    /// divergence this seeds: each location's mission reward pays once per
    /// campaign. The strict oracle clears it to retain the recovered
    /// every-map-open payment.
    pub single_mission_rewards: bool,
    /// See [`GameplayState::item_notifications`].
    pub item_notifications: bool,
    /// **Deliberate divergence, on by default.** Ambushes on the road to the
    /// three camps; see [`encounter`]. Cleared, travel is the recovered
    /// straight line.
    pub random_encounters: bool,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            profile: BehaviorProfile::FaithfulN70,
            random_seed: 0x0053_5441_4c4b_4552,
            slot_accurate_item_selection: true,
            preserve_shop_selection: true,
            counterparty_first_shop: true,
            safe_transfer_pickups: true,
            corpse_clear_rewards: true,
            continuous_key_aim: true,
            modern_reload_flow: true,
            recoil_enabled: true,
            derived_accuracy_stats: true,
            modern_armor_stats: true,
            single_mission_rewards: true,
            item_notifications: true,
            random_encounters: true,
            aim_assist: true,
            auto_reload: false,
            auto_pickup: false,
        }
    }
}

pub struct GameSession {
    content: Arc<ContentDatabase>,
    /// The one planned or active ambush: its standalone map, route fraction,
    /// roster and reward. See [`encounter`].
    pending_encounter: Option<encounter::Encounter>,
    profile: BehaviorProfile,
    world: World,
    dialogue: Option<DialogueMachine>,
    dialogue_context: DialogueContext,
    /// The one shared level construction (`LevelWorld::build`), owned for
    /// play. `InspectionSession` consumes the identical construction
    /// read-only.
    level: Option<LevelWorld>,
    /// Faithful N70 simulation state for the loaded level.
    gameplay: Option<GameplayState>,
    /// The seventeen map-marker pixel positions recovered from the `/d`
    /// composite table; the map-travel duration derives from them.
    map_positions: Option<[[i32; 2]; locations::LOCATION_COUNT]>,
    /// `InputState`'s directional hold state, and the recovered paint-frame
    /// cadence its steps run on. One owner, shared by every host.
    key_aim: KeyAimState,
    /// The shared character rig read once from this archive's `pers.m3g`.
    /// Installed into every `GameplayState` this session builds or restores,
    /// so a save can never carry a muzzle-flash offset that disagrees with
    /// the content it is being played against.
    rig: CharacterRig,
    /// [`GameConfig::slot_accurate_item_selection`], installed into every
    /// `GameplayState` this session builds or restores for the same reason
    /// the rig is: it is policy, not campaign state, so a record must not be
    /// able to carry it.
    slot_accurate_item_selection: bool,
    modern_reload_flow: bool,
    auto_reload: bool,
    auto_pickup: bool,
    recoil_enabled: bool,
    derived_accuracy_stats: bool,
    modern_armor_stats: bool,
    single_mission_rewards: bool,
    /// The content's authored data set, converted once at session build and
    /// installed into every gameplay state like the character rig.
    game_data: std::sync::Arc<data::GameData>,
    item_notifications: bool,
    random_encounters: bool,
    /// [`GameConfig::preserve_shop_selection`], likewise installed into every
    /// gameplay state as session policy rather than persisted campaign state.
    preserve_shop_selection: bool,
    /// [`GameConfig::counterparty_first_shop`], retained as session policy.
    counterparty_first_shop: bool,
    /// [`GameConfig::safe_transfer_pickups`], retained as session policy.
    safe_transfer_pickups: bool,
    /// [`GameConfig::corpse_clear_rewards`], retained as session policy.
    corpse_clear_rewards: bool,
    /// [`GameConfig::continuous_key_aim`], retained as session policy rather
    /// than save data just like the other deliberate modernizations.
    continuous_key_aim: bool,
    /// [`GameConfig::aim_assist`], retained across level loads and restores.
    aim_assist: bool,
}

/// The campaign flag a hostile speaker's one-time corpse drop is claimed
/// under, derived from the definitions speaker so the rows stay the single
/// authority.
fn hostile_drop_claim_flag(speaker: &str) -> String {
    format!("{speaker}-drop-claimed")
}

/// Neither exit from the mandatory opening tutorial may insert another fight.
fn tutorial_departure_is_safe(source_level: Option<&LevelId>, departure: TravelDeparture) -> bool {
    source_level.is_some_and(|level| level.as_str() == "levels/l0")
        && departure.origin_location == 0
        && matches!(departure.origin_section, 0 | 1)
        && departure.destination_location == 1
}

impl GameSession {
    pub fn new(content: Arc<ContentDatabase>, config: GameConfig) -> Result<Self, EngineError> {
        let mut world = World::new();
        world.insert_resource(ClockState {
            now_milliseconds: 0,
            elapsed_milliseconds: 0,
            initialized: false,
        });
        world.insert_resource(PendingInput::default());
        world.insert_resource(PendingEvents::default());
        world.insert_resource(CampaignState::default());
        world.insert_resource(RandomState(JavaRandom::new(config.random_seed as i64)));
        world.spawn((
            StableEntity(EntityId::new("player").expect("constant player ID")),
            Actor(ActorKind::Player),
            WorldTransform::default(),
            Velocity([0.0; 3]),
            Health {
                current: 100,
                maximum: 100,
            },
        ));
        let map_positions = locations::map_location_positions(&content);
        let rig = CharacterRig::from_content(&content).unwrap_or_default();
        let game_data =
            std::sync::Arc::new(data::GameData::from_definitions(content.definitions())?);
        Ok(Self {
            content,
            pending_encounter: None,
            profile: config.profile,
            world,
            dialogue: None,
            dialogue_context: DialogueContext::default(),
            level: None,
            gameplay: None,
            map_positions,
            key_aim: KeyAimState::default(),
            rig,
            slot_accurate_item_selection: config.slot_accurate_item_selection,
            modern_reload_flow: config.modern_reload_flow,
            auto_reload: config.auto_reload,
            auto_pickup: config.auto_pickup,
            recoil_enabled: config.recoil_enabled,
            derived_accuracy_stats: config.derived_accuracy_stats,
            modern_armor_stats: config.modern_armor_stats,
            single_mission_rewards: config.single_mission_rewards,
            game_data,
            item_notifications: config.item_notifications,
            random_encounters: config.random_encounters,
            preserve_shop_selection: config.preserve_shop_selection,
            counterparty_first_shop: config.counterparty_first_shop,
            safe_transfer_pickups: config.safe_transfer_pickups,
            corpse_clear_rewards: config.corpse_clear_rewards,
            continuous_key_aim: config.continuous_key_aim,
            aim_assist: config.aim_assist,
        })
    }

    /// Applies the modern target-snap setting without changing target
    /// acquisition: firing and the hostile crosshair still use the recovered
    /// aim window, but manual mouse/key deltas are never locked out when the
    /// assist is off.
    /// The player's auto-reload setting, applied live like aim assist.
    pub fn set_auto_reload(&mut self, enabled: bool) {
        self.auto_reload = enabled;
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.auto_reload = enabled;
        }
    }

    /// The player's auto-pickup setting, applied live like auto-reload.
    pub fn set_auto_pickup(&mut self, enabled: bool) {
        self.auto_pickup = enabled;
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.auto_pickup = enabled;
        }
    }

    /// The player's recoil setting, applied live.
    pub fn set_recoil_enabled(&mut self, enabled: bool) {
        self.recoil_enabled = enabled;
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.recoil_enabled = enabled;
        }
    }

    pub fn set_aim_assist(&mut self, enabled: bool) {
        self.aim_assist = enabled;
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.aim_assist = enabled;
            if !enabled {
                gameplay.aim.snap_active = false;
                gameplay.aim.snap_started_at_millis = -1;
            }
        }
    }

    /// `InputState.clearMappedKeyFlags()`: the host lost the canvas (blur,
    /// `hideNotify`, a chrome screen taking the keys), so nothing is held.
    pub fn release_aim_keys(&mut self) {
        self.key_aim.release_all();
    }

    /// Ends the hidden `death_music` sequence through the game's ordinary
    /// timed death mode. This is session presentation state rather than save
    /// data: it closes any open dialogue, unpauses, paints the recovered death
    /// screen for its normal interval, then emits [`GameEvent::GameOver`].
    pub fn trigger_death_music_game_over(&mut self) -> bool {
        let Some(gameplay) = self.gameplay.as_mut() else {
            return false;
        };
        if matches!(gameplay.mode, PlayMode::Death | PlayMode::Ending) {
            return false;
        }
        gameplay.player.current_health = 0;
        gameplay.timed_mode_deadline_millis =
            (gameplay.simulation_time_millis as i32).wrapping_add(DEATH_MODE_MILLIS);
        gameplay.mode = PlayMode::Death;
        self.dialogue = None;
        self.world.resource_mut::<CampaignState>().paused = false;
        self.world
            .resource_mut::<PendingEvents>()
            .game
            .push(GameEvent::PlayerDied);
        self.sync_presentation_views();
        true
    }

    /// Replaces an open `autumn_camp` merchant with the hidden artifact stock.
    ///
    /// Hosts call this derived-state hook only while the `l1s4` scene variant
    /// is resident. No campaign or save flag is introduced. The open-screen
    /// event is rewritten alongside the live shop so observers and chrome see
    /// the same seven free items.
    pub fn apply_autumn_camp_shop(&mut self, events: &mut [GameEvent]) -> bool {
        let Some(gameplay) = self.gameplay.as_mut() else {
            return false;
        };
        if gameplay.current_location != 1 || gameplay.current_section != 0 {
            return false;
        }
        let Some(shop) = gameplay.shop.as_mut() else {
            return false;
        };
        if shop.screen != ShopScreen::Trade {
            return false;
        }
        let letov_stock = self.game_data.merchant_stock(items::MerchantTier::Letov);
        shop.counterparty_items = letov_stock.to_vec();
        shop.counterparty_count = shop.counterparty_items.len() as i32;
        shop.counterparty_selected = shop
            .counterparty_selected
            .clamp(0, shop.counterparty_count.saturating_sub(1));
        shop.counterparty_items_free = true;
        shop.player_panel_active = false;
        shop.player_item_ids.clear();
        shop.player_count = 0;
        for event in events {
            if let GameEvent::MerchantOpened { stock } = event {
                *stock = letov_stock.to_vec();
            }
        }
        true
    }

    /// Applies the terminal player policy of the resident `autumn_camp`.
    ///
    /// Entering this ending scene permanently removes every carried pistol
    /// and the map-availability flag. The no-shoot and no-map input gates are
    /// derived resident state and are refreshed by each host; leaving the
    /// scene does not synthesize either campaign item back into existence.
    pub fn apply_autumn_camp_player_policy(&mut self, active: bool) -> bool {
        let Some(gameplay) = self.gameplay.as_mut() else {
            return false;
        };
        gameplay.player_weapon_disabled = active;
        gameplay.map_disabled = active;
        if active {
            self.dialogue_context
                .inventory
                .retain(|item| item.item_type != items::item_id::FORT_12_PISTOL);
            self.dialogue_context.flags.remove("map-available");
            self.sync_dialogue_context();
        }
        true
    }

    /// Milliseconds already banked toward the next recovered paint frame.
    ///
    /// The cadence is anchored to the engine clock, not to the host's frame
    /// boundaries, so a host or harness that wants its own frames to *be*
    /// the recovered frames has to close this phase first — advancing
    /// `RECOVERED_PAINT_FRAME_MILLIS - phase` puts the next paint frame
    /// exactly on a host frame boundary. The differential oracle uses it to
    /// put one recovered aim step under each reference paint.
    pub fn paint_frame_phase_millis(&self) -> u32 {
        self.key_aim.carry_millis
    }

    pub fn profile(&self) -> BehaviorProfile {
        self.profile
    }

    pub fn content(&self) -> &ContentDatabase {
        &self.content
    }

    pub fn start_dialogue(&mut self, id: &DialogueId, phase: i32) -> Result<(), EngineError> {
        let graph = self
            .content
            .dialogue(id)
            .cloned()
            .ok_or_else(|| EngineError::MissingDialogue(id.clone()))?;
        self.dialogue = Some(
            DialogueMachine::start(graph, phase, &mut self.dialogue_context)
                .map_err(|error| EngineError::Dialogue(error.to_string()))?,
        );
        self.drain_dialogue_item_operations();
        self.sync_dialogue_context();
        // A session with a conversation mounted is in dialogue mode, which is
        // what the recovered `beginDialogue` does and what the choice input
        // path checks before it advances one. Reaching this entry point
        // without the mode left a mounted dialogue that no key could answer.
        if let Some(gameplay) = self.gameplay.as_mut() {
            if gameplay.mode == PlayMode::Playing {
                gameplay.mode = PlayMode::Dialogue;
            }
        }
        Ok(())
    }

    /// Performs the item grants and removals the last dialogue actions
    /// logged, at the one mutation point.
    ///
    /// With a level loaded they go through the faithful gameplay inventory:
    /// the weight gate, the implicit magazine chain, the slot order, and the
    /// recovered deactivate-if-equipped removal (the Battery handover).
    /// Without one — dialogue tooling, the dialogue oracle — the plain
    /// ungated append and first-match removal apply instead. The dialogue
    /// vocabulary itself never touches the carried slots, so this is the
    /// only place a conversation can move an item.
    fn drain_dialogue_item_operations(&mut self) {
        if self.dialogue_context.item_operations.is_empty() {
            return;
        }
        let operations = std::mem::take(&mut self.dialogue_context.item_operations);
        let Some(gameplay) = self.gameplay.as_mut() else {
            for operation in operations {
                self.dialogue_context.apply_item_operation(operation);
            }
            return;
        };
        let mut effects = FrameEffects::default();
        for operation in operations {
            match operation {
                dialogue::DialogueItemOperation::Give(raw) => {
                    gameplay.apply_dialogue_item_grant(
                        &mut self.dialogue_context,
                        raw,
                        &mut effects,
                    );
                }
                dialogue::DialogueItemOperation::Take(raw) => {
                    gameplay.apply_dialogue_item_take(
                        &mut self.dialogue_context,
                        raw,
                        &mut effects,
                    );
                }
            }
        }
        let mut pending = self.world.resource_mut::<PendingEvents>();
        pending.game.extend(effects.game);
        pending.host.extend(effects.host);
    }

    pub fn dialogue_view(&self) -> Result<Option<DialogueView>, EngineError> {
        self.dialogue
            .as_ref()
            .map(|dialogue| {
                dialogue
                    .view(&self.dialogue_context)
                    .map_err(|error| EngineError::Dialogue(error.to_string()))
            })
            .transpose()
    }

    pub fn close_finished_dialogue(&mut self) -> bool {
        if self
            .dialogue
            .as_ref()
            .is_some_and(DialogueMachine::is_finished)
        {
            // A phase finished at its opening (a single effect-carrying
            // line: Muzzle phase 2, Kobold phase 2) fires its deferred
            // entry actions on this dismissal press, exactly where the
            // original's advance arm fires them; the item and world
            // consequences drain with the conversation still mounted.
            if let Some(dialogue) = self.dialogue.as_mut() {
                if dialogue
                    .apply_pending_entry(&mut self.dialogue_context)
                    .is_err()
                {
                    self.dialogue = None;
                    return true;
                }
            }
            self.drain_dialogue_item_operations();
            self.consume_dialogue_world_actions();
            self.sync_dialogue_context();
            self.dialogue = None;
            // Dismissing the last line restores the previous world mode,
            // as `advanceDialogue`'s empty-layout exit does.
            if let Some(gameplay) = self.gameplay.as_mut() {
                if gameplay.mode == PlayMode::Dialogue {
                    gameplay.mode = PlayMode::Playing;
                }
            }
            true
        } else {
            false
        }
    }

    /// Loads a level for play through the one shared construction and starts
    /// a fresh N70 campaign in it (`resetForNewGame` + `loadLocation`).
    pub fn load_level(&mut self, level_id: &LevelId) -> Result<(), EngineError> {
        // Through the campaign construction, like every other way a session
        // reaches a level: this is how a new game starts in both hosts, and
        // using the campaign construction here is what makes the conditional
        // Whistler-at-his-fire addition agree across a new game, restore and
        // later travel. Static additions already live in compiled level source.
        let level = LevelWorld::build_for_campaign(
            &self.content,
            level_id,
            &self.dialogue_context,
            &self.game_data,
        )?;
        let initial_phases: BTreeMap<String, i32> = stalker_content::n70_dialogue_bindings()
            .iter()
            .map(|binding| (binding.id.clone(), binding.initial_phase))
            .collect();
        let mut effects = FrameEffects::default();
        let gameplay = {
            let mut random = self.world.resource_mut::<RandomState>();
            GameplayState::new_game(
                level.map(),
                self.rig.clone(),
                locations::location_of_level(level_id),
                &mut self.dialogue_context,
                &mut random.0,
                &initial_phases,
                &mut effects,
            )
        };
        self.level = Some(level);
        self.gameplay = Some(gameplay);
        self.install_session_policy();
        // The hostile-speaker claim flags are campaign state derived from
        // the data rows; a fresh campaign starts with none claimed. They
        // cannot live in `resetForNewGame`'s literal list because the rows
        // — and so the flags — are authored data.
        let claim_flags: Vec<String> = self
            .game_data
            .hostile_speakers()
            .map(|(speaker, _)| hostile_drop_claim_flag(speaker))
            .collect();
        for flag in claim_flags {
            self.dialogue_context.flags.remove(&flag);
        }
        self.sync_dialogue_context();
        self.respawn_level_entities()?;
        let mut pending = self.world.resource_mut::<PendingEvents>();
        pending.game.extend(effects.game);
        pending.host.extend(effects.host);
        Ok(())
    }

    /// The loaded shared level construction, if any.
    pub fn level_world(&self) -> Option<&LevelWorld> {
        self.level.as_ref()
    }

    /// Environmental hazard audible in the currently presented room.
    /// Loading, map, ending and death screens deliberately report silence;
    /// dialogue and a walk within the room keep its environment sounding.
    pub fn audible_hazard(&self) -> Option<AudibleHazard> {
        let (level, gameplay) = self.level.as_ref().zip(self.gameplay.as_ref())?;
        if !matches!(
            gameplay.mode,
            gameplay::PlayMode::Playing
                | gameplay::PlayMode::Dialogue
                | gameplay::PlayMode::SublevelConnection
                | gameplay::PlayMode::FinalizeSublevelConnection
        ) {
            return None;
        }
        let section = level.map().sections.get(gameplay.current_section)?;
        let anomaly = level
            .map()
            .object_registry
            .as_ref()
            .is_some_and(|registry| {
                section.instances.iter().any(|instance| {
                    instance
                        .object_index
                        .and_then(|index| registry.definitions.get(usize::from(index)))
                        .is_some_and(|definition| definition.model.starts_with("GreenAcid1_00."))
                })
            });
        if anomaly {
            return Some(AudibleHazard::Anomaly);
        }
        let class = gameplay.radiation_class(level.map());
        (class >= 0).then_some(AudibleHazard::Radiation { class })
    }

    /// Replaces the recovered upright placement boxes for rendered type-4
    /// interactives with compact targets around their actually posed models.
    /// The bounds are renderer-derived content and deliberately never enter a
    /// save; hosts install them whenever they assemble a resident level.
    pub fn configure_interactive_visual_bounds(
        &mut self,
        bounds: Vec<Vec<Option<stalker_scene::Bounds>>>,
    ) {
        let Some(map) = self.level.as_ref().map(|level| Arc::clone(level.map())) else {
            return;
        };
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.configure_interactive_visual_bounds(&map, bounds);
        }
    }

    /// Re-seeds the one deterministic random stream (`new Random(seed)`
    /// semantics), for differential traces that pin the generator at a frame
    /// boundary exactly as the transliteration harness does.
    pub fn seed_random(&mut self, seed: i64) {
        self.world.resource_mut::<RandomState>().0 = JavaRandom::new(seed);
    }

    /// The faithful gameplay state, if a level is loaded.
    pub fn gameplay(&self) -> Option<&GameplayState> {
        self.gameplay.as_ref()
    }

    /// Read-only view of the live campaign context (flags, item counts,
    /// money, attributes, dialogue phases) that dialogue and gameplay share.
    pub fn campaign(&self) -> &DialogueContext {
        &self.dialogue_context
    }

    /// The raw 48-bit state of the deterministic random stream, for
    /// differential traces.
    pub fn random_state(&self) -> u64 {
        self.world.resource::<RandomState>().0.state()
    }

    /// Grants an item through the recovered `addInventoryItem` rules.
    pub fn give_item(&mut self, raw_item_id: items::ItemId) -> Result<(), EngineError> {
        let gameplay = self
            .gameplay
            .as_mut()
            .ok_or_else(|| EngineError::Save("no level is loaded".into()))?;
        let mut effects = FrameEffects::default();
        gameplay.add_inventory_item(&mut self.dialogue_context, raw_item_id, &mut effects);
        self.sync_dialogue_context();
        let mut pending = self.world.resource_mut::<PendingEvents>();
        pending.game.extend(effects.game);
        pending.host.extend(effects.host);
        Ok(())
    }

    /// Uses or equips the item in one **carried slot**, the way the
    /// equipment carousel names it.
    ///
    /// The recovered screen reads `inventoryItemIds[playerSelectedIndex]` and
    /// hands the resulting ID to `activateInventoryItem`, which then removes
    /// the *first* copy it finds. Naming the slot instead is the deliberate
    /// divergence: see
    /// [`GameplayState::slot_accurate_item_selection`], which decides whether
    /// the slot or the recovered scan wins once the ID is known.
    pub fn use_item_in_slot(&mut self, slot: usize) -> Result<(), EngineError> {
        let gameplay = self
            .gameplay
            .as_mut()
            .ok_or_else(|| EngineError::Save("no level is loaded".into()))?;
        let mut effects = FrameEffects::default();
        gameplay.activate_inventory_slot(&mut self.dialogue_context, slot, &mut effects);
        self.sync_dialogue_context();
        let mut pending = self.world.resource_mut::<PendingEvents>();
        pending.game.extend(effects.game);
        pending.host.extend(effects.host);
        Ok(())
    }

    /// Unequips the item in one carried slot. Taking something off removes
    /// nothing from the inventory, and the equipped slots hold IDs rather
    /// than slots, so this resolves the slot and runs the recovered
    /// `deactivateInventoryItem` unchanged.
    pub fn deactivate_item_in_slot(&mut self, slot: usize) -> Result<(), EngineError> {
        let gameplay = self
            .gameplay
            .as_mut()
            .ok_or_else(|| EngineError::Save("no level is loaded".into()))?;
        let mut effects = FrameEffects::default();
        gameplay.deactivate_inventory_slot(&mut self.dialogue_context, slot, &mut effects);
        self.sync_dialogue_context();
        let mut pending = self.world.resource_mut::<PendingEvents>();
        pending.game.extend(effects.game);
        pending.host.extend(effects.host);
        Ok(())
    }

    /// Reorders the one canonical carried list for the modern equipment
    /// screen while retaining the recovered ID-based equipment owner.
    pub fn sort_inventory(&mut self) -> Result<(), EngineError> {
        let gameplay = self
            .gameplay
            .as_ref()
            .ok_or_else(|| EngineError::Save("no level is loaded".into()))?;
        gameplay.sort_inventory(&mut self.dialogue_context.inventory);
        self.sync_dialogue_context();
        Ok(())
    }

    /// Uses or equips an item through the recovered `activateInventoryItem`
    /// rules.
    pub fn use_item(&mut self, raw_item_id: items::ItemId) -> Result<(), EngineError> {
        let gameplay = self
            .gameplay
            .as_mut()
            .ok_or_else(|| EngineError::Save("no level is loaded".into()))?;
        let mut effects = FrameEffects::default();
        gameplay.activate_inventory_item(&mut self.dialogue_context, raw_item_id, &mut effects);
        self.sync_dialogue_context();
        let mut pending = self.world.resource_mut::<PendingEvents>();
        pending.game.extend(effects.game);
        pending.host.extend(effects.host);
        Ok(())
    }

    /// Discards an item through the recovered `removeInventoryItem` rules.
    pub fn remove_item(&mut self, raw_item_id: items::ItemId) -> Result<(), EngineError> {
        let gameplay = self
            .gameplay
            .as_mut()
            .ok_or_else(|| EngineError::Save("no level is loaded".into()))?;
        gameplay.remove_inventory_item(&mut self.dialogue_context, raw_item_id);
        self.sync_dialogue_context();
        Ok(())
    }

    /// Unequips an item through the recovered `deactivateInventoryItem`
    /// rules: the pistol refuses, armors and artifacts reverse their stats,
    /// and a rifle hands back to the pistol.
    pub fn deactivate_item(&mut self, raw_item_id: items::ItemId) -> Result<(), EngineError> {
        let gameplay = self
            .gameplay
            .as_mut()
            .ok_or_else(|| EngineError::Save("no level is loaded".into()))?;
        let mut effects = FrameEffects::default();
        gameplay.deactivate_inventory_item(&mut self.dialogue_context, raw_item_id, &mut effects);
        self.sync_dialogue_context();
        let mut pending = self.world.resource_mut::<PendingEvents>();
        pending.game.extend(effects.game);
        pending.host.extend(effects.host);
        Ok(())
    }

    /// Spends one character-panel upgrade point through the recovered
    /// `upgradeAttribute` rules: 0 accuracy, 1 maximum health, 2 carry
    /// capacity.
    pub fn upgrade_attribute(&mut self, attribute_index: usize) -> Result<(), EngineError> {
        let gameplay = self
            .gameplay
            .as_mut()
            .ok_or_else(|| EngineError::Save("no level is loaded".into()))?;
        gameplay.upgrade_attribute(&self.dialogue_context, attribute_index);
        Ok(())
    }

    /// The retail continue route (`LOAD_SAVED_GAME`): restores the subset of
    /// campaign state the retail record carries from an engine save, resets
    /// everything else to boot values — the cleared tables, quest slots, and
    /// the map/radio flags are lost, exactly as the original loses them —
    /// and opens the world map over an unloaded world. Confirming the
    /// current location then reloads the whole location through the live
    /// travel path (the confirm-reloads-level quirk); confirming another
    /// available location travels there.
    pub fn open_continue_map(&mut self, save: &SaveGame) -> Result<(), EngineError> {
        if save.snapshot.content_fingerprint != self.content.fingerprint() {
            return Err(EngineError::ContentMismatch {
                expected: self.content.fingerprint(),
                actual: save.snapshot.content_fingerprint,
            });
        }
        let snapshot = &save.snapshot;
        let mut saved = snapshot
            .gameplay
            .as_ref()
            .ok_or_else(|| EngineError::Save("the save carries no gameplay state".into()))?
            .clone();
        let location = saved.current_location;
        let level_id = locations::level_of_location(location)
            .map_err(|error| EngineError::Save(error.to_string()))?;

        // The record's campaign half, onto boot statics: dialogue phases,
        // the two story booleans, money, experience and level, and the three
        // location tables. Everything else resets.
        let mut context = DialogueContext::default();
        for flag in ["gave-first-aid-to-whistler", "chose-to-kill-manikovskiy"] {
            if snapshot.flags.contains(flag) {
                context.flags.insert(flag.to_owned());
            }
        }
        context.dialogue_phases = snapshot
            .dialogue_phases
            .iter()
            .map(|(id, phase)| {
                DialogueId::new(id.clone())
                    .map(|id| (id, *phase))
                    .map_err(|error| EngineError::Save(error.to_string()))
            })
            .collect::<Result<_, _>>()?;
        context.money = snapshot.money;
        for key in ["experience", "player-level"] {
            if let Some(value) = snapshot.attributes.get(key) {
                context.attributes.insert(key.to_owned(), *value);
            }
        }
        context.unlocked_locations = snapshot.unlocked_locations.clone();
        context.closed_locations = snapshot.closed_locations.clone();
        context.repeatable_locations = snapshot.repeatable_locations.clone();
        // The record stores the carried slot order; the quest tail is not in
        // the retail record and is lost, exactly as the original loses it.
        context.inventory = snapshot.inventory.clone();
        context.next_inventory_item_id = snapshot.next_inventory_item_id;
        let legacy_item_types = context.migrate_inventory_item_ids();
        saved.migrate_inventory_references(&mut context.inventory, legacy_item_types);

        // Built after the campaign half exists: the construction stages the
        // accepted campaign additions from the restored record's own state.
        let level =
            LevelWorld::build_for_campaign(&self.content, &level_id, &context, &self.game_data)?;
        let gameplay =
            GameplayState::continue_saved_game(level.map(), self.rig.clone(), &mut context, &saved);
        self.dialogue = None;
        self.dialogue_context = context;
        self.level = Some(level);
        self.gameplay = Some(gameplay);
        self.install_session_policy();
        self.sync_dialogue_context();
        let mut pending = self.world.resource_mut::<PendingEvents>();
        pending.game.push(GameEvent::ContinueOpened { location });
        Ok(())
    }

    /// Places the loaded world at one authored section arrival viewpoint
    /// through the exact tail of the recovered transition
    /// (`finishSublevelConnection`): publish the destination, reset the
    /// active-sublevel state, and leave the world in
    /// `FINALIZE_SUBLEVEL_CONNECTION` so the next ordinary frame runs the
    /// production loader. The counterpart of the transliteration session's
    /// `enter_sublevel_viewpoint_for_diagnostic`; only the preceding
    /// eligibility and camera animation are bypassed.
    pub fn enter_section_for_diagnostic(
        &mut self,
        section: usize,
        viewpoint: usize,
    ) -> Result<(), EngineError> {
        let map = Arc::clone(
            self.level
                .as_ref()
                .ok_or_else(|| EngineError::Save("no level is loaded".into()))?
                .map(),
        );
        let level_id = self
            .level
            .as_ref()
            .expect("checked above")
            .level_id()
            .clone();
        let Some(target) = map.sections.get(section) else {
            return Err(EngineError::MissingSection {
                level: level_id,
                section,
            });
        };
        if viewpoint >= target.viewpoints.len() {
            return Err(EngineError::MissingViewpoint {
                level: level_id,
                section,
                viewpoint,
            });
        }
        let gameplay = self
            .gameplay
            .as_mut()
            .expect("a loaded level always has gameplay");
        gameplay.enter_section_diagnostic(&map, section, viewpoint);
        // `finishSublevelConnection`'s `setWorldMode(FINALIZE)` stops the
        // audio channel; the diagnostic replays the exact tail, so it carries
        // the same stop.
        self.world
            .resource_mut::<PendingEvents>()
            .host
            .push(HostCommand::StopAudio);
        Ok(())
    }

    /// Respawns the ECS view of the loaded section: the player at the section
    /// camera plus one actor per enemy and interactive record. These entities
    /// are derived presentation views; the gameplay state owns the truth.
    fn respawn_level_entities(&mut self) -> Result<(), EngineError> {
        let Some((level, gameplay)) = self.level.as_ref().zip(self.gameplay.as_ref()) else {
            return Ok(());
        };
        let map = Arc::clone(level.map());
        let section_index = gameplay.current_section;
        let section = &map.sections[section_index];
        let doomed: Vec<Entity> = {
            let mut query = self.world.query::<(Entity, &StableEntity)>();
            query
                .iter(&self.world)
                .filter(|(_, id)| id.0.as_str() != "player")
                .map(|(entity, _)| entity)
                .collect()
        };
        for entity in doomed {
            let _ = self.world.despawn(entity);
        }
        let enemy_snapshots: Vec<(EntityId, WorldTransform, Option<Health>)> = section
            .enemies
            .iter()
            .enumerate()
            .map(|(index, enemy)| {
                // Where the character `Group` stands, not the walk
                // destination `enemyCurrentPositions` latches: the entity
                // mirror is a view of the drawn body.
                let position = self
                    .gameplay
                    .as_ref()
                    .and_then(|state| state.enemies.node_translations.get(index).copied())
                    .unwrap_or(enemy.position);
                (
                    EntityId::new(format!("enemy-{index}")).expect("stable enemy IDs"),
                    WorldTransform {
                        position,
                        yaw_degrees: enemy.yaw_degrees,
                        pitch_degrees: 0.0,
                    },
                    None,
                )
            })
            .collect();
        let interactive_snapshots: Vec<(EntityId, WorldTransform)> = section
            .instances
            .iter()
            .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
            .enumerate()
            .map(|(index, instance)| {
                (
                    EntityId::new(format!("interactive-{index}")).expect("stable interactive IDs"),
                    WorldTransform {
                        position: instance.position,
                        yaw_degrees: instance.rotation_degrees[1],
                        pitch_degrees: 0.0,
                    },
                )
            })
            .collect();
        for (id, transform, health) in enemy_snapshots {
            self.spawn_actor(id, ActorKind::Enemy, transform, health)?;
        }
        for (id, transform) in interactive_snapshots {
            self.spawn_actor(id, ActorKind::Npc, transform, None)?;
        }
        self.sync_presentation_views();
        Ok(())
    }

    /// Refreshes the derived ECS views (player camera pose, enemy positions,
    /// player health) from the owning gameplay state.
    fn sync_presentation_views(&mut self) {
        let Some(gameplay) = self.gameplay.as_ref() else {
            return;
        };
        let player_pose = WorldTransform {
            position: gameplay.camera_position,
            yaw_degrees: gameplay.base_camera_yaw_degrees as f32 + gameplay.aim.yaw_degrees,
            pitch_degrees: gameplay.aim.pitch_degrees,
        };
        let player_health = Health {
            current: gameplay.player.current_health,
            maximum: gameplay.player.maximum_health,
        };
        let enemy_positions = gameplay.enemies.node_translations.clone();
        let mut query = self.world.query::<(
            &StableEntity,
            &Actor,
            &mut WorldTransform,
            Option<&mut Health>,
        )>();
        for (id, actor, mut transform, health) in query.iter_mut(&mut self.world) {
            match actor.0 {
                ActorKind::Player => {
                    *transform = player_pose;
                    if let Some(mut health) = health {
                        *health = player_health;
                    }
                }
                ActorKind::Enemy => {
                    if let Some(index) =
                        id.0.as_str()
                            .strip_prefix("enemy-")
                            .and_then(|digits| digits.parse::<usize>().ok())
                    {
                        if let Some(position) = enemy_positions.get(index) {
                            transform.position = *position;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub fn spawn_actor(
        &mut self,
        id: EntityId,
        kind: ActorKind,
        transform: WorldTransform,
        health: Option<Health>,
    ) -> Result<(), EngineError> {
        if self.entity_exists(&id) {
            return Err(EngineError::DuplicateEntity(id));
        }
        let mut entity =
            self.world
                .spawn((StableEntity(id), Actor(kind), transform, Velocity([0.0; 3])));
        if let Some(health) = health {
            entity.insert(health);
        }
        Ok(())
    }

    pub fn advance(
        &mut self,
        now_milliseconds: u64,
        commands: impl IntoIterator<Item = InputCommand>,
    ) -> Result<FrameEvents, EngineError> {
        let commands: Vec<InputCommand> = commands.into_iter().collect();
        let elapsed = {
            let mut clock = self.world.resource_mut::<ClockState>();
            let elapsed = if clock.initialized {
                now_milliseconds
                    .saturating_sub(clock.now_milliseconds)
                    .min(250) as u32
            } else {
                clock.initialized = true;
                0
            };
            clock.now_milliseconds = now_milliseconds;
            clock.elapsed_milliseconds = elapsed;
            elapsed
        };

        if self.gameplay.is_some() {
            self.advance_gameplay(commands)?;
        } else {
            self.advance_without_level(commands)?;
        }
        let mut events = self.world.resource_mut::<PendingEvents>();
        Ok(FrameEvents {
            elapsed_milliseconds: elapsed,
            game: std::mem::take(&mut events.game),
            host: std::mem::take(&mut events.host),
        })
    }

    /// One faithful frame over the loaded level, in the original
    /// `GameplayScreen.updateAndRenderFrame` order.
    fn advance_gameplay(&mut self, commands: Vec<InputCommand>) -> Result<(), EngineError> {
        let mut input = FrameInput::default();
        let mut pause = None;
        let mut dismiss_dialogue = false;
        let mut aim_edges = Vec::new();
        let (now_milliseconds, elapsed_milliseconds) = {
            let clock = self.world.resource::<ClockState>();
            (clock.now_milliseconds, clock.elapsed_milliseconds)
        };
        for command in commands {
            match command {
                // The faithful profile has no free player movement: the
                // camera is the player and it stands on a viewpoint.
                InputCommand::Move { .. } => {}
                InputCommand::Aim {
                    yaw_delta,
                    pitch_delta,
                } => {
                    input.aim_yaw_delta += yaw_delta;
                    input.aim_pitch_delta += pitch_delta;
                }
                InputCommand::AimKey { key, pressed } => {
                    aim_edges.push((key, pressed));
                }
                InputCommand::Fire | InputCommand::Activate => input.fire = true,
                InputCommand::Reload => input.reload = true,
                InputCommand::UseFirstAid => input.use_first_aid = true,
                InputCommand::DialogueChoice { index } => input.dialogue_choice = Some(index),
                InputCommand::DismissDialogue => dismiss_dialogue = true,
                InputCommand::Pause { paused } => pause = Some(paused),
                InputCommand::OpenMap => input.open_map = true,
                InputCommand::MapNext => input.map_next = true,
                InputCommand::MapPrevious => input.map_previous = true,
                InputCommand::ShopPrevious => input.shop_previous = true,
                InputCommand::ShopNext => input.shop_next = true,
                InputCommand::ShopSwitchPanel => input.shop_switch_panel = true,
                InputCommand::ShopBrowseNext => input.shop_browse_next = true,
                InputCommand::ShopBrowsePrevious => input.shop_browse_previous = true,
                InputCommand::ShopConfirm => input.shop_confirm = true,
                InputCommand::ShopClose => input.shop_close = true,
                InputCommand::DismissNarrative => input.dismiss_narrative = true,
                InputCommand::EnterCurrentConnection => input.enter_current_connection = true,
            }
        }
        if let Some(paused) = pause {
            self.world.resource_mut::<CampaignState>().paused = paused;
            self.world
                .resource_mut::<PendingEvents>()
                .game
                .push(GameEvent::Paused { paused });
        }
        let paused = self.world.resource::<CampaignState>().paused;

        // In the modern continuous policy an edge is timestamped at this
        // frame's end: integrate the preceding interval using the state that
        // was actually held during it, then install the edge for the next
        // interval. The recovered policy handles edges first because the
        // original key flag is already visible to that paint's whole step.
        if !self.continuous_key_aim {
            for &(key, pressed) in &aim_edges {
                self.key_aim.edge(key, pressed, now_milliseconds);
            }
        }
        let (key_yaw, key_pitch) = if self.continuous_key_aim {
            self.key_aim
                .take_continuous(now_milliseconds, elapsed_milliseconds)
        } else {
            self.key_aim
                .take_paint_frames(now_milliseconds, elapsed_milliseconds)
        };
        if self.continuous_key_aim {
            for (key, pressed) in aim_edges {
                self.key_aim.edge(key, pressed, now_milliseconds);
            }
        }
        if !paused {
            input.aim_yaw_delta += key_yaw;
            input.aim_pitch_delta += key_pitch;
        }

        // Dialogue-mode input is a session concern: the dialogue machine and
        // its campaign context live here.
        if dismiss_dialogue && !paused {
            let unfinished = self
                .dialogue
                .as_ref()
                .is_some_and(|dialogue| !dialogue.is_finished());
            self.dialogue = None;
            if let Some(gameplay) = self.gameplay.as_mut() {
                if gameplay.mode == PlayMode::Dialogue {
                    gameplay.mode = PlayMode::Playing;
                }
                // An abandoned conversation spends nothing: the recovered
                // stale-spend rule may have cleared the body at open, and
                // walking away with its business undone must not strand the
                // campaign. See `rearm_active_interactive`.
                if unfinished {
                    if let Some(level) = self.level.as_ref() {
                        gameplay.rearm_active_interactive(level.map());
                    }
                }
            }
        } else if let Some(index) = input.dialogue_choice {
            let in_dialogue = self
                .gameplay
                .as_ref()
                .is_some_and(|gameplay| gameplay.mode == PlayMode::Dialogue);
            if in_dialogue && !paused {
                if self
                    .dialogue
                    .as_ref()
                    .is_some_and(DialogueMachine::is_finished)
                {
                    self.close_finished_dialogue();
                } else {
                    let dialogue = self
                        .dialogue
                        .as_mut()
                        .ok_or_else(|| EngineError::Dialogue("no dialogue is active".into()))?;
                    dialogue
                        .choose(index, &mut self.dialogue_context)
                        .map_err(|error| EngineError::Dialogue(error.to_string()))?;
                    self.drain_dialogue_item_operations();
                    self.consume_dialogue_world_actions();
                    // The recovered immediate-exit arms restore the previous
                    // world mode on the advancing press itself: their final
                    // node draws nothing, so a finished conversation whose
                    // last node has no speech closes now rather than waiting
                    // for a dismissal press. Terminal arms with text keep the
                    // recovered extra press.
                    let immediate_exit = self
                        .dialogue
                        .as_ref()
                        .is_some_and(DialogueMachine::is_finished)
                        && self
                            .dialogue_view()?
                            .is_some_and(|view| view.speech.is_empty());
                    if immediate_exit {
                        self.close_finished_dialogue();
                    }
                    self.sync_dialogue_context();
                    self.world
                        .resource_mut::<PendingEvents>()
                        .game
                        .push(GameEvent::DialogueAdvanced { choice: index });
                }
            }
        }

        let map = Arc::clone(
            self.level
                .as_ref()
                .expect("a gameplay state always has its level")
                .map(),
        );
        let mut effects = FrameEffects::default();
        let map_positions = self.map_positions;
        {
            let gameplay = self
                .gameplay
                .as_mut()
                .expect("advance_gameplay is gated on gameplay");
            let now_milliseconds = self.world.resource::<ClockState>().now_milliseconds;
            let mut random = self.world.resource_mut::<RandomState>();
            gameplay.frame(
                &map,
                &mut self.dialogue_context,
                &mut random.0,
                &input,
                now_milliseconds as i64,
                paused,
                map_positions.as_ref(),
                &mut effects,
            );
        }
        if let Some(departure) = effects.travel_started.take() {
            self.plan_encounter(departure);
        }
        if effects.encounter_reached {
            if let Some(encounter) = self.pending_encounter.as_mut() {
                encounter.active = true;
            }
        }
        self.sync_dialogue_context();

        // A converted speaker's death stages his authored drop: exactly one
        // item from the data pool, drawn with the seeded session randomness,
        // waiting on his own corpse through the ordinary spoils search. The
        // derived claim flag caps the drop at once per campaign even if a
        // reloaded room respawns him.
        let hostile_kills: Vec<(usize, String)> = effects
            .game
            .iter()
            .filter_map(|event| match event {
                GameEvent::EnemyDefeated { enemy } => {
                    let section = self.gameplay.as_ref()?.current_section;
                    self.level
                        .as_ref()?
                        .hostile_slot_speaker(section, *enemy)
                        .map(|speaker| (*enemy, speaker.to_owned()))
                }
                _ => None,
            })
            .collect();
        for (slot, speaker) in hostile_kills {
            let Some(hostile) = self.game_data.hostile_speaker(&speaker).cloned() else {
                continue;
            };
            let claim_flag = hostile_drop_claim_flag(&speaker);
            if self.dialogue_context.flags.contains(&claim_flag) {
                continue;
            }
            let choice = {
                let mut random = self.world.resource_mut::<RandomState>();
                random.0.random_int(hostile.drops.len() as i32).max(0) as usize
            };
            let Some(item) = hostile
                .drops
                .get(choice.min(hostile.drops.len() - 1))
                .copied()
            else {
                continue;
            };
            self.dialogue_context.flags.insert(claim_flag);
            if let Some(gameplay) = self.gameplay.as_mut() {
                gameplay.stage_hostile_drop(
                    &map,
                    slot,
                    item,
                    &mut self.dialogue_context,
                    &mut effects,
                );
            }
        }

        if effects.unpause {
            self.world.resource_mut::<CampaignState>().paused = false;
        }
        // A LOAD_LOCATION frame performs the location load before it returns:
        // the shared `LevelWorld::build`, then the campaign-state half.
        if let Some(location) = effects.load_location.take() {
            self.perform_location_load(location, &mut effects)?;
        }
        if let Some(speaker) = effects.begin_dialogue_speaker.take() {
            self.begin_speaker_dialogue(speaker)?;
        }
        // An ambush ends when the last of it is down: all copied section
        // rewards plus the separately rolled reward become one corpse-loot
        // transfer. The journey they set out on does not resume by itself —
        // the road took them somewhere, and where to go next is the map's
        // question again, which is theirs to answer.
        if self.encounter_cleared() {
            let encounter = self
                .pending_encounter
                .take()
                .expect("encounter_cleared is gated on a pending encounter");
            let route_position = encounter.route.and_then(|route| {
                self.map_positions
                    .as_ref()
                    .and_then(|positions| route.map_position(positions))
            });
            if let Some(gameplay) = self.gameplay.as_mut() {
                gameplay.random_encounter_active = false;
                if let Some(route) = encounter.route {
                    gameplay.current_location = route.origin_location;
                    gameplay.map_continuation_destination = Some(route.destination_location);
                    if let Some(position) = route_position {
                        gameplay.map_position_override = Some(position);
                    }
                }
            }
            // Standalone encounter maps deliberately have no connection. The
            // map is their exit, restored only after the final enemy so it
            // cannot be used to abandon the fight.
            self.dialogue_context
                .flags
                .insert("map-available".to_owned());
            // The copied room's ordinary rewards already wait in the section
            // table with a corpse marked to hold them; only the separately
            // rolled road reward still has to join them, through the same
            // classification the kill used (money is granted outright, an
            // item joins the body).
            if let Some(reward) = encounter.reward {
                if let Some(gameplay) = self.gameplay.as_mut() {
                    if let Some(level) = self.level.as_ref() {
                        gameplay.stage_clear_reward(
                            level.map(),
                            &mut self.dialogue_context,
                            reward,
                            &mut effects,
                        );
                    }
                }
            }
            self.sync_dialogue_context();
        }
        let section_changed = effects
            .game
            .iter()
            .any(|event| matches!(event, GameEvent::SectionEntered { .. }));
        {
            let mut pending = self.world.resource_mut::<PendingEvents>();
            pending.game.extend(effects.game);
            pending.host.extend(effects.host);
        }
        if section_changed {
            self.respawn_level_entities()?;
        } else {
            self.sync_presentation_views();
        }
        Ok(())
    }

    /// `advanceWorldMode`'s `LOAD_LOCATION` arm, session half: build the
    /// destination level through the one shared construction and hand it to
    /// the gameplay world's `relocate`.
    fn perform_location_load(
        &mut self,
        location: i32,
        effects: &mut FrameEffects,
    ) -> Result<(), EngineError> {
        // Encounter selection happened when the player confirmed the route;
        // loading only consumes a plan whose marker has now reached its
        // stored fraction.
        let ambush = self
            .pending_encounter
            .as_ref()
            .filter(|encounter| encounter.active)
            .cloned();
        let (level_id, location) = match &ambush {
            Some(encounter) => {
                let route_location = encounter
                    .route
                    .map(|route| route.origin_location)
                    .unwrap_or(encounter.map.map_location);
                (
                    locations::level_of_location(encounter.map.level)
                        .map_err(|error| EngineError::Save(error.to_string()))?,
                    route_location,
                )
            }
            None => (
                locations::level_of_location(location)
                    .map_err(|error| EngineError::Save(error.to_string()))?,
                location,
            ),
        };
        let mut level = LevelWorld::build_for_campaign(
            &self.content,
            &level_id,
            &self.dialogue_context,
            &self.game_data,
        )?;
        if let Some(encounter) = &ambush {
            level = level.with_encounter(&encounter.archetypes);
        }
        {
            let gameplay = self
                .gameplay
                .as_mut()
                .expect("perform_location_load is gated on gameplay");
            let mut random = self.world.resource_mut::<RandomState>();
            gameplay.relocate(
                level.map(),
                location,
                &mut self.dialogue_context,
                &mut random.0,
                effects,
            );
            gameplay.random_encounter_active = ambush.is_some();
        }
        self.level = Some(level);
        self.sync_dialogue_context();
        if ambush.is_some() {
            // Arriving in the ambush means arriving in its room, not at the
            // section the load would otherwise have opened. The plan remains
            // the one owner of its route and reward until the room is clear.
            self.enter_section_for_diagnostic(0, 0)?;
        }
        effects.game.push(GameEvent::LocationLoaded { location });
        Ok(())
    }

    /// Whether the ambush the player is standing in is over.
    fn encounter_cleared(&self) -> bool {
        if !self
            .pending_encounter
            .as_ref()
            .is_some_and(|encounter| encounter.active)
        {
            return false;
        }
        let Some(gameplay) = self.gameplay.as_ref() else {
            return false;
        };
        gameplay.current_section == 0
            && gameplay.enemies.dying == -1
            && gameplay
                .defeated
                .first()
                .is_some_and(|defeated| !defeated.is_empty() && defeated.iter().all(|down| *down))
    }

    /// Rolls once when a route begins, then pins the encounter to a fraction
    /// of that exact line. A continuation from an encounter position is safe:
    /// its non-location start point is itself the cooldown, and is cleared
    /// only on reaching a real destination.
    fn plan_encounter(&mut self, departure: TravelDeparture) {
        let source_level = self.level.as_ref().map(LevelWorld::level_id);
        // An inactive plan only belongs to the journey which created it. If
        // an older save or an interrupted host frame carries one into a new
        // confirmation, it has no marker fraction on this new journey and
        // would otherwise suppress every later encounter.
        if self
            .pending_encounter
            .as_ref()
            .is_some_and(|encounter| !encounter.active)
        {
            self.pending_encounter = None;
        }
        // A zero-length journey — the recovered reload-in-place confirmation
        // — has no road for an ambush to stand on.
        if !self.random_encounters
            || self.pending_encounter.is_some()
            || departure.start_position.is_some()
            || departure.destination_location == departure.origin_location
            || tutorial_departure_is_safe(source_level, departure)
        {
            return;
        }
        if self.map_positions.is_none() {
            return;
        }
        // The ambush tables are data the recovered set simply lacks, so a
        // JAR session never rolls one whatever the policy flag says.
        let Some(encounters) = self.game_data.encounters().cloned() else {
            return;
        };
        let Some(mut encounter) = ({
            let mut random = self.world.resource_mut::<RandomState>();
            let rolled = encounter::roll(
                &encounters,
                departure.origin_location,
                departure.destination_location,
                encounter::MAX_ENCOUNTER_ENEMIES,
                &mut random.0,
            );
            rolled.map(|encounter| (encounter, random.0.random_int(999) as u16 + 1))
        })
        .map(|(mut encounter, fraction)| {
            encounter.route = Some(encounter::EncounterRoute {
                origin_location: departure.origin_location,
                destination_location: departure.destination_location,
                fraction_per_mille: fraction,
            });
            encounter
        }) else {
            return;
        };
        let fraction = encounter
            .route
            .expect("a planned encounter owns its route")
            .fraction_per_mille;
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.travel.encounter_fraction_per_mille = Some(fraction);
        }
        encounter.active = false;
        self.pending_encounter = Some(encounter);
    }

    /// Applies the campaign consequences a dialogue press deferred to the
    /// world systems: `set_entity_trigger ... none` spends the interactive
    /// that opened the conversation, `travel_to_location` performs the
    /// recovered kobold finale jump, and `trigger_ending` arms the timed
    /// ENDING mode after Ghost's last line.
    fn consume_dialogue_world_actions(&mut self) {
        let Some(gameplay) = self.gameplay.as_mut() else {
            return;
        };
        // clearDialogueEntityTrigger: the level table is the storage, so a
        // spent speaker stays spent for the rest of the section's life.
        if let Some(view) = self
            .dialogue
            .as_ref()
            .and_then(|dialogue| dialogue.view(&self.dialogue_context).ok())
        {
            // A variant graph is a content variant of a recovered speaker.
            // Its actions still address the level entity by the recovered
            // speaker ID; resolving that owner here preserves the original
            // clear-trigger tail instead of leaving Coward usable forever
            // merely because his reward graph has a distinct ID.
            let entity = EntityId::new(
                self.game_data
                    .dialogue_variant_owner(view.dialogue.as_str())
                    .unwrap_or(view.dialogue.as_str()),
            )
            .ok();
            let spent = entity
                .as_ref()
                .and_then(|entity| self.dialogue_context.entity_triggers.get(entity))
                .is_some_and(|trigger| trigger == "none");
            if spent {
                if let Some(index) = gameplay.active_dialogue_interactive {
                    let section = gameplay.current_section;
                    if let Some(code) =
                        gameplay.interactive_trigger_codes[section].get_mut(index.max(0) as usize)
                    {
                        *code = items::trigger_code::NONE;
                        // The shipped refusal kills Whistler: his corpse
                        // takes the authored body trigger so the payout is
                        // searched off him, not spoken. Content without a
                        // definitions row for the body (the recovered set)
                        // keeps the plain spent clear.
                        if entity.as_ref() == Some(gameplay::whistler_entity())
                            && whistler_refused_dead(&self.dialogue_context)
                            && self
                                .game_data
                                .trigger_transfer(items::trigger_code::WHISTLER_BODY)
                                .is_some()
                        {
                            *code = items::trigger_code::WHISTLER_BODY;
                        }
                    }
                }
            }
            // A `start_combat` conversation turns its speaker into a live
            // enemy on the spot, when the data declares the conversion: the
            // map gains his enemy record at the character's own spot, the
            // sublevel runtime rebuilds from it, and the flag the
            // conversation recorded lets every later rebuild of this level
            // restage him.
            if self.dialogue_context.combat_started {
                self.dialogue_context.combat_started = false;
                let hostile = entity
                    .as_ref()
                    .and_then(|entity| self.game_data.hostile_speaker(entity.as_str()))
                    .cloned();
                if let (Some(hostile), Some(entity), Some(index)) = (
                    hostile,
                    entity.as_ref(),
                    gameplay.active_dialogue_interactive,
                ) {
                    let section = gameplay.current_section;
                    let staged = self.level.as_mut().and_then(|level| {
                        level.stage_hostile_speaker(
                            section,
                            index.max(0) as usize,
                            i8::from(hostile.archetype),
                            entity.as_str(),
                        )
                    });
                    if staged.is_some() {
                        let map = Arc::clone(
                            self.level
                                .as_ref()
                                .expect("the hostile staging just used the level")
                                .map(),
                        );
                        let mut effects = FrameEffects::default();
                        {
                            let mut random = self.world.resource_mut::<RandomState>();
                            gameplay.install_hostile_enemy(
                                &map,
                                &mut self.dialogue_context,
                                &mut random.0,
                                &mut effects,
                            );
                        }
                        self.world
                            .resource_mut::<PendingEvents>()
                            .game
                            .extend(effects.game);
                    }
                }
            }
        }
        // The kobold finale jump: straight to LOAD_REQUESTED, no map screen
        // and no save.
        if let Some(name) = self.dialogue_context.pending_travel_location.take() {
            if let Some(location) = locations::location_id(&name) {
                gameplay.travel_directly_to(&mut self.dialogue_context, location);
                self.dialogue = None;
            }
        }
        // Ghost's final line: `playerCount = 0` plus the timed ENDING mode.
        if self.dialogue_context.ending_triggered && gameplay.mode == PlayMode::Dialogue {
            gameplay.timed_mode_deadline_millis =
                (gameplay.simulation_time_millis as i32).wrapping_add(ENDING_MODE_MILLIS);
            gameplay.mode = PlayMode::Ending;
            self.dialogue = None;
            self.world
                .resource_mut::<PendingEvents>()
                .game
                .push(GameEvent::EndingTriggered);
        }
    }

    /// Starts the ledger-bound conversation for a level speaker trigger.
    /// An exhausted phase (-1) opens nothing, exactly as `beginDialogue`
    /// refuses.
    fn begin_speaker_dialogue(&mut self, speaker: i16) -> Result<(), EngineError> {
        let Some(binding) = stalker_content::n70_dialogue_bindings()
            .iter()
            .find(|binding| binding.speaker_id == speaker)
        else {
            return Ok(());
        };
        // Accepted port addition: at the campfire the staged trigger carries
        // Whistler's recovered speaker code, but the retired Whistler opens
        // his one-line dismissal, never the recovered l4 rescue graph. The
        // recovered l4 entity cannot reach this arm — its trigger is cleared
        // by the rescue that sets the very flag this condition needs.
        let retired_at_camp = binding.id == "whistler"
            && self.gameplay.as_ref().is_some_and(|gameplay| {
                gameplay.current_location == gameplay::WHISTLER_CAMP_SITE.0
            })
            && gameplay::whistler_retired_to_camp(&self.dialogue_context);
        if retired_at_camp {
            let id = DialogueId::new("whistler-camp")
                .map_err(|error| EngineError::Dialogue(error.to_string()))?;
            self.start_dialogue(&id, 0)?;
            if let Some(gameplay) = self.gameplay.as_mut() {
                gameplay.mode = PlayMode::Dialogue;
            }
            self.world
                .resource_mut::<PendingEvents>()
                .game
                .push(GameEvent::DialogueStarted { dialogue: id });
            return Ok(());
        }
        // A conversation variant is data: the shipped set names the graphs
        // it opens instead of the recovered ones, and the recovered set
        // names none, so the JAR — the oracles' input — plays the recovered
        // graphs with no flag involved.
        let dialogue_id = self
            .game_data
            .dialogue_variant(binding.id.as_str())
            .unwrap_or(binding.id.as_str());
        let id = DialogueId::new(dialogue_id)
            .map_err(|error| EngineError::Dialogue(error.to_string()))?;
        // A shipped graph is a behavior variant, not a second character: its
        // phases remain owned by the recovered speaker ID in campaign saves
        // and in mission-completion writes.
        let phase_owner = DialogueId::new(binding.id.as_str())
            .map_err(|error| EngineError::Dialogue(error.to_string()))?;
        let phase = self
            .dialogue_context
            .dialogue_phases
            .get(&phase_owner)
            .copied()
            .unwrap_or(binding.initial_phase);
        if phase < 0 {
            return Ok(());
        }
        self.start_dialogue(&id, phase)?;
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.mode = PlayMode::Dialogue;
        }
        self.world
            .resource_mut::<PendingEvents>()
            .game
            .push(GameEvent::DialogueStarted { dialogue: id });
        Ok(())
    }

    pub fn snapshot(&mut self) -> GameSnapshot {
        let campaign = self.world.resource::<CampaignState>().clone();
        let now_milliseconds = self.world.resource::<ClockState>().now_milliseconds;
        let random_state = self.world.resource::<RandomState>().0.state();
        let active_dialogue = self.dialogue_view().ok().flatten();
        let mut query = self
            .world
            .query::<(&StableEntity, &Actor, &WorldTransform, Option<&Health>)>();
        let mut entities: Vec<_> = query
            .iter(&self.world)
            .map(|(id, actor, transform, health)| EntitySnapshot {
                id: id.0.clone(),
                kind: actor.0,
                transform: *transform,
                health: health.copied(),
            })
            .collect();
        entities.sort_by(|left, right| left.id.cmp(&right.id));
        GameSnapshot {
            content_fingerprint: self.content.fingerprint(),
            now_milliseconds,
            random_state,
            paused: campaign.paused,
            flags: campaign.flags,
            dialogue_phases: campaign.dialogue_phases,
            // Read straight from the one owner rather than from the ECS
            // projection: the carried slots have no second home to fall out
            // of step with.
            inventory: self.dialogue_context.inventory.clone(),
            next_inventory_item_id: self.dialogue_context.next_inventory_item_id,
            quest_items: self.dialogue_context.quest_items.clone(),
            money: campaign.money,
            attributes: campaign.attributes,
            entity_triggers: campaign.entity_triggers,
            unlocked_locations: campaign.unlocked_locations,
            closed_locations: campaign.closed_locations,
            repeatable_locations: campaign.repeatable_locations,
            pending_travel_location: campaign.pending_travel_location,
            pending_encounter: self.pending_encounter.clone(),
            ending_triggered: campaign.ending_triggered,
            level: self.level.as_ref().map(|level| level.level_id().clone()),
            gameplay: self.gameplay.clone(),
            hostile_conversions: self
                .level
                .as_ref()
                .map(|level| level.hostile_slots().len())
                .unwrap_or(0),
            entities,
            active_dialogue,
        }
    }

    pub fn save(&mut self) -> SaveGame {
        SaveGame {
            snapshot: self.snapshot(),
        }
    }

    pub fn restore(&mut self, save: SaveGame) -> Result<(), EngineError> {
        if save.snapshot.content_fingerprint != self.content.fingerprint() {
            return Err(EngineError::ContentMismatch {
                expected: self.content.fingerprint(),
                actual: save.snapshot.content_fingerprint,
            });
        }
        let snapshot = save.snapshot;
        let active_dialogue = snapshot.active_dialogue.clone();
        self.world = World::new();
        self.world.insert_resource(ClockState {
            now_milliseconds: snapshot.now_milliseconds,
            elapsed_milliseconds: 0,
            initialized: true,
        });
        self.world.insert_resource(PendingInput::default());
        self.world.insert_resource(PendingEvents::default());
        self.world
            .insert_resource(RandomState(JavaRandom::from_state(snapshot.random_state)));
        self.level = None;
        self.gameplay = None;
        // The campaign half is assembled before the level so the shared
        // construction can stage the accepted campaign additions from the
        // restored state.
        self.dialogue_context = DialogueContext {
            flags: snapshot.flags.clone(),
            inventory: snapshot.inventory.clone(),
            next_inventory_item_id: snapshot.next_inventory_item_id,
            quest_items: snapshot.quest_items.clone(),
            dialogue_phases: snapshot
                .dialogue_phases
                .iter()
                .map(|(id, phase)| {
                    DialogueId::new(id.clone())
                        .map(|id| (id, *phase))
                        .map_err(|error| EngineError::Save(error.to_string()))
                })
                .collect::<Result<_, _>>()?,
            money: snapshot.money,
            attributes: snapshot.attributes.clone(),
            entity_triggers: snapshot
                .entity_triggers
                .iter()
                .map(|(id, trigger)| {
                    EntityId::new(id.clone())
                        .map(|id| (id, trigger.clone()))
                        .map_err(|error| EngineError::Save(error.to_string()))
                })
                .collect::<Result<_, _>>()?,
            unlocked_locations: snapshot.unlocked_locations.clone(),
            closed_locations: snapshot.closed_locations.clone(),
            repeatable_locations: snapshot.repeatable_locations.clone(),
            pending_travel_location: snapshot.pending_travel_location.clone(),
            ending_triggered: snapshot.ending_triggered,
            ..DialogueContext::default()
        };
        if let Some(level_id) = snapshot.level.clone() {
            let level = LevelWorld::build_for_campaign(
                &self.content,
                &level_id,
                &self.dialogue_context,
                &self.game_data,
            )?;
            self.gameplay = snapshot.gameplay.clone();
            if let Some(gameplay) = self.gameplay.as_mut() {
                gameplay.migrate_restored();
                // A save written before a staged interactive existed carries
                // the shorter recovered trigger table; join the staged tail.
                gameplay.reconcile_interactive_codes(level.map());
                // The rig is content, not campaign state: re-read it from the
                // archive this session actually holds rather than trusting
                // whatever the record was written against.
                gameplay.rig = self.rig.clone();
            }
            self.level = Some(level);
            self.install_session_policy();
        }
        let legacy_item_types = self.dialogue_context.migrate_inventory_item_ids();
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.migrate_inventory_references(
                &mut self.dialogue_context.inventory,
                legacy_item_types,
            );
        }
        self.world.insert_resource(CampaignState {
            paused: snapshot.paused,
            flags: snapshot.flags,
            dialogue_phases: snapshot.dialogue_phases,
            money: snapshot.money,
            attributes: snapshot.attributes,
            entity_triggers: snapshot.entity_triggers,
            unlocked_locations: snapshot.unlocked_locations,
            closed_locations: snapshot.closed_locations,
            repeatable_locations: snapshot.repeatable_locations,
            pending_travel_location: snapshot.pending_travel_location,
            ending_triggered: snapshot.ending_triggered,
        });
        self.pending_encounter = snapshot.pending_encounter;
        self.dialogue = active_dialogue
            .map(|state| {
                let graph = self
                    .content
                    .dialogue(&state.dialogue)
                    .cloned()
                    .ok_or_else(|| EngineError::MissingDialogue(state.dialogue.clone()))?;
                DialogueMachine::resume(graph, &state)
                    .map_err(|error| EngineError::Dialogue(error.to_string()))
            })
            .transpose()?;
        for entity in snapshot.entities {
            self.spawn_actor(entity.id, entity.kind, entity.transform, entity.health)?;
        }
        Ok(())
    }

    /// Compatibility path used by dialogue-only tests and callers that have
    /// not loaded a level. Real recovered gameplay always runs through
    /// `advance_gameplay`; this path deliberately contains no pretend combat
    /// or interaction schedule.
    fn advance_without_level(&mut self, commands: Vec<InputCommand>) -> Result<(), EngineError> {
        self.world.resource_mut::<PendingInput>().0 = commands;
        self.input_without_level()?;
        self.move_sandbox_entities();
        self.cleanup_sandbox_entities();
        Ok(())
    }

    fn input_without_level(&mut self) -> Result<(), EngineError> {
        let commands = std::mem::take(&mut self.world.resource_mut::<PendingInput>().0);
        let mut pause = None;
        let mut movement = [0.0f32; 2];
        let mut aim = [0.0f32; 2];
        let mut fire = false;
        let mut activate = false;
        let mut dialogue_choice = None;
        for command in commands {
            match command {
                InputCommand::Move { right, forward } => movement = [right, forward],
                InputCommand::Aim {
                    yaw_delta,
                    pitch_delta,
                } => aim = [yaw_delta, pitch_delta],
                InputCommand::Fire => fire = true,
                InputCommand::Activate => activate = true,
                // Reload, first-aid use, the map keys, and the exchange
                // screens are gameplay-world commands; the legacy stage path
                // has neither weapons, a world map, nor shops. The recovered
                // key-aim model belongs to the loaded gameplay world too.
                InputCommand::AimKey { .. }
                | InputCommand::Reload
                | InputCommand::UseFirstAid
                | InputCommand::OpenMap
                | InputCommand::MapNext
                | InputCommand::MapPrevious
                | InputCommand::ShopPrevious
                | InputCommand::ShopNext
                | InputCommand::ShopSwitchPanel
                | InputCommand::ShopBrowseNext
                | InputCommand::ShopBrowsePrevious
                | InputCommand::ShopConfirm
                | InputCommand::ShopClose
                | InputCommand::DismissDialogue
                | InputCommand::DismissNarrative
                | InputCommand::EnterCurrentConnection => {}
                InputCommand::DialogueChoice { index } => dialogue_choice = Some(index),
                InputCommand::Pause { paused } => pause = Some(paused),
            }
        }
        if let Some(paused) = pause {
            self.world.resource_mut::<CampaignState>().paused = paused;
            self.world
                .resource_mut::<PendingEvents>()
                .game
                .push(GameEvent::Paused { paused });
        }
        let paused = self.world.resource::<CampaignState>().paused;
        if paused {
            return Ok(());
        }
        if let Some(index) = dialogue_choice {
            let dialogue = self
                .dialogue
                .as_mut()
                .ok_or_else(|| EngineError::Dialogue("no dialogue is active".into()))?;
            dialogue
                .choose(index, &mut self.dialogue_context)
                .map_err(|error| EngineError::Dialogue(error.to_string()))?;
            // The legacy stage path has no gameplay world, so the drain takes
            // its plain arm — but it must still run: the dialogue vocabulary
            // only records item moves, and this is the second of the two
            // places that apply a choice.
            self.drain_dialogue_item_operations();
            self.sync_dialogue_context();
            self.world
                .resource_mut::<PendingEvents>()
                .game
                .push(GameEvent::DialogueAdvanced { choice: index });
            return Ok(());
        }
        let mut query = self
            .world
            .query::<(&Actor, &mut Velocity, &mut WorldTransform)>();
        for (actor, mut velocity, mut transform) in query.iter_mut(&mut self.world) {
            if actor.0 != ActorKind::Player {
                continue;
            }
            velocity.0 = [movement[0], 0.0, movement[1]];
            transform.yaw_degrees += aim[0];
            transform.pitch_degrees = (transform.pitch_degrees + aim[1]).clamp(-89.0, 89.0);
        }
        let mut events = self.world.resource_mut::<PendingEvents>();
        if fire {
            events.game.push(GameEvent::Fired);
        }
        if activate {
            events.game.push(GameEvent::Activated {
                entity: EntityId::new("player").expect("constant player ID"),
            });
        }
        Ok(())
    }

    fn move_sandbox_entities(&mut self) {
        if self.world.resource::<CampaignState>().paused {
            return;
        }
        let seconds = self.world.resource::<ClockState>().elapsed_milliseconds as f32 / 1_000.0;
        let mut query = self.world.query::<(&Velocity, &mut WorldTransform)>();
        for (velocity, mut transform) in query.iter_mut(&mut self.world) {
            for (position, velocity) in transform.position.iter_mut().zip(velocity.0) {
                *position += velocity * seconds;
            }
        }
    }

    fn cleanup_sandbox_entities(&mut self) {
        // Players enter the timed DEATH mode rather than despawning, and
        // defeated enemies remain as corpses, as the original keeps them.
        let mut query = self.world.query::<(Entity, &Actor, &Health)>();
        let dead: Vec<_> = query
            .iter(&self.world)
            .filter_map(|(entity, actor, health)| {
                (health.current <= 0 && !matches!(actor.0, ActorKind::Player | ActorKind::Enemy))
                    .then_some(entity)
            })
            .collect();
        for entity in dead {
            let _ = self.world.despawn(entity);
        }
    }

    fn entity_exists(&mut self, id: &EntityId) -> bool {
        let mut query = self.world.query::<&StableEntity>();
        query.iter(&self.world).any(|candidate| &candidate.0 == id)
    }

    /// Stamps this session's policy onto the loaded gameplay state.
    ///
    /// The gameplay policies are rules the session chose, not campaign state
    /// a record earned, so — exactly like the character rig — every
    /// construction and every restore re-installs them rather than trusting
    /// whatever a save was written against.
    fn install_session_policy(&mut self) {
        let slot_accurate = self.slot_accurate_item_selection;
        let preserve_shop_selection = self.preserve_shop_selection;
        let counterparty_first_shop = self.counterparty_first_shop;
        let safe_transfer_pickups = self.safe_transfer_pickups;
        let corpse_clear_rewards = self.corpse_clear_rewards;
        let modern_reload_flow = self.modern_reload_flow;
        let auto_reload = self.auto_reload;
        let auto_pickup = self.auto_pickup;
        let recoil_enabled = self.recoil_enabled;
        let derived_accuracy_stats = self.derived_accuracy_stats;
        let modern_armor_stats = self.modern_armor_stats;
        let single_mission_rewards = self.single_mission_rewards;
        let game_data = std::sync::Arc::clone(&self.game_data);
        let item_notifications = self.item_notifications;
        let aim_assist = self.aim_assist;
        if let Some(gameplay) = self.gameplay.as_mut() {
            gameplay.slot_accurate_item_selection = slot_accurate;
            gameplay.preserve_shop_selection = preserve_shop_selection;
            gameplay.counterparty_first_shop = counterparty_first_shop;
            gameplay.safe_transfer_pickups = safe_transfer_pickups;
            gameplay.corpse_clear_rewards = corpse_clear_rewards;
            gameplay.modern_reload_flow = modern_reload_flow;
            gameplay.auto_reload = auto_reload;
            gameplay.auto_pickup = auto_pickup;
            gameplay.recoil_enabled = recoil_enabled;
            gameplay.derived_accuracy_stats = derived_accuracy_stats;
            gameplay.modern_armor_stats = modern_armor_stats;
            gameplay.single_mission_rewards = single_mission_rewards;
            gameplay.data = game_data;
            gameplay.item_notifications = item_notifications;
            gameplay.aim_assist = aim_assist;
        }
    }

    fn sync_dialogue_context(&mut self) {
        let mut campaign = self.world.resource_mut::<CampaignState>();
        campaign.flags = self.dialogue_context.flags.clone();
        campaign.dialogue_phases = self
            .dialogue_context
            .dialogue_phases
            .iter()
            .map(|(id, phase)| (id.as_str().to_owned(), *phase))
            .collect();
        campaign.money = self.dialogue_context.money;
        campaign.attributes = self.dialogue_context.attributes.clone();
        campaign.entity_triggers = self
            .dialogue_context
            .entity_triggers
            .iter()
            .map(|(id, trigger)| (id.as_str().to_owned(), trigger.clone()))
            .collect();
        campaign.unlocked_locations = self.dialogue_context.unlocked_locations.clone();
        campaign.closed_locations = self.dialogue_context.closed_locations.clone();
        campaign.repeatable_locations = self.dialogue_context.repeatable_locations.clone();
        campaign.pending_travel_location = self.dialogue_context.pending_travel_location.clone();
        campaign.ending_triggered = self.dialogue_context.ending_triggered;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntitySnapshot {
    pub id: EntityId,
    pub kind: ActorKind,
    pub transform: WorldTransform,
    pub health: Option<Health>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameSnapshot {
    pub content_fingerprint: ContentFingerprint,
    pub now_milliseconds: u64,
    pub random_state: u64,
    pub paused: bool,
    pub flags: BTreeSet<String>,
    pub dialogue_phases: BTreeMap<String, i32>,
    /// The carried slots in order (`GameState.inventoryItemIds`), the
    /// campaign's one inventory owner. Not a count map: the record stores
    /// the order because the order is the state.
    pub inventory: Vec<items::InventoryItem>,
    /// Next stable carried-occurrence identity. Old saves omit it and are
    /// repaired from the maximum migrated ID during restore.
    #[serde(default)]
    pub next_inventory_item_id: u32,
    /// The five-slot quest tail (`GameState.questItemIds`).
    #[serde(default)]
    pub quest_items: Vec<items::ItemId>,
    /// Signed 32-bit modern balance. The JSON save keeps values above the
    /// retail Java `short` ceiling without narrowing.
    pub money: i32,
    pub attributes: BTreeMap<String, i32>,
    pub entity_triggers: BTreeMap<String, String>,
    pub unlocked_locations: BTreeSet<String>,
    pub closed_locations: BTreeSet<String>,
    pub repeatable_locations: BTreeSet<String>,
    pub pending_travel_location: Option<String>,
    /// **Accepted port addition.** The ambush the player is standing in:
    /// standalone map, roster, and reward. `None` on the open road.
    #[serde(default)]
    pub pending_encounter: Option<encounter::Encounter>,
    pub ending_triggered: bool,
    /// The loaded level and its faithful gameplay state, when a level world
    /// is active.
    pub level: Option<LevelId>,
    pub gameplay: Option<GameplayState>,
    /// **Accepted port addition.** How many hostile-speaker conversions the
    /// loaded level world carries; a resident scene compares its own staged
    /// count to know it must rebuild in place. Zero — every recovered
    /// campaign — is omitted from the wire entirely, so recovered saves and
    /// oracle snapshots are byte-identical to before the field existed.
    #[serde(default, skip_serializing_if = "usize_is_zero")]
    pub hostile_conversions: usize,
    pub entities: Vec<EntitySnapshot>,
    pub active_dialogue: Option<DialogueView>,
}

fn usize_is_zero(value: &usize) -> bool {
    *value == 0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveGame {
    pub snapshot: GameSnapshot,
}

impl SaveGame {
    pub fn to_bytes(&self) -> Result<Vec<u8>, EngineError> {
        serde_json::to_vec(self).map_err(|error| EngineError::Save(error.to_string()))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EngineError> {
        serde_json::from_slice(bytes).map_err(|error| EngineError::Save(error.to_string()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InspectionCamera {
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
    pub free_flight: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InspectionSection {
    pub index: usize,
    pub default_camera: InspectionCamera,
    pub viewpoints: BTreeMap<usize, InspectionCamera>,
    /// The recovered camera a visitor entering this room *without* coming
    /// through a portal lands on: a room picked from a selector, or named by a
    /// URL that carries no viewpoint of its own.
    ///
    /// The game has no such entry -- it only ever arrives through a
    /// connection, at that connection's destination viewpoint -- so the choice
    /// is a museum one, and the honest options are all recovered cameras. This
    /// is the level's initial viewpoint for the level's initial room, and each
    /// other room's first recovered viewpoint. `None` only where a room
    /// recovered no viewpoints at all, and there
    /// [`InspectionRuntime::enter_section`] falls back to framing its bounds.
    pub entry_viewpoint: Option<usize>,
}

impl InspectionSection {
    /// Fills in [`InspectionSection::entry_viewpoint`] from the recovered
    /// data, and is the only place that rule is written down.
    ///
    /// `level_initial_viewpoint` is the level header's initial viewpoint, and
    /// is passed only for the level's initial room; every other room takes its
    /// own first recovered viewpoint. A room that recovered no viewpoints
    /// keeps `None`.
    pub fn with_recovered_entry(mut self, level_initial_viewpoint: Option<usize>) -> Self {
        self.entry_viewpoint = level_initial_viewpoint
            .filter(|viewpoint| self.viewpoints.contains_key(viewpoint))
            .or_else(|| self.viewpoints.keys().copied().next());
        self
    }
}

/// Shared mutable state for every level-inspection host.
///
/// Renderers may keep projection-specific data such as an orbit target or clip
/// planes, but section/viewpoint selection, the canonical camera pose, and the
/// animation clock live here. This prevents the museum, editor, and native host
/// from growing independent navigation state machines.
#[derive(Debug, Clone, PartialEq)]
pub struct InspectionRuntime {
    sections: BTreeMap<usize, InspectionSection>,
    section_index: usize,
    viewpoint_index: Option<usize>,
    camera: InspectionCamera,
    animation_time_milliseconds: f32,
}

impl InspectionRuntime {
    pub fn new(
        sections: impl IntoIterator<Item = InspectionSection>,
        initial_section: usize,
        initial_viewpoint: Option<usize>,
    ) -> Result<Self, InspectionRuntimeError> {
        let mut indexed = BTreeMap::new();
        for section in sections {
            let index = section.index;
            if indexed.insert(index, section).is_some() {
                return Err(InspectionRuntimeError::DuplicateSection(index));
            }
        }
        let initial_camera = indexed
            .get(&initial_section)
            .ok_or(InspectionRuntimeError::MissingSection(initial_section))?
            .default_camera;
        let mut runtime = Self {
            sections: indexed,
            section_index: initial_section,
            viewpoint_index: None,
            camera: initial_camera,
            animation_time_milliseconds: 0.0,
        };
        if let Some(viewpoint) = initial_viewpoint {
            runtime.enter_viewpoint(initial_section, viewpoint)?;
        }
        Ok(runtime)
    }

    /// Enters a room the way a visitor picks one: at its recovered entry
    /// viewpoint, falling back to framing its bounds only where the room
    /// recovered no viewpoint at all. Returns the viewpoint entered, so the
    /// caller can put it in a URL and get the same camera back.
    ///
    /// This is what makes arriving by selector and arriving by link the same
    /// arrival. They used to differ: a selector called `select_section` and
    /// framed the room's bounding box -- a camera the game never had -- while
    /// a link entered the recovered pose.
    pub fn enter_section(
        &mut self,
        section_index: usize,
    ) -> Result<Option<usize>, InspectionRuntimeError> {
        let entry = self
            .sections
            .get(&section_index)
            .ok_or(InspectionRuntimeError::MissingSection(section_index))?
            .entry_viewpoint;
        match entry {
            Some(viewpoint) => {
                self.enter_viewpoint(section_index, viewpoint)?;
                Ok(Some(viewpoint))
            }
            None => {
                self.select_section(section_index, true)?;
                Ok(None)
            }
        }
    }

    pub fn select_section(
        &mut self,
        section_index: usize,
        reset_camera: bool,
    ) -> Result<(), InspectionRuntimeError> {
        let section = self
            .sections
            .get(&section_index)
            .ok_or(InspectionRuntimeError::MissingSection(section_index))?;
        self.section_index = section_index;
        self.viewpoint_index = None;
        if reset_camera {
            self.camera = section.default_camera;
        }
        Ok(())
    }

    pub fn enter_viewpoint(
        &mut self,
        section_index: usize,
        viewpoint_index: usize,
    ) -> Result<(), InspectionRuntimeError> {
        let section = self
            .sections
            .get(&section_index)
            .ok_or(InspectionRuntimeError::MissingSection(section_index))?;
        let camera = section.viewpoints.get(&viewpoint_index).copied().ok_or(
            InspectionRuntimeError::MissingViewpoint {
                section: section_index,
                viewpoint: viewpoint_index,
            },
        )?;
        self.section_index = section_index;
        self.viewpoint_index = Some(viewpoint_index);
        self.camera = camera;
        Ok(())
    }

    pub fn set_free_camera(&mut self, camera: InspectionCamera) {
        self.viewpoint_index = None;
        self.camera = InspectionCamera {
            free_flight: true,
            ..camera
        };
    }

    /// Updates the renderer-derived pose while retaining the route viewpoint
    /// that placed the visitor in this room. Orbit target and clip-plane state
    /// remain renderer concerns; this is the shared canonical position/look.
    pub fn update_camera(&mut self, camera: InspectionCamera) {
        self.camera = camera;
    }

    pub fn set_animation_time(&mut self, milliseconds: f32) {
        self.animation_time_milliseconds = milliseconds.max(0.0);
    }

    pub fn advance_animation(&mut self, elapsed_milliseconds: f32) {
        self.set_animation_time(self.animation_time_milliseconds + elapsed_milliseconds.max(0.0));
    }

    pub fn section_index(&self) -> usize {
        self.section_index
    }

    pub fn viewpoint_index(&self) -> Option<usize> {
        self.viewpoint_index
    }

    pub fn camera(&self) -> InspectionCamera {
        self.camera
    }

    pub fn animation_time_milliseconds(&self) -> f32 {
        self.animation_time_milliseconds
    }

    pub fn section_count(&self) -> usize {
        self.sections.len()
    }

    pub fn viewpoint_count(&self, section_index: usize) -> Option<usize> {
        self.sections
            .get(&section_index)
            .map(|section| section.viewpoints.len())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectionRuntimeError {
    DuplicateSection(usize),
    MissingSection(usize),
    MissingViewpoint { section: usize, viewpoint: usize },
}

impl fmt::Display for InspectionRuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSection(section) => {
                write!(formatter, "inspection section {section} is duplicated")
            }
            Self::MissingSection(section) => {
                write!(formatter, "inspection section {section} is absent")
            }
            Self::MissingViewpoint { section, viewpoint } => write!(
                formatter,
                "inspection section {section} viewpoint {viewpoint} is absent"
            ),
        }
    }
}

impl std::error::Error for InspectionRuntimeError {}

pub struct InspectionSession {
    content: Arc<ContentDatabase>,
    /// The one shared level construction, consumed read-only: inspection
    /// disables AI, combat, campaign mutation, and gameplay transitions.
    world: LevelWorld,
    runtime: InspectionRuntime,
}

impl InspectionSession {
    pub fn open_level(
        content: Arc<ContentDatabase>,
        level_id: &LevelId,
    ) -> Result<Self, EngineError> {
        let world = LevelWorld::build(&content, level_id)?;
        let runtime = InspectionRuntime::new(
            world.inspection_sections().iter().cloned(),
            world.initial_section_index(),
            world.initial_viewpoint_index(),
        )
        .map_err(|error| match error {
            InspectionRuntimeError::MissingSection(section) => EngineError::MissingSection {
                level: level_id.clone(),
                section,
            },
            InspectionRuntimeError::MissingViewpoint { section, viewpoint } => {
                EngineError::MissingViewpoint {
                    level: level_id.clone(),
                    section,
                    viewpoint,
                }
            }
            InspectionRuntimeError::DuplicateSection(section) => EngineError::MissingSection {
                level: level_id.clone(),
                section,
            },
        })?;
        Ok(Self {
            content,
            world,
            runtime,
        })
    }

    pub fn content(&self) -> &ContentDatabase {
        &self.content
    }

    pub fn level_map(&self) -> &LevelMap {
        self.world.map()
    }

    /// The shared construction this read-only session consumes.
    pub fn level_world(&self) -> &LevelWorld {
        &self.world
    }

    /// Enters a room at its recovered entry viewpoint, framing its bounds only
    /// where it recovered none; returns the viewpoint entered.
    pub fn enter_section(&mut self, section_index: usize) -> Result<Option<usize>, EngineError> {
        self.runtime
            .enter_section(section_index)
            .map_err(|_| EngineError::MissingSection {
                level: self.world.level_id().clone(),
                section: section_index,
            })
    }

    pub fn select_section(
        &mut self,
        section_index: usize,
        reset_camera: bool,
    ) -> Result<(), EngineError> {
        self.runtime
            .select_section(section_index, reset_camera)
            .map_err(|_| EngineError::MissingSection {
                level: self.world.level_id().clone(),
                section: section_index,
            })
    }

    pub fn enter_viewpoint(
        &mut self,
        section_index: usize,
        viewpoint_index: usize,
    ) -> Result<(), EngineError> {
        self.runtime
            .enter_viewpoint(section_index, viewpoint_index)
            .map_err(|error| match error {
                InspectionRuntimeError::MissingSection(_) => EngineError::MissingSection {
                    level: self.world.level_id().clone(),
                    section: section_index,
                },
                _ => EngineError::MissingViewpoint {
                    level: self.world.level_id().clone(),
                    section: section_index,
                    viewpoint: viewpoint_index,
                },
            })
    }

    pub fn set_free_camera(&mut self, camera: InspectionCamera) {
        self.runtime.set_free_camera(camera);
    }

    pub fn update_camera(&mut self, camera: InspectionCamera) {
        self.runtime.update_camera(camera);
    }

    pub fn set_animation_time(&mut self, milliseconds: f32) {
        self.runtime.set_animation_time(milliseconds);
    }

    pub fn advance_animation(&mut self, elapsed_milliseconds: f32) {
        self.runtime.advance_animation(elapsed_milliseconds);
    }

    pub fn section_index(&self) -> usize {
        self.runtime.section_index()
    }

    pub fn viewpoint_index(&self) -> Option<usize> {
        self.runtime.viewpoint_index()
    }

    pub fn camera(&self) -> InspectionCamera {
        self.runtime.camera()
    }

    pub fn animation_time_milliseconds(&self) -> f32 {
        self.runtime.animation_time_milliseconds()
    }

    pub fn snapshot(&self) -> InspectionSnapshot {
        let section_index = self.runtime.section_index();
        let section = &self.world.map().sections[section_index];
        InspectionSnapshot {
            content_fingerprint: self.content.fingerprint(),
            level: self.world.level_id().clone(),
            section_index,
            viewpoint_index: self.runtime.viewpoint_index(),
            section_count: self.world.map().sections.len(),
            instance_count: section.instances.len(),
            enemy_count: section.enemies.len(),
            camera: self.runtime.camera(),
            animation_time_milliseconds: self.runtime.animation_time_milliseconds(),
            background_color: section.background_color,
            ambient_light_color: section.ambient_light_color,
            ambient_light_intensity: section.ambient_light_intensity,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InspectionSnapshot {
    pub content_fingerprint: ContentFingerprint,
    pub level: LevelId,
    pub section_index: usize,
    pub viewpoint_index: Option<usize>,
    pub section_count: usize,
    pub instance_count: usize,
    pub enemy_count: usize,
    pub camera: InspectionCamera,
    pub animation_time_milliseconds: f32,
    pub background_color: u32,
    pub ambient_light_color: u32,
    pub ambient_light_intensity: f32,
}

pub trait Clock {
    fn now_milliseconds(&self) -> u64;
}

pub trait SaveStorage {
    type Error: std::error::Error + Send + Sync + 'static;

    fn load(&self, slot: &str) -> Result<Option<Vec<u8>>, Self::Error>;
    fn store(&mut self, slot: &str, bytes: &[u8]) -> Result<(), Self::Error>;
}

pub trait AudioOutput {
    fn submit(&mut self, command: &HostCommand);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    DuplicateEntity(EntityId),
    MissingLevel(LevelId),
    MissingDialogue(DialogueId),
    MissingSection {
        level: LevelId,
        section: usize,
    },
    MissingViewpoint {
        level: LevelId,
        section: usize,
        viewpoint: usize,
    },
    ContentMismatch {
        expected: ContentFingerprint,
        actual: ContentFingerprint,
    },
    Save(String),
    Dialogue(String),
    MissingText(TextKey),
    /// The content's authored data set failed engine-side conversion.
    Content(String),
}

impl fmt::Display for EngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateEntity(id) => write!(formatter, "entity {id} already exists"),
            Self::MissingLevel(id) => write!(formatter, "level {id} is absent"),
            Self::Content(message) => write!(formatter, "content definitions: {message}"),
            Self::MissingDialogue(id) => write!(formatter, "dialogue {id} is absent"),
            Self::MissingSection { level, section } => {
                write!(formatter, "level {level} has no section {section}")
            }
            Self::MissingViewpoint {
                level,
                section,
                viewpoint,
            } => write!(
                formatter,
                "level {level} section {section} has no viewpoint {viewpoint}"
            ),
            Self::ContentMismatch { expected, actual } => write!(
                formatter,
                "save belongs to content {actual}, current content is {expected}"
            ),
            Self::Save(message) => write!(formatter, "cannot read or write save: {message}"),
            Self::Dialogue(message) => formatter.write_str(message),
            Self::MissingText(key) => write!(formatter, "localization key {key} is absent"),
        }
    }
}

impl std::error::Error for EngineError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_l0_tutorial_departures_are_encounter_free() {
        let l0 = LevelId::new("levels/l0").unwrap();
        let l2 = LevelId::new("levels/l2").unwrap();
        let departure = TravelDeparture {
            origin_location: 0,
            origin_section: 0,
            destination_location: 1,
            start_position: None,
        };
        assert!(tutorial_departure_is_safe(Some(&l0), departure));
        let direct_departure = TravelDeparture {
            origin_section: 1,
            ..departure
        };
        assert!(tutorial_departure_is_safe(Some(&l0), direct_departure));
        assert!(!tutorial_departure_is_safe(
            Some(&l0),
            TravelDeparture {
                origin_location: 2,
                ..departure
            }
        ));
        assert!(!tutorial_departure_is_safe(Some(&l2), departure));
        assert!(!tutorial_departure_is_safe(
            Some(&l0),
            TravelDeparture {
                destination_location: 6,
                ..departure
            }
        ));
    }

    #[test]
    fn save_has_no_schema_version_field() {
        let save = SaveGame {
            snapshot: GameSnapshot {
                content_fingerprint: ContentFingerprint([7; 32]),
                now_milliseconds: 10,
                random_state: 1,
                paused: false,
                flags: BTreeSet::new(),
                dialogue_phases: BTreeMap::new(),
                inventory: Vec::new(),
                next_inventory_item_id: 1,
                quest_items: Vec::new(),
                money: 50_000,
                attributes: BTreeMap::new(),
                entity_triggers: BTreeMap::new(),
                unlocked_locations: BTreeSet::new(),
                closed_locations: BTreeSet::new(),
                repeatable_locations: BTreeSet::new(),
                pending_travel_location: None,
                pending_encounter: None,
                ending_triggered: false,
                level: None,
                gameplay: None,
                hostile_conversions: 0,
                entities: Vec::new(),
                active_dialogue: None,
            },
        };
        let text = String::from_utf8(save.to_bytes().unwrap()).unwrap();
        assert!(!text.contains("schema"));
        let decoded = SaveGame::from_bytes(text.as_bytes()).unwrap();
        assert_eq!(decoded.snapshot.money, 50_000);
        assert_eq!(decoded, save);
    }

    #[test]
    fn inspection_runtime_is_the_single_navigation_and_animation_owner() {
        let default_camera = InspectionCamera {
            position: [1.0, 2.0, 3.0],
            yaw_degrees: 15.0,
            pitch_degrees: 0.0,
            free_flight: false,
        };
        let viewpoint_camera = InspectionCamera {
            position: [4.0, 5.0, 6.0],
            yaw_degrees: 90.0,
            pitch_degrees: -5.0,
            free_flight: false,
        };
        let mut runtime = InspectionRuntime::new(
            [InspectionSection {
                index: 7,
                default_camera,
                viewpoints: BTreeMap::from([(3, viewpoint_camera)]),
                entry_viewpoint: None,
            }
            .with_recovered_entry(Some(3))],
            7,
            Some(3),
        )
        .unwrap();

        assert_eq!(runtime.section_index(), 7);
        assert_eq!(runtime.viewpoint_index(), Some(3));
        assert_eq!(runtime.camera(), viewpoint_camera);
        runtime.advance_animation(250.0);
        runtime.advance_animation(-10.0);
        assert_eq!(runtime.animation_time_milliseconds(), 250.0);

        // Picking the room by hand lands on its recovered entry viewpoint, not
        // on the framing default -- the same camera a link to it gives.
        assert_eq!(runtime.enter_section(7).unwrap(), Some(3));
        assert_eq!(runtime.viewpoint_index(), Some(3));
        assert_eq!(runtime.camera(), viewpoint_camera);

        let moved_camera = InspectionCamera {
            position: [8.0, 9.0, 10.0],
            free_flight: true,
            ..default_camera
        };
        runtime.select_section(7, false).unwrap();
        runtime.set_free_camera(moved_camera);
        assert_eq!(runtime.camera(), moved_camera);
        assert_eq!(runtime.viewpoint_index(), None);
        // Leaving and picking the room again returns the recovered camera.
        assert_eq!(runtime.enter_section(7).unwrap(), Some(3));
        assert_eq!(runtime.camera(), viewpoint_camera);
    }

    /// The recovered entry rule, and the one case that still frames bounds.
    #[test]
    fn a_room_without_a_recovered_viewpoint_falls_back_to_its_bounds() {
        let camera = |x: f32| InspectionCamera {
            position: [x, 0.0, 0.0],
            yaw_degrees: 0.0,
            pitch_degrees: 0.0,
            free_flight: false,
        };
        let section =
            |index: usize, viewpoints: BTreeMap<usize, InspectionCamera>| InspectionSection {
                index,
                default_camera: camera(-1.0),
                viewpoints,
                entry_viewpoint: None,
            };
        // The level's initial room takes the level's initial viewpoint even
        // when it is not that room's lowest.
        let initial = section(0, BTreeMap::from([(0, camera(1.0)), (1, camera(2.0))]))
            .with_recovered_entry(Some(1));
        assert_eq!(initial.entry_viewpoint, Some(1));
        // Every other room takes its own first recovered viewpoint.
        let ordinary = section(1, BTreeMap::from([(2, camera(3.0)), (1, camera(4.0))]))
            .with_recovered_entry(None);
        assert_eq!(ordinary.entry_viewpoint, Some(1));
        // A level header naming a viewpoint this room does not have cannot
        // invent one; the room's own first viewpoint wins.
        let mismatched =
            section(2, BTreeMap::from([(5, camera(5.0))])).with_recovered_entry(Some(9));
        assert_eq!(mismatched.entry_viewpoint, Some(5));
        // ...and a room with no recovered viewpoint keeps none.
        let viewpointless = section(3, BTreeMap::new()).with_recovered_entry(Some(0));
        assert_eq!(viewpointless.entry_viewpoint, None);

        let mut runtime =
            InspectionRuntime::new([initial, ordinary, mismatched, viewpointless], 0, None)
                .unwrap();
        assert_eq!(runtime.enter_section(1).unwrap(), Some(1));
        assert_eq!(runtime.camera(), camera(4.0));
        // The only bounds-framing case left: no recovered viewpoint to enter.
        assert_eq!(runtime.enter_section(3).unwrap(), None);
        assert_eq!(runtime.viewpoint_index(), None);
        assert_eq!(runtime.camera(), camera(-1.0));
        assert!(runtime.enter_section(9).is_err());
    }
}
