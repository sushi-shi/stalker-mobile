use serde::{Deserialize, Serialize};
use stalker_content::{
    Action, Comparison, Condition, DialogueGraph, DialogueId, DialogueNode, EntityId, ItemId,
    LevelId, Speech, TextKey, Transition,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::Arc,
};

/// Mutable values visible to the dialogue condition/action vocabulary.
///
/// This is ordinary campaign state, not an ECS component. Keeping it explicit
/// makes dialogue traces deterministic and independently comparable with the
/// recovered Java behavior.
/// One inventory mutation a dialogue action performed on the raw counts, in
/// action order. The engine session replays these through the faithful
/// gameplay inventory — the weight gate, the slot order, and the recovered
/// deactivate-if-equipped removal — then clears the log. Contexts driven
/// without a gameplay world (unit tests, tooling) simply ignore it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogueItemOperation {
    Give(ItemId),
    Take(ItemId),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DialogueContext {
    pub flags: BTreeSet<String>,
    pub world_flags: BTreeSet<String>,
    pub inventory: BTreeMap<ItemId, u32>,
    /// See [`DialogueItemOperation`].
    pub item_operations: Vec<DialogueItemOperation>,
    pub dialogue_phases: BTreeMap<DialogueId, i32>,
    pub attributes: BTreeMap<String, i32>,
    pub current_level: Option<LevelId>,
    pub combat_started: bool,
    pub entity_triggers: BTreeMap<EntityId, String>,
    pub money: i32,
    /// Locations unlocked on the world map (`World.locationUnlocked`).
    pub unlocked_locations: BTreeSet<String>,
    /// Locations closed to travel (`World.locationClosed`).
    pub closed_locations: BTreeSet<String>,
    /// Locations that stay open after every visit (`World.locationRepeatable`)
    /// — the three camps, re-marked by `commitMapTravelSelection` on arrival.
    pub repeatable_locations: BTreeSet<String>,
    /// Location a dialogue asked the travel system to load next.
    pub pending_travel_location: Option<String>,
    /// Set when a dialogue triggered the campaign ending sequence.
    pub ending_triggered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleChoice {
    pub text: TextKey,
    pub target: EntityId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueView {
    pub dialogue: DialogueId,
    pub phase: String,
    pub node: EntityId,
    pub speech: Vec<Speech>,
    pub choices: Vec<VisibleChoice>,
    pub finished: bool,
}

/// Deterministic interpreter for the compiled, closed dialogue IR.
pub struct DialogueMachine {
    graph: Arc<DialogueGraph>,
    phase: String,
    node: EntityId,
    finished: bool,
    /// Actions of the phase's entry node, deferred to the first press: the
    /// original never fires effects at `beginDialogue` — a phase whose
    /// single line carries effects (Muzzle phase 2, Kobold phase 2) fires
    /// them on the dismissal press itself, and the campaign oracle compares
    /// the mid-conversation frames where the difference is observable.
    pending_entry: Vec<Action>,
}

impl DialogueMachine {
    pub fn start(
        graph: Arc<DialogueGraph>,
        phase: i32,
        context: &mut DialogueContext,
    ) -> Result<Self, DialogueRuntimeError> {
        let phase = phase.to_string();
        let node = graph
            .phases
            .get(&phase)
            .ok_or_else(|| DialogueRuntimeError::MissingPhase(phase.clone()))?
            .entry
            .clone();
        let mut machine = Self {
            graph,
            phase,
            node,
            finished: false,
            pending_entry: Vec::new(),
        };
        machine.enter_current(context, true)?;
        Ok(machine)
    }

    pub fn resume(
        graph: Arc<DialogueGraph>,
        state: &DialogueView,
    ) -> Result<Self, DialogueRuntimeError> {
        if graph.id != state.dialogue {
            return Err(DialogueRuntimeError::GraphMismatch);
        }
        if !graph
            .phases
            .get(&state.phase)
            .is_some_and(|phase| phase.nodes.contains_key(&state.node))
        {
            return Err(DialogueRuntimeError::MissingNode(state.node.clone()));
        }
        Ok(Self {
            graph,
            phase: state.phase.clone(),
            node: state.node.clone(),
            finished: state.finished,
            pending_entry: Vec::new(),
        })
    }

    pub fn view(&self, context: &DialogueContext) -> Result<DialogueView, DialogueRuntimeError> {
        let node = self.current_node()?;
        let choices = if self.finished {
            Vec::new()
        } else {
            node.choices
                .iter()
                .filter(|choice| {
                    choice
                        .condition
                        .as_ref()
                        .is_none_or(|condition| evaluate(condition, context))
                })
                .map(|choice| VisibleChoice {
                    text: choice.text.clone(),
                    target: choice.target.clone(),
                })
                .collect()
        };
        Ok(DialogueView {
            dialogue: self.graph.id.clone(),
            phase: self.phase.clone(),
            node: self.node.clone(),
            speech: node.speech.clone(),
            choices,
            finished: self.finished,
        })
    }

    pub fn choose(
        &mut self,
        visible_index: usize,
        context: &mut DialogueContext,
    ) -> Result<(), DialogueRuntimeError> {
        if self.finished {
            return Err(DialogueRuntimeError::Finished);
        }
        self.apply_pending_entry(context)?;
        let target = {
            let node = self.current_node()?;
            node.choices
                .iter()
                .filter(|choice| {
                    choice
                        .condition
                        .as_ref()
                        .is_none_or(|condition| evaluate(condition, context))
                })
                .nth(visible_index)
                .map(|choice| choice.target.clone())
                .ok_or(DialogueRuntimeError::MissingChoice(visible_index))?
        };
        self.node = target;
        self.enter_current(context, false)
    }

    /// Applies the entry actions deferred at `start`, in order. The session
    /// calls this on the dismissal press of a finished-at-open conversation;
    /// `choose` applies them before resolving the first choice.
    pub fn apply_pending_entry(
        &mut self,
        context: &mut DialogueContext,
    ) -> Result<(), DialogueRuntimeError> {
        for action in std::mem::take(&mut self.pending_entry) {
            apply(&action, context)?;
        }
        Ok(())
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    fn current_node(&self) -> Result<&DialogueNode, DialogueRuntimeError> {
        self.graph
            .phases
            .get(&self.phase)
            .and_then(|phase| phase.nodes.get(&self.node))
            .ok_or_else(|| DialogueRuntimeError::MissingNode(self.node.clone()))
    }

    fn enter_current(
        &mut self,
        context: &mut DialogueContext,
        defer_actions: bool,
    ) -> Result<(), DialogueRuntimeError> {
        // The compiler rejects unapproved closed cycles. The runtime bound
        // still turns corrupt or hand-built IR into an error instead of a hang.
        for _ in 0..1_024 {
            let (actions, transition, has_choices) = {
                let node = self.current_node()?;
                (
                    node.actions.clone(),
                    node.transition.clone(),
                    !node.choices.is_empty(),
                )
            };
            if defer_actions {
                self.pending_entry.extend(actions.iter().cloned());
            } else {
                for action in &actions {
                    apply(action, context)?;
                }
            }
            if has_choices {
                return Ok(());
            }
            match transition {
                Some(Transition::Goto { target }) => self.node = target,
                Some(Transition::End) => {
                    self.finished = true;
                    return Ok(());
                }
                None => return Err(DialogueRuntimeError::OpenNode(self.node.clone())),
            }
        }
        Err(DialogueRuntimeError::TransitionLimit)
    }
}

fn evaluate(condition: &Condition, context: &DialogueContext) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Flag { id } => context.flags.contains(id),
        Condition::WorldFlag { id } => context.world_flags.contains(id),
        Condition::HasItem { item } => context.inventory.get(item).copied().unwrap_or(0) > 0,
        Condition::DialoguePhase {
            dialogue,
            comparison,
            value,
        } => compare(
            context.dialogue_phases.get(dialogue).copied().unwrap_or(0),
            *comparison,
            *value,
        ),
        Condition::Attribute {
            id,
            comparison,
            value,
        } => compare(
            context.attributes.get(id).copied().unwrap_or(0),
            *comparison,
            *value,
        ),
        Condition::Money { comparison, value } => compare(context.money, *comparison, *value),
        Condition::Not { value } => !evaluate(value, context),
        Condition::All { values } => values.iter().all(|value| evaluate(value, context)),
        Condition::Any { values } => values.iter().any(|value| evaluate(value, context)),
    }
}

fn compare(left: i32, comparison: Comparison, right: i32) -> bool {
    match comparison {
        Comparison::Equal => left == right,
        Comparison::NotEqual => left != right,
        Comparison::Less => left < right,
        Comparison::LessOrEqual => left <= right,
        Comparison::Greater => left > right,
        Comparison::GreaterOrEqual => left >= right,
    }
}

fn apply(action: &Action, context: &mut DialogueContext) -> Result<(), DialogueRuntimeError> {
    match action {
        Action::SetFlag { id } => {
            context.flags.insert(id.clone());
        }
        Action::ClearFlag { id } => {
            context.flags.remove(id);
        }
        Action::GiveItem { item, count } => {
            let value = context.inventory.entry(item.clone()).or_default();
            *value = value
                .checked_add(*count)
                .ok_or(DialogueRuntimeError::CountOverflow)?;
            for _ in 0..*count {
                context
                    .item_operations
                    .push(DialogueItemOperation::Give(item.clone()));
            }
        }
        Action::TakeItem { item, count } => {
            let available = context.inventory.get(item).copied().unwrap_or(0);
            if available < *count {
                return Err(DialogueRuntimeError::InsufficientItem {
                    item: item.clone(),
                    requested: *count,
                    available,
                });
            }
            if available == *count {
                context.inventory.remove(item);
            } else {
                context.inventory.insert(item.clone(), available - count);
            }
            for _ in 0..*count {
                context
                    .item_operations
                    .push(DialogueItemOperation::Take(item.clone()));
            }
        }
        Action::SetDialoguePhase { dialogue, phase } => {
            context.dialogue_phases.insert(dialogue.clone(), *phase);
        }
        Action::Travel { level } => context.current_level = Some(level.clone()),
        Action::StartCombat => context.combat_started = true,
        Action::SetEntityTrigger { entity, trigger } => {
            context
                .entity_triggers
                .insert(entity.clone(), trigger.clone());
        }
        Action::RewardMoney { amount } => context.money = context.money.wrapping_add(*amount),
        Action::AdjustAttribute { id, delta } => {
            let value = context.attributes.entry(id.clone()).or_default();
            *value = value.wrapping_add(*delta);
        }
        Action::UnlockLocation { location } => {
            context.unlocked_locations.insert(location.clone());
        }
        Action::CloseLocation { location } => {
            context.closed_locations.insert(location.clone());
        }
        Action::TravelToLocation { location } => {
            context.pending_travel_location = Some(location.clone());
        }
        Action::TriggerEnding => context.ending_triggered = true,
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogueRuntimeError {
    MissingPhase(String),
    MissingNode(EntityId),
    MissingChoice(usize),
    OpenNode(EntityId),
    Finished,
    CountOverflow,
    InsufficientItem {
        item: ItemId,
        requested: u32,
        available: u32,
    },
    TransitionLimit,
    GraphMismatch,
}

impl fmt::Display for DialogueRuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPhase(phase) => write!(formatter, "dialogue phase {phase} is absent"),
            Self::MissingNode(node) => write!(formatter, "dialogue node {node} is absent"),
            Self::MissingChoice(index) => {
                write!(formatter, "visible dialogue choice {index} is absent")
            }
            Self::OpenNode(node) => write!(formatter, "dialogue node {node} has no exit"),
            Self::Finished => formatter.write_str("dialogue has already ended"),
            Self::CountOverflow => formatter.write_str("dialogue item count overflowed"),
            Self::InsufficientItem {
                item,
                requested,
                available,
            } => write!(
                formatter,
                "dialogue tried to take {requested} of {item}, but only {available} are present"
            ),
            Self::TransitionLimit => {
                formatter.write_str("dialogue automatic transition limit exceeded")
            }
            Self::GraphMismatch => formatter.write_str("dialogue state belongs to another graph"),
        }
    }
}

impl std::error::Error for DialogueRuntimeError {}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_content::compile_dialogue;

    #[test]
    fn conditions_filter_choices_and_actions_mutate_campaign_state() {
        let source = r#"
            dialogue botanik {
              phase 0 {
                node start {
                  choice help -> helped when attribute reputation >= 5;
                  choice leave -> left;
                }
                node helped {
                  do give_item first-aid 2;
                  do set_flag helped-botanik;
                  do reward_money 40;
                  say botanik thanks;
                  end;
                }
                node left { end; }
              }
            }
        "#;
        let graph = Arc::new(compile_dialogue(source, None).unwrap());
        let mut context = DialogueContext::default();
        let mut machine = DialogueMachine::start(Arc::clone(&graph), 0, &mut context).unwrap();
        assert_eq!(machine.view(&context).unwrap().choices.len(), 1);

        context.attributes.insert("reputation".into(), 5);
        assert_eq!(machine.view(&context).unwrap().choices.len(), 2);
        machine.choose(0, &mut context).unwrap();
        assert!(machine.view(&context).unwrap().finished);
        assert_eq!(context.inventory[&ItemId::new("first-aid").unwrap()], 2);
        assert!(context.flags.contains("helped-botanik"));
        assert_eq!(context.money, 40);
    }

    #[test]
    fn money_conditions_gate_choices_and_campaign_actions_mutate_context() {
        let source = r#"
            dialogue gutalin-like {
              phase 0 {
                node start {
                  choice train -> trained when money >= 600;
                  choice train -> start when money < 600;
                  choice leave -> left;
                }
                node trained {
                  do reward_money -600;
                  do adjust_attribute player-level 1;
                  do unlock_location find-battery;
                  do close_location find-battery;
                  do travel_to_location location-16;
                  do trigger_ending;
                  end;
                }
                node left { end; }
              }
            }
        "#;
        let graph = Arc::new(compile_dialogue(source, None).unwrap());
        let mut context = DialogueContext::default();
        let mut machine = DialogueMachine::start(Arc::clone(&graph), 0, &mut context).unwrap();

        // Below the threshold the pay choice self-loops instead of firing.
        let view = machine.view(&context).unwrap();
        assert_eq!(view.choices.len(), 2);
        machine.choose(0, &mut context).unwrap();
        assert!(!machine.is_finished());
        assert_eq!(context.money, 0);

        context.money = 600;
        machine.choose(0, &mut context).unwrap();
        assert!(machine.is_finished());
        assert_eq!(context.money, 0);
        assert_eq!(context.attributes["player-level"], 1);
        assert!(context.unlocked_locations.contains("find-battery"));
        assert!(context.closed_locations.contains("find-battery"));
        assert_eq!(
            context.pending_travel_location.as_deref(),
            Some("location-16")
        );
        assert!(context.ending_triggered);
    }
}
