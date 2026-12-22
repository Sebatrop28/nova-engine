use nova_core::{Scene, Script};
use nova_scripting::{RpgEventCommand, RpgState, ScriptInstance, Transform2d};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(format!("nova project {}", nova_assets::AssetId::generate()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn write(&self, relative: &str, contents: impl AsRef<[u8]>) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn write_audio(&self, relative: &str) {
        self.write(
            &format!("{relative}/chime.wav"),
            include_bytes!("../../../assets/audio/chime.wav"),
        );
        self.write(
            &format!("{relative}/chime.wav.meta.ron"),
            include_bytes!("../../../assets/audio/chime.wav.meta.ron"),
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn runtime(cwd: &Path) -> Command {
    runtime_with_ticks(cwd, "2")
}

fn runtime_with_ticks(cwd: &Path, ticks: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nova_runtime"));
    command
        .current_dir(cwd)
        .args(["--headless", "--ticks", ticks])
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1");
    command
}

fn logs(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn lantern_trail_replay_transfers_to_ruins_and_lights_beacon() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lantern_trail");
    let output = runtime_with_ticks(&project, "840")
        .args(["--input-replay", "replays/lantern.ron"])
        .output()
        .unwrap();
    let logs = logs(&output);
    assert!(output.status.success(), "{logs}");
    assert!(
        !logs
            .lines()
            .any(|line| line.contains("WARN") || line.contains("ERROR")),
        "{logs}"
    );
    let mut remaining = logs.as_str();
    for milestone in [
        "Starting scene: Lantern Trail | 01 - Aldea del Valle",
        "Lantern received from Alba",
        "Starting scene: Lantern Trail | 02 - Ruinas del Faro",
        "Amber spark collected",
        "Mint spark collected",
        "Lantern Trail complete",
    ] {
        let (_, after) = remaining
            .split_once(milestone)
            .unwrap_or_else(|| panic!("missing or out-of-order milestone {milestone:?}:\n{logs}"));
        remaining = after;
    }
}

#[test]
fn lantern_trail_gate_does_not_apply_ruins_state_before_transfer() {
    let mut state = RpgState::default();
    state.set_switch("has_lantern", true).unwrap();
    let mut gate = ScriptInstance::from_source_with_rpg_state(
        "gate.rhai",
        include_str!("../../../examples/lantern_trail/scenes/gate.rhai"),
        Transform2d::default(),
        state,
    )
    .unwrap();
    gate.on_trigger("Player").unwrap();

    assert_eq!(
        gate.drain_rpg_commands(),
        [RpgEventCommand::TransferMap {
            scene_path: "ruins.ron".into(),
            x: 72.0,
            y: -168.0,
        }]
    );
    assert!(!gate.rpg_state().get_switch("in_ruins"));
}

#[test]
fn explicit_project_resolves_scene_assets_and_input_from_another_directory() {
    let fixture = Fixture::new();
    fixture.write(
        "game data/project.ron",
        r#"(
            version: 1,
            name: "Project",
            entry_scene: "levels/start.ron",
            asset_root: "game media",
            input_map: Some((bindings: {"project_action": [KeyJ]})),
        )"#,
    );
    let mut scene = Scene::from_ron(include_str!("../../../assets/scenes/audio.ron")).unwrap();
    scene.name = "Project entry".into();
    let entity = scene.entities()[0].id();
    *scene.script_mut(entity).unwrap() = Some(Script {
        path: "input.rhai".into(),
    });
    fixture.write("game data/levels/start.ron", scene.to_ron().unwrap());
    fixture.write(
        "game data/levels/input.rhai",
        r#"fn on_update(dt) {
            if is_action_just_pressed("project_action") {
                log_info("project action received");
            }
        }"#,
    );
    fixture.write_audio("game data/game media");
    fixture.write("replay.ron", "{0: [KeyJ]}");
    let output = runtime(&fixture.0)
        .args(["--project", "game data", "--input-replay", "replay.ron"])
        .output()
        .unwrap();
    let project_logs = logs(&output);
    assert!(output.status.success(), "{project_logs}");
    assert!(
        project_logs.contains("Starting scene: Project entry"),
        "{project_logs}"
    );
    assert!(
        project_logs.contains("project action received"),
        "{project_logs}"
    );

    scene.name = "CLI entry".into();
    fixture.write("levels/override.ron", scene.to_ron().unwrap());
    fixture.write(
        "levels/input.rhai",
        r#"fn on_update(dt) {
            if is_action_just_pressed("cli_action") {
                log_info("CLI action received");
            }
        }"#,
    );
    fixture.write_audio("cli assets");
    fixture.write(
        "override-input.ron",
        r#"(bindings: {"cli_action": [KeyJ]})"#,
    );
    fs::remove_dir_all(fixture.0.join("game data/game media")).unwrap();
    let output = runtime(&fixture.0)
        .args([
            "--project",
            "game data",
            "--assets",
            "cli assets",
            "--input-map",
            "override-input.ron",
            "--input-replay",
            "replay.ron",
            "levels/override.ron",
        ])
        .output()
        .unwrap();
    let cli_logs = logs(&output);
    assert!(output.status.success(), "{cli_logs}");
    assert!(cli_logs.contains("Starting scene: CLI entry"), "{cli_logs}");
    assert!(cli_logs.contains("CLI action received"), "{cli_logs}");
}

#[test]
fn detects_working_directory_manifest_with_only_export_fields() {
    let fixture = Fixture::new();
    fixture.write(
        "project.ron",
        r#"(version: 1, name: "Export project", entry_scene: "scenes/start.ron")"#,
    );
    fixture.write(
        "scenes/start.ron",
        include_str!("../../../assets/scenes/audio.ron"),
    );
    fixture.write_audio("assets");
    let output = runtime(&fixture.0).output().unwrap();
    let logs = logs(&output);
    assert!(output.status.success(), "{logs}");
    assert!(
        logs.contains("Starting scene: NOVA Runtime — Audio"),
        "{logs}"
    );
}

#[test]
fn loads_legacy_embedded_scene_without_manifest_paths() {
    let fixture = Fixture::new();
    fixture.write(
        "project.ron",
        r#"(name: "Legacy", scenes: [(name: "Legacy entry", entities: [
            (name: "Player", position: (1.0, 2.0)),
        ])])"#,
    );
    let output = runtime(&fixture.0)
        .args(["--project", "."])
        .output()
        .unwrap();
    let logs = logs(&output);
    assert!(output.status.success(), "{logs}");
    assert!(logs.contains("Starting scene: Legacy entry"), "{logs}");
}

#[test]
fn reports_missing_manifest_entry_scene_and_asset_root() {
    let fixture = Fixture::new();
    let output = runtime(&fixture.0)
        .args(["--project", "missing project"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(logs(&output).contains("project.ron"), "{}", logs(&output));

    fixture.write("start.ron", Scene::new("Entry").to_ron().unwrap());
    for (manifest, missing) in [
        (
            r#"(name: "Game", entry_scene: "missing.ron")"#,
            "missing.ron",
        ),
        (
            r#"(name: "Game", entry_scene: "start.ron", asset_root: "missing assets")"#,
            "missing assets",
        ),
    ] {
        fixture.write("project.ron", manifest);
        let output = runtime(&fixture.0).output().unwrap();
        let logs = logs(&output);
        assert!(!output.status.success(), "{logs}");
        assert!(logs.contains(missing), "{logs}");
    }
}
