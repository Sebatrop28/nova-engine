use nova_scripting::{
    visual::{
        Comparison, Connection, GraphCompileError, GraphError, GraphRonError, NodeId, NodeKind,
        PortRef, PortType, VisualNode, VisualScriptGraph, VISUAL_SCRIPT_VERSION,
    },
    InputSnapshot, LogLevel, ScriptCommand, ScriptErrorKind, ScriptInstance, Transform2d,
};
use std::sync::Arc;

fn graph(
    nodes: Vec<(NodeId, NodeKind)>,
    edges: &[(NodeId, &str, NodeId, &str)],
) -> VisualScriptGraph {
    VisualScriptGraph {
        version: VISUAL_SCRIPT_VERSION,
        nodes: nodes
            .into_iter()
            .map(|(id, kind)| VisualNode { id, kind })
            .collect(),
        connections: edges
            .iter()
            .map(|&(from, out, to, input)| Connection {
                from: endpoint(from, out),
                to: endpoint(to, input),
            })
            .collect(),
    }
}

fn endpoint(node: NodeId, port: &str) -> PortRef {
    PortRef {
        node,
        port: port.into(),
    }
}

struct Input {
    held: bool,
    edge: bool,
}

impl InputSnapshot for Input {
    fn pressed(&self, action: &str) -> bool {
        self.held && action == "move"
    }

    fn just_pressed(&self, action: &str) -> bool {
        self.edge && action == "turn"
    }

    fn axis(&self, negative: &str, positive: &str) -> f64 {
        if (negative, positive) == ("left", "right") {
            1.0
        } else {
            0.0
        }
    }
}

#[test]
fn executes_ron_graph_through_sandbox_hooks() {
    use NodeKind::*;
    let message = "hello \"Rhai\" \\ ` ${not_code}\n\r\t\0é 🌱";
    let program = graph(
        vec![
            (1, OnStart),
            (2, OnUpdate),
            (3, SetPosition),
            (4, Number(2.0)),
            (5, Number(-1.0)),
            (
                6,
                Log {
                    message: message.into(),
                },
            ),
            (
                7,
                IsActionPressed {
                    action: "move".into(),
                },
            ),
            (8, Branch),
            (
                9,
                GetAxis {
                    negative: "left".into(),
                    positive: "right".into(),
                },
            ),
            (10, Mul),
            (11, Translate),
            (12, Add),
            (
                13,
                IsActionJustPressed {
                    action: "turn".into(),
                },
            ),
            (14, Branch),
            (15, Rotate),
            (16, Compare(Comparison::Greater)),
            (17, Branch),
            (
                18,
                Log {
                    message: "moved".into(),
                },
            ),
        ],
        &[
            (1, "out", 3, "in"),
            (4, "value", 3, "x"),
            (5, "value", 3, "y"),
            (3, "out", 6, "in"),
            (2, "out", 8, "in"),
            (7, "value", 8, "condition"),
            (8, "true", 11, "in"),
            (8, "false", 14, "in"),
            (11, "out", 14, "in"),
            (9, "value", 10, "a"),
            (2, "dt", 10, "b"),
            (10, "value", 11, "x"),
            (12, "value", 11, "y"),
            (5, "value", 12, "a"),
            (9, "value", 12, "b"),
            (13, "value", 14, "condition"),
            (14, "true", 15, "in"),
            (4, "value", 15, "radians"),
            (15, "out", 17, "in"),
            (16, "value", 17, "condition"),
            (4, "value", 16, "a"),
            (5, "value", 16, "b"),
            (17, "true", 18, "in"),
        ],
    );
    let parsed = VisualScriptGraph::from_ron(&program.to_ron().unwrap()).unwrap();
    assert_eq!(parsed, program);
    let source = parsed.compile_rhai().unwrap();
    assert!(source.contains("fn on_start() {"));
    assert!(source.contains("fn on_update(dt) {"));
    let mut reversed = parsed;
    reversed.nodes.reverse();
    reversed.connections.reverse();
    assert_eq!(reversed.compile_rhai().unwrap(), source);

    let mut script =
        ScriptInstance::from_source("visual graph", &source, Transform2d::default()).unwrap();
    assert_eq!(script.transform(), Transform2d::default());
    script.on_start().unwrap();
    assert_eq!(script.transform().position, [2.0, -1.0]);
    let logs = script.drain_logs();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].level, LogLevel::Info);
    assert_eq!(logs[0].message, message);

    script.on_update(0.5).unwrap();
    assert_eq!(script.transform().position, [2.0, -1.0]);
    assert_eq!(script.transform().rotation, 0.0);
    script
        .on_update_with_input(
            0.5,
            Arc::new(Input {
                held: true,
                edge: false,
            }),
        )
        .unwrap();
    assert_eq!(script.transform().position, [2.5, -1.0]);
    assert_eq!(script.transform().rotation, 0.0);
    assert!(script.drain_logs().is_empty());
    script
        .on_update_with_input(
            0.5,
            Arc::new(Input {
                held: false,
                edge: true,
            }),
        )
        .unwrap();
    assert_eq!(script.transform().position, [2.5, -1.0]);
    assert_eq!(script.transform().rotation, 2.0);
    let logs = script.drain_logs();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].message, "moved");
}

#[test]
fn compiles_and_executes_playback_nodes() {
    use NodeKind::*;
    let clip = "run \"fast\" \\ ` ${not_code}\n\0é";
    let program = graph(
        vec![
            (1, OnStart),
            (2, PlayAnimation { clip: clip.into() }),
            (3, PlayAudio),
            (4, OnUpdate),
            (5, SetAudioVolume),
            (6, StopAnimation),
            (7, StopAudio),
        ],
        &[
            (1, "out", 2, "in"),
            (2, "out", 3, "in"),
            (4, "out", 5, "in"),
            (4, "dt", 5, "volume"),
            (5, "out", 6, "in"),
            (6, "out", 7, "in"),
        ],
    );
    let parsed = VisualScriptGraph::from_ron(&program.to_ron().unwrap()).unwrap();
    assert_eq!(parsed, program);
    let source = parsed.compile_rhai().unwrap();
    let mut script =
        ScriptInstance::from_source("playback graph", &source, Transform2d::default()).unwrap();
    assert!(script.drain_commands().is_empty());
    script.on_start().unwrap();
    assert_eq!(
        script.drain_commands(),
        [
            ScriptCommand::PlayAnimation { clip: clip.into() },
            ScriptCommand::PlayAudio,
        ]
    );
    let error = script.on_update(1.5).unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Runtime);
    assert!(error.message.contains("audio volume"), "{error}");
    assert!(script.drain_commands().is_empty());
    script.on_update(0.25).unwrap();
    assert_eq!(
        script.drain_commands(),
        [
            ScriptCommand::SetAudioVolume { volume: 0.25 },
            ScriptCommand::StopAnimation,
            ScriptCommand::StopAudio,
        ]
    );
}

#[test]
fn compiler_rejects_oversized_playback_strings_and_missing_volume_input() {
    use NodeKind::*;
    let program = graph(
        vec![
            (1, OnStart),
            (
                2,
                PlayAnimation {
                    clip: "x".repeat(4097),
                },
            ),
        ],
        &[(1, "out", 2, "in")],
    );
    assert_eq!(
        program.compile_rhai(),
        Err(GraphCompileError::StringTooLarge { node: 2 })
    );
    let program = graph(
        vec![(1, OnStart), (2, SetAudioVolume)],
        &[(1, "out", 2, "in")],
    );
    assert_eq!(
        program.compile_rhai(),
        Err(GraphCompileError::Invalid(GraphError::MissingDataInput {
            port: endpoint(2, "volume"),
        }))
    );
}

#[test]
fn compiles_hand_authored_v1_ron_and_preserves_float_literals() {
    let program = VisualScriptGraph::from_ron(
        r#"(
        version: 1,
        nodes: [
            (id: 1, kind: OnStart),
            (id: 2, kind: Number(1.7976931348623157e308)),
            (id: 3, kind: Number(5e-324)),
            (id: 4, kind: SetPosition),
        ],
        connections: [
            (from: (node: 1, port: "out"), to: (node: 4, port: "in")),
            (from: (node: 2, port: "value"), to: (node: 4, port: "x")),
            (from: (node: 3, port: "value"), to: (node: 4, port: "y")),
        ],
    )"#,
    )
    .unwrap();
    let mut script = ScriptInstance::from_source(
        "literal graph",
        &program.compile_rhai().unwrap(),
        Transform2d::default(),
    )
    .unwrap();
    script.on_start().unwrap();
    script.on_update(1.0).unwrap();
    assert_eq!(script.transform().position, [f64::MAX, f64::from_bits(1)]);
}

#[test]
fn compare_operators_are_complementary_at_the_rhai_float_tolerance_boundary() {
    use NodeKind::*;
    for (comparison, a, b, expected) in [
        (Comparison::Greater, 1.0, 1.0 - f64::EPSILON, false),
        (Comparison::LessOrEqual, 1.0, 1.0 - f64::EPSILON, true),
        (Comparison::Less, 1.0 - f64::EPSILON, 1.0, false),
        (Comparison::GreaterOrEqual, 1.0 - f64::EPSILON, 1.0, true),
        (Comparison::Equal, 1.0, 1.0 - f64::EPSILON, true),
        (Comparison::NotEqual, 1.0, 1.0 - f64::EPSILON, false),
    ] {
        let program = graph(
            vec![
                (1, OnStart),
                (2, Number(a)),
                (3, Number(b)),
                (4, Compare(comparison)),
                (5, Branch),
                (
                    6,
                    Log {
                        message: "true".into(),
                    },
                ),
            ],
            &[
                (1, "out", 5, "in"),
                (2, "value", 4, "a"),
                (3, "value", 4, "b"),
                (4, "value", 5, "condition"),
                (5, "true", 6, "in"),
            ],
        );
        let source = program.compile_rhai().unwrap();
        let mut script =
            ScriptInstance::from_source("compare", &source, Transform2d::default()).unwrap();
        script.on_start().unwrap();
        assert_eq!(!script.drain_logs().is_empty(), expected, "{comparison:?}");
    }
}

#[test]
fn rhai_float_operators_have_gaps_at_the_tolerance_boundary_and_on_nonfinite_values() {
    let source = r#"
        fn on_start() {
            let a = 1.0;
            let b = 0.9999999999999998;
            let inf = 1.7976931348623157e308 * 2.0;
            let nan = inf * 0.0;
            if a == b && !(a > b) && !(a <= b) {
                log_info("tolerance boundary");
            }
            if is_infinite(inf) && !(inf > a) && !(-inf < a) {
                log_info("infinities");
            }
            if is_nan(nan) && !(nan == a) && !(nan != a) {
                log_info("NaN");
            }
        }
    "#;
    let mut script =
        ScriptInstance::from_source("raw Rhai comparisons", source, Transform2d::default())
            .unwrap();
    script.on_start().unwrap();
    assert_eq!(
        script
            .drain_logs()
            .into_iter()
            .map(|log| log.message)
            .collect::<Vec<_>>(),
        ["tolerance boundary", "infinities", "NaN"]
    );
}

#[test]
fn compare_operators_order_overflowed_values_and_treat_nan_as_unordered() {
    use NodeKind::*;
    let operators = [
        Comparison::Equal,
        Comparison::NotEqual,
        Comparison::Less,
        Comparison::LessOrEqual,
        Comparison::Greater,
        Comparison::GreaterOrEqual,
    ];
    for (a, b, outcomes) in [
        (7, 2, [false, true, false, false, true, true]),
        (8, 2, [false, true, true, true, false, false]),
        (2, 7, [false, true, true, true, false, false]),
        (2, 8, [false, true, false, false, true, true]),
        (7, 8, [false, true, false, false, true, true]),
        (7, 7, [true, false, false, true, false, true]),
        (8, 8, [true, false, false, true, false, true]),
        (9, 2, [false, true, false, false, false, false]),
        (2, 9, [false, true, false, false, false, false]),
        (9, 9, [false, true, false, false, false, false]),
    ] {
        for (comparison, expected) in operators.into_iter().zip(outcomes) {
            let program = graph(
                vec![
                    (1, OnStart),
                    (2, Number(1.0)),
                    (3, Number(f64::MAX)),
                    (4, Number(2.0)),
                    (5, Number(-2.0)),
                    (6, Number(0.0)),
                    (7, Mul),
                    (8, Mul),
                    (9, Mul),
                    (10, Compare(comparison)),
                    (11, Branch),
                    (
                        12,
                        Log {
                            message: "true".into(),
                        },
                    ),
                ],
                &[
                    (1, "out", 11, "in"),
                    (3, "value", 7, "a"),
                    (4, "value", 7, "b"),
                    (3, "value", 8, "a"),
                    (5, "value", 8, "b"),
                    (7, "value", 9, "a"),
                    (6, "value", 9, "b"),
                    (a, "value", 10, "a"),
                    (b, "value", 10, "b"),
                    (10, "value", 11, "condition"),
                    (11, "true", 12, "in"),
                ],
            );
            let source = program.compile_rhai().unwrap();
            let mut script =
                ScriptInstance::from_source("compare", &source, Transform2d::default()).unwrap();
            script.on_start().unwrap();
            assert_eq!(
                !script.drain_logs().is_empty(),
                expected,
                "{comparison:?} for nodes {a} and {b}"
            );
        }
    }
}

#[test]
fn validates_ports_types_and_connection_cardinality() {
    use NodeKind::*;
    let make = |edges: &[(NodeId, &str, NodeId, &str)]| {
        graph(
            vec![
                (1, OnStart),
                (2, IsActionPressed { action: "a".into() }),
                (3, Rotate),
                (4, Number(1.0)),
            ],
            edges,
        )
    };
    assert_eq!(
        make(&[(3, "out", 5, "in")]).validate(),
        Err(GraphError::MissingNode { node: 5 })
    );
    assert_eq!(
        make(&[(1, "oops", 3, "in")]).validate(),
        Err(GraphError::UnknownOutput {
            port: endpoint(1, "oops")
        })
    );
    assert_eq!(
        make(&[(1, "out", 3, "oops")]).validate(),
        Err(GraphError::UnknownInput {
            port: endpoint(3, "oops")
        })
    );
    assert_eq!(
        make(&[(2, "value", 3, "radians")]).compile_rhai(),
        Err(GraphCompileError::Invalid(GraphError::TypeMismatch {
            from: endpoint(2, "value"),
            to: endpoint(3, "radians"),
            output: PortType::Bool,
            input: PortType::Number,
        })),
    );
    assert_eq!(
        make(&[(1, "out", 3, "in"), (1, "out", 3, "in")]).validate(),
        Err(GraphError::MultipleFlowOutputs {
            port: endpoint(1, "out")
        }),
    );
    assert_eq!(
        make(&[(4, "value", 3, "radians"), (4, "value", 3, "radians")]).validate(),
        Err(GraphError::MultipleDataInputs {
            port: endpoint(3, "radians")
        }),
    );
    assert_eq!(
        make(&[]).validate(),
        Err(GraphError::MissingDataInput {
            port: endpoint(3, "radians")
        })
    );
}

#[test]
fn rejects_cycles_even_outside_hooks_and_dt_in_start() {
    use NodeKind::*;
    assert_eq!(
        graph(
            vec![(
                1,
                Log {
                    message: "loop".into()
                }
            )],
            &[(1, "out", 1, "in")]
        )
        .validate(),
        Err(GraphError::Cycle),
    );
    assert_eq!(
        graph(
            vec![(1, Number(1.0)), (2, Add), (3, Mul)],
            &[
                (1, "value", 2, "a"),
                (1, "value", 3, "a"),
                (2, "value", 3, "b"),
                (3, "value", 2, "b"),
            ]
        )
        .validate(),
        Err(GraphError::Cycle),
    );
    assert_eq!(
        graph(
            vec![(1, OnStart), (2, OnUpdate), (3, Add), (4, Rotate)],
            &[
                (1, "out", 4, "in"),
                (2, "dt", 3, "a"),
                (2, "dt", 3, "b"),
                (3, "value", 4, "radians"),
            ]
        )
        .validate(),
        Err(GraphError::UpdateDataInStart { node: 4 }),
    );
}

#[test]
fn distinguishes_bad_ron_and_unsupported_version() {
    assert!(matches!(
        VisualScriptGraph::from_ron("("),
        Err(GraphRonError::Parse(_))
    ));
    assert!(matches!(
        VisualScriptGraph::from_ron("(version: 2, nodes: [a_future_node], connections: [])"),
        Err(GraphRonError::Invalid(GraphError::UnsupportedVersion {
            version: 2
        })),
    ));
    assert_eq!(
        graph(vec![(1, NodeKind::OnStart), (1, NodeKind::OnUpdate)], &[]).validate(),
        Err(GraphError::DuplicateNode { node: 1 })
    );
    assert_eq!(
        graph(vec![(1, NodeKind::OnStart), (2, NodeKind::OnStart)], &[]).validate(),
        Err(GraphError::DuplicateEvent {
            first: 1,
            second: 2
        })
    );
    assert_eq!(
        graph(vec![(1, NodeKind::Number(f64::NAN))], &[]).validate(),
        Err(GraphError::NonFiniteNumber { node: 1 })
    );
}

#[test]
fn reports_generated_source_that_would_exceed_sandbox_limits() {
    use NodeKind::*;
    let message = "x".repeat(4097);
    let program = graph(
        vec![(1, OnStart), (2, Log { message })],
        &[(1, "out", 2, "in")],
    );
    assert_eq!(
        program.compile_rhai(),
        Err(GraphCompileError::StringTooLarge { node: 2 })
    );
    let mut nodes = vec![(1, OnStart)];
    let mut edges = Vec::new();
    for id in 2..=18 {
        nodes.push((
            id,
            Log {
                message: "x".repeat(4096),
            },
        ));
        edges.push((id - 1, "out", id, "in"));
    }
    assert_eq!(
        graph(nodes, &edges).compile_rhai(),
        Err(GraphCompileError::SourceTooLarge)
    );
    let mut nodes = vec![(1, OnStart), (2, Rotate), (3, Number(1.0))];
    let mut edges = vec![(1, "out", 2, "in")];
    for id in 4..=130 {
        nodes.push((id, Add));
        edges.extend([(id - 1, "value", id, "a"), (3, "value", id, "b")]);
    }
    edges.push((130, "value", 2, "radians"));
    assert_eq!(
        graph(nodes, &edges).compile_rhai(),
        Err(GraphCompileError::TooManyValues { node: 2 })
    );
}
