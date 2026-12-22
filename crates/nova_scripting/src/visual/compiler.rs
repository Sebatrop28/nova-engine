use super::{Comparison, GraphError, NodeId, NodeKind, NodeRef, RpgNodeKind, ValidatedGraph};
use crate::{MAX_SOURCE_BYTES, MAX_STRING_BYTES, MAX_VARIABLES};
use std::{
    collections::BTreeSet,
    fmt::{self, Write},
};

const COMPARE_NUMBERS: &str = r#"fn compare_numbers(a, b) {
    // -1: less, 0: equal, 1: greater, 2: unordered.
    if is_nan(a) || is_nan(b) {
        return 2;
    }
    if is_infinite(a) || is_infinite(b) {
        let a_rank = if is_infinite(a) { sign(a) } else { 0 };
        let b_rank = if is_infinite(b) { sign(b) } else { 0 };
        return sign(a_rank - b_rank);
    }
    if a < b { return -1; }
    if a > b { return 1; }
    0
}"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphCompileError {
    Invalid(GraphError),
    SourceTooLarge,
    StringTooLarge { node: NodeId },
    TooManyValues { node: NodeId },
}

impl fmt::Display for GraphCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(error) => error.fmt(f),
            Self::SourceTooLarge => write!(f, "compiled source exceeds {MAX_SOURCE_BYTES} bytes"),
            Self::StringTooLarge { node } => {
                write!(
                    f,
                    "node {node} contains a string longer than {MAX_STRING_BYTES} bytes"
                )
            }
            Self::TooManyValues { node } => {
                write!(f, "node {node} needs too many values for the Rhai scope")
            }
        }
    }
}

impl std::error::Error for GraphCompileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Invalid(error) => Some(error),
            _ => None,
        }
    }
}

pub(super) fn compile(graph: &ValidatedGraph<'_>) -> Result<String, GraphCompileError> {
    let mut source = Source::default();
    for (signature, entry, parameters) in [
        ("on_start()", graph.start, 0),
        ("on_update(dt)", graph.update, 1),
    ] {
        let Some(entry) = entry else { continue };
        if !source.text.is_empty() {
            source.line("")?;
        }
        hook(&mut source, graph, signature, entry, parameters)?;
    }
    if source.uses_comparison {
        source.line("")?;
        source.line(COMPARE_NUMBERS)?;
    }
    Ok(source.text)
}

fn hook(
    source: &mut Source,
    graph: &ValidatedGraph<'_>,
    signature: &str,
    entry: NodeId,
    parameters: usize,
) -> Result<(), GraphCompileError> {
    source.line(&format!("fn {signature} {{"))?;
    let Some(&first) = graph.flow.get(&(entry, "out")) else {
        return source.line("}");
    };
    source.line(&format!("    let next = {first};"))?;
    source.line("    while next != -1 {")?;
    source.line("        switch next {")?;

    let mut pending = vec![first];
    let mut reachable = BTreeSet::new();
    while let Some(node) = pending.pop() {
        if reachable.insert(node) {
            pending.extend(
                graph.nodes[&node]
                    .outputs()
                    .iter()
                    .filter_map(|port| graph.flow.get(&(node, port.name)).copied()),
            );
        }
    }

    for node in reachable {
        source.line(&format!("            {node} => {{"))?;
        action(source, graph, node, parameters)?;
        source.line("            },")?;
    }
    source.line("        }")?;
    source.line("    }")?;
    source.line("}")
}

fn action(
    source: &mut Source,
    graph: &ValidatedGraph<'_>,
    node: NodeId,
    parameters: usize,
) -> Result<(), GraphCompileError> {
    let kind = graph.nodes[&node];
    let mut bound = BTreeSet::new();
    let capacity = MAX_VARIABLES
        - parameters
        - 1
        - usize::from(matches!(kind, NodeRef::Base(NodeKind::Translate)));
    let ref_for = |port| value_ref(graph, graph.data[&(node, port)]);
    for input in kind.inputs().iter().filter(|input| input.ty != super::Flow) {
        bind_value(
            source,
            graph,
            graph.data[&(node, input.name)],
            &mut bound,
            capacity,
            node,
        )?;
    }
    let target = |port| {
        graph
            .flow
            .get(&(node, port))
            .map_or(-1, |&target| i64::from(target))
    };
    let statement = match kind {
        NodeRef::Rpg(kind) => rpg_action(kind, node, ref_for)?,
        NodeRef::Base(kind) => match kind {
            NodeKind::Branch => format!(
                "next = if {} {{ {} }} else {{ {} }};",
                ref_for("condition"),
                target("true"),
                target("false")
            ),
            NodeKind::Translate => {
                source.line("                let position = get_position();")?;
                format!(
                    "set_position(position[0] + {}, position[1] + {});",
                    ref_for("x"),
                    ref_for("y")
                )
            }
            NodeKind::Rotate => format!("set_rotation(get_rotation() + {});", ref_for("radians")),
            NodeKind::SetPosition => format!("set_position({}, {});", ref_for("x"), ref_for("y")),
            NodeKind::Log { message } => format!("log_info({});", literal(message, node)?),
            NodeKind::PlayAnimation { clip } => {
                format!("play_animation({});", literal(clip, node)?)
            }
            NodeKind::StopAnimation => "stop_animation();".into(),
            NodeKind::TriggerAnimationEvent { event } => {
                format!("trigger_animation_event({});", literal(event, node)?)
            }
            NodeKind::PlayAudio => "play_audio();".into(),
            NodeKind::StopAudio => "stop_audio();".into(),
            NodeKind::SetAudioVolume => format!("set_audio_volume({});", ref_for("volume")),
            _ => return Ok(()),
        },
    };
    source.line(&format!("                {statement}"))?;
    if !matches!(kind, NodeRef::Base(NodeKind::Branch)) {
        source.line(&format!("                next = {};", target("out")))?;
    }
    Ok(())
}

fn rpg_action(
    kind: &RpgNodeKind,
    node: NodeId,
    input: impl Fn(&'static str) -> String,
) -> Result<String, GraphCompileError> {
    let text = |value| literal(value, node);
    Ok(match kind {
        RpgNodeKind::ShowDialogue {
            speaker,
            text: message,
        } => {
            format!("show_dialogue({}, {});", text(speaker)?, text(message)?)
        }
        RpgNodeKind::ShowChoices { prompt, choices } => {
            let labels = choices
                .iter()
                .map(|choice| text(choice))
                .collect::<Result<Vec<_>, _>>()?
                .join(", ");
            format!("show_choices({}, [{labels}]);", text(prompt)?)
        }
        RpgNodeKind::SetSwitch { name } => {
            format!("set_switch({}, {});", text(name)?, input("value"))
        }
        RpgNodeKind::SetVar { name } => {
            format!("set_var({}, {});", text(name)?, input("value"))
        }
        RpgNodeKind::GiveItem { item_id } => {
            format!("give_item({}, {});", text(item_id)?, input("qty"))
        }
        RpgNodeKind::RemoveItem { item_id } => {
            format!("remove_item({}, {});", text(item_id)?, input("qty"))
        }
        RpgNodeKind::HealParty => format!("heal_party({});", input("amount")),
        RpgNodeKind::TransferMap { scene_path } => format!(
            "transfer_map({}, {}, {});",
            text(scene_path)?,
            input("x"),
            input("y")
        ),
        RpgNodeKind::StartBattle { troop_id } => format!("start_battle({});", text(troop_id)?),
        RpgNodeKind::SaveGame => format!("save_game({});", input("slot")),
        RpgNodeKind::LoadGame => format!("load_game({});", input("slot")),
        RpgNodeKind::Base(_)
        | RpgNodeKind::Bool(_)
        | RpgNodeKind::GetSwitch { .. }
        | RpgNodeKind::GetVar { .. } => unreachable!("only flow nodes are emitted as actions"),
    })
}

fn bind_value(
    source: &mut Source,
    graph: &ValidatedGraph<'_>,
    root: NodeId,
    bound: &mut BTreeSet<NodeId>,
    capacity: usize,
    consumer: NodeId,
) -> Result<(), GraphCompileError> {
    let mut pending = vec![(root, false)];
    while let Some((node, expanded)) = pending.pop() {
        let kind = graph.nodes[&node];
        if bound.contains(&node) || matches!(kind, NodeRef::Base(NodeKind::OnUpdate)) {
            continue;
        }
        if !expanded {
            pending.push((node, true));
            pending.extend(
                kind.inputs()
                    .iter()
                    .rev()
                    .map(|port| (graph.data[&(node, port.name)], false)),
            );
            continue;
        }
        if bound.len() == capacity {
            return Err(GraphCompileError::TooManyValues { node: consumer });
        }
        bound.insert(node);
        let operand = |port| value_ref(graph, graph.data[&(node, port)]);
        let expression = match kind {
            NodeRef::Rpg(RpgNodeKind::Bool(value)) => value.to_string(),
            NodeRef::Rpg(RpgNodeKind::GetSwitch { name }) => {
                format!("get_switch({})", literal(name, node)?)
            }
            NodeRef::Rpg(RpgNodeKind::GetVar { name }) => {
                format!("get_var({})", literal(name, node)?)
            }
            NodeRef::Rpg(_) => unreachable!("only data nodes produce values"),
            NodeRef::Base(kind) => match kind {
                NodeKind::Number(value) => format!("{value:?}"),
                NodeKind::GetAxis { negative, positive } => format!(
                    "get_axis({}, {})",
                    literal(negative, node)?,
                    literal(positive, node)?
                ),
                NodeKind::IsActionPressed { action } => {
                    format!("is_action_pressed({})", literal(action, node)?)
                }
                NodeKind::IsActionJustPressed { action } => {
                    format!("is_action_just_pressed({})", literal(action, node)?)
                }
                NodeKind::Add => format!("{} + {}", operand("a"), operand("b")),
                NodeKind::Mul => format!("{} * {}", operand("a"), operand("b")),
                NodeKind::Compare(comparison) => {
                    source.uses_comparison = true;
                    let predicate = match comparison {
                        Comparison::Equal => "== 0",
                        Comparison::NotEqual => "!= 0",
                        Comparison::Less => "== -1",
                        Comparison::LessOrEqual => "in [-1, 0]",
                        Comparison::Greater => "== 1",
                        Comparison::GreaterOrEqual => "in [0, 1]",
                    };
                    format!(
                        "compare_numbers({}, {}) {predicate}",
                        operand("a"),
                        operand("b")
                    )
                }
                _ => continue,
            },
        };
        source.line(&format!("                let value_{node} = {expression};"))?;
    }
    Ok(())
}

fn value_ref(graph: &ValidatedGraph<'_>, node: NodeId) -> String {
    if matches!(graph.nodes[&node], NodeRef::Base(NodeKind::OnUpdate)) {
        "dt".into()
    } else {
        format!("value_{node}")
    }
}

fn literal(value: &str, node: NodeId) -> Result<String, GraphCompileError> {
    if value.len() > MAX_STRING_BYTES {
        return Err(GraphCompileError::StringTooLarge { node });
    }
    let mut escaped = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(escaped, "\\u{:04x}", u32::from(c));
            }
            c => escaped.push(c),
        }
    }
    escaped.push('"');
    Ok(escaped)
}

#[derive(Default)]
struct Source {
    text: String,
    uses_comparison: bool,
}

impl Source {
    fn line(&mut self, line: &str) -> Result<(), GraphCompileError> {
        if self.text.len() + line.len() + 1 > MAX_SOURCE_BYTES {
            return Err(GraphCompileError::SourceTooLarge);
        }
        self.text.push_str(line);
        self.text.push('\n');
        Ok(())
    }
}
