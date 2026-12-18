use nova_scripting::{
    InputSnapshot, LogEntry, LogLevel, ScriptError, ScriptErrorKind, ScriptInstance, Transform2d,
};
use std::{path::Path, sync::Arc};

#[test]
fn numeric_state_persists_per_instance_and_enforces_its_key_budget() {
    let source = r#"
        fn on_start() { set_state("cargo", 2.0); }
        fn on_update(dt) { set_position(get_state("cargo"), get_state("unknown")); }
        fn on_trigger(other) {
            for i in 0..32 { set_state(to_string(i), 1.0); }
        }
    "#;
    let make =
        || ScriptInstance::from_source("state.rhai", source, Transform2d::default()).unwrap();
    let mut first = make();
    let mut second = make();
    first.on_start().unwrap();
    first.on_update(0.0).unwrap();
    second.on_update(0.0).unwrap();
    assert_eq!(first.transform().position, [2.0, 0.0]);
    assert_eq!(second.transform().position, [0.0, 0.0]);
    assert!(first
        .on_trigger("any")
        .unwrap_err()
        .to_string()
        .contains("numeric state key limit exceeded"));
}

#[test]
fn file_lifecycle_updates_transform_and_keeps_scope_between_ticks() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/move.rhai");
    let mut script = ScriptInstance::from_file(
        path,
        Transform2d {
            position: [5.0, 8.0],
            rotation: 0.5,
            scale: [1.0, 4.0],
        },
    )
    .unwrap();
    assert_eq!(script.transform().position, [5.0, 8.0]);
    script.on_start().unwrap();
    assert_eq!(script.transform().position, [6.0, 7.0]);

    script.on_update(0.25).unwrap();
    script.on_update(0.5).unwrap();
    assert_eq!(
        script.transform(),
        Transform2d {
            position: [7.25, 7.0],
            rotation: 1.25,
            scale: [4.0, 1.0],
        },
    );
    assert_eq!(
        script.drain_logs(),
        [
            (LogLevel::Info, "loaded"),
            (LogLevel::Warn, "started"),
            (LogLevel::Error, "updated"),
            (LogLevel::Error, "updated"),
        ]
        .map(|(level, message)| LogEntry {
            level,
            message: message.into(),
        }),
    );
    assert!(script.drain_logs().is_empty());
}

#[test]
fn input_queries_use_only_the_current_update_snapshot() {
    struct Frame;
    impl InputSnapshot for Frame {
        fn pressed(&self, action: &str) -> bool {
            action == "right"
        }

        fn just_pressed(&self, action: &str) -> bool {
            action == "right"
        }

        fn axis(&self, negative: &str, positive: &str) -> f64 {
            f64::from(u8::from(self.pressed(positive)))
                - f64::from(u8::from(self.pressed(negative)))
        }
    }

    let mut script = ScriptInstance::from_source(
        "input.rhai",
        r#"
            let initially_held = is_action_pressed("right");
            fn axis() { get_axis("left", "right") }
            fn on_start() {
                set_scale(axis(), axis());
            }
            fn on_update(dt) {
                set_position(axis() * dt, get_axis("right", "left") * dt);
                if is_action_pressed("right") && !initially_held {
                    set_scale(2.0, 2.0);
                }
                if is_action_just_pressed("right") {
                    set_rotation(get_rotation() + 1.0);
                }
            }
        "#,
        Transform2d::default(),
    )
    .unwrap();

    script.on_update_with_input(0.25, Arc::new(Frame)).unwrap();
    assert_eq!(script.transform().position, [0.25, -0.25]);
    assert_eq!(script.transform().scale, [2.0; 2]);
    assert_eq!(script.transform().rotation, 1.0);
    script.on_start().unwrap();
    assert_eq!(script.transform().scale, [0.0; 2]);
    script.on_update(0.25).unwrap();
    assert_eq!(script.transform().position, [0.0; 2]);
    assert_eq!(script.transform().scale, [0.0; 2]);
    assert_eq!(script.transform().rotation, 1.0);
}

#[test]
fn source_instances_keep_separate_transforms_and_accept_host_changes() {
    let source = "fn on_update(dt) { set_rotation(get_rotation() + dt); log_info(\"tick\"); }";
    let mut first =
        ScriptInstance::from_source("first.rhai", source, Transform2d::default()).unwrap();
    let mut second =
        ScriptInstance::from_source("second.rhai", source, Transform2d::default()).unwrap();

    first.on_start().unwrap();
    first.set_transform(Transform2d {
        rotation: 1.0,
        ..Default::default()
    });
    first.on_update(0.5).unwrap();
    assert_eq!(first.transform().rotation, 1.5);
    assert_eq!(second.transform(), Transform2d::default());
    assert!(second.drain_logs().is_empty());

    let mut empty = ScriptInstance::from_source("empty.rhai", "", Transform2d::default()).unwrap();
    empty.on_start().unwrap();
    empty.on_update(1.0).unwrap();
}

#[test]
fn both_hooks_can_read_initialized_global_constants() {
    let mut script = ScriptInstance::from_source(
        "constants.rhai",
        r#"
            const SPEED = 3.0 * 2.0;
            log_info("initialized");
            fn on_start() { set_rotation(global::SPEED); }
            fn on_update(dt) { set_rotation(get_rotation() + global::SPEED * dt); }
        "#,
        Transform2d::default(),
    )
    .unwrap();

    script.on_start().unwrap();
    assert_eq!(script.transform().rotation, 6.0);
    script.on_update(0.5).unwrap();
    assert_eq!(script.transform().rotation, 9.0);
    assert_eq!(script.drain_logs().len(), 1);
}

fn load_error(name: &str, source: &str) -> ScriptError {
    ScriptInstance::from_source(name, source, Transform2d::default())
        .err()
        .expect("script should fail to load")
}

#[test]
fn syntax_runtime_and_io_errors_include_script_context() {
    let syntax = load_error("syntax.rhai", "\nfn on_update( { }");
    assert_eq!(syntax.kind, ScriptErrorKind::Syntax);
    assert_eq!(syntax.script_name, "syntax.rhai");
    assert_eq!(syntax.line, Some(2));
    assert!(syntax.column.is_some());
    assert!(syntax.to_string().starts_with("syntax.rhai:2:"));

    let mut script = ScriptInstance::from_source(
        "runtime.rhai",
        "fn broken() {\n  undefined_call();\n}\nfn on_start() { broken(); }",
        Transform2d::default(),
    )
    .unwrap();
    let runtime = script.on_start().unwrap_err();
    assert_eq!(runtime.kind, ScriptErrorKind::Runtime);
    assert_eq!(runtime.script_name, "runtime.rhai");
    assert_eq!(runtime.line, Some(2));
    assert!(runtime.column.is_some());
    assert!(runtime.message.contains("undefined_call"));

    let init = load_error("init.rhai", "throw \"initialization failed\";");
    assert_eq!(init.kind, ScriptErrorKind::Runtime);
    assert!(init.message.contains("initialization failed"));

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/missing.rhai");
    let io = ScriptInstance::from_file(&path, Transform2d::default())
        .err()
        .expect("missing file should fail to load");
    assert_eq!(io.kind, ScriptErrorKind::Io);
    assert_eq!(io.script_name, path.to_string_lossy());
    assert_eq!(io.line, None);
}

#[test]
fn operations_are_limited_during_initialization_and_hooks() {
    let init = load_error("spin.rhai", "loop {}");
    assert_eq!(init.kind, ScriptErrorKind::OperationLimit);
    assert_eq!(init.script_name, "spin.rhai");

    let mut script = ScriptInstance::from_source(
        "tick.rhai",
        "fn spin() { let i = 0; loop { i += 1; } } fn on_update(dt) { if dt > 0.0 { spin(); } }",
        Transform2d::default(),
    )
    .unwrap();
    let error = script.on_update(1.0).unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::OperationLimit);
    assert_eq!(error.script_name, "tick.rhai");
    assert!(error.message.contains("Too many operations"));
    script.on_update(0.0).unwrap();
}

#[test]
fn initialization_rejects_oversized_array_after_indexed_write() {
    let error = load_error(
        "init-limits.rhai",
        "let values = [0, 0]; let part = [0]; for n in 0..8 { part = part + part; }
         values[0] = part;",
    );
    assert_eq!(error.kind, ScriptErrorKind::Runtime);
    assert!(error.message.contains("Size of array"), "{error}");
}

#[test]
fn initialization_rejects_oversized_string_data_after_indexed_writes() {
    let error = load_error(
        "init-limits.rhai",
        r#"let values = ["", ""]; let part = "ab"; for n in 0..11 { part += part; }
           values[0] = part; values[1] = part;"#,
    );
    assert_eq!(error.kind, ScriptErrorKind::Runtime);
    assert!(error.message.contains("Length of string"), "{error}");
}

#[test]
fn indexed_writes_in_hooks_cannot_leave_oversized_state() {
    let mut script = ScriptInstance::from_source(
        "hook-limits.rhai",
        "let values = [0, 0]; let part = [0]; for n in 0..8 { part = part + part; }
         fn on_update(dt) { values[0] = part; }",
        Transform2d::default(),
    )
    .unwrap();
    let error = script.on_update(0.0).unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Runtime);
    assert!(error.message.contains("Size of array"), "{error}");
}

#[test]
fn oversized_push_cannot_leave_persistent_state_usable() {
    let mut script = ScriptInstance::from_source(
        "push-limit.rhai",
        "let values = [0]; for n in 0..8 { values = values + values; }
         fn on_update(dt) { if dt > 0.0 { push(values, 1); } else { log_info(\"tick\"); } }",
        Transform2d::default(),
    )
    .unwrap();
    let error = script.on_update(1.0).unwrap_err();
    assert!(error.message.contains("Size of array"), "{error}");
    assert!(script.on_update(0.0).is_err());
    assert!(script.drain_logs().is_empty());
}

#[test]
fn sandbox_rejects_imports_dynamic_evaluation_and_filesystem_calls() {
    for source in [
        "import \"move\" as other;",
        "eval(\"40 + 2\");",
        "let m = #{};",
    ] {
        assert_eq!(
            load_error("restricted.rhai", source).kind,
            ScriptErrorKind::Syntax
        );
    }
    for (source, function) in [
        ("read_file(\"move.rhai\");", "read_file"),
        ("sleep(0);", "sleep"),
    ] {
        let error = load_error("restricted.rhai", source);
        assert_eq!(error.kind, ScriptErrorKind::Runtime);
        assert!(error.message.contains(function));
    }
}
