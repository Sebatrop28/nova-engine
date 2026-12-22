use nova_core::{
    MechanicAttachment, MechanicDef, MechanicParamDef, MechanicParamValue, MechanicScope,
    MechanicScriptSource, Project, Scene,
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

fn unique_dir(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "nova-runtime-mechanics-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn headless_runtime_executes_character_npc_and_world_mechanics_with_params() {
    let root = unique_dir("all-scopes");
    let scenes_dir = root.join("scenes");
    let mechanics_dir = root.join("mechanics");
    fs::create_dir_all(&scenes_dir).unwrap();
    fs::create_dir_all(&mechanics_dir).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();

    fs::write(
        mechanics_dir.join("npc_patrol.rhai"),
        r#"
fn on_start() {
    set_state("steps", 0.0);
    log_info("npc_start:" + param_string("tag"));
}

fn on_update(dt) {
    let pos = get_position();
    set_position(pos[0] + param_float("speed") * dt, pos[1]);
    let steps = get_state("steps") + 1.0;
    set_state("steps", steps);
    if steps == 2.0 {
        log_info(`npc_moved:${pos[0]}`);
    }
}
"#,
    )
    .unwrap();

    let mut project = Project::new("Mechanics Runtime Test");
    project.entry_scene = Some(PathBuf::from("scenes/main.ron"));
    project.mechanics.push(MechanicDef {
        id: "hero_boost".into(),
        name: "Hero Boost".into(),
        scope: MechanicScope::Character,
        description: String::new(),
        params: vec![
            MechanicParamDef::new("boost", MechanicParamValue::Float(10.0)),
            MechanicParamDef::new("active", MechanicParamValue::Bool(true)),
        ],
        script: MechanicScriptSource::Inline(
            r#"
fn on_start() {
    if param_bool("active") {
        log_info(`hero_boost:${param_float("boost")}`);
    }
}
"#
            .into(),
        ),
    });
    project.mechanics.push(MechanicDef {
        id: "guard_patrol".into(),
        name: "Guard Patrol".into(),
        scope: MechanicScope::Npc,
        description: String::new(),
        params: vec![
            MechanicParamDef::new("speed", MechanicParamValue::Float(50.0)),
            MechanicParamDef::new("tag", MechanicParamValue::String("default".into())),
        ],
        script: MechanicScriptSource::File("mechanics/npc_patrol.rhai".into()),
    });

    let mut scene = Scene::new("Mechanics Level");
    scene.mechanics.push(MechanicDef {
        id: "world_tick".into(),
        name: "World Tick".into(),
        scope: MechanicScope::World,
        description: String::new(),
        params: vec![MechanicParamDef::new(
            "label",
            MechanicParamValue::String("sunny".into()),
        )],
        script: MechanicScriptSource::Inline(
            r#"
fn on_start() {
    set_switch("world_ready", true);
    log_info("world_start:" + param_string("label"));
}
fn on_update(dt) {
    let ticks = get_var("world_ticks") + 1.0;
    set_var("world_ticks", ticks);
    if ticks == 2.0 && get_switch("world_ready") {
        log_info("world_ticks_ok");
    }
}
"#
            .into(),
        ),
    });

    let mut world_attach = MechanicAttachment::new("world_tick");
    world_attach
        .params
        .insert("label".into(), MechanicParamValue::String("storm".into()));
    scene.world_mechanics.push(world_attach);

    let hero = scene.spawn("Hero", None).unwrap();
    let mut hero_attach = MechanicAttachment::new("hero_boost");
    hero_attach
        .params
        .insert("boost".into(), MechanicParamValue::Float(42.5));
    scene.mechanics_mut(hero).unwrap().push(hero_attach);

    let npc = scene.spawn("Guard", None).unwrap();
    let mut npc_attach = MechanicAttachment::new("guard_patrol");
    npc_attach
        .params
        .insert("speed".into(), MechanicParamValue::Float(120.0));
    npc_attach
        .params
        .insert("tag".into(), MechanicParamValue::String("gate".into()));
    scene.mechanics_mut(npc).unwrap().push(npc_attach);

    let mut disabled_attach = MechanicAttachment::new("hero_boost");
    disabled_attach.enabled = false;
    scene.mechanics_mut(npc).unwrap().push(disabled_attach);

    scene.save(scenes_dir.join("main.ron")).unwrap();
    fs::write(root.join("project.ron"), project.to_ron().unwrap()).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_nova_runtime"))
        .args(["--headless", "--ticks", "3", "--project"])
        .arg(&root)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout}\n{stderr}");

    assert!(output.status.success(), "runtime failed:\n{combined}");
    assert!(
        combined.contains("world_start:storm"),
        "missing world start log:\n{combined}"
    );
    assert!(
        combined.contains("world_ticks_ok"),
        "missing world update log:\n{combined}"
    );
    assert!(
        combined.contains("hero_boost:42.5"),
        "missing character mechanic log:\n{combined}"
    );
    assert!(
        combined.contains("npc_start:gate"),
        "missing npc start log:\n{combined}"
    );
    assert!(
        combined.contains("npc_moved:"),
        "missing npc update log:\n{combined}"
    );
    assert!(
        !combined.contains("Mechanic "),
        "unexpected mechanic runtime error:\n{combined}"
    );

    let _ = fs::remove_dir_all(&root);
}
