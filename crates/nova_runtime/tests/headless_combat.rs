use std::{path::Path, process::Command};

#[test]
fn runtime_delivers_combat_callbacks_and_applies_damage_headlessly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO_BIN_EXE_nova_runtime"))
        .current_dir(root)
        .args(["--headless", "--ticks", "4", "assets/scenes/combat.ron"])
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
    let start = logs.find("starting health: 10").expect(&logs);
    let trigger = logs.find("trigger: Hazard; health: 7").expect(&logs);
    let collision = logs.find("collision: Floor; health: 7").expect(&logs);
    assert!(start < trigger && trigger < collision, "{logs}");
    assert_eq!(logs.matches("trigger: Hazard;").count(), 1, "{logs}");
    assert_eq!(logs.matches("collision: Floor;").count(), 1, "{logs}");
    assert!(
        logs.contains("additional damage blocked by invulnerability"),
        "{logs}"
    );
}
