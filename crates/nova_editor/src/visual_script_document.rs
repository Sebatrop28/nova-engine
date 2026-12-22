use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use nova_editor::command::{Command, CommandStack};
use nova_editor::i18n::{TextKey, UiMessage};
use nova_scripting::visual::{
    Connection, GraphCompileError, GraphError, NodeId, PortRef, PortType, RpgNodeKind,
    RpgVisualNode, RpgVisualScriptGraph, VisualNode, VISUAL_SCRIPT_VERSION,
};
use serde::{Deserialize, Serialize};

use crate::document::HISTORY_LIMIT;

pub(crate) fn port_type_key(ty: PortType) -> TextKey {
    match ty {
        PortType::Flow => TextKey::PortFlow,
        PortType::Number => TextKey::NodeNumber,
        PortType::Bool => TextKey::PortBool,
    }
}

pub(crate) fn graph_validation_message(error: GraphError) -> UiMessage {
    match error {
        GraphError::UnsupportedVersion { version } => message!(UnsupportedGraphVersion, version),
        GraphError::DuplicateNode { node } => message!(GraphDuplicateNode, node),
        GraphError::DuplicateEvent { first, second } => {
            message!(GraphDuplicateEvent, first, second)
        }
        GraphError::NonFiniteNumber { node } => message!(GraphNonFiniteNumber, node),
        GraphError::InvalidRpgFields { node } => message!(GraphInvalidRpgFields, node),
        GraphError::MissingNode { node } => message!(GraphMissingNode, node),
        GraphError::UnknownOutput { port } => message!(UnknownGraphOutput, port),
        GraphError::UnknownInput { port } => message!(UnknownGraphInput, port),
        GraphError::TypeMismatch {
            from,
            to,
            output,
            input,
        } => UiMessage::with_messages(
            TextKey::GraphTypeMismatch,
            [
                from.to_string().into(),
                UiMessage::new(port_type_key(output), []),
                to.to_string().into(),
                UiMessage::new(port_type_key(input), []),
            ],
        ),
        GraphError::MultipleDataInputs { port } => message!(GraphMultipleDataInputs, port),
        GraphError::MultipleFlowOutputs { port } => message!(GraphMultipleFlowOutputs, port),
        GraphError::MissingDataInput { port } => message!(GraphMissingDataInput, port),
        GraphError::Cycle => message!(GraphCycle),
        GraphError::UpdateDataInStart { node } => message!(GraphUpdateDataInStart, node),
    }
}

pub(crate) fn graph_compilation_message(error: GraphCompileError) -> UiMessage {
    match error {
        GraphCompileError::Invalid(error) => graph_validation_message(error),
        error => error.to_string().into(),
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct GraphState {
    pub(crate) graph: RpgVisualScriptGraph,
    pub(crate) positions: BTreeMap<NodeId, [f32; 2]>,
}

impl GraphState {
    fn from_graph(graph: RpgVisualScriptGraph, mut positions: BTreeMap<NodeId, [f32; 2]>) -> Self {
        positions.retain(|id, xy| {
            graph.nodes.iter().any(|node| node.id == *id) && xy.iter().all(|v| v.is_finite())
        });
        for (index, node) in graph.nodes.iter().enumerate() {
            positions.entry(node.id).or_insert_with(|| {
                [
                    24.0 + (index % 3) as f32 * 205.0,
                    24.0 + (index / 3) as f32 * 140.0,
                ]
            });
        }
        Self { graph, positions }
    }
}

struct GraphChange(GraphState);

impl Command<GraphState> for GraphChange {
    fn execute(&mut self, target: &mut GraphState) {
        std::mem::swap(target, &mut self.0);
    }

    fn undo(&mut self, target: &mut GraphState) {
        self.execute(target);
    }
}

pub(crate) struct GraphDocument {
    pub(crate) state: GraphState,
    saved: GraphState,
    pub(crate) history: CommandStack<GraphState>,
    pub(crate) path: Option<PathBuf>,
}

impl Default for GraphDocument {
    fn default() -> Self {
        Self::new(
            RpgVisualScriptGraph {
                version: VISUAL_SCRIPT_VERSION,
                nodes: Vec::new(),
                connections: Vec::new(),
            },
            BTreeMap::new(),
            None,
        )
    }
}

impl GraphDocument {
    fn new(
        graph: RpgVisualScriptGraph,
        positions: BTreeMap<NodeId, [f32; 2]>,
        path: Option<PathBuf>,
    ) -> Self {
        let state = GraphState::from_graph(graph, positions);
        Self {
            saved: state.clone(),
            state,
            history: CommandStack::new(HISTORY_LIMIT),
            path,
        }
    }

    pub(crate) fn open(path: &Path) -> Result<Self, UiMessage> {
        #[derive(Deserialize)]
        struct Layout {
            #[serde(default)]
            editor_positions: BTreeMap<NodeId, [f32; 2]>,
        }
        check_extension(path, ".vscript.ron")?;
        let path = std::path::absolute(path).map_err(|error| UiMessage::from(error.to_string()))?;
        let text = fs::read_to_string(&path).map_err(|error| UiMessage::from(error.to_string()))?;
        let Layout { editor_positions } =
            ron::from_str(&text).map_err(|error| UiMessage::from(error.to_string()))?;
        let graph = RpgVisualScriptGraph::from_ron_draft(&text)
            .map_err(|error| UiMessage::from(error.to_string()))?;
        if graph.version != VISUAL_SCRIPT_VERSION {
            return Err(message!(UnsupportedGraphVersion, graph.version));
        }
        Ok(Self::new(graph, editor_positions, Some(path)))
    }

    pub(crate) fn save(&mut self, path: &Path) -> Result<(), UiMessage> {
        #[derive(Serialize)]
        struct GraphFile<'a, T> {
            version: u32,
            nodes: &'a [T],
            connections: &'a [Connection],
            editor_positions: &'a BTreeMap<NodeId, [f32; 2]>,
        }
        check_extension(path, ".vscript.ron")?;
        let path = std::path::absolute(path).map_err(|error| UiMessage::from(error.to_string()))?;
        let graph = &self.state.graph;
        let base_nodes: Option<Vec<_>> = graph
            .nodes
            .iter()
            .map(|node| match &node.kind {
                RpgNodeKind::Base(kind) => Some(VisualNode {
                    id: node.id,
                    kind: kind.clone(),
                }),
                _ => None,
            })
            .collect();
        let text = if let Some(nodes) = &base_nodes {
            ron::ser::to_string_pretty(
                &GraphFile {
                    version: graph.version,
                    nodes,
                    connections: &graph.connections,
                    editor_positions: &self.state.positions,
                },
                ron::ser::PrettyConfig::default(),
            )
        } else {
            ron::ser::to_string_pretty(
                &GraphFile {
                    version: graph.version,
                    nodes: &graph.nodes,
                    connections: &graph.connections,
                    editor_positions: &self.state.positions,
                },
                ron::ser::PrettyConfig::default(),
            )
        }
        .map_err(|error| UiMessage::from(error.to_string()))?;
        write_file(&path, &text).map_err(|error| UiMessage::from(error.to_string()))?;
        self.path = Some(path);
        self.saved = self.state.clone();
        Ok(())
    }

    pub(crate) fn export(&self, path: &Path) -> Result<(), UiMessage> {
        check_extension(path, ".rhai")?;
        let source = self
            .state
            .graph
            .compile_rhai()
            .map_err(graph_compilation_message)?;
        write_file(path, &source).map_err(|error| UiMessage::from(error.to_string()))
    }

    pub(crate) fn dirty(&self) -> bool {
        self.state != self.saved
    }

    fn edit(&mut self, edit: impl FnOnce(&mut GraphState)) {
        let mut next = self.state.clone();
        edit(&mut next);
        if next != self.state {
            self.history.execute(GraphChange(next), &mut self.state);
        }
    }

    pub(crate) fn add(
        &mut self,
        kind: impl Into<RpgNodeKind>,
        position: [f32; 2],
    ) -> Result<NodeId, UiMessage> {
        let graph = &self.state.graph;
        let reserved: BTreeSet<_> = graph
            .nodes
            .iter()
            .map(|node| node.id)
            .chain(
                graph
                    .connections
                    .iter()
                    .flat_map(|edge| [edge.from.node, edge.to.node]),
            )
            .collect();
        let id = (1..=NodeId::MAX)
            .find(|id| !reserved.contains(id))
            .ok_or(message!(NoFreeNodeIds))?;
        self.edit(|state| {
            state.graph.nodes.push(RpgVisualNode {
                id,
                kind: kind.into(),
            });
            state.positions.insert(id, position);
        });
        Ok(id)
    }

    pub(crate) fn remove(&mut self, index: usize) {
        self.edit(|state| {
            let id = state.graph.nodes.remove(index).id;
            if state.graph.nodes.iter().any(|node| node.id == id) {
                return;
            }
            state
                .graph
                .connections
                .retain(|edge| edge.from.node != id && edge.to.node != id);
            state.positions.remove(&id);
        });
    }

    pub(crate) fn move_node(&mut self, id: NodeId, position: [f32; 2]) {
        self.edit(|state| {
            if let Some(xy) = state.positions.get_mut(&id) {
                *xy = position;
            }
        });
    }

    pub(crate) fn set_parameters(&mut self, index: usize, kind: impl Into<RpgNodeKind>) {
        let kind = kind.into();
        self.edit(|state| {
            if let Some(node) = state.graph.nodes.get_mut(index) {
                let same_kind = match (&node.kind, &kind) {
                    (RpgNodeKind::Base(a), RpgNodeKind::Base(b)) => {
                        std::mem::discriminant(a) == std::mem::discriminant(b)
                    }
                    (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
                };
                if same_kind {
                    node.kind = kind;
                }
            }
        });
    }

    pub(crate) fn connect(&mut self, from: PortRef, to: PortRef) -> Result<(), UiMessage> {
        let port_type = |port: &PortRef, output: bool| {
            let node = self
                .state
                .graph
                .nodes
                .iter()
                .find(|node| node.id == port.node)?;
            let ports = if output {
                node.kind.outputs()
            } else {
                node.kind.inputs()
            };
            ports
                .iter()
                .find(|spec| spec.name == port.port)
                .map(|spec| spec.ty)
        };
        let output = port_type(&from, true).ok_or_else(|| message!(UnknownGraphOutput, from))?;
        let input = port_type(&to, false).ok_or_else(|| message!(UnknownGraphInput, to))?;
        if output != input {
            return Err(message!(IncompatibleGraphPorts, from, to));
        }
        if from.node == to.node {
            return Err(message!(ConnectNodeToSelf));
        }
        let connections = &self.state.graph.connections;
        let edge = Connection { from, to };
        if connections.contains(&edge) {
            return Ok(());
        }
        if connections.iter().any(|other| {
            (output == PortType::Flow && other.from == edge.from)
                || (input != PortType::Flow && other.to == edge.to)
        }) {
            return Err(message!(DisconnectOccupiedPort));
        }
        self.edit(|state| state.graph.connections.push(edge));
        Ok(())
    }

    pub(crate) fn disconnect(&mut self, port: &PortRef, output: bool) {
        self.edit(|state| {
            state.graph.connections.retain(|edge| {
                if output {
                    &edge.from != port
                } else {
                    &edge.to != port
                }
            });
        });
    }

    pub(crate) fn disconnect_wire(&mut self, index: usize) {
        self.edit(|state| {
            if index < state.graph.connections.len() {
                state.graph.connections.remove(index);
            }
        });
    }
}

fn check_extension(path: &Path, suffix: &str) -> Result<(), UiMessage> {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.len() > suffix.len() && name.ends_with(suffix))
    {
        Ok(())
    } else {
        Err(message!(GraphFileExtension, suffix))
    }
}

fn write_file(path: &Path, text: &str) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_type_mismatch_translates_types_without_changing_port_ids() {
        let message = graph_validation_message(GraphError::TypeMismatch {
            from: PortRef {
                node: 4,
                port: "value".into(),
            },
            to: PortRef {
                node: 2,
                port: "a".into(),
            },
            output: PortType::Bool,
            input: PortType::Number,
        });
        assert_eq!(
            message.render(nova_editor::i18n::Locale::Es),
            "no se puede conectar 4.value (Booleano) a 2.a (Número)"
        );
        assert_eq!(
            message.render(nova_editor::i18n::Locale::Zh),
            "无法将 4.value (布尔值) 连接到 2.a (数字)"
        );
        assert_eq!(
            message.render(nova_editor::i18n::Locale::Ja),
            "4.value (真偽値) から 2.a (数値) に接続できません"
        );
    }
    use nova_scripting::visual::{NodeKind, VisualScriptGraph};

    fn port(node: NodeId, name: &str) -> PortRef {
        PortRef {
            node,
            port: name.into(),
        }
    }

    fn sample() -> (GraphDocument, NodeId, NodeId) {
        let mut doc = GraphDocument::default();
        let start = doc.add(NodeKind::OnStart, [20.0, 30.0]).unwrap();
        let log = doc
            .add(
                NodeKind::Log {
                    message: "hello".into(),
                },
                [250.0, 60.0],
            )
            .unwrap();
        doc.connect(port(start, "out"), port(log, "in")).unwrap();
        (doc, start, log)
    }

    #[test]
    fn writes_and_compiles_rpg_nodes_with_base_nodes() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("test.vscript.ron");
        let (mut doc, _, log) = sample();
        let heal = doc.add(RpgNodeKind::HealParty, [50.0, 50.0]).unwrap();
        let amount = doc.add(NodeKind::Number(10.0), [10.0, 10.0]).unwrap();
        doc.connect(port(log, "out"), port(heal, "in")).unwrap();
        doc.connect(port(amount, "value"), port(heal, "amount"))
            .unwrap();
        doc.save(&path).unwrap();
        let reopened = GraphDocument::open(&path).unwrap();
        assert!(reopened.state == doc.state);
        assert!(reopened
            .state
            .graph
            .compile_rhai()
            .unwrap()
            .contains("heal_party("));
    }

    #[test]
    fn undo_redo_graph_edits_restore_wires_parameters_and_layout() {
        let (mut doc, start, log) = sample();
        let original = doc.state.clone();
        doc.set_parameters(
            1,
            NodeKind::Log {
                message: "changed".into(),
            },
        );
        doc.move_node(log, [200.0, 100.0]);
        let edited = doc.state.clone();
        doc.disconnect(&port(log, "in"), false);
        doc.remove(1);
        assert_eq!(doc.state.graph.nodes.len(), 1);
        assert_eq!(doc.state.graph.nodes[0].id, start);
        assert!(doc.history.undo(&mut doc.state));
        assert!(doc.state.graph.connections.is_empty());
        assert!(doc.history.undo(&mut doc.state));
        assert!(doc.state == edited);
        assert!(doc.history.undo(&mut doc.state));
        assert!(doc.history.undo(&mut doc.state));
        assert!(doc.state == original);
        for _ in 0..3 {
            assert!(doc.history.undo(&mut doc.state));
        }
        assert!(!doc.dirty());
        for _ in 0..5 {
            assert!(doc.history.redo(&mut doc.state));
        }
        assert!(doc.state == edited);
        doc.remove(1);
        assert!(doc.state.graph.connections.is_empty());
        assert!(doc.history.undo(&mut doc.state));
        assert!(doc.state == edited);
        assert!(doc.history.redo(&mut doc.state));
        assert_eq!(doc.state.graph.nodes.len(), 1);
    }

    #[test]
    fn removing_one_duplicate_preserves_the_other_node_and_its_wire() {
        let (mut doc, _, log) = sample();
        doc.state.graph.nodes.push(RpgVisualNode {
            id: log,
            kind: NodeKind::Add.into(),
        });
        assert!(doc.state.graph.validate().is_err());
        let previous = doc.state.clone();

        doc.remove(2);

        assert!(doc.state.graph.validate().is_ok());
        assert_eq!(doc.state.graph.connections, previous.graph.connections);
        assert_eq!(doc.state.positions, previous.positions);
        assert!(doc.history.undo(&mut doc.state));
        assert!(doc.state == previous);
    }

    #[test]
    fn adding_a_node_does_not_claim_either_dangling_wire_endpoint() {
        let mut doc = GraphDocument::default();
        let wire = Connection {
            from: port(1, "out"),
            to: port(2, "in"),
        };
        doc.state.graph.connections.push(wire.clone());

        assert_eq!(doc.add(NodeKind::OnStart, [10.0, 10.0]).unwrap(), 3);
        assert_eq!(doc.state.graph.connections, [wire]);
        assert!(matches!(
            doc.state.graph.validate(),
            Err(nova_scripting::visual::GraphError::MissingNode { node: 1 })
        ));
    }

    #[test]
    fn connection_rules_reject_wrong_types_and_occupied_ports() {
        let (mut doc, start, log) = sample();
        let other = doc.add(NodeKind::Rotate, [10.0, 10.0]).unwrap();
        let value = doc.add(NodeKind::Number(1.0), [0.0, 0.0]).unwrap();
        assert!(doc.connect(port(value, "value"), port(log, "in")).is_err());
        assert!(doc.connect(port(start, "out"), port(other, "in")).is_err());
        doc.connect(port(value, "value"), port(other, "radians"))
            .unwrap();
        let update = doc.add(NodeKind::OnUpdate, [5.0, 5.0]).unwrap();
        assert!(doc
            .connect(port(update, "dt"), port(other, "radians"))
            .is_err());
        assert_eq!(doc.state.graph.connections.len(), 2);
    }

    #[test]
    fn saves_loads_and_exports_compatible_graphs_and_keeps_invalid_drafts() {
        let directory = tempfile::tempdir().unwrap();
        let graph = directory.path().join("test.vscript.ron");
        let script = directory.path().join("test.rhai");
        let (mut doc, _, _) = sample();
        doc.save(&graph).unwrap();
        assert!(!doc.dirty());
        let parsed = VisualScriptGraph::from_ron(&fs::read_to_string(&graph).unwrap()).unwrap();
        assert_eq!(RpgVisualScriptGraph::from(parsed.clone()), doc.state.graph);
        let mut reopened = GraphDocument::open(&graph).unwrap();
        assert!(reopened.state == doc.state);
        assert!(!reopened.history.can_undo());
        let source = parsed.compile_rhai().unwrap();
        assert!(source.contains("fn on_start"));
        assert!(source.contains("hello"));
        reopened.export(&script).unwrap();
        assert_eq!(fs::read_to_string(&script).unwrap(), source);

        reopened.add(NodeKind::Rotate, [5.0, 5.0]).unwrap();
        reopened.save(&graph).unwrap();
        let draft = GraphDocument::open(&graph).unwrap();
        assert!(draft.state.graph.validate().is_err());
        assert!(draft.export(&script).is_err());
        assert_eq!(fs::read_to_string(&script).unwrap(), source);
    }
}
