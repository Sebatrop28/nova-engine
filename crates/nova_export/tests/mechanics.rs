use nova_core::{
    MechanicAttachment, MechanicDef, MechanicParamDef, MechanicParamValue, MechanicScope,
    MechanicScriptSource, Project, Scene,
};
use nova_export::{export_android, export_wasm, AndroidExportConfig, ProjectManifest};
use std::{fs, path::Path};
use tempfile::tempdir;

fn build_mechanics_project(root: &Path) {
    fs::create_dir_all(root.join("scenes")).unwrap();
    fs::create_dir_all(root.join("mechanics")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();

    fs::write(
        root.join("mechanics/patrol.rhai"),
        r#"
fn on_update(dt) {
    let pos = get_position();
    set_position(pos[0] + param_float("speed") * dt, pos[1]);
}
"#,
    )
    .unwrap();

    let manifest = ProjectManifest {
        display: None,
        version: 1,
        name: "Mechanics Export Test".into(),
        entry_scene: "scenes/main.ron".into(),
        asset_root: None,
        input_map: None,
        mechanics: vec![
            MechanicDef {
                id: "patrol".into(),
                name: "Patrol".into(),
                scope: MechanicScope::Npc,
                description: String::new(),
                params: vec![MechanicParamDef::new(
                    "speed",
                    MechanicParamValue::Float(40.0),
                )],
                script: MechanicScriptSource::File("mechanics/patrol.rhai".into()),
            },
            MechanicDef {
                id: "world_weather".into(),
                name: "World Weather".into(),
                scope: MechanicScope::World,
                description: String::new(),
                params: vec![MechanicParamDef::new(
                    "weather",
                    MechanicParamValue::String("rain".into()),
                )],
                script: MechanicScriptSource::Inline(
                    r#"
fn on_start() {
    log_info(param_string("weather"));
}
"#
                    .into(),
                ),
            },
        ],
    };

    let mut scene = Scene::new("Main");
    scene
        .world_mechanics
        .push(MechanicAttachment::new("world_weather"));
    let npc = scene.spawn("Guard", None).unwrap();
    let mut patrol = MechanicAttachment::new("patrol");
    patrol
        .params
        .insert("speed".into(), MechanicParamValue::Float(75.0));
    scene.mechanics_mut(npc).unwrap().push(patrol);

    scene.save(root.join("scenes/main.ron")).unwrap();
    fs::write(
        root.join("project.ron"),
        ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default()).unwrap(),
    )
    .unwrap();
}

#[test]
fn wasm_and_android_exports_bundle_and_snapshot_mechanics() {
    let temp = tempdir().unwrap();
    let project_dir = temp.path().join("project");
    build_mechanics_project(&project_dir);

    let wasm_out = temp.path().join("wasm-out");
    export_wasm(&project_dir.join("project.ron"), &wasm_out).unwrap();
    assert!(wasm_out.join("mechanics/patrol.rhai").is_file());
    assert!(wasm_out
        .join("build/crates/nova_core/src/mechanics.rs")
        .is_file());
    assert!(wasm_out
        .join("build/crates/nova_scripting/src/mechanics.rs")
        .is_file());
    assert!(wasm_out
        .join("build/crates/nova_runtime/src/mechanics.rs")
        .is_file());

    let web_content =
        fs::read_to_string(wasm_out.join("build/crates/nova_runtime/src/web_content.rs")).unwrap();
    assert!(
        web_content.contains("mechanics/patrol.rhai"),
        "expected mechanic script in web_content.rs:\n{web_content}"
    );
    let web_rs = fs::read_to_string(wasm_out.join("build/crates/nova_runtime/src/web.rs")).unwrap();
    assert!(
        web_rs.contains("ProjectMechanics"),
        "expected ProjectMechanics resource injection in web.rs"
    );

    let exported_project =
        Project::from_ron(&fs::read_to_string(wasm_out.join("project.ron")).unwrap()).unwrap();
    assert_eq!(exported_project.mechanics.len(), 2);

    let android_out = temp.path().join("android-out");
    let config: AndroidExportConfig = ron::from_str(include_str!("fixtures/android.ron")).unwrap();
    export_android(&project_dir.join("project.ron"), &config, &android_out).unwrap();
    assert!(android_out
        .join("crates/nova_core/src/mechanics.rs")
        .is_file());
    assert!(android_out
        .join("crates/nova_scripting/src/mechanics.rs")
        .is_file());
    assert!(android_out
        .join("crates/nova_runtime/src/mechanics.rs")
        .is_file());
    let packaged =
        fs::read_to_string(android_out.join("crates/nova_runtime/src/packaged.rs")).unwrap();
    assert!(
        packaged.contains("mechanics/patrol.rhai"),
        "expected mechanic script in Android packaged.rs:\n{packaged}"
    );
}

#[test]
fn export_rejects_invalid_mechanic_script_and_missing_file() {
    let temp = tempdir().unwrap();
    let project_dir = temp.path().join("project");
    build_mechanics_project(&project_dir);

    // Syntax error in mechanic script
    fs::write(
        project_dir.join("mechanics/patrol.rhai"),
        "fn on_update(dt) { let x = ; }",
    )
    .unwrap();
    let err = export_wasm(
        &project_dir.join("project.ron"),
        &temp.path().join("out-syntax"),
    )
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("invalid mechanic script"),
        "unexpected error: {err}"
    );

    // Missing mechanic script file
    fs::remove_file(project_dir.join("mechanics/patrol.rhai")).unwrap();
    let err = export_wasm(
        &project_dir.join("project.ron"),
        &temp.path().join("out-missing"),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("patrol.rhai"), "unexpected error: {err}");
}

#[test]
fn export_rejects_unknown_mechanic_id_in_scene() {
    let temp = tempdir().unwrap();
    let project_dir = temp.path().join("project");
    build_mechanics_project(&project_dir);

    let mut scene = Scene::load(project_dir.join("scenes/main.ron")).unwrap();
    scene
        .world_mechanics
        .push(MechanicAttachment::new("does_not_exist"));
    scene.save(project_dir.join("scenes/main.ron")).unwrap();

    let err = export_wasm(
        &project_dir.join("project.ron"),
        &temp.path().join("out-unknown"),
    )
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("unknown mechanic ID"),
        "unexpected error: {err}"
    );
}
