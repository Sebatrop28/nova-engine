use std::{path::Path, process::Command};

#[test]
fn runtime_executes_visual_script_scene_headlessly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO_BIN_EXE_nova_runtime"))
        .current_dir(root)
        .args([
            "--headless",
            "--ticks",
            "3",
            "assets/scenes/visual_scripted.ron",
        ])
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let logs = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{logs}");
    assert!(
        logs.contains("[script Runner (visual_scripted.vscript.ron)] visual script started"),
        "{logs}"
    );
    assert!(!logs.contains("failed on entity"), "{logs}");
}
