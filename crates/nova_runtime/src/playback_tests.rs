use super::*;
use bevy::audio::{AudioPlayer, AudioSource as BevyAudioSource, PlaybackSettings, Volume};
use nova_scripting::visual::{
    Connection, NodeKind, PortRef, VisualNode, VisualScriptGraph, VISUAL_SCRIPT_VERSION,
};
use std::time::Duration;

fn playback_scene(script_path: &str) -> Scene {
    let mut scene = Scene::from_ron(include_str!("../../../assets/scenes/animated.ron")).unwrap();
    let entity = scene.entities()[0].id();
    let animation = scene
        .sprite_animation_mut(entity)
        .unwrap()
        .as_mut()
        .unwrap();
    let mut alternate = animation.clips["pulse"].clone();
    alternate.frames = vec![2, 3];
    animation.clips.insert("alternate".into(), alternate);
    let audio_scene = Scene::from_ron(include_str!("../../../assets/scenes/audio.ron")).unwrap();
    let mut source = audio_scene.entities()[0].audio_source.clone().unwrap();
    source.autoplay = false;
    *scene.audio_source_mut(entity).unwrap() = Some(source);
    *scene.script_mut(entity).unwrap() = Some(nova_core::Script {
        path: script_path.into(),
    });
    scene
}

fn with_playback_app(
    scene: Scene,
    script_path: &str,
    source: &str,
    test: impl FnOnce(&mut App, Entity),
) {
    let dir = std::env::temp_dir().join(format!(
        "nova-runtime-playback-{}",
        nova_assets::AssetId::generate()
    ));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(script_path), source).unwrap();
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let audio = AudioAssets::resolve(&scene, &assets).unwrap();
    let mut app = headless_app_with_script_root(scene, dir.clone());
    app.insert_resource(audio)
        .register_asset_source(
            IMPORTED_SOURCE,
            AssetSource::build().with_reader(AssetSource::get_default_reader(
                assets.to_str().unwrap().into(),
            )),
        )
        .add_plugins(AssetPlugin::default())
        .init_asset::<BevyAudioSource>();
    app.world_mut().run_schedule(Startup);
    let world = app.world_mut();
    let entity = world
        .query_filtered::<Entity, With<audio::AudioPlayback>>()
        .single(world)
        .unwrap();
    test(&mut app, entity);
    let errors = app
        .world()
        .non_send_resource::<scripting::GameScripts>()
        .errors();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(errors.is_empty(), "{errors:?}");
}

fn tick(app: &mut App) {
    let world = app.world_mut();
    let duration = Duration::from_millis(125);
    world.resource_mut::<Time<Fixed>>().advance_by(duration);
    world.run_schedule(FixedUpdate);
    world.resource_mut::<Time>().advance_by(duration);
    world.run_schedule(Update);
}

fn assert_playback(app: &App, entity: Entity, frame: u32, playing: bool, volume: f32) {
    let target = app.world().entity(entity);
    let x = (frame % 2 * 64) as f32;
    let y = (frame / 2 * 64) as f32;
    assert_eq!(
        target.get::<Sprite>().unwrap().rect,
        Some(Rect::new(x, y, x + 64.0, y + 64.0))
    );
    let audio = target.get::<audio::AudioPlayback>().unwrap();
    assert_eq!(audio.playing, playing);
    assert_eq!(audio.volume, volume);
}

fn assert_player(app: &App, entity: Entity, volume: Option<f32>) {
    let target = app.world().entity(entity);
    assert_eq!(
        target.contains::<AudioPlayer<BevyAudioSource>>(),
        volume.is_some()
    );
    assert_eq!(
        target
            .get::<PlaybackSettings>()
            .map(|settings| settings.volume),
        volume.map(Volume::Linear)
    );
}

#[test]
fn rhai_playback_commands_switch_freeze_and_restart() {
    with_playback_app(
        playback_scene("playback.rhai"),
        "playback.rhai",
        r#"
            fn on_start() {
                play_animation("alternate");
                play_audio();
                set_audio_volume(0.25);
            }
            fn on_update(dt) {
                if dt <= 0.0 { return; }
                let step = get_state("step");
                if step == 0.0 {
                    play_animation("missing");
                    set_audio_volume(0.5);
                } else if step == 2.0 {
                    stop_animation();
                    stop_audio();
                    set_audio_volume(0);
                } else if step == 4.0 {
                    play_animation("alternate");
                    play_audio();
                }
                set_state("step", step + 1.0);
            }
        "#,
        |app, entity| {
            assert_playback(app, entity, 2, true, 0.25);
            app.world_mut().run_schedule(Update);
            assert_player(app, entity, Some(0.25));
            tick(app);
            assert_playback(app, entity, 3, true, 0.5);
            assert_player(app, entity, Some(0.5));
            tick(app);
            tick(app);
            assert_playback(app, entity, 3, false, 0.0);
            assert_player(app, entity, None);
            tick(app);
            assert_playback(app, entity, 3, false, 0.0);
            tick(app);
            assert_playback(app, entity, 2, true, 0.0);
            assert_player(app, entity, Some(0.0));
        },
    );
}

#[test]
fn visual_script_playback_nodes_use_the_same_entity_state() {
    use NodeKind::*;
    let graph = VisualScriptGraph {
        version: VISUAL_SCRIPT_VERSION,
        nodes: [
            OnStart,
            PlayAnimation {
                clip: "alternate".into(),
            },
            PlayAudio,
            OnUpdate,
            StopAnimation,
            StopAudio,
            SetAudioVolume,
            Number(1.0),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, kind)| VisualNode {
            id: index as u32 + 1,
            kind,
        })
        .collect(),
        connections: [
            (1, "out", 2, "in"),
            (2, "out", 3, "in"),
            (4, "out", 5, "in"),
            (5, "out", 6, "in"),
            (6, "out", 7, "in"),
            (8, "value", 7, "volume"),
        ]
        .into_iter()
        .map(|(from, out, to, input)| Connection {
            from: PortRef {
                node: from,
                port: out.into(),
            },
            to: PortRef {
                node: to,
                port: input.into(),
            },
        })
        .collect(),
    };
    with_playback_app(
        playback_scene("playback.vscript.ron"),
        "playback.vscript.ron",
        &graph.to_ron().unwrap(),
        |app, entity| {
            assert_playback(app, entity, 2, true, 0.65);
            app.world_mut().run_schedule(Update);
            for _ in 0..4 {
                tick(app);
                assert_playback(app, entity, 2, false, 1.0);
                assert_player(app, entity, None);
            }
        },
    );
}

#[test]
fn contact_started_animation_shows_its_first_frame_before_advancing() {
    let mut scene = playback_scene("contact.rhai");
    let owner = scene.entities()[0].id();
    let trigger = scene.spawn("Trigger", None).unwrap();
    *scene.transform_mut(trigger).unwrap() = scene.entity(owner).unwrap().transform;
    for entity in [owner, trigger] {
        *scene.collider_mut(entity).unwrap() = Some(nova_core::Collider::Circle { radius: 2.0 });
    }
    *scene.is_trigger_mut(trigger).unwrap() = true;
    let clip = scene
        .sprite_animation_mut(owner)
        .unwrap()
        .as_mut()
        .unwrap()
        .clips
        .get_mut("alternate")
        .unwrap();
    clip.fps = 180;

    with_playback_app(
        scene,
        "contact.rhai",
        r#"fn on_trigger(other) { if other == "Trigger" { play_animation("alternate"); } }"#,
        |app, entity| {
            assert_playback(app, entity, 0, false, 0.65);
            let fixed_tick = app.world().resource::<Time<Fixed>>().timestep();
            let step = |app: &mut App| {
                let world = app.world_mut();
                world.resource_mut::<Time<Fixed>>().advance_by(fixed_tick);
                world.run_schedule(FixedUpdate);
            };
            step(app);
            assert_playback(app, entity, 2, false, 0.65);
            step(app);
            assert_playback(app, entity, 3, false, 0.65);
        },
    );
}

#[test]
fn declarative_trigger_and_custom_event_activate_clips_headlessly() {
    use nova_core::{AnimationTrigger, AnimationTriggerCondition};

    let mut scene = playback_scene("custom_event.rhai");
    let owner = scene.entities()[0].id();
    let zone = scene.spawn("Portal", None).unwrap();
    *scene.transform_mut(zone).unwrap() = scene.entity(owner).unwrap().transform;
    for entity in [owner, zone] {
        *scene.collider_mut(entity).unwrap() = Some(nova_core::Collider::Circle { radius: 2.0 });
    }
    *scene.is_trigger_mut(zone).unwrap() = true;
    let anim = scene.sprite_animation_mut(owner).unwrap().as_mut().unwrap();
    anim.triggers = vec![
        AnimationTrigger {
            condition: AnimationTriggerCondition::OnTriggerEnter {
                other_name: Some("Portal".into()),
            },
            clip: "alternate".into(),
            return_to_clip: Some("idle".into()),
            priority: 5,
        },
        AnimationTrigger {
            condition: AnimationTriggerCondition::OnCustomEvent {
                name: "burst".into(),
            },
            clip: "alternate".into(),
            return_to_clip: None,
            priority: 10,
        },
    ];

    with_playback_app(
        scene,
        "custom_event.rhai",
        r#"fn on_start() { trigger_animation_event("burst"); }"#,
        |app, entity| {
            // Startup evaluates OnCustomEvent("burst") queued by on_start()
            assert_playback(app, entity, 2, false, 0.65);
        },
    );
}
