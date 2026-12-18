use std::{path::Path, process::Command};

#[test]
fn runtime_runs_audio_scene_headlessly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO_BIN_EXE_nova_runtime"))
        .current_dir(root)
        .args([
            "--headless",
            "--assets",
            "assets",
            "assets/scenes/audio.ron",
        ])
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "runtime exited with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
