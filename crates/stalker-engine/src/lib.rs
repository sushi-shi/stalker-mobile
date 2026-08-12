//! Platform-neutral modern game and museum runtime.
//!
//! ECS is an implementation detail. Public callers exchange stable content
//! IDs, commands, events, and immutable snapshots; no `bevy_ecs::Entity`
//! escapes this crate.

mod dialogue;

pub use dialogue::{
    DialogueContext, DialogueMachine, DialogueRuntimeError, DialogueView, VisibleChoice,
};

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};
use stalker_content::{
    ContentDatabase, ContentFingerprint, DialogueId, EntityId, LevelId, TextKey,
};
use stalker_scene::{LevelMap, LevelRuntimeProfile};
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum InputCommand {
    Move { right: f32, forward: f32 },
    Aim { yaw_delta: f32, pitch_delta: f32 },
    Fire,
    Activate,
    DialogueChoice { index: usize },
    Pause { paused: bool },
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
    Activated { entity: EntityId },
    Fired,
    Paused { paused: bool },
    DialogueAdvanced { choice: usize },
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
    inventory: BTreeMap<String, u32>,
    money: i32,
    attributes: BTreeMap<String, i32>,
    entity_triggers: BTreeMap<String, String>,
    unlocked_locations: BTreeSet<String>,
    closed_locations: BTreeSet<String>,
    pending_travel_location: Option<String>,
    ending_triggered: bool,
}

#[derive(Resource, Debug, Clone, Copy)]
struct RandomState(u64);

impl RandomState {
    #[allow(dead_code)]
    fn next_u32(&mut self) -> u32 {
        // Small deterministic generator. The seed and call sites are explicit,
        // so tests can compare behavior without platform entropy.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationStage {
    Input,
    Clock,
    Movement,
    Interaction,
    Combat,
    Cleanup,
    Extract,
}

pub const FAITHFUL_STAGE_ORDER: [SimulationStage; 7] = [
    SimulationStage::Input,
    SimulationStage::Clock,
    SimulationStage::Movement,
    SimulationStage::Interaction,
    SimulationStage::Combat,
    SimulationStage::Cleanup,
    SimulationStage::Extract,
];

#[derive(Debug, Clone)]
pub struct GameConfig {
    pub profile: BehaviorProfile,
    pub random_seed: u64,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            profile: BehaviorProfile::FaithfulN70,
            random_seed: 0x0053_5441_4c4b_4552,
        }
    }
}

pub struct GameSession {
    content: Arc<ContentDatabase>,
    profile: BehaviorProfile,
    world: World,
    dialogue: Option<DialogueMachine>,
    dialogue_context: DialogueContext,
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
        world.insert_resource(RandomState(config.random_seed.max(1)));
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
        Ok(Self {
            content,
            profile: config.profile,
            world,
            dialogue: None,
            dialogue_context: DialogueContext::default(),
        })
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
        self.sync_dialogue_context();
        Ok(())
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
            self.dialogue = None;
            true
        } else {
            false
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
        self.world.resource_mut::<PendingInput>().0 = commands.into_iter().collect();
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

        for stage in FAITHFUL_STAGE_ORDER {
            self.run_stage(stage)?;
        }
        let mut events = self.world.resource_mut::<PendingEvents>();
        Ok(FrameEvents {
            elapsed_milliseconds: elapsed,
            game: std::mem::take(&mut events.game),
            host: std::mem::take(&mut events.host),
        })
    }

    pub fn snapshot(&mut self) -> GameSnapshot {
        let campaign = self.world.resource::<CampaignState>().clone();
        let now_milliseconds = self.world.resource::<ClockState>().now_milliseconds;
        let random_state = self.world.resource::<RandomState>().0;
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
            inventory: campaign.inventory,
            money: campaign.money,
            attributes: campaign.attributes,
            entity_triggers: campaign.entity_triggers,
            unlocked_locations: campaign.unlocked_locations,
            closed_locations: campaign.closed_locations,
            pending_travel_location: campaign.pending_travel_location,
            ending_triggered: campaign.ending_triggered,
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
            .insert_resource(RandomState(snapshot.random_state.max(1)));
        self.dialogue_context = DialogueContext {
            flags: snapshot.flags.clone(),
            inventory: snapshot
                .inventory
                .iter()
                .map(|(id, count)| {
                    stalker_content::ItemId::new(id.clone())
                        .map(|id| (id, *count))
                        .map_err(|error| EngineError::Save(error.to_string()))
                })
                .collect::<Result<_, _>>()?,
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
            pending_travel_location: snapshot.pending_travel_location.clone(),
            ending_triggered: snapshot.ending_triggered,
            ..DialogueContext::default()
        };
        self.world.insert_resource(CampaignState {
            paused: snapshot.paused,
            flags: snapshot.flags,
            dialogue_phases: snapshot.dialogue_phases,
            inventory: snapshot.inventory,
            money: snapshot.money,
            attributes: snapshot.attributes,
            entity_triggers: snapshot.entity_triggers,
            unlocked_locations: snapshot.unlocked_locations,
            closed_locations: snapshot.closed_locations,
            pending_travel_location: snapshot.pending_travel_location,
            ending_triggered: snapshot.ending_triggered,
        });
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

    fn run_stage(&mut self, stage: SimulationStage) -> Result<(), EngineError> {
        match stage {
            SimulationStage::Input => self.input_stage()?,
            SimulationStage::Clock => {}
            SimulationStage::Movement => self.movement_stage(),
            SimulationStage::Interaction => self.interaction_stage(),
            SimulationStage::Combat => self.combat_stage(),
            SimulationStage::Cleanup => self.cleanup_stage(),
            SimulationStage::Extract => {}
        }
        Ok(())
    }

    fn input_stage(&mut self) -> Result<(), EngineError> {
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

    fn movement_stage(&mut self) {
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

    fn interaction_stage(&mut self) {}

    fn combat_stage(&mut self) {}

    fn cleanup_stage(&mut self) {
        let mut query = self.world.query::<(Entity, &Health)>();
        let dead: Vec<_> = query
            .iter(&self.world)
            .filter_map(|(entity, health)| (health.current <= 0).then_some(entity))
            .collect();
        for entity in dead {
            let _ = self.world.despawn(entity);
        }
    }

    fn entity_exists(&mut self, id: &EntityId) -> bool {
        let mut query = self.world.query::<&StableEntity>();
        query.iter(&self.world).any(|candidate| &candidate.0 == id)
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
        campaign.inventory = self
            .dialogue_context
            .inventory
            .iter()
            .map(|(id, count)| (id.as_str().to_owned(), *count))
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
    pub inventory: BTreeMap<String, u32>,
    pub money: i32,
    pub attributes: BTreeMap<String, i32>,
    pub entity_triggers: BTreeMap<String, String>,
    pub unlocked_locations: BTreeSet<String>,
    pub closed_locations: BTreeSet<String>,
    pub pending_travel_location: Option<String>,
    pub ending_triggered: bool,
    pub entities: Vec<EntitySnapshot>,
    pub active_dialogue: Option<DialogueView>,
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

    pub fn enter_section(&mut self, section_index: usize) -> Result<(), InspectionRuntimeError> {
        self.select_section(section_index, true)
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
    level_id: LevelId,
    level: Arc<LevelMap>,
    runtime: InspectionRuntime,
}

impl InspectionSession {
    pub fn open_level(
        content: Arc<ContentDatabase>,
        level_id: &LevelId,
    ) -> Result<Self, EngineError> {
        let imported = content
            .level(level_id)
            .ok_or_else(|| EngineError::MissingLevel(level_id.clone()))?;
        let level = Arc::clone(&imported.map);
        let initial_section = level.initial_section_index.unwrap_or(0);
        let sections = level.sections.iter().enumerate().map(|(index, section)| {
            let viewpoints = (0..section.viewpoints.len())
                .filter_map(|viewpoint_index| {
                    section
                        .viewpoint_camera_pose(LevelRuntimeProfile::M3g, viewpoint_index)
                        .map(|pose| {
                            (
                                viewpoint_index,
                                InspectionCamera {
                                    position: pose.position,
                                    yaw_degrees: pose.yaw_degrees,
                                    pitch_degrees: 0.0,
                                    free_flight: true,
                                },
                            )
                        })
                })
                .collect();
            InspectionSection {
                index,
                default_camera: InspectionCamera {
                    position: section.anchor,
                    yaw_degrees: section.heading_degrees,
                    pitch_degrees: 0.0,
                    free_flight: true,
                },
                viewpoints,
            }
        });
        let runtime =
            InspectionRuntime::new(sections, initial_section, level.initial_viewpoint_index)
                .map_err(|error| match error {
                    InspectionRuntimeError::MissingSection(section) => {
                        EngineError::MissingSection {
                            level: level_id.clone(),
                            section,
                        }
                    }
                    InspectionRuntimeError::MissingViewpoint { section, viewpoint } => {
                        EngineError::MissingViewpoint {
                            level: level_id.clone(),
                            section,
                            viewpoint,
                        }
                    }
                    InspectionRuntimeError::DuplicateSection(section) => {
                        EngineError::MissingSection {
                            level: level_id.clone(),
                            section,
                        }
                    }
                })?;
        Ok(Self {
            content,
            level_id: level_id.clone(),
            level,
            runtime,
        })
    }

    pub fn content(&self) -> &ContentDatabase {
        &self.content
    }

    pub fn level_map(&self) -> &LevelMap {
        &self.level
    }

    pub fn enter_section(&mut self, section_index: usize) -> Result<(), EngineError> {
        self.select_section(section_index, true)
    }

    pub fn select_section(
        &mut self,
        section_index: usize,
        reset_camera: bool,
    ) -> Result<(), EngineError> {
        self.runtime
            .select_section(section_index, reset_camera)
            .map_err(|_| EngineError::MissingSection {
                level: self.level_id.clone(),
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
                    level: self.level_id.clone(),
                    section: section_index,
                },
                _ => EngineError::MissingViewpoint {
                    level: self.level_id.clone(),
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
        let section = &self.level.sections[section_index];
        InspectionSnapshot {
            content_fingerprint: self.content.fingerprint(),
            level: self.level_id.clone(),
            section_index,
            viewpoint_index: self.runtime.viewpoint_index(),
            section_count: self.level.sections.len(),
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
}

impl fmt::Display for EngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateEntity(id) => write!(formatter, "entity {id} already exists"),
            Self::MissingLevel(id) => write!(formatter, "level {id} is absent"),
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

    // A full imported-content test lives in integration tests because the
    // repository corpus is intentionally ignored. Unit tests exercise ECS
    // behavior through a tiny database assembled by that test helper later.
    #[test]
    fn faithful_stage_order_is_explicit_and_stable() {
        assert_eq!(FAITHFUL_STAGE_ORDER[0], SimulationStage::Input);
        assert_eq!(FAITHFUL_STAGE_ORDER[6], SimulationStage::Extract);
        assert_eq!(FAITHFUL_STAGE_ORDER.len(), 7);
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
                inventory: BTreeMap::new(),
                money: 0,
                attributes: BTreeMap::new(),
                entity_triggers: BTreeMap::new(),
                unlocked_locations: BTreeSet::new(),
                closed_locations: BTreeSet::new(),
                pending_travel_location: None,
                ending_triggered: false,
                entities: Vec::new(),
                active_dialogue: None,
            },
        };
        let text = String::from_utf8(save.to_bytes().unwrap()).unwrap();
        assert!(!text.contains("schema"));
        assert_eq!(SaveGame::from_bytes(text.as_bytes()).unwrap(), save);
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
            }],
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

        runtime.enter_section(7).unwrap();
        assert_eq!(runtime.viewpoint_index(), None);
        assert_eq!(runtime.camera(), default_camera);

        let moved_camera = InspectionCamera {
            position: [8.0, 9.0, 10.0],
            free_flight: true,
            ..default_camera
        };
        runtime.select_section(7, false).unwrap();
        runtime.set_free_camera(moved_camera);
        assert_eq!(runtime.camera(), moved_camera);
        assert_eq!(runtime.viewpoint_index(), None);
    }
}
