use nova_export::{export, ExportManifest};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::{tempdir, TempDir};

const EXPORTER: &str = env!("CARGO_BIN_EXE_nova_export");
const PROJECT: &str = include_str!("fixtures/project.ron");
const ENTRY: &str = "scenes/Relay Area/entry scene.ron";
const TEXTURED: &str = include_str!("../../../assets/scenes/textured.ron");
const TEXTURE: &str = "assets/textures/orbital-relay.png";
const PNG: &[u8] = include_bytes!("../../../assets/textures/orbital-relay.png");
const SIDECAR: &str = "assets/textures/orbital-relay.png.meta.ron";
const METADATA: &str = include_str!("../../../assets/textures/orbital-relay.png.meta.ron");

struct Sample {
    dir: TempDir,
    project: PathBuf,
    manifest: PathBuf,
    bundle: PathBuf,
}

impl Sample {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let project = dir.path().join("source project");
        let manifest = project.join("project.ron");
        let bundle = dir.path().join("exported game");
        let sample = Self {
            dir,
            project,
            manifest,
            bundle,
        };
        sample.write("project.ron", PROJECT);
        sample.write(ENTRY, TEXTURED);
        sample.write(
            "scenes/second.ron",
            include_str!("../../../assets/scenes/sample.ron"),
        );
        sample.write(TEXTURE, PNG);
        sample.write(SIDECAR, METADATA);
        sample.write("scenes/Relay Area/scripts/relay.rhai", "fn on_start() {}");
        sample.write("scripts/common.rhai", "fn on_update(dt) {}");
        sample
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let file = self.project.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    fn expect_validation_error(&self, expected: &str) {
        let error = export(
            &self.manifest,
            &self.dir.path().join("runtime does not exist"),
            &self.bundle,
        )
        .unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
        assert!(!self.bundle.exists());
    }
}

#[test]
fn rejects_invalid_manifest_and_missing_entry_scene_before_copying() {
    let sample = Sample::new();
    sample.write("project.ron", r#"(version: 1, name: "Incomplete")"#);
    sample.expect_validation_error("entry_scene");
    sample.write("project.ron", PROJECT);
    fs::remove_file(sample.project.join(ENTRY)).unwrap();
    sample.expect_validation_error("entry scene");
    fs::remove_file(&sample.manifest).unwrap();
    sample.expect_validation_error("project manifest");
}

#[test]
fn rejects_missing_or_invalid_referenced_asset_ids() {
    let sample = Sample::new();
    fs::remove_file(sample.project.join(TEXTURE)).unwrap();
    sample.expect_validation_error("missing asset ID orbital-relay-patch");
    sample.write(TEXTURE, PNG);
    sample.write(ENTRY, TEXTURED.replace("orbital-relay-patch", ""));
    sample.expect_validation_error("asset ID cannot be empty");
}

#[test]
fn validates_legacy_paths_in_non_entry_scenes() {
    let sample = Sample::new();
    let legacy = TEXTURED
        .replace("Some(\"orbital-relay-patch\")", "None")
        .replace("asset_path: None", "asset_path: Some(\"not found.png\")");
    sample.write("scenes/second.ron", legacy);
    sample.expect_validation_error("not found.png");
}

#[test]
fn rejects_a_missing_runtime_and_does_not_overwrite_output() {
    let sample = Sample::new();
    sample.expect_validation_error("runtime binary");
    fs::create_dir(&sample.bundle).unwrap();
    let existing = sample.bundle.join("existing.txt");
    fs::write(&existing, b"keep this").unwrap();
    assert!(export(&sample.manifest, Path::new(EXPORTER), &sample.bundle).is_err());
    assert_eq!(fs::read(&existing).unwrap(), b"keep this");
    assert_eq!(fs::read_dir(&sample.bundle).unwrap().count(), 1);
}

#[test]
fn removes_bundle_when_copied_runtime_fails_verification() {
    let sample = Sample::new();
    let error = export(&sample.manifest, Path::new(EXPORTER), &sample.bundle).unwrap_err();
    assert!(
        error.to_string().contains("headless verification failed"),
        "{error}"
    );
    assert!(error.to_string().contains("Usage: nova_export"), "{error}");
    assert!(!sample.bundle.exists());
}

#[test]
fn cli_exports_a_relocatable_desktop_bundle_that_runs_headlessly() {
    let sample = Sample::new();
    let mut entry_scene = nova_core::Scene::from_ron(TEXTURED).unwrap();
    let sprite = entry_scene.entities()[0].id();
    *entry_scene.script_mut(sprite).unwrap() = Some(nova_core::Script {
        path: "scripts/relay.rhai".into(),
    });
    let entry_source = entry_scene.to_ron().unwrap();
    sample.write(ENTRY, &entry_source);
    assert_success(
        Command::new(EXPORTER)
            .arg(&sample.manifest)
            .arg(runtime_binary())
            .arg(&sample.bundle)
            .output()
            .unwrap(),
    );
    let manifest: ExportManifest =
        ron::from_str(&fs::read_to_string(sample.bundle.join("export.ron")).unwrap()).unwrap();
    assert_eq!(manifest.version, 1);
    assert_eq!(manifest.name, "Orbital Relay Export");
    assert_eq!(manifest.platform, std::env::consts::OS);
    assert_eq!(manifest.architecture, std::env::consts::ARCH);
    assert_eq!(manifest.entry_scene, ENTRY);
    assert_eq!(manifest.assets_dir, "assets");
    assert_eq!(
        manifest.runtime,
        format!("nova_runtime{}", std::env::consts::EXE_SUFFIX)
    );
    assert_eq!(fs::read(sample.bundle.join(TEXTURE)).unwrap(), PNG);
    assert_eq!(
        fs::read_to_string(sample.bundle.join(SIDECAR)).unwrap(),
        METADATA
    );
    assert_eq!(
        fs::read_to_string(sample.bundle.join(ENTRY)).unwrap(),
        entry_source
    );
    for relative in [
        "scenes/second.ron",
        "scenes/Relay Area/scripts/relay.rhai",
        "scripts/common.rhai",
    ] {
        assert_eq!(
            fs::read(sample.bundle.join(relative)).unwrap(),
            fs::read(sample.project.join(relative)).unwrap()
        );
    }

    fs::remove_dir_all(&sample.project).unwrap();
    let moved = sample.dir.path().join("relocated game");
    fs::rename(&sample.bundle, &moved).unwrap();
    assert_success(launch_headless(&moved, &manifest.launcher));

    fs::remove_file(moved.join(TEXTURE)).unwrap();
    let result = launch_headless(&moved, &manifest.launcher);
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("orbital-relay-patch"),
        "{result:?}"
    );
}

fn runtime_binary() -> PathBuf {
    let profile_dir = Path::new(EXPORTER).parent().unwrap();
    let name = format!("nova_runtime{}", std::env::consts::EXE_SUFFIX);
    let runtime = profile_dir.join(name);
    if !runtime.is_file() {
        let profile = profile_dir.file_name().unwrap();
        let profile = if profile == "debug" {
            std::ffi::OsStr::new("dev")
        } else {
            profile
        };
        assert_success(
            Command::new(env!("CARGO"))
                .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
                .args(["build", "--locked", "-p", "nova_runtime", "--profile"])
                .arg(profile)
                .arg("--target-dir")
                .arg(profile_dir.parent().unwrap())
                .output()
                .unwrap(),
        );
    }
    runtime
}

fn launch_headless(bundle: &Path, launcher: &str) -> Output {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("cmd");
        command.args(["/D", "/S", "/C"]).raw_arg(format!(
            "\"\"{}\\{launcher}\" --headless\"",
            bundle.file_name().unwrap().to_str().unwrap()
        ));
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new(bundle.join(launcher));
        command.arg("--headless");
        command
    };
    command
        .current_dir(bundle.parent().unwrap())
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap()
}

fn assert_success(result: Output) {
    assert!(
        result.status.success(),
        "{}\nstdout:\n{}\nstderr:\n{}",
        result.status,
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}
