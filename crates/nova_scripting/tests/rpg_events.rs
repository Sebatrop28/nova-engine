use nova_scripting::{
    RpgEventCommand::*, RpgState, RpgStateError, ScriptCommand, ScriptErrorKind, ScriptInstance,
    Transform2d, MAX_RPG_EVENT_COMMANDS,
};

#[test]
fn sandbox_dispatches_requests_and_reads_seeded_state() {
    let mut state = RpgState::default();
    state.set_switch("entrance", true).unwrap();
    state.set_var("gold", 5.0).unwrap();
    let mut instance = ScriptInstance::from_source_with_rpg_state(
        "quest",
        r#"
const entrance_open = get_switch("entrance");
const old_gold = get_var("gold");
fn on_start() {
    if global::entrance_open && !get_switch("unknown") && get_var("unknown") == 0.0 {
        show_dialogue("Guard", "Welcome!");
        show_choices("Enter?", ["Yes", "No"]);
    }
    set_switch("entrance", false);
    if !get_switch("entrance") {
        set_var("gold", global::old_gold + 1.5);
        if get_var("gold") == 6.5 {
            give_item("potion", 2);
            remove_item("key", 1.0);
            heal_party(5);
            transfer_map("scenes/castle.ron", 5, -3.5);
            start_battle("slimes");
            save_game(0);
            load_game(1.0);
        }
    }
}
fn on_update(dt) {
    set_var("counter", 7);
    if get_switch("entrance") {
        transfer_map("scenes/exit.ron", 1.5, 0);
    }
}
"#,
        Transform2d::default(),
        state,
    )
    .unwrap();
    assert!(instance.drain_rpg_commands().is_empty());
    instance.on_start().unwrap();
    assert_eq!(
        instance.drain_rpg_commands(),
        [
            ShowDialogue {
                speaker: "Guard".into(),
                text: "Welcome!".into()
            },
            ShowChoices {
                prompt: "Enter?".into(),
                choices: vec!["Yes".into(), "No".into()]
            },
            SetSwitch {
                name: "entrance".into(),
                value: false
            },
            SetVar {
                name: "gold".into(),
                value: 6.5
            },
            GiveItem {
                item_id: "potion".into(),
                qty: 2
            },
            RemoveItem {
                item_id: "key".into(),
                qty: 1
            },
            HealParty { amount: 5.0 },
            TransferMap {
                scene_path: "scenes/castle.ron".into(),
                x: 5.0,
                y: -3.5
            },
            StartBattle {
                troop_id: "slimes".into()
            },
            SaveGame { slot: 0 },
            LoadGame { slot: 1 },
        ]
    );
    assert!(!instance.rpg_state().get_switch("entrance"));
    assert_eq!(instance.rpg_state().get_var("gold"), 6.5);
    instance
        .rpg_state_mut()
        .set_switch("entrance", true)
        .unwrap();
    assert!(instance.drain_rpg_commands().is_empty());
    instance.on_update(0.1).unwrap();
    assert_eq!(
        instance.drain_rpg_commands(),
        [
            SetVar {
                name: "counter".into(),
                value: 7.0
            },
            TransferMap {
                scene_path: "scenes/exit.ron".into(),
                x: 1.5,
                y: 0.0
            },
        ]
    );
    assert!(instance.drain_rpg_commands().is_empty());
}

#[test]
fn rpg_queue_keeps_the_most_recent_requests_without_evicting_playback() {
    let source = format!(
        "play_audio(); for i in 0..{} {{ save_game(i); }}",
        MAX_RPG_EVENT_COMMANDS + 3
    );
    let mut instance =
        ScriptInstance::from_source("queue", &source, Transform2d::default()).unwrap();
    assert_eq!(instance.drain_commands(), [ScriptCommand::PlayAudio]);
    let commands = instance.drain_rpg_commands();
    assert_eq!(commands.len(), MAX_RPG_EVENT_COMMANDS);
    for (index, command) in commands.into_iter().enumerate() {
        assert_eq!(
            command,
            SaveGame {
                slot: (index + 3) as u32
            }
        );
    }
    assert!(instance.drain_rpg_commands().is_empty());
}

#[test]
fn bad_arguments_do_not_enqueue_or_mutate_state() {
    let big = "a".repeat(3000);
    for call in [
        r#"show_dialogue("Guard", "");"#.into(),
        r#"show_choices("?", []);"#.into(),
        r#"show_choices("?", ["yes", 1]);"#.into(),
        format!(r#"show_choices("?", ["{big}", "{big}"]);"#),
        r#"set_switch("", true);"#.into(),
        r#"set_switch("door", 1);"#.into(),
        format!(r#"set_var("{}", 1);"#, "a".repeat(65)),
        r#"set_var("gold", 1.0e308 * 2.0);"#.into(),
        r#"give_item("potion", 1.25);"#.into(),
        r#"give_item("potion", 4294967296);"#.into(),
        r#"remove_item("potion", 0);"#.into(),
        r#"heal_party(-1);"#.into(),
        r#"transfer_map("", 0, 0);"#.into(),
        r#"transfer_map("castle", 1.0e308 * 2.0, 0);"#.into(),
        r#"start_battle("");"#.into(),
        "save_game(-1);".into(),
        "load_game(0.5);".into(),
    ] {
        let mut instance = ScriptInstance::from_source(
            "invalid",
            &format!("fn on_start() {{ {call} }}"),
            Transform2d::default(),
        )
        .unwrap();
        instance.rpg_state_mut().set_var("gold", 5.0).unwrap();
        assert_eq!(
            instance.on_start().unwrap_err().kind,
            ScriptErrorKind::Runtime,
            "{call}"
        );
        assert!(instance.drain_rpg_commands().is_empty(), "{call}");
        assert_eq!(instance.rpg_state().get_var("gold"), 5.0, "{call}");
    }
}

#[test]
fn rpg_state_is_bounded_and_existing_keys_can_still_change() {
    let mut state = RpgState::default();
    for index in 0..32 {
        let name = format!("key_{index}");
        state.set_switch(&name, true).unwrap();
        state.set_var(&name, f64::from(index)).unwrap();
    }
    assert_eq!(
        state.set_switch("extra", true),
        Err(RpgStateError::KeyLimit)
    );
    assert_eq!(state.set_var("extra", 1.0), Err(RpgStateError::KeyLimit));
    state.set_switch("key_0", false).unwrap();
    state.set_var("key_0", 10.0).unwrap();
    assert!(!state.get_switch("key_0"));
    assert_eq!(state.get_var("key_0"), 10.0);

    let mut instance = ScriptInstance::from_source_with_rpg_state(
        "limit",
        r#"fn on_start() { set_switch("extra", true); }"#,
        Transform2d::default(),
        state,
    )
    .unwrap();
    let error = instance.on_start().unwrap_err();
    assert!(
        error.message.contains("RPG state key limit exceeded"),
        "{error}"
    );
    assert!(!instance.rpg_state().get_switch("extra"));
    assert!(instance.drain_rpg_commands().is_empty());
}

#[test]
fn rpg_host_functions_do_not_bypass_the_sandbox() {
    for call in [
        r#"eval("save_game(1)")"#,
        r#"read_file("slot1")"#,
        r#"show_choices("?", ["yes", ["nested"]])"#,
    ] {
        assert!(ScriptInstance::from_source("blocked", call, Transform2d::default()).is_err());
    }
    match ScriptInstance::from_source("budget", "loop { load_game(0); }", Transform2d::default()) {
        Err(error) => assert_eq!(error.kind, ScriptErrorKind::OperationLimit),
        Ok(_) => panic!("a loop issuing RPG commands must run out of operations"),
    }
}
