use nova_scripting::{
    visual::{
        Connection, GraphCompileError, GraphError, NodeId, NodeKind, PortRef, PortType,
        RpgNodeKind::{self, *},
        RpgVisualNode, RpgVisualScriptGraph, VISUAL_SCRIPT_VERSION,
    },
    RpgEventCommand, ScriptInstance, Transform2d,
};

fn graph(
    nodes: Vec<(NodeId, RpgNodeKind)>,
    edges: &[(NodeId, &str, NodeId, &str)],
) -> RpgVisualScriptGraph {
    let port = |node, name: &str| PortRef {
        node,
        port: name.into(),
    };
    RpgVisualScriptGraph {
        version: VISUAL_SCRIPT_VERSION,
        nodes: nodes
            .into_iter()
            .map(|(id, kind)| RpgVisualNode { id, kind })
            .collect(),
        connections: edges
            .iter()
            .map(|&(from, out, to, input)| Connection {
                from: port(from, out),
                to: port(to, input),
            })
            .collect(),
    }
}

#[test]
fn rpg_graph_round_trips_and_executes_every_rpg_node() {
    let text = "Hello \"traveler\"! \\ ` ${not_code}\né";
    let program = graph(
        vec![
            (1, NodeKind::OnStart.into()),
            (2, NodeKind::Number(2.0).into()),
            (3, Bool(true)),
            (
                4,
                SetSwitch {
                    name: "opened".into(),
                },
            ),
            (
                5,
                GetSwitch {
                    name: "opened".into(),
                },
            ),
            (6, NodeKind::Branch.into()),
            (
                7,
                ShowDialogue {
                    speaker: "Guard".into(),
                    text: text.into(),
                },
            ),
            (
                8,
                ShowChoices {
                    prompt: "Enter?\n".into(),
                    choices: vec!["\"Yes\"".into(), "No\\".into()],
                },
            ),
            (
                9,
                SetVar {
                    name: "gold".into(),
                },
            ),
            (
                10,
                GetVar {
                    name: "gold".into(),
                },
            ),
            (
                11,
                GiveItem {
                    item_id: "potion".into(),
                },
            ),
            (
                12,
                RemoveItem {
                    item_id: "key".into(),
                },
            ),
            (13, HealParty),
            (
                14,
                TransferMap {
                    scene_path: "scenes/town.ron".into(),
                },
            ),
            (
                15,
                StartBattle {
                    troop_id: "slimes".into(),
                },
            ),
            (16, SaveGame),
            (17, LoadGame),
        ],
        &[
            (1, "out", 4, "in"),
            (3, "value", 4, "value"),
            (4, "out", 6, "in"),
            (5, "value", 6, "condition"),
            (6, "true", 7, "in"),
            (7, "out", 8, "in"),
            (8, "out", 9, "in"),
            (2, "value", 9, "value"),
            (9, "out", 11, "in"),
            (10, "value", 11, "qty"),
            (11, "out", 12, "in"),
            (2, "value", 12, "qty"),
            (12, "out", 13, "in"),
            (2, "value", 13, "amount"),
            (13, "out", 14, "in"),
            (10, "value", 14, "x"),
            (2, "value", 14, "y"),
            (14, "out", 15, "in"),
            (15, "out", 16, "in"),
            (2, "value", 16, "slot"),
            (16, "out", 17, "in"),
            (10, "value", 17, "slot"),
        ],
    );
    let round_trip = RpgVisualScriptGraph::from_ron(&program.to_ron().unwrap()).unwrap();
    assert_eq!(program, round_trip);
    let source = round_trip.compile_rhai().unwrap();
    let mut script =
        ScriptInstance::from_source("rpg graph", &source, Transform2d::default()).unwrap();
    script.on_start().unwrap();
    assert_eq!(
        script.drain_rpg_commands(),
        [
            RpgEventCommand::SetSwitch {
                name: "opened".into(),
                value: true
            },
            RpgEventCommand::ShowDialogue {
                speaker: "Guard".into(),
                text: text.into()
            },
            RpgEventCommand::ShowChoices {
                prompt: "Enter?\n".into(),
                choices: vec!["\"Yes\"".into(), "No\\".into()]
            },
            RpgEventCommand::SetVar {
                name: "gold".into(),
                value: 2.0
            },
            RpgEventCommand::GiveItem {
                item_id: "potion".into(),
                qty: 2
            },
            RpgEventCommand::RemoveItem {
                item_id: "key".into(),
                qty: 2
            },
            RpgEventCommand::HealParty { amount: 2.0 },
            RpgEventCommand::TransferMap {
                scene_path: "scenes/town.ron".into(),
                x: 2.0,
                y: 2.0
            },
            RpgEventCommand::StartBattle {
                troop_id: "slimes".into()
            },
            RpgEventCommand::SaveGame { slot: 2 },
            RpgEventCommand::LoadGame { slot: 2 },
        ]
    );
}

#[test]
fn rpg_graph_rejects_bad_wiring_and_invalid_fields() {
    let bad_type = graph(
        vec![
            (
                1,
                GetVar {
                    name: "gold".into(),
                },
            ),
            (
                2,
                SetSwitch {
                    name: "opened".into(),
                },
            ),
        ],
        &[(1, "value", 2, "value")],
    );
    assert!(matches!(
        bad_type.compile_rhai(),
        Err(GraphCompileError::Invalid(GraphError::TypeMismatch {
            output: PortType::Number,
            input: PortType::Bool,
            ..
        }))
    ));
    let missing = graph(
        vec![(
            1,
            TransferMap {
                scene_path: "town".into(),
            },
        )],
        &[],
    );
    assert_eq!(
        missing.validate(),
        Err(GraphError::MissingDataInput {
            port: PortRef {
                node: 1,
                port: "x".into()
            },
        })
    );
    let cycle = graph(
        vec![(
            1,
            StartBattle {
                troop_id: "slimes".into(),
            },
        )],
        &[(1, "out", 1, "in")],
    );
    assert_eq!(cycle.validate(), Err(GraphError::Cycle));
    for kind in [
        ShowDialogue {
            speaker: "x".repeat(4097),
            text: "hello".into(),
        },
        ShowChoices {
            prompt: "Enter?".into(),
            choices: vec![],
        },
        ShowChoices {
            prompt: "Enter?".into(),
            choices: vec!["a".into(); 257],
        },
        ShowChoices {
            prompt: "Enter?".into(),
            choices: vec!["a".repeat(3000); 2],
        },
        GetSwitch {
            name: String::new(),
        },
        GetVar {
            name: "a".repeat(65),
        },
        GiveItem {
            item_id: String::new(),
        },
        TransferMap {
            scene_path: String::new(),
        },
    ] {
        assert_eq!(
            graph(vec![(1, kind)], &[]).validate(),
            Err(GraphError::InvalidRpgFields { node: 1 })
        );
    }
}

#[test]
fn rpg_nodes_respect_hook_data_restrictions() {
    let program = graph(
        vec![
            (1, NodeKind::OnStart.into()),
            (2, NodeKind::OnUpdate.into()),
            (3, HealParty),
        ],
        &[(1, "out", 3, "in"), (2, "dt", 3, "amount")],
    );
    assert_eq!(
        program.validate(),
        Err(GraphError::UpdateDataInStart { node: 3 })
    );
    let mut update = program;
    update.connections[0].from.node = 2;
    let mut script = ScriptInstance::from_source(
        "update graph",
        &update.compile_rhai().unwrap(),
        Transform2d::default(),
    )
    .unwrap();
    script.on_update(0.5).unwrap();
    assert_eq!(
        script.drain_rpg_commands(),
        [RpgEventCommand::HealParty { amount: 0.5 }]
    );
}
