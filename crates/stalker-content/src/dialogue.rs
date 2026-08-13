use crate::{Diagnostic, DialogueId, EntityId, ItemId, LocalizationRegistry, SourceSpan, TextKey};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Condition {
    True,
    False,
    Flag {
        id: String,
    },
    WorldFlag {
        id: String,
    },
    HasItem {
        item: ItemId,
    },
    DialoguePhase {
        dialogue: DialogueId,
        comparison: Comparison,
        value: i32,
    },
    Attribute {
        id: String,
        comparison: Comparison,
        value: i32,
    },
    /// Player money comparison (`GameState.moneyBalance` gates in N70
    /// dialogues, e.g. Parent's 500 and Gutalin's 600 checks).
    Money {
        comparison: Comparison,
        value: i32,
    },
    Not {
        value: Box<Condition>,
    },
    All {
        values: Vec<Condition>,
    },
    Any {
        values: Vec<Condition>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Action {
    SetFlag {
        id: String,
    },
    ClearFlag {
        id: String,
    },
    GiveItem {
        item: ItemId,
        count: u32,
    },
    TakeItem {
        item: ItemId,
        count: u32,
    },
    SetDialoguePhase {
        dialogue: DialogueId,
        phase: i32,
    },
    Travel {
        level: crate::LevelId,
    },
    StartCombat,
    SetEntityTrigger {
        entity: EntityId,
        trigger: String,
    },
    RewardMoney {
        amount: i32,
    },
    /// Adds a signed delta to a named campaign attribute such as
    /// `experience` or `player-level` (N70 quest XP and Gutalin's training).
    AdjustAttribute {
        id: String,
        delta: i32,
    },
    /// `GameState.unlockMapLocation(id)` equivalent for one named location.
    /// The recovered helper also raises the map flag; N70 dialogue sources
    /// pair this action with `set_flag map-available` explicitly so the flag
    /// keeps a single owner.
    UnlockLocation {
        location: String,
    },
    /// `World.locationClosed[id] = true` for one named location.
    CloseLocation {
        location: String,
    },
    /// Requests map travel to a named location; the travel system applies
    /// its own closed/repeatable bookkeeping (Kobold's finale jump).
    TravelToLocation {
        location: String,
    },
    /// Triggers the campaign ending sequence (Ghost's final node).
    TriggerEnding,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speech {
    pub speaker: EntityId,
    pub text: TextKey,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueChoice {
    pub text: TextKey,
    pub target: EntityId,
    pub condition: Option<Condition>,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Transition {
    Goto { target: EntityId },
    End,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueNode {
    pub id: EntityId,
    pub speech: Vec<Speech>,
    pub choices: Vec<DialogueChoice>,
    pub actions: Vec<Action>,
    pub transition: Option<Transition>,
    pub allow_cycle: bool,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialoguePhase {
    pub id: String,
    pub entry: EntityId,
    pub nodes: BTreeMap<EntityId, DialogueNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueGraph {
    pub id: DialogueId,
    pub phases: BTreeMap<String, DialoguePhase>,
}

impl DialogueGraph {
    /// Stable Graphviz output for review and source-control diffs.
    pub fn to_dot(&self) -> String {
        let mut output = format!("digraph {} {{\n", self.id.as_str().replace('-', "_"));
        for (phase_id, phase) in &self.phases {
            output.push_str(&format!("  subgraph cluster_{} {{\n", safe_dot(phase_id)));
            output.push_str(&format!("    label=\"phase {phase_id}\";\n"));
            for node in phase.nodes.values() {
                let name = dot_node(phase_id, &node.id);
                let shape = if matches!(node.transition, Some(Transition::End)) {
                    "doublecircle"
                } else {
                    "box"
                };
                output.push_str(&format!(
                    "    {name} [label=\"{}\", shape={shape}];\n",
                    node.id
                ));
                for choice in &node.choices {
                    output.push_str(&format!(
                        "    {name} -> {} [label=\"{}\"];\n",
                        dot_node(phase_id, &choice.target),
                        choice.text
                    ));
                }
                if let Some(Transition::Goto { target }) = &node.transition {
                    output.push_str(&format!("    {name} -> {};\n", dot_node(phase_id, target)));
                }
            }
            output.push_str("  }\n");
        }
        output.push_str("}\n");
        output
    }
}

fn safe_dot(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect()
}

fn dot_node(phase: &str, node: &EntityId) -> String {
    format!("{}_{}", safe_dot(phase), safe_dot(node.as_str()))
}

/// Compiles one dialogue source file into typed runtime IR.
pub fn compile_dialogue(
    source: &str,
    localization: Option<&LocalizationRegistry>,
) -> Result<DialogueGraph, DialogueCompileError> {
    let tokens = Lexer::new(source).lex()?;
    let graph = Parser::new(tokens).parse()?;
    let diagnostics = validate(&graph, localization);
    if diagnostics.is_empty() {
        Ok(graph)
    } else {
        Err(DialogueCompileError { diagnostics })
    }
}

fn validate(graph: &DialogueGraph, localization: Option<&LocalizationRegistry>) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for (phase_id, phase) in &graph.phases {
        let mut reachable = BTreeSet::new();
        let mut queue = VecDeque::from([phase.entry.clone()]);
        while let Some(node_id) = queue.pop_front() {
            if !reachable.insert(node_id.clone()) {
                continue;
            }
            let Some(node) = phase.nodes.get(&node_id) else {
                continue;
            };
            for target in node_targets(node) {
                if !phase.nodes.contains_key(target) {
                    diagnostics.push(
                        Diagnostic::new(
                            "dialogue.missing-target",
                            format!(
                                "dialogue {} phase {phase_id} node {} targets absent node {target}",
                                graph.id, node.id
                            ),
                        )
                        .at(node.span),
                    );
                } else {
                    queue.push_back(target.clone());
                }
            }
        }
        for node in phase.nodes.values() {
            if !reachable.contains(&node.id) {
                diagnostics.push(
                    Diagnostic::new(
                        "dialogue.unreachable",
                        format!(
                            "dialogue {} phase {phase_id} node {} is unreachable",
                            graph.id, node.id
                        ),
                    )
                    .at(node.span),
                );
            }
            if node.choices.is_empty() && node.transition.is_none() {
                diagnostics.push(
                    Diagnostic::new(
                        "dialogue.open-node",
                        format!("node {} has no choice, goto, or end", node.id),
                    )
                    .at(node.span),
                );
            }
            if !node.choices.is_empty() && node.transition.is_some() {
                diagnostics.push(
                    Diagnostic::new(
                        "dialogue.ambiguous-exit",
                        format!("node {} combines choices with goto/end", node.id),
                    )
                    .at(node.span),
                );
            }
            if let Some(registry) = localization {
                for speech in &node.speech {
                    if !registry.contains(&speech.text) {
                        diagnostics.push(
                            Diagnostic::new(
                                "dialogue.text-key",
                                format!("say references unregistered key {}", speech.text),
                            )
                            .at(speech.span),
                        );
                    }
                }
                for choice in &node.choices {
                    if !registry.contains(&choice.text) {
                        diagnostics.push(
                            Diagnostic::new(
                                "dialogue.text-key",
                                format!("choice references unregistered key {}", choice.text),
                            )
                            .at(choice.span),
                        );
                    }
                }
            }
        }

        // A node is safe when it is terminal, explicitly declares an intended
        // loop, or can reach a safe node. This catches accidental closed SCCs.
        let mut can_exit: BTreeSet<EntityId> = phase
            .nodes
            .values()
            .filter(|node| matches!(node.transition, Some(Transition::End)) || node.allow_cycle)
            .map(|node| node.id.clone())
            .collect();
        loop {
            let before = can_exit.len();
            for node in phase.nodes.values() {
                if node_targets(node).any(|target| can_exit.contains(target)) {
                    can_exit.insert(node.id.clone());
                }
            }
            if before == can_exit.len() {
                break;
            }
        }
        for node_id in reachable {
            if phase.nodes.contains_key(&node_id) && !can_exit.contains(&node_id) {
                let node = &phase.nodes[&node_id];
                diagnostics.push(
                    Diagnostic::new(
                        "dialogue.closed-cycle",
                        format!(
                            "node {} cannot reach end; write allow_cycle only for an intentional loop",
                            node.id
                        ),
                    )
                    .at(node.span),
                );
            }
        }
    }
    diagnostics
}

fn node_targets(node: &DialogueNode) -> impl Iterator<Item = &EntityId> {
    node.choices
        .iter()
        .map(|choice| &choice.target)
        .chain(
            node.transition
                .iter()
                .filter_map(|transition| match transition {
                    Transition::Goto { target } => Some(target),
                    Transition::End => None,
                }),
        )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueCompileError {
    pub diagnostics: Vec<Diagnostic>,
}

impl fmt::Display for DialogueCompileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index != 0 {
                formatter.write_str("; ")?;
            }
            diagnostic.fmt(formatter)?;
        }
        Ok(())
    }
}

impl std::error::Error for DialogueCompileError {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    kind: TokenKind,
    span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Word(String),
    Number(i32),
    LeftBrace,
    RightBrace,
    LeftParen,
    RightParen,
    Semicolon,
    Arrow,
    Compare(Comparison),
}

struct Lexer<'a> {
    source: &'a str,
    index: usize,
    line: usize,
    column: usize,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            index: 0,
            line: 1,
            column: 1,
        }
    }

    fn lex(mut self) -> Result<Vec<Token>, DialogueCompileError> {
        let mut tokens = Vec::new();
        while self.index < self.source.len() {
            let byte = self.source.as_bytes()[self.index];
            if byte.is_ascii_whitespace() {
                self.bump(byte);
                continue;
            }
            if byte == b'#' {
                while self.index < self.source.len() {
                    let byte = self.source.as_bytes()[self.index];
                    self.bump(byte);
                    if byte == b'\n' {
                        break;
                    }
                }
                continue;
            }
            let start = self.span_start();
            let kind = match byte {
                b'{' => {
                    self.bump(byte);
                    TokenKind::LeftBrace
                }
                b'}' => {
                    self.bump(byte);
                    TokenKind::RightBrace
                }
                b'(' => {
                    self.bump(byte);
                    TokenKind::LeftParen
                }
                b')' => {
                    self.bump(byte);
                    TokenKind::RightParen
                }
                b';' => {
                    self.bump(byte);
                    TokenKind::Semicolon
                }
                b'-' if self.peek(1) == Some(b'>') => {
                    self.bump(b'-');
                    self.bump(b'>');
                    TokenKind::Arrow
                }
                b'=' if self.peek(1) == Some(b'=') => {
                    self.bump(b'=');
                    self.bump(b'=');
                    TokenKind::Compare(Comparison::Equal)
                }
                b'!' if self.peek(1) == Some(b'=') => {
                    self.bump(b'!');
                    self.bump(b'=');
                    TokenKind::Compare(Comparison::NotEqual)
                }
                b'<' => {
                    self.bump(b'<');
                    if self.peek(0) == Some(b'=') {
                        self.bump(b'=');
                        TokenKind::Compare(Comparison::LessOrEqual)
                    } else {
                        TokenKind::Compare(Comparison::Less)
                    }
                }
                b'>' => {
                    self.bump(b'>');
                    if self.peek(0) == Some(b'=') {
                        self.bump(b'=');
                        TokenKind::Compare(Comparison::GreaterOrEqual)
                    } else {
                        TokenKind::Compare(Comparison::Greater)
                    }
                }
                b'-' | b'0'..=b'9'
                    if byte.is_ascii_digit()
                        || self.peek(1).is_some_and(|next| next.is_ascii_digit()) =>
                {
                    let value = self
                        .take_while(|candidate| candidate.is_ascii_digit() || candidate == b'-');
                    TokenKind::Number(value.parse().map_err(|_| DialogueCompileError {
                        diagnostics: vec![Diagnostic::new(
                                "dialogue.number",
                                format!("invalid number {value}"),
                            )
                            .at(start)],
                    })?)
                }
                _ if word_byte(byte) => TokenKind::Word(self.take_while(word_byte).to_owned()),
                _ => {
                    return Err(DialogueCompileError {
                        diagnostics: vec![Diagnostic::new(
                            "dialogue.character",
                            format!("unexpected character {:?}", byte as char),
                        )
                        .at(start)],
                    });
                }
            };
            tokens.push(Token {
                kind,
                span: SourceSpan {
                    end: self.index,
                    ..start
                },
            });
        }
        Ok(tokens)
    }

    fn span_start(&self) -> SourceSpan {
        SourceSpan {
            start: self.index,
            end: self.index,
            line: self.line,
            column: self.column,
        }
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.source.as_bytes().get(self.index + offset).copied()
    }

    fn bump(&mut self, byte: u8) {
        self.index += 1;
        if byte == b'\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
    }

    fn take_while(&mut self, predicate: impl Fn(u8) -> bool) -> &'a str {
        let start = self.index;
        while self.index < self.source.len() && predicate(self.source.as_bytes()[self.index]) {
            let byte = self.source.as_bytes()[self.index];
            self.bump(byte);
        }
        &self.source[start..self.index]
    }
}

fn word_byte(byte: u8) -> bool {
    matches!(byte, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'/')
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, index: 0 }
    }

    fn parse(&mut self) -> Result<DialogueGraph, DialogueCompileError> {
        self.keyword("dialogue")?;
        let id = DialogueId::new(self.word()?.0).map_err(|error| self.error_here(error))?;
        self.punctuation(TokenKind::LeftBrace)?;
        let mut phases = BTreeMap::new();
        while !self.at(&TokenKind::RightBrace) {
            let phase = self.phase()?;
            if phases.insert(phase.id.clone(), phase).is_some() {
                return Err(self.error_here("duplicate phase ID"));
            }
        }
        self.punctuation(TokenKind::RightBrace)?;
        if self.index != self.tokens.len() {
            return Err(self.error_here("tokens remain after dialogue block"));
        }
        if phases.is_empty() {
            return Err(self.error_here("dialogue has no phases"));
        }
        Ok(DialogueGraph { id, phases })
    }

    fn phase(&mut self) -> Result<DialoguePhase, DialogueCompileError> {
        self.keyword("phase")?;
        let id = match self.next() {
            Some(Token {
                kind: TokenKind::Word(value),
                ..
            }) => value,
            Some(Token {
                kind: TokenKind::Number(value),
                ..
            }) => value.to_string(),
            _ => return Err(self.error_here("expected phase ID")),
        };
        self.punctuation(TokenKind::LeftBrace)?;
        let mut nodes = BTreeMap::new();
        let mut entry = None;
        while !self.at(&TokenKind::RightBrace) {
            let node = self.node()?;
            entry.get_or_insert_with(|| node.id.clone());
            if nodes.insert(node.id.clone(), node).is_some() {
                return Err(self.error_here("duplicate node ID"));
            }
        }
        self.punctuation(TokenKind::RightBrace)?;
        let entry = entry.ok_or_else(|| self.error_here("phase has no nodes"))?;
        Ok(DialoguePhase { id, entry, nodes })
    }

    fn node(&mut self) -> Result<DialogueNode, DialogueCompileError> {
        self.keyword("node")?;
        let (raw_id, span) = self.word()?;
        let id = EntityId::new(raw_id).map_err(|error| self.error_at(error, span))?;
        self.punctuation(TokenKind::LeftBrace)?;
        let mut speech = Vec::new();
        let mut choices = Vec::new();
        let mut actions = Vec::new();
        let mut transition = None;
        let mut allow_cycle = false;
        while !self.at(&TokenKind::RightBrace) {
            let statement = self.peek_word().ok_or_else(|| {
                self.error_here("expected say, choice, do, goto, end, or allow_cycle")
            })?;
            match statement {
                "say" => {
                    let start = self.keyword("say")?;
                    let speaker = self.stable_id(EntityId::new, "speaker ID")?;
                    let text = self.stable_id(TextKey::new, "text key")?;
                    self.punctuation(TokenKind::Semicolon)?;
                    speech.push(Speech {
                        speaker,
                        text,
                        span: start,
                    });
                }
                "choice" => {
                    let start = self.keyword("choice")?;
                    let text = self.stable_id(TextKey::new, "text key")?;
                    self.punctuation(TokenKind::Arrow)?;
                    let target = self.stable_id(EntityId::new, "node ID")?;
                    let condition = if self.peek_word() == Some("when") {
                        self.keyword("when")?;
                        Some(self.condition()?)
                    } else {
                        None
                    };
                    self.punctuation(TokenKind::Semicolon)?;
                    choices.push(DialogueChoice {
                        text,
                        target,
                        condition,
                        span: start,
                    });
                }
                "do" => {
                    self.keyword("do")?;
                    actions.push(self.action()?);
                    self.punctuation(TokenKind::Semicolon)?;
                }
                "goto" => {
                    self.keyword("goto")?;
                    let target = self.stable_id(EntityId::new, "node ID")?;
                    self.set_transition(&mut transition, Transition::Goto { target })?;
                    self.punctuation(TokenKind::Semicolon)?;
                }
                "end" => {
                    self.keyword("end")?;
                    self.set_transition(&mut transition, Transition::End)?;
                    self.punctuation(TokenKind::Semicolon)?;
                }
                "allow_cycle" => {
                    self.keyword("allow_cycle")?;
                    allow_cycle = true;
                    self.punctuation(TokenKind::Semicolon)?;
                }
                _ => return Err(self.error_here(format!("unknown node statement {statement}"))),
            }
        }
        self.punctuation(TokenKind::RightBrace)?;
        Ok(DialogueNode {
            id,
            speech,
            choices,
            actions,
            transition,
            allow_cycle,
            span,
        })
    }

    fn set_transition(
        &self,
        slot: &mut Option<Transition>,
        transition: Transition,
    ) -> Result<(), DialogueCompileError> {
        if slot.replace(transition).is_some() {
            Err(self.error_here("node has more than one goto/end transition"))
        } else {
            Ok(())
        }
    }

    fn action(&mut self) -> Result<Action, DialogueCompileError> {
        match self.peek_word().unwrap_or("") {
            "set_flag" => {
                self.keyword("set_flag")?;
                Ok(Action::SetFlag { id: self.word()?.0 })
            }
            "clear_flag" => {
                self.keyword("clear_flag")?;
                Ok(Action::ClearFlag { id: self.word()?.0 })
            }
            "give_item" => {
                self.keyword("give_item")?;
                let item = self.stable_id(ItemId::new, "item ID")?;
                let count = self.optional_u32()?.unwrap_or(1);
                Ok(Action::GiveItem { item, count })
            }
            "take_item" => {
                self.keyword("take_item")?;
                let item = self.stable_id(ItemId::new, "item ID")?;
                let count = self.optional_u32()?.unwrap_or(1);
                Ok(Action::TakeItem { item, count })
            }
            "set_phase" => {
                self.keyword("set_phase")?;
                Ok(Action::SetDialoguePhase {
                    dialogue: self.stable_id(DialogueId::new, "dialogue ID")?,
                    phase: self.number()?,
                })
            }
            "travel" => {
                self.keyword("travel")?;
                Ok(Action::Travel {
                    level: self.stable_id(crate::LevelId::new, "level ID")?,
                })
            }
            "start_combat" => {
                self.keyword("start_combat")?;
                Ok(Action::StartCombat)
            }
            "set_entity_trigger" => {
                self.keyword("set_entity_trigger")?;
                Ok(Action::SetEntityTrigger {
                    entity: self.stable_id(EntityId::new, "entity ID")?,
                    trigger: self.word()?.0,
                })
            }
            "reward_money" => {
                self.keyword("reward_money")?;
                Ok(Action::RewardMoney {
                    amount: self.number()?,
                })
            }
            "adjust_attribute" => {
                self.keyword("adjust_attribute")?;
                Ok(Action::AdjustAttribute {
                    id: self.word()?.0,
                    delta: self.number()?,
                })
            }
            "unlock_location" => {
                self.keyword("unlock_location")?;
                Ok(Action::UnlockLocation {
                    location: self.word()?.0,
                })
            }
            "close_location" => {
                self.keyword("close_location")?;
                Ok(Action::CloseLocation {
                    location: self.word()?.0,
                })
            }
            "travel_to_location" => {
                self.keyword("travel_to_location")?;
                Ok(Action::TravelToLocation {
                    location: self.word()?.0,
                })
            }
            "trigger_ending" => {
                self.keyword("trigger_ending")?;
                Ok(Action::TriggerEnding)
            }
            value => Err(self.error_here(format!("unknown action {value}"))),
        }
    }

    fn condition(&mut self) -> Result<Condition, DialogueCompileError> {
        self.condition_or()
    }

    fn condition_or(&mut self) -> Result<Condition, DialogueCompileError> {
        let mut values = vec![self.condition_and()?];
        while self.peek_word() == Some("or") {
            self.keyword("or")?;
            values.push(self.condition_and()?);
        }
        Ok(if values.len() == 1 {
            values.pop().unwrap()
        } else {
            Condition::Any { values }
        })
    }

    fn condition_and(&mut self) -> Result<Condition, DialogueCompileError> {
        let mut values = vec![self.condition_not()?];
        while self.peek_word() == Some("and") {
            self.keyword("and")?;
            values.push(self.condition_not()?);
        }
        Ok(if values.len() == 1 {
            values.pop().unwrap()
        } else {
            Condition::All { values }
        })
    }

    fn condition_not(&mut self) -> Result<Condition, DialogueCompileError> {
        if self.peek_word() == Some("not") {
            self.keyword("not")?;
            Ok(Condition::Not {
                value: Box::new(self.condition_not()?),
            })
        } else {
            self.condition_atom()
        }
    }

    fn condition_atom(&mut self) -> Result<Condition, DialogueCompileError> {
        if self.at(&TokenKind::LeftParen) {
            self.punctuation(TokenKind::LeftParen)?;
            let result = self.condition()?;
            self.punctuation(TokenKind::RightParen)?;
            return Ok(result);
        }
        match self.peek_word().unwrap_or("") {
            "true" => {
                self.keyword("true")?;
                Ok(Condition::True)
            }
            "false" => {
                self.keyword("false")?;
                Ok(Condition::False)
            }
            "flag" => {
                self.keyword("flag")?;
                Ok(Condition::Flag { id: self.word()?.0 })
            }
            "world_flag" => {
                self.keyword("world_flag")?;
                Ok(Condition::WorldFlag { id: self.word()?.0 })
            }
            "has_item" => {
                self.keyword("has_item")?;
                Ok(Condition::HasItem {
                    item: self.stable_id(ItemId::new, "item ID")?,
                })
            }
            "phase" => {
                self.keyword("phase")?;
                Ok(Condition::DialoguePhase {
                    dialogue: self.stable_id(DialogueId::new, "dialogue ID")?,
                    comparison: self.comparison()?,
                    value: self.number()?,
                })
            }
            "attribute" => {
                self.keyword("attribute")?;
                Ok(Condition::Attribute {
                    id: self.word()?.0,
                    comparison: self.comparison()?,
                    value: self.number()?,
                })
            }
            "money" => {
                self.keyword("money")?;
                Ok(Condition::Money {
                    comparison: self.comparison()?,
                    value: self.number()?,
                })
            }
            value => Err(self.error_here(format!("unknown condition {value}"))),
        }
    }

    fn comparison(&mut self) -> Result<Comparison, DialogueCompileError> {
        match self.next() {
            Some(Token {
                kind: TokenKind::Compare(value),
                ..
            }) => Ok(value),
            _ => Err(self.error_here("expected comparison operator")),
        }
    }

    fn optional_u32(&mut self) -> Result<Option<u32>, DialogueCompileError> {
        if matches!(
            self.tokens.get(self.index).map(|token| &token.kind),
            Some(TokenKind::Number(_))
        ) {
            let number = self.number()?;
            u32::try_from(number)
                .map(Some)
                .map_err(|_| self.error_here("item count must be non-negative"))
        } else {
            Ok(None)
        }
    }

    fn number(&mut self) -> Result<i32, DialogueCompileError> {
        match self.next() {
            Some(Token {
                kind: TokenKind::Number(value),
                ..
            }) => Ok(value),
            _ => Err(self.error_here("expected number")),
        }
    }

    fn stable_id<T>(
        &mut self,
        constructor: impl FnOnce(String) -> Result<T, crate::StableIdError>,
        label: &str,
    ) -> Result<T, DialogueCompileError> {
        let (value, span) = self.word()?;
        constructor(value).map_err(|error| self.error_at(format!("invalid {label}: {error}"), span))
    }

    fn keyword(&mut self, expected: &str) -> Result<SourceSpan, DialogueCompileError> {
        match self.next() {
            Some(Token {
                kind: TokenKind::Word(value),
                span,
            }) if value == expected => Ok(span),
            _ => Err(self.error_here(format!("expected keyword {expected}"))),
        }
    }

    fn word(&mut self) -> Result<(String, SourceSpan), DialogueCompileError> {
        match self.next() {
            Some(Token {
                kind: TokenKind::Word(value),
                span,
            }) => Ok((value, span)),
            _ => Err(self.error_here("expected identifier")),
        }
    }

    fn punctuation(&mut self, expected: TokenKind) -> Result<(), DialogueCompileError> {
        match self.next() {
            Some(token) if token.kind == expected => Ok(()),
            _ => Err(self.error_here(format!("expected {expected:?}"))),
        }
    }

    fn at(&self, expected: &TokenKind) -> bool {
        self.tokens
            .get(self.index)
            .is_some_and(|token| &token.kind == expected)
    }

    fn peek_word(&self) -> Option<&str> {
        match self.tokens.get(self.index).map(|token| &token.kind) {
            Some(TokenKind::Word(value)) => Some(value),
            _ => None,
        }
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.index).cloned();
        self.index += usize::from(token.is_some());
        token
    }

    fn error_here(&self, message: impl fmt::Display) -> DialogueCompileError {
        let span = self
            .tokens
            .get(self.index)
            .map(|token| token.span)
            .or_else(|| self.tokens.last().map(|token| token.span));
        let mut diagnostic = Diagnostic::new("dialogue.syntax", message.to_string());
        diagnostic.span = span;
        DialogueCompileError {
            diagnostics: vec![diagnostic],
        }
    }

    fn error_at(&self, message: impl fmt::Display, span: SourceSpan) -> DialogueCompileError {
        DialogueCompileError {
            diagnostics: vec![Diagnostic::new("dialogue.syntax", message.to_string()).at(span)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LocalizationRegistry, MessageSpec};

    fn registry() -> LocalizationRegistry {
        let mut registry = LocalizationRegistry::default();
        for key in ["rusty-greeting", "rusty-help", "rusty-leave", "rusty-done"] {
            registry
                .register(MessageSpec {
                    key: TextKey::new(key).unwrap(),
                    subsystem: "dialogue".into(),
                    variables: BTreeSet::new(),
                })
                .unwrap();
        }
        registry
    }

    const SOURCE: &str = r#"
        dialogue rusty {
          phase 0 {
            node start {
              say rusty rusty-greeting;
              choice rusty-help -> help when not flag refused;
              choice rusty-leave -> leave;
            }
            node help {
              do set_flag helped;
              do give_item first-aid 1;
              say rusty rusty-done;
              end;
            }
            node leave { end; }
          }
        }
    "#;

    #[test]
    fn compiles_typed_graph_and_review_dot() {
        let graph = compile_dialogue(SOURCE, Some(&registry())).unwrap();
        assert_eq!(graph.id.as_str(), "rusty");
        assert_eq!(graph.phases["0"].nodes.len(), 3);
        let dot = graph.to_dot();
        assert!(dot.contains("rusty-help"));
        assert!(dot.contains("start ->"));
    }

    #[test]
    fn rejects_missing_targets_and_unregistered_text() {
        let source = "dialogue test { phase 0 { node start { choice absent-key -> nowhere; } } }";
        let error = compile_dialogue(source, Some(&registry())).unwrap_err();
        let rendered = error.to_string();
        assert!(rendered.contains("absent node"));
        assert!(rendered.contains("unregistered key"));
    }

    #[test]
    fn parses_the_recovered_n70_condition_and_action_vocabulary() {
        let source = r#"
          dialogue quartermaster {
            phase 0 {
              node start {
                choice pay -> paid when money >= 600 and not flag trained;
                choice pay -> start when money < 600;
                choice leave -> gone;
              }
              node paid {
                do reward_money -600;
                do adjust_attribute player-level 1;
                do unlock_location find-battery;
                do close_location find-battery;
                do travel_to_location location-16;
                do trigger_ending;
                end;
              }
              node gone { end; }
            }
          }
        "#;
        let graph = compile_dialogue(source, None).unwrap();
        let start = &graph.phases["0"].nodes[&EntityId::new("start").unwrap()];
        assert_eq!(
            start.choices[0].condition,
            Some(Condition::All {
                values: vec![
                    Condition::Money {
                        comparison: Comparison::GreaterOrEqual,
                        value: 600,
                    },
                    Condition::Not {
                        value: Box::new(Condition::Flag {
                            id: "trained".into(),
                        }),
                    },
                ],
            })
        );
        let paid = &graph.phases["0"].nodes[&EntityId::new("paid").unwrap()];
        assert_eq!(
            paid.actions,
            vec![
                Action::RewardMoney { amount: -600 },
                Action::AdjustAttribute {
                    id: "player-level".into(),
                    delta: 1,
                },
                Action::UnlockLocation {
                    location: "find-battery".into(),
                },
                Action::CloseLocation {
                    location: "find-battery".into(),
                },
                Action::TravelToLocation {
                    location: "location-16".into(),
                },
                Action::TriggerEnding,
            ]
        );
    }

    #[test]
    fn rejects_malformed_money_conditions_and_location_actions() {
        for source in [
            "dialogue t { phase 0 { node a { choice k -> b when money 500; } node b { end; } } }",
            "dialogue t { phase 0 { node a { do unlock_location; end; } } }",
            "dialogue t { phase 0 { node a { do adjust_attribute experience; end; } } }",
        ] {
            assert!(compile_dialogue(source, None).is_err(), "{source}");
        }
    }

    #[test]
    fn rejects_accidental_closed_cycles() {
        let source = r#"
          dialogue test {
            phase 0 {
              node a { goto b; }
              node b { goto a; }
            }
          }
        "#;
        let error = compile_dialogue(source, None).unwrap_err();
        assert!(error.to_string().contains("cannot reach end"));
    }
}
