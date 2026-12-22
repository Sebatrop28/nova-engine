use nova_export::{
    export, export_android, export_wasm, AndroidExportConfig, AndroidExportManifest,
    ExportManifest, WasmExportManifest,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::{tempdir, TempDir};

const EXPORTER: &str = env!("CARGO_BIN_EXE_nova_export");
const PROJECT: &str = include_str!("fixtures/project.ron");
const PROJECT_SETTINGS: &str = include_str!("fixtures/project-settings.ron");
const ENTRY: &str = "scenes/Relay Area/entry scene.ron";
const TEXTURED: &str = include_str!("../../../assets/scenes/textured.ron");
const TEXTURE: &str = "assets/textures/orbital-relay.png";
const PNG: &[u8] = include_bytes!("../../../assets/textures/orbital-relay.png");
const SIDECAR: &str = "assets/textures/orbital-relay.png.meta.ron";
const METADATA: &str = include_str!("../../../assets/textures/orbital-relay.png.meta.ron");
const ANDROID: &str = include_str!("fixtures/android.ron");
const AUDIO_SCENE: &str = include_str!("../../../assets/scenes/audio.ron");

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
fn cli_generates_a_relocatable_web_project_without_a_toolchain() {
    let sample = Sample::new();
    let mut scene = nova_core::Scene::from_ron(TEXTURED).unwrap();
    let sprite = scene.entities()[0].id();
    *scene.script_mut(sprite).unwrap() = Some(nova_core::Script {
        path: "scripts/relay.rhai".into(),
    });
    sample.write(ENTRY, scene.to_ron().unwrap());
    let output = Command::new(EXPORTER)
        .args(["--target", "wasm"])
        .arg(&sample.manifest)
        .arg(&sample.bundle)
        .env("PATH", "")
        .output()
        .unwrap();
    assert_success(output);

    let expected: Vec<_> = [
        ENTRY,
        "scenes/second.ron",
        TEXTURE,
        SIDECAR,
        "scenes/Relay Area/scripts/relay.rhai",
        "scripts/common.rhai",
    ]
    .into_iter()
    .map(|path| (path, fs::read(sample.project.join(path)).unwrap()))
    .collect();
    fs::remove_dir_all(&sample.project).unwrap();
    let moved = sample.dir.path().join("relocated web project");
    fs::rename(sample.bundle, &moved).unwrap();
    let read = |path| fs::read_to_string(moved.join(path)).unwrap();
    for (path, bytes) in expected {
        assert_eq!(fs::read(moved.join(path)).unwrap(), bytes, "{path}");
    }
    assert_eq!(
        ron::from_str::<WasmExportManifest>(&read("export.ron")).unwrap(),
        WasmExportManifest {
            version: 1,
            name: "Orbital Relay Export".into(),
            platform: "wasm".into(),
            target: "wasm32-unknown-unknown".into(),
            entry_scene: ENTRY.into(),
            assets_dir: "assets".into(),
            launcher: "index.html".into(),
        }
    );
    assert!(read("index.html").contains("id=\"nova-game\""));
    assert!(read("bootstrap.js").contains("./pkg/nova_runtime.js"));
    assert!(read("build.sh").contains("wasm-bindgen --target web"));
    assert!(!read("build.sh").contains('\r'));
    assert!(read("README.md").contains("sh build.sh"));
    assert!(read("build/Cargo.toml").contains("crates/nova_runtime"));
    assert!(!read("build/Cargo.toml").contains("nova_editor"));
    assert!(moved.join("build/Cargo.lock").is_file());
    assert!(moved.join("build/crates/nova_runtime/src/web.rs").is_file());
    assert!(moved
        .join("build/crates/nova_runtime/src/camera.rs")
        .is_file());
    assert_eq!(
        read("build/crates/nova_core/src/combat.rs"),
        include_str!("../../nova_core/src/combat.rs")
    );
    let content = read("build/crates/nova_runtime/src/web_content.rs");
    assert!(content.contains(ENTRY));
    assert!(content.contains("scenes/Relay Area/scripts/relay.rhai"));
    assert!(content.contains(
        r#"("orbital-relay-patch", "textures/orbital-relay.png", AssetKind::Texture2d)"#
    ));
    assert!(!moved.join("pkg").exists());
}

#[test]
fn web_export_includes_a_stage_background_and_inherited_character_script() {
    let sample = Sample::new();
    let mut scene = nova_core::Scene::from_ron(
        r#"(
            version: 2, name: "Stage", next_entity_id: 1, entities: [],
            stage: Some((size: (800.0, 540.0), background: Some(Path("stage.png")))),
            characters: {
                "relay": (name: "Relay", script: Some((path: "scripts/relay.rhai"))),
            },
        )"#,
    )
    .unwrap();
    scene.spawn_character("relay", None).unwrap();
    sample.write(ENTRY, scene.to_ron().unwrap());
    let error = export_wasm(&sample.manifest, &sample.bundle).unwrap_err();
    assert!(error.to_string().contains("stage background"), "{error}");
    let background = "scenes/Relay Area/stage.png";
    let image = fs::read(sample.project.join(TEXTURE)).unwrap();
    fs::write(sample.project.join(background), &image).unwrap();
    export_wasm(&sample.manifest, &sample.bundle).unwrap();
    assert_eq!(fs::read(sample.bundle.join(background)).unwrap(), image);
    let content = fs::read_to_string(
        sample
            .bundle
            .join("build/crates/nova_runtime/src/web_content.rs"),
    )
    .unwrap();
    assert!(
        content.contains("scenes/Relay Area/scripts/relay.rhai"),
        "{content}"
    );
    assert!(sample
        .bundle
        .join("build/crates/nova_core/src/world.rs")
        .is_file());
}

#[test]
fn web_export_rejects_non_png_stage_backgrounds() {
    let sample = Sample::new();
    for name in ["stage.jpg", "stage.png"] {
        sample.write(
            ENTRY,
            format!(
                "(version: 2, name: \"Stage\", next_entity_id: 1, entities: [],
                    stage: Some((size: (800.0, 540.0), background: Some(Path(\"{name}\")))))"
            ),
        );
        fs::write(
            sample.project.join("scenes/Relay Area").join(name),
            [0xff, 0xd8, 0xff, 0xe0],
        )
        .unwrap();
        let error = export_wasm(&sample.manifest, &sample.bundle).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("stage background: expected a PNG"),
            "{error}"
        );
        assert!(!sample.bundle.exists());
    }
}

#[test]
fn web_export_accepts_a_project_without_assets_or_scripts() {
    let sample = Sample::new();
    sample.write(ENTRY, include_str!("../../../assets/scenes/sample.ron"));
    fs::remove_dir_all(sample.project.join("assets")).unwrap();
    fs::remove_dir_all(sample.project.join("scripts")).unwrap();
    export_wasm(&sample.manifest, &sample.bundle).unwrap();
    assert!(sample.bundle.join("assets").is_dir());
    assert!(!sample.bundle.join("scripts").exists());
}

#[test]
fn web_cli_reports_invalid_projects_without_writing_output() {
    let sample = Sample::new();
    let run = |expected: &str| {
        let output = Command::new(EXPORTER)
            .args(["--target", "wasm"])
            .arg(&sample.manifest)
            .arg(&sample.bundle)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(expected), "{stderr}");
        assert!(!sample.bundle.exists());
    };
    sample.write("scenes/second.ron", "invalid RON");
    run("second.ron");
    fs::remove_file(sample.project.join("scenes/second.ron")).unwrap();
    fs::remove_file(sample.project.join(SIDECAR)).unwrap();
    run("missing asset ID");
    sample.write(SIDECAR, METADATA);
    let mut scene = nova_core::Scene::from_ron(TEXTURED).unwrap();
    let sprite = scene.entities()[0].id();
    *scene.script_mut(sprite).unwrap() = Some(nova_core::Script {
        path: "missing.rhai".into(),
    });
    sample.write(ENTRY, scene.to_ron().unwrap());
    run("script on entity");
}

#[test]
fn web_cli_requires_project_and_output() {
    let output = Command::new(EXPORTER)
        .args(["--target", "wasm", "project.ron"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("--target wasm <project.ron> <output-directory>"));
}

#[test]
fn cli_generates_a_relocatable_android_project_without_a_toolchain() {
    let sample = Sample::new();
    let config = sample.project.join("android.ron");
    fs::write(&config, ANDROID).unwrap();
    sample.write("scenes/audio.ron", AUDIO_SCENE);
    sample.write(
        "assets/audio/chime.wav",
        include_bytes!("../../../assets/audio/chime.wav"),
    );
    sample.write(
        "assets/audio/chime.wav.meta.ron",
        include_str!("../../../assets/audio/chime.wav.meta.ron"),
    );
    assert_success(
        Command::new(EXPORTER)
            .args(["--target", "android"])
            .arg(&sample.manifest)
            .arg(&config)
            .arg(&sample.bundle)
            .env_remove("ANDROID_HOME")
            .env_remove("ANDROID_SDK_ROOT")
            .env_remove("ANDROID_NDK_HOME")
            .env_remove("JAVA_HOME")
            .env("PATH", "")
            .output()
            .unwrap(),
    );
    let expected: Vec<_> = [
        ENTRY,
        "scenes/second.ron",
        "scenes/audio.ron",
        "assets/audio/chime.wav",
        "assets/audio/chime.wav.meta.ron",
        TEXTURE,
        SIDECAR,
        "scenes/Relay Area/scripts/relay.rhai",
        "scripts/common.rhai",
    ]
    .into_iter()
    .map(|path| (path, fs::read(sample.project.join(path)).unwrap()))
    .collect();
    fs::remove_dir_all(&sample.project).unwrap();
    let moved = sample.dir.path().join("relocated android project");
    fs::rename(sample.bundle, &moved).unwrap();
    let read = |path| fs::read_to_string(moved.join(path)).unwrap();
    let assets = moved.join("src/main/assets");
    for (path, bytes) in expected {
        assert_eq!(fs::read(assets.join(path)).unwrap(), bytes, "{path}");
    }
    let manifest: AndroidExportManifest =
        ron::from_str(&read("src/main/assets/export.ron")).unwrap();
    assert_eq!(manifest.version, 1);
    assert_eq!(manifest.name, "Orbital Relay Export");
    assert_eq!(manifest.platform, "android");
    assert_eq!(manifest.entry_scene, ENTRY);
    assert_eq!(manifest.assets_dir, "assets");
    assert_eq!(
        manifest.android,
        ron::from_str::<AndroidExportConfig>(ANDROID).unwrap()
    );
    let gradle = read("build.gradle");
    for expected in [
        "applicationId = 'io.nova.orbital_relay'",
        "compileSdk = 35",
        "minSdk = 24",
        "targetSdk = 35",
        "versionCode = 42",
        r"versionName = '1.2\'s \\ beta'",
        "'cargo', 'ndk', '--platform', '24', '-t', 'arm64-v8a', '-t', 'x86_64'",
    ] {
        assert!(gradle.contains(expected), "{gradle}");
    }
    assert!(read("settings.gradle").contains("google()"));
    let xml = read("src/main/AndroidManifest.xml");
    for expected in [
        "android.app.NativeActivity",
        "android:label=\"@string/app_name\"",
        "android:exported=\"true\"",
        "android:configChanges=\"orientation|screenSize|keyboardHidden|uiMode\"",
        "android:name=\"android.app.lib_name\" android:value=\"nova_runtime\"",
        "android.intent.category.LAUNCHER",
    ] {
        assert!(xml.contains(expected), "{xml}");
    }
    assert!(read("src/main/res/values/strings.xml")
        .contains(r#"&amp; &lt;Relay&gt; \&quot;Deluxe\&quot;"#));
    assert!(read("README.md").contains("gradle assembleDebug"));
    assert!(read("Cargo.toml").contains("android-native-activity"));
    assert!(read("crates/nova_runtime/Cargo.toml").contains("crate-type = [\"cdylib\"]"));
    assert!(read("crates/nova_runtime/src/android.rs").contains("#[bevy_main]"));
    assert!(read("crates/nova_runtime/src/audio.rs").contains("struct AudioAssets"));
    assert_eq!(
        read("crates/nova_core/src/combat.rs"),
        include_str!("../../nova_core/src/combat.rs")
    );
    assert_eq!(
        read("crates/nova_scripting/src/visual.rs"),
        include_str!("../../nova_scripting/src/visual.rs")
    );
    assert_eq!(
        read("crates/nova_scripting/src/visual/compiler.rs"),
        include_str!("../../nova_scripting/src/visual/compiler.rs")
    );
    let content = read("crates/nova_runtime/src/packaged.rs");
    assert!(content.contains(&format!("const ENTRY_SCENE: &str = {ENTRY:?};")));
    assert!(content.contains("scenes/Relay Area/scripts/relay.rhai"));
    assert!(content.contains("export.ron"));
}

#[test]
fn android_rejects_bad_project_content_and_config_without_creating_output() {
    let sample = Sample::new();
    let mut config: AndroidExportConfig = ron::from_str(ANDROID).unwrap();
    let expect_error = |config: &AndroidExportConfig, expected: &str| {
        let error = export_android(&sample.manifest, config, &sample.bundle)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
        assert!(!sample.bundle.exists());
    };
    let application_id = std::mem::replace(&mut config.application_id, "io.1relay".into());
    expect_error(&config, "application_id");
    config.application_id = application_id;
    fs::remove_file(sample.project.join(TEXTURE)).unwrap();
    expect_error(&config, "missing asset ID orbital-relay-patch");
    sample.write(TEXTURE, PNG);
    sample.write("scenes/audio.ron", AUDIO_SCENE);
    expect_error(&config, "missing asset ID nova-chime");
    sample.write(
        "scenes/audio.ron",
        AUDIO_SCENE.replace("nova-chime", "orbital-relay-patch"),
    );
    expect_error(
        &config,
        "asset ID orbital-relay-patch is not an audio asset",
    );
    fs::remove_file(sample.project.join("scenes/audio.ron")).unwrap();
    let mut entry = nova_core::Scene::from_ron(TEXTURED).unwrap();
    let sprite = entry.entities()[0].id();
    *entry.script_mut(sprite).unwrap() = Some(nova_core::Script {
        path: "missing.rhai".into(),
    });
    sample.write(ENTRY, entry.to_ron().unwrap());
    expect_error(&config, "missing.rhai");
    sample.write("scenes/Relay Area/missing.rhai", [0xff]);
    expect_error(&config, "UTF-8");
    fs::remove_file(sample.project.join("scenes/Relay Area/missing.rhai")).unwrap();
    sample.write("scenes/Relay Area/Missing.rhai", "fn on_start() {}");
    expect_error(&config, "script on entity");
    sample.write(ENTRY, TEXTURED);
    sample.write("scenes/second.ron", "malformed!");
    expect_error(&config, "second.ron");
    fs::remove_file(sample.project.join(ENTRY)).unwrap();
    expect_error(&config, "entry scene");
}

#[test]
fn android_rejects_a_referenced_texture_with_a_mis_cased_sidecar() {
    let sample = Sample::new();
    let config: AndroidExportConfig = ron::from_str(ANDROID).unwrap();
    let expected_sidecar = sample.project.join(SIDECAR);
    fs::remove_file(&expected_sidecar).unwrap();
    let mis_cased_sidecar = "assets/textures/Orbital-relay.png.meta.ron";
    sample.write(mis_cased_sidecar, METADATA);

    let error = export_android(&sample.manifest, &config, &sample.bundle)
        .unwrap_err()
        .to_string();
    let expected_error = if expected_sidecar.is_file() {
        "sidecar for asset ID orbital-relay-patch"
    } else {
        "missing asset ID orbital-relay-patch"
    };
    assert!(error.contains(expected_error), "{error}");
    assert!(!sample.bundle.exists());

    fs::remove_file(sample.project.join(mis_cased_sidecar)).unwrap();
    sample.write(SIDECAR, METADATA);
    export_android(&sample.manifest, &config, &sample.bundle).unwrap();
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

#[test]
fn exports_visual_scripted_scene_to_desktop_android_and_wasm() {
    let sample = Sample::new();
    let visual_graph = include_str!("../../../assets/scenes/visual_scripted.vscript.ron");
    sample.write("scenes/Relay Area/scripts/relay.vscript.ron", visual_graph);
    let mut entry_scene = nova_core::Scene::from_ron(TEXTURED).unwrap();
    let sprite = entry_scene.entities()[0].id();
    *entry_scene.script_mut(sprite).unwrap() = Some(nova_core::Script {
        path: "scripts/relay.vscript.ron".into(),
    });
    sample.write(ENTRY, entry_scene.to_ron().unwrap());

    // Desktop export + headless verification + relocated launch
    let desktop_bundle = sample.dir.path().join("desktop visual bundle");
    let desktop_manifest = export(&sample.manifest, &runtime_binary(), &desktop_bundle).unwrap();
    assert_eq!(
        fs::read_to_string(desktop_bundle.join("scenes/Relay Area/scripts/relay.vscript.ron"))
            .unwrap(),
        visual_graph
    );
    assert_success(launch_headless(&desktop_bundle, &desktop_manifest.launcher));

    // Android export
    let android_bundle = sample.dir.path().join("android visual bundle");
    let config: AndroidExportConfig = ron::from_str(ANDROID).unwrap();
    export_android(&sample.manifest, &config, &android_bundle).unwrap();
    assert_eq!(
        fs::read_to_string(
            android_bundle.join("src/main/assets/scenes/Relay Area/scripts/relay.vscript.ron")
        )
        .unwrap(),
        visual_graph
    );
    let packaged =
        fs::read_to_string(android_bundle.join("crates/nova_runtime/src/packaged.rs")).unwrap();
    assert!(
        packaged.contains("scenes/Relay Area/scripts/relay.vscript.ron"),
        "{packaged}"
    );

    // WebAssembly export
    let wasm_bundle = sample.dir.path().join("wasm visual bundle");
    export_wasm(&sample.manifest, &wasm_bundle).unwrap();
    assert_eq!(
        fs::read_to_string(wasm_bundle.join("scenes/Relay Area/scripts/relay.vscript.ron"))
            .unwrap(),
        visual_graph
    );
    let web_content =
        fs::read_to_string(wasm_bundle.join("build/crates/nova_runtime/src/web_content.rs"))
            .unwrap();
    assert!(
        web_content.contains("scenes/Relay Area/scripts/relay.vscript.ron"),
        "{web_content}"
    );
}

#[test]
fn exports_custom_asset_root_and_input_map_to_all_targets() {
    let sample = Sample::new();
    sample.write("project.ron", PROJECT_SETTINGS);
    fs::create_dir(sample.project.join("data")).unwrap();
    fs::rename(
        sample.project.join("assets"),
        sample.project.join("data/game media"),
    )
    .unwrap();
    sample.write("assets/not-selected.txt", "not part of the export");
    let mut scene = nova_core::Scene::from_ron(TEXTURED).unwrap();
    let sprite = scene.entities()[0].id();
    *scene.script_mut(sprite).unwrap() = Some(nova_core::Script {
        path: "scripts/relay.rhai".into(),
    });
    sample.write(ENTRY, scene.to_ron().unwrap());
    sample.write(
        "scenes/Relay Area/scripts/relay.rhai",
        r#"fn on_update(dt) {
            if is_action_just_pressed("relay_action") {
                log_info("exported input map received");
            }
        }"#,
    );

    let desktop = sample.dir.path().join("desktop");
    let android = sample.dir.path().join("android");
    let wasm = sample.dir.path().join("wasm");
    let config = ron::from_str(ANDROID).unwrap();
    let nested_output = sample.project.join("data/game media/output");
    let error = export_wasm(&sample.manifest, &nested_output).unwrap_err();
    assert!(
        error.to_string().contains("cannot be inside project"),
        "{error}"
    );
    assert!(!nested_output.exists());
    let desktop_manifest = export(&sample.manifest, &runtime_binary(), &desktop).unwrap();
    assert_eq!(desktop_manifest.assets_dir, "assets");
    assert_eq!(
        export_android(&sample.manifest, &config, &android)
            .unwrap()
            .assets_dir,
        "assets"
    );
    assert_eq!(
        export_wasm(&sample.manifest, &wasm).unwrap().assets_dir,
        "assets"
    );
    fs::remove_dir_all(&sample.project).unwrap();

    for bundle in [&desktop, &android.join("src/main/assets"), &wasm] {
        assert_eq!(fs::read(bundle.join(TEXTURE)).unwrap(), PNG);
        assert_eq!(fs::read_to_string(bundle.join(SIDECAR)).unwrap(), METADATA);
        assert!(!bundle.join("assets/not-selected.txt").exists());
        assert!(!bundle.join("data").exists());
        let manifest =
            nova_core::Project::from_ron(&fs::read_to_string(bundle.join("project.ron")).unwrap())
                .unwrap();
        assert_eq!(manifest.asset_root, Some("assets".into()));
        assert_eq!(manifest.entry_scene, Some(ENTRY.into()));
        let display = manifest.display.unwrap();
        assert_eq!(display.orientation, nova_core::DisplayOrientation::Portrait);
        assert_eq!(display.oriented_resolution(), (1080, 2340));
        assert_eq!(
            manifest.input_map.unwrap().bindings["relay_action"],
            vec![nova_core::InputKey::KeyJ]
        );
    }

    let moved = sample.dir.path().join("relocated desktop");
    fs::rename(&desktop, &moved).unwrap();
    fs::write(moved.join("replay.ron"), "{0: [KeyJ]}").unwrap();
    let result = launch_headless_with_args(
        &moved,
        &desktop_manifest.launcher,
        &["--ticks", "2", "--input-replay", "replay.ron"],
    );
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("exported input map received")
            || String::from_utf8_lossy(&result.stdout).contains("exported input map received"),
        "{result:?}"
    );
    assert_success(result);

    let packaged = fs::read_to_string(android.join("crates/nova_runtime/src/packaged.rs")).unwrap();
    assert!(packaged.contains(r#""project.ron""#), "{packaged}");
    assert!(packaged.contains(TEXTURE), "{packaged}");
    let activity = fs::read_to_string(android.join("crates/nova_runtime/src/android.rs")).unwrap();
    assert!(activity.contains("project: Some(root)"), "{activity}");
    let android_manifest =
        fs::read_to_string(android.join("src/main/AndroidManifest.xml")).unwrap();
    assert!(android_manifest.contains(r#"android:screenOrientation="portrait""#));
    let page = fs::read_to_string(wasm.join("index.html")).unwrap();
    assert!(page.contains(r#"width="1080" height="2340" data-nova-display"#));
    let web_src = wasm.join("build/crates/nova_runtime/src");
    let content = fs::read_to_string(web_src.join("web_content.rs")).unwrap();
    assert!(
        content.contains(r#"include_str!("../../../../project.ron")"#),
        "{content}"
    );
    assert!(
        content.contains(r#""textures/orbital-relay.png""#),
        "{content}"
    );
    let web = fs::read_to_string(web_src.join("web.rs")).unwrap();
    assert!(
        web.contains("GameInputMap(project.input_map.unwrap_or_default())"),
        "{web}"
    );
}

#[test]
fn rejects_invalid_manifest_settings_before_packaging() {
    let sample = Sample::new();
    let config = ron::from_str(ANDROID).unwrap();
    let rejects = |manifest: &str, expected: &str| {
        sample.write("project.ron", manifest);
        sample.expect_validation_error(expected);
        for error in [
            export_android(&sample.manifest, &config, &sample.bundle).unwrap_err(),
            export_wasm(&sample.manifest, &sample.bundle).unwrap_err(),
        ] {
            assert!(error.to_string().contains(expected), "{error}");
        }
        assert!(!sample.bundle.exists());
    };
    for root in [
        "",
        ".",
        "../outside",
        "assets/../scenes",
        "/assets",
        "C:/assets",
        r"data\assets",
    ] {
        rejects(
            &PROJECT_SETTINGS.replace("data/game media", &root.replace('\\', "\\\\")),
            "invalid asset_root",
        );
    }
    rejects(PROJECT_SETTINGS, "asset_root");
    rejects(
        &PROJECT_SETTINGS.replace("data/game media", TEXTURE),
        "expected a directory",
    );
    rejects(
        &PROJECT_SETTINGS
            .replace("data/game media", "assets")
            .replace("KeyJ", "InvalidKey"),
        "InvalidKey",
    );
    #[cfg(unix)]
    {
        let outside = sample.dir.path().join("outside");
        fs::create_dir_all(outside.join("game media")).unwrap();
        std::os::unix::fs::symlink(outside, sample.project.join("data")).unwrap();
        rejects(PROJECT_SETTINGS, "not a symlink or file");
        rejects(
            &PROJECT_SETTINGS.replace("data/game media", "data"),
            "not a symlink or file",
        );
        fs::remove_dir_all(sample.project.join("assets")).unwrap();
        std::os::unix::fs::symlink(
            sample.dir.path().join("outside"),
            sample.project.join("assets"),
        )
        .unwrap();
        rejects(PROJECT, "not a symlink or file");
    }
}

#[test]
fn star_collector_plays_headlessly_and_exports_to_all_targets() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/star_collector");
    let manifest = project.join("project.ron");
    let replay = project.join("replays/mission.ron");
    let entry = "scenes/hangar.ron";
    let scratch = tempdir().unwrap();
    let runtime = runtime_binary();
    let desktop = scratch.path().join("Star Collector Desktop");
    let android = scratch.path().join("Star Collector Android");
    let wasm = scratch.path().join("Star Collector Web");

    let play = |runtime: &Path, root: &Path, replay: Option<&Path>| {
        let mut command = Command::new(runtime);
        command
            .current_dir(root)
            .args(["--headless", "--ticks", "390", "--assets", "assets", entry])
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1");
        if let Some(replay) = replay {
            command.arg("--input-replay").arg(replay);
        }
        let output = command.output().unwrap();
        let logs = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_success(output);
        assert!(!logs.contains("failed on entity"), "{logs}");
        logs
    };
    let assert_mission = |logs: &str| {
        let mut remaining = logs;
        for event in [
            "mission start; hull: 3",
            "exit beacon online",
            "Star 1 collected; cargo: 1/3",
            "Laser A; hull: 2; damage",
            "Laser B; hull: 2; cooldown",
            "Star 2 collected; cargo: 2/3",
            "Star 3 collected; cargo: 3/3",
            "Laser C; hull: 1; damage",
            "mission won; cargo: 3/3; hull: 1",
        ] {
            remaining = remaining
                .split_once(event)
                .unwrap_or_else(|| panic!("Missing or out-of-order event {event:?}:\n{logs}"))
                .1;
            assert_eq!(logs.matches(event).count(), 1, "{logs}");
        }
    };
    assert_mission(&play(&runtime, &project, Some(&replay)));

    let idle = play(&runtime, &project, None);
    assert!(idle.contains("exit beacon online"), "{idle}");
    for event in ["collected", "; damage", "mission won", "mission lost"] {
        assert!(!idle.contains(event), "{idle}");
    }

    let stalled = scratch.path().join("stall.ron");
    fs::write(&stalled, "{0: [KeyD], 108: []}").unwrap();
    let loss = play(&runtime, &project, Some(&stalled));
    assert!(loss.contains("mission lost; cargo: 1/3; hull: 0"), "{loss}");

    assert_success(
        Command::new(EXPORTER)
            .args([&manifest, &runtime, &desktop])
            .output()
            .unwrap(),
    );
    let desktop_manifest: ExportManifest =
        ron::from_str(&fs::read_to_string(desktop.join("export.ron")).unwrap()).unwrap();
    let relocated = scratch.path().join("Relocated Star Collector");
    fs::rename(&desktop, &relocated).unwrap();
    assert_success(launch_headless(&relocated, &desktop_manifest.launcher));
    assert_mission(&play(
        &relocated.join(desktop_manifest.runtime),
        &relocated,
        Some(&replay),
    ));

    assert_success(
        Command::new(EXPORTER)
            .args(["--target", "android"])
            .arg(&manifest)
            .arg(project.join("android.ron"))
            .arg(&android)
            .output()
            .unwrap(),
    );
    assert_success(
        Command::new(EXPORTER)
            .args(["--target", "wasm"])
            .arg(&manifest)
            .arg(&wasm)
            .output()
            .unwrap(),
    );
    assert!(android.join("build.gradle").is_file());
    assert!(wasm.join("index.html").is_file());
    for file in [
        entry,
        "scenes/courier.rhai",
        "scenes/pickup.rhai",
        "scenes/beacon.vscript.ron",
        "assets/courier.png",
        "assets/courier.png.meta.ron",
        "assets/radio.wav",
        "assets/radio.wav.meta.ron",
    ] {
        let source = fs::read(project.join(file)).unwrap();
        for package in [android.join("src/main/assets"), wasm.clone()] {
            assert_eq!(fs::read(package.join(file)).unwrap(), source, "{file}");
        }
    }
}

#[test]
fn rejects_missing_and_invalid_visual_scripts_before_packaging() {
    let sample = Sample::new();
    let config: AndroidExportConfig = ron::from_str(ANDROID).unwrap();
    let mut entry_scene = nova_core::Scene::from_ron(TEXTURED).unwrap();
    let sprite = entry_scene.entities()[0].id();
    *entry_scene.script_mut(sprite).unwrap() = Some(nova_core::Script {
        path: "scripts/bad.vscript.ron".into(),
    });
    sample.write(ENTRY, entry_scene.to_ron().unwrap());

    let assert_all_targets_fail = |expected: &str| {
        let desktop_err = export(
            &sample.manifest,
            &sample.dir.path().join("missing-runtime"),
            &sample.bundle,
        )
        .unwrap_err()
        .to_string();
        assert!(desktop_err.contains(expected), "desktop: {desktop_err}");
        assert!(!sample.bundle.exists());

        let android_err = export_android(&sample.manifest, &config, &sample.bundle)
            .unwrap_err()
            .to_string();
        assert!(android_err.contains(expected), "android: {android_err}");
        assert!(!sample.bundle.exists());

        let wasm_err = export_wasm(&sample.manifest, &sample.bundle)
            .unwrap_err()
            .to_string();
        assert!(wasm_err.contains(expected), "wasm: {wasm_err}");
        assert!(!sample.bundle.exists());
    };

    // Missing file
    assert_all_targets_fail("bad.vscript.ron");

    // Malformed RON
    sample.write("scenes/Relay Area/scripts/bad.vscript.ron", "(version: 1,");
    assert_all_targets_fail("invalid visual script");

    // Invalid graph (cycle)
    sample.write(
        "scenes/Relay Area/scripts/bad.vscript.ron",
        r#"(
            version: 1,
            nodes: [(id: 1, kind: Log(message: "loop"))],
            connections: [(from: (node: 1, port: "out"), to: (node: 1, port: "in"))],
        )"#,
    );
    assert_all_targets_fail("cycle");

    // Uncompilable graph (string exceeds sandbox limit)
    sample.write(
        "scenes/Relay Area/scripts/bad.vscript.ron",
        format!(
            r#"(
                version: 1,
                nodes: [(id: 1, kind: OnStart), (id: 2, kind: Log(message: {:?}))],
                connections: [(from: (node: 1, port: "out"), to: (node: 2, port: "in"))],
            )"#,
            "x".repeat(4097)
        ),
    );
    assert_all_targets_fail("could not compile visual script");

    // Manifest entry_scene cannot point to a .vscript.ron file
    sample.write(
        "project.ron",
        r#"(version: 1, name: "Bad Entry", entry_scene: "scenes/Relay Area/scripts/bad.vscript.ron")"#,
    );
    assert_all_targets_fail("invalid entry scene");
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
    launch_headless_with_args(bundle, launcher, &[])
}

fn launch_headless_with_args(bundle: &Path, launcher: &str, args: &[&str]) -> Output {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("cmd");
        let bundle = bundle.file_name().unwrap().to_str().unwrap();
        let mut invocation = format!("\"\"{bundle}\\{launcher}\" --headless");
        for arg in args {
            invocation.push(' ');
            invocation.push_str(arg);
        }
        invocation.push('"');
        command.args(["/D", "/S", "/C"]).raw_arg(invocation);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new(bundle.join(launcher));
        command.arg("--headless").args(args);
        command
    };
    command
        .current_dir(bundle.parent().unwrap())
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("RUST_LOG", "info")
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
