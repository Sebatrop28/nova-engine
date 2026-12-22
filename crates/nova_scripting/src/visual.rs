//! Versioned visual scripting graphs and compilation to the NOVA Rhai host API.

mod compiler;

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

pub const VISUAL_SCRIPT_VERSION: u32 = 1;
pub type NodeId = u32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisualScriptGraph {
    pub version: u32,
    pub nodes: Vec<VisualNode>,
    pub connections: Vec<Connection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisualNode {
    pub id: NodeId,
    pub kind: NodeKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NodeKind {
    OnStart,
    OnUpdate,
    Number(f64),
    GetAxis { negative: String, positive: String },
    IsActionPressed { action: String },
    IsActionJustPressed { action: String },
    Add,
    Mul,
    Compare(Comparison),
    Branch,
    Translate,
    Rotate,
    SetPosition,
    Log { message: String },
    PlayAnimation { clip: String },
    StopAnimation,
    TriggerAnimationEvent { event: String },
    PlayAudio,
    StopAudio,
    SetAudioVolume,
}

/// RPG graphs can also use every node in the base visual graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpgVisualScriptGraph {
    pub version: u32,
    pub nodes: Vec<RpgVisualNode>,
    pub connections: Vec<Connection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpgVisualNode {
    pub id: NodeId,
    pub kind: RpgNodeKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RpgNodeKind {
    Base(NodeKind),
    Bool(bool),
    ShowDialogue {
        speaker: String,
        text: String,
    },
    ShowChoices {
        prompt: String,
        choices: Vec<String>,
    },
    SetSwitch {
        name: String,
    },
    GetSwitch {
        name: String,
    },
    SetVar {
        name: String,
    },
    GetVar {
        name: String,
    },
    GiveItem {
        item_id: String,
    },
    RemoveItem {
        item_id: String,
    },
    HealParty,
    TransferMap {
        scene_path: String,
    },
    StartBattle {
        troop_id: String,
    },
    SaveGame,
    LoadGame,
}

impl From<NodeKind> for RpgNodeKind {
    fn from(kind: NodeKind) -> Self {
        Self::Base(kind)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub from: PortRef,
    pub to: PortRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortRef {
    pub node: NodeId,
    pub port: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortType {
    Flow,
    Number,
    Bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortSpec {
    pub name: &'static str,
    pub ty: PortType,
}

const fn port(name: &'static str, ty: PortType) -> PortSpec {
    PortSpec { name, ty }
}

use PortType::{Bool, Flow, Number};

impl NodeKind {
    /// Flow inputs are optional. All data inputs are required.
    pub fn inputs(&self) -> &'static [PortSpec] {
        match self {
            Self::Add | Self::Mul | Self::Compare(_) => {
                const { &[port("a", Number), port("b", Number)] }
            }
            Self::Branch => const { &[port("in", Flow), port("condition", Bool)] },
            Self::Translate | Self::SetPosition => {
                const { &[port("in", Flow), port("x", Number), port("y", Number)] }
            }
            Self::Rotate => const { &[port("in", Flow), port("radians", Number)] },
            Self::SetAudioVolume => const { &[port("in", Flow), port("volume", Number)] },
            Self::Log { .. }
            | Self::PlayAnimation { .. }
            | Self::StopAnimation
            | Self::TriggerAnimationEvent { .. }
            | Self::PlayAudio
            | Self::StopAudio => const { &[port("in", Flow)] },
            _ => &[],
        }
    }

    pub fn outputs(&self) -> &'static [PortSpec] {
        match self {
            Self::OnStart
            | Self::Translate
            | Self::Rotate
            | Self::SetPosition
            | Self::Log { .. }
            | Self::PlayAnimation { .. }
            | Self::StopAnimation
            | Self::TriggerAnimationEvent { .. }
            | Self::PlayAudio
            | Self::StopAudio
            | Self::SetAudioVolume => const { &[port("out", Flow)] },
            Self::OnUpdate => const { &[port("out", Flow), port("dt", Number)] },
            Self::Branch => const { &[port("true", Flow), port("false", Flow)] },
            Self::Number(_) | Self::GetAxis { .. } | Self::Add | Self::Mul => {
                const { &[port("value", Number)] }
            }
            Self::IsActionPressed { .. } | Self::IsActionJustPressed { .. } | Self::Compare(_) => {
                const { &[port("value", Bool)] }
            }
        }
    }
}

impl RpgNodeKind {
    /// Flow inputs are optional. All data inputs are required.
    pub fn inputs(&self) -> &'static [PortSpec] {
        match self {
            Self::Base(kind) => kind.inputs(),
            Self::Bool(_) | Self::GetSwitch { .. } | Self::GetVar { .. } => &[],
            Self::ShowDialogue { .. } | Self::ShowChoices { .. } | Self::StartBattle { .. } => {
                const { &[port("in", Flow)] }
            }
            Self::SetSwitch { .. } => const { &[port("in", Flow), port("value", Bool)] },
            Self::SetVar { .. } => const { &[port("in", Flow), port("value", Number)] },
            Self::GiveItem { .. } | Self::RemoveItem { .. } => {
                const { &[port("in", Flow), port("qty", Number)] }
            }
            Self::HealParty => const { &[port("in", Flow), port("amount", Number)] },
            Self::TransferMap { .. } => {
                const { &[port("in", Flow), port("x", Number), port("y", Number)] }
            }
            Self::SaveGame | Self::LoadGame => const { &[port("in", Flow), port("slot", Number)] },
        }
    }

    pub fn outputs(&self) -> &'static [PortSpec] {
        match self {
            Self::Base(kind) => kind.outputs(),
            Self::Bool(_) | Self::GetSwitch { .. } => const { &[port("value", Bool)] },
            Self::GetVar { .. } => const { &[port("value", Number)] },
            _ => const { &[port("out", Flow)] },
        }
    }

    fn valid_fields(&self) -> bool {
        use crate::rpg::{required_text, valid_choices, valid_name, valid_text};
        match self {
            Self::ShowDialogue { speaker, text } => valid_text(speaker) && required_text(text),
            Self::ShowChoices { prompt, choices } => {
                valid_text(prompt)
                    && valid_choices(choices.len(), choices.iter().map(String::as_str))
            }
            Self::SetSwitch { name }
            | Self::GetSwitch { name }
            | Self::SetVar { name }
            | Self::GetVar { name } => valid_name(name),
            Self::GiveItem { item_id } | Self::RemoveItem { item_id } => required_text(item_id),
            Self::TransferMap { scene_path } => required_text(scene_path),
            Self::StartBattle { troop_id } => required_text(troop_id),
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError {
    UnsupportedVersion {
        version: u32,
    },
    DuplicateNode {
        node: NodeId,
    },
    DuplicateEvent {
        first: NodeId,
        second: NodeId,
    },
    NonFiniteNumber {
        node: NodeId,
    },
    InvalidRpgFields {
        node: NodeId,
    },
    MissingNode {
        node: NodeId,
    },
    UnknownOutput {
        port: PortRef,
    },
    UnknownInput {
        port: PortRef,
    },
    TypeMismatch {
        from: PortRef,
        to: PortRef,
        output: PortType,
        input: PortType,
    },
    MultipleDataInputs {
        port: PortRef,
    },
    MultipleFlowOutputs {
        port: PortRef,
    },
    MissingDataInput {
        port: PortRef,
    },
    Cycle,
    UpdateDataInStart {
        node: NodeId,
    },
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedVersion { version } => {
                write!(f, "unsupported graph version {version}")
            }
            Self::DuplicateNode { node } => write!(f, "duplicate node ID {node}"),
            Self::DuplicateEvent { first, second } => {
                write!(f, "nodes {first} and {second} define the same event")
            }
            Self::NonFiniteNumber { node } => {
                write!(f, "node {node} has a non-finite numeric literal")
            }
            Self::InvalidRpgFields { node } => write!(f, "node {node} has invalid RPG fields"),
            Self::MissingNode { node } => write!(f, "connection references missing node {node}"),
            Self::UnknownOutput { port } => write!(f, "unknown output {port}"),
            Self::UnknownInput { port } => write!(f, "unknown input {port}"),
            Self::TypeMismatch {
                from,
                to,
                output,
                input,
            } => write!(f, "cannot connect {from} ({output:?}) to {to} ({input:?})"),
            Self::MultipleDataInputs { port } => {
                write!(f, "multiple connections to data input {port}")
            }
            Self::MultipleFlowOutputs { port } => {
                write!(f, "multiple connections from flow output {port}")
            }
            Self::MissingDataInput { port } => write!(f, "unconnected data input {port}"),
            Self::Cycle => f.write_str("graph contains a cycle"),
            Self::UpdateDataInStart { node } => write!(
                f,
                "node {node} requires OnUpdate.dt but can execute from OnStart"
            ),
        }
    }
}

impl std::error::Error for GraphError {}

impl fmt::Display for PortRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.node, self.port)
    }
}

#[derive(Debug)]
pub enum GraphRonError {
    Parse(ron::error::SpannedError),
    Serialize(ron::Error),
    Invalid(GraphError),
}

impl fmt::Display for GraphRonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => error.fmt(f),
            Self::Serialize(error) => error.fmt(f),
            Self::Invalid(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for GraphRonError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Parse(error) => Some(error),
            Self::Serialize(error) => Some(error),
            Self::Invalid(error) => Some(error),
        }
    }
}

pub use compiler::GraphCompileError;

impl VisualScriptGraph {
    /// Loads and validates a versioned graph. Use Serde directly for an unfinished draft.
    pub fn from_ron(source: &str) -> Result<Self, GraphRonError> {
        let graph: Self = parse_ron(source)?;
        graph.validate().map_err(GraphRonError::Invalid)?;
        Ok(graph)
    }

    /// Validates and serializes the graph as pretty RON.
    pub fn to_ron(&self) -> Result<String, GraphRonError> {
        self.validate().map_err(GraphRonError::Invalid)?;
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(GraphRonError::Serialize)
    }

    pub fn validate(&self) -> Result<(), GraphError> {
        self.validated().map(|_| ())
    }

    /// Compiles to a Rhai source string for `ScriptInstance::from_source`.
    pub fn compile_rhai(&self) -> Result<String, GraphCompileError> {
        let graph = self.validated().map_err(GraphCompileError::Invalid)?;
        compiler::compile(&graph)
    }

    fn validated(&self) -> Result<ValidatedGraph<'_>, GraphError> {
        ValidatedGraph::new(
            self.version,
            self.nodes
                .iter()
                .map(|node| (node.id, NodeRef::Base(&node.kind))),
            &self.connections,
        )
    }
}

impl RpgVisualScriptGraph {
    /// Reads either graph format without validating unfinished editor drafts.
    pub fn from_ron_draft(source: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(source).or_else(|error| {
            ron::from_str::<VisualScriptGraph>(source)
                .map(Self::from)
                .map_err(|_| error)
        })
    }
    /// Loads and validates an RPG graph. Use Serde directly for an unfinished draft.
    pub fn from_ron(source: &str) -> Result<Self, GraphRonError> {
        let graph: Self = parse_ron(source)?;
        graph.validate().map_err(GraphRonError::Invalid)?;
        Ok(graph)
    }

    /// Validates and serializes the RPG graph as pretty RON.
    pub fn to_ron(&self) -> Result<String, GraphRonError> {
        self.validate().map_err(GraphRonError::Invalid)?;
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(GraphRonError::Serialize)
    }

    pub fn validate(&self) -> Result<(), GraphError> {
        self.validated().map(|_| ())
    }

    /// Compiles to a Rhai source string for `ScriptInstance::from_source`.
    pub fn compile_rhai(&self) -> Result<String, GraphCompileError> {
        let graph = self.validated().map_err(GraphCompileError::Invalid)?;
        compiler::compile(&graph)
    }

    fn validated(&self) -> Result<ValidatedGraph<'_>, GraphError> {
        ValidatedGraph::new(
            self.version,
            self.nodes.iter().map(|node| {
                let kind = match &node.kind {
                    RpgNodeKind::Base(kind) => NodeRef::Base(kind),
                    kind => NodeRef::Rpg(kind),
                };
                (node.id, kind)
            }),
            &self.connections,
        )
    }
}

impl From<VisualScriptGraph> for RpgVisualScriptGraph {
    fn from(graph: VisualScriptGraph) -> Self {
        Self {
            version: graph.version,
            nodes: graph
                .nodes
                .into_iter()
                .map(|node| RpgVisualNode {
                    id: node.id,
                    kind: node.kind.into(),
                })
                .collect(),
            connections: graph.connections,
        }
    }
}

fn parse_ron<T: serde::de::DeserializeOwned>(source: &str) -> Result<T, GraphRonError> {
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }

    let Version { version } = ron::from_str(source).map_err(GraphRonError::Parse)?;
    check_version(version).map_err(GraphRonError::Invalid)?;
    ron::from_str(source).map_err(GraphRonError::Parse)
}

fn check_version(version: u32) -> Result<(), GraphError> {
    if version == VISUAL_SCRIPT_VERSION {
        Ok(())
    } else {
        Err(GraphError::UnsupportedVersion { version })
    }
}

#[derive(Clone, Copy)]
enum NodeRef<'a> {
    Base(&'a NodeKind),
    Rpg(&'a RpgNodeKind),
}

impl NodeRef<'_> {
    fn inputs(self) -> &'static [PortSpec] {
        match self {
            Self::Base(kind) => kind.inputs(),
            Self::Rpg(kind) => kind.inputs(),
        }
    }

    fn outputs(self) -> &'static [PortSpec] {
        match self {
            Self::Base(kind) => kind.outputs(),
            Self::Rpg(kind) => kind.outputs(),
        }
    }
}

struct ValidatedGraph<'a> {
    nodes: BTreeMap<NodeId, NodeRef<'a>>,
    data: BTreeMap<(NodeId, &'static str), NodeId>,
    flow: BTreeMap<(NodeId, &'static str), NodeId>,
    start: Option<NodeId>,
    update: Option<NodeId>,
}

impl<'a> ValidatedGraph<'a> {
    fn new(
        version: u32,
        nodes_iter: impl Iterator<Item = (NodeId, NodeRef<'a>)>,
        connections: &[Connection],
    ) -> Result<Self, GraphError> {
        check_version(version)?;
        let mut nodes = BTreeMap::new();
        let (mut start, mut update) = (None, None);
        for (node, kind) in nodes_iter {
            if nodes.insert(node, kind).is_some() {
                return Err(GraphError::DuplicateNode { node });
            }
            let event = match kind {
                NodeRef::Base(NodeKind::Number(value)) if !value.is_finite() => {
                    return Err(GraphError::NonFiniteNumber { node });
                }
                NodeRef::Rpg(kind) if !kind.valid_fields() => {
                    return Err(GraphError::InvalidRpgFields { node });
                }
                NodeRef::Base(NodeKind::OnStart) => &mut start,
                NodeRef::Base(NodeKind::OnUpdate) => &mut update,
                _ => continue,
            };
            if let Some(first) = event.replace(node) {
                return Err(GraphError::DuplicateEvent {
                    first,
                    second: node,
                });
            }
        }

        let mut flow = BTreeMap::new();
        let mut data = BTreeMap::new();
        let mut edges = BTreeMap::<NodeId, Vec<(NodeId, PortType)>>::new();
        let mut indegrees: BTreeMap<_, usize> = nodes.keys().map(|&node| (node, 0)).collect();
        for Connection { from, to } in connections {
            let from_kind = nodes
                .get(&from.node)
                .ok_or(GraphError::MissingNode { node: from.node })?;
            let to_kind = nodes
                .get(&to.node)
                .ok_or(GraphError::MissingNode { node: to.node })?;
            let output = from_kind
                .outputs()
                .iter()
                .find(|out| out.name == from.port)
                .ok_or_else(|| GraphError::UnknownOutput { port: from.clone() })?;
            let input = to_kind
                .inputs()
                .iter()
                .find(|input| input.name == to.port)
                .ok_or_else(|| GraphError::UnknownInput { port: to.clone() })?;
            if output.ty != input.ty {
                return Err(GraphError::TypeMismatch {
                    from: from.clone(),
                    to: to.clone(),
                    output: output.ty,
                    input: input.ty,
                });
            }
            if output.ty == Flow {
                if flow.insert((from.node, output.name), to.node).is_some() {
                    return Err(GraphError::MultipleFlowOutputs { port: from.clone() });
                }
            } else if data.insert((to.node, input.name), from.node).is_some() {
                return Err(GraphError::MultipleDataInputs { port: to.clone() });
            }
            edges
                .entry(from.node)
                .or_default()
                .push((to.node, output.ty));
            *indegrees.entry(to.node).or_default() += 1;
        }

        for (&node, kind) in &nodes {
            for input in kind.inputs() {
                if input.ty != Flow && !data.contains_key(&(node, input.name)) {
                    return Err(GraphError::MissingDataInput {
                        port: PortRef {
                            node,
                            port: input.name.into(),
                        },
                    });
                }
            }
        }

        let mut ready: Vec<_> = indegrees
            .iter()
            .filter_map(|(&id, &count)| (count == 0).then_some(id))
            .collect();
        let mut visited = 0;
        let mut from_start = BTreeSet::from_iter(start);
        let mut uses_dt = BTreeSet::from_iter(update);
        let mut invalid_start = None;
        while let Some(id) = ready.pop() {
            visited += 1;
            let start_reachable = from_start.contains(&id);
            let needs_dt = uses_dt.contains(&id);
            if start_reachable && needs_dt {
                invalid_start.get_or_insert(id);
            }
            for &(next, ty) in edges.get(&id).into_iter().flatten() {
                if ty == Flow && start_reachable {
                    from_start.insert(next);
                }
                if ty != Flow && needs_dt {
                    uses_dt.insert(next);
                }
                let degree = indegrees.entry(next).or_default();
                *degree -= 1;
                if *degree == 0 {
                    ready.push(next);
                }
            }
        }
        if visited != nodes.len() {
            return Err(GraphError::Cycle);
        }
        if let Some(node) = invalid_start {
            return Err(GraphError::UpdateDataInStart { node });
        }

        Ok(Self {
            nodes,
            data,
            flow,
            start,
            update,
        })
    }
}
