use bevy::{
    asset::{AssetPath, RenderAssetUsages},
    camera::{visibility::RenderLayers, ClearColorConfig, ScalingMode},
    core_pipeline::tonemapping::Tonemapping,
    ecs::system::SystemParam,
    gltf::Gltf,
    mesh::PrimitiveTopology,
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
};
use nova_core::{
    Camera3dConfig, Camera3dPreset, Character3d, CharacterAction3d, Level3d, Material3d,
    ModelAsset3d, Shape3d, Terrain3d,
};
use nova_runtime::model3d::{
    load_gltf, model_transform, spawn_mannequin, ModelVisual3d, Playback3d,
};
use nova_scripting::InputSnapshot;
use std::collections::{BTreeMap, HashMap};

#[derive(Component)]
struct Ground3d;

#[derive(Component)]
struct Prop3d;

#[derive(Component)]
struct Collidable3d;

#[derive(Component)]
struct Player3d {
    config: Character3d,
    visual: Entity,
    playback: BTreeMap<CharacterAction3d, Playback3d>,
    action: Option<CharacterAction3d>,
    timed_action: Option<(CharacterAction3d, f32)>,
}

#[derive(Component)]
struct Npc3d;

#[derive(Component)]
struct Follow3d(Vec3);

#[derive(SystemParam)]
pub(super) struct RenderAssets3d<'w> {
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
}

pub(super) fn spawn<'a>(
    commands: &mut Commands,
    level: &'a Level3d,
    mut assets: RenderAssets3d,
    server: Option<&AssetServer>,
) -> Vec<(&'a Character3d, Entity)> {
    let lighting = &level.lighting;
    let mut camera = commands.spawn((
        Name::new("3D camera"),
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(rgb(lighting.sky_color)),
            ..default()
        },
        Tonemapping::SomewhatBoringDisplayTransform,
        projection(&level.camera),
        facing(
            Vec3::from_array(level.camera.position),
            Vec3::from_array(level.camera.look_at) - Vec3::from_array(level.camera.position),
        ),
        AmbientLight {
            color: rgb(lighting.ambient_color),
            brightness: lighting.ambient_brightness,
            ..default()
        },
    ));
    if lighting.fog.enabled {
        camera.insert(DistanceFog {
            color: rgb(lighting.fog.color),
            falloff: FogFalloff::Linear {
                start: lighting.fog.start,
                end: lighting.fog.end,
            },
            ..default()
        });
    }
    #[cfg(nova_runtime_rpg)]
    camera.insert(super::rpg_runtime::SceneOwned);
    if level.camera.preset == Camera3dPreset::ThirdPerson {
        if let Some(character) = &level.character {
            camera.insert(Follow3d(
                Vec3::from_array(level.camera.position)
                    - Vec3::from_array(character.transform.position),
            ));
        }
    }

    commands.spawn((
        #[cfg(nova_runtime_rpg)]
        super::rpg_runtime::SceneOwned,
        Name::new("Sun"),
        DirectionalLight {
            color: rgb(lighting.sun_color),
            illuminance: lighting.sun_intensity,
            ..default()
        },
        facing(Vec3::ZERO, Vec3::from_array(lighting.sun_direction)),
    ));

    let mut assets = assets
        .meshes
        .as_deref_mut()
        .zip(assets.materials.as_deref_mut());
    let terrain = &level.terrain;
    let mut ground = commands.spawn((
        #[cfg(nova_runtime_rpg)]
        super::rpg_runtime::SceneOwned,
        Name::new("Ground"),
        Ground3d,
        Transform::from_xyz(0.0, terrain.elevation, 0.0),
    ));
    if let Some((meshes, materials)) = &mut assets {
        ground.insert((
            Mesh3d(
                meshes.add(
                    Plane3d::default()
                        .mesh()
                        .size(terrain.size[0], terrain.size[1]),
                ),
            ),
            MeshMaterial3d(materials.add(pbr_material(&terrain.material))),
        ));
        if terrain.show_grid {
            let color = terrain.grid_color;
            let mesh = meshes.add(grid_mesh(terrain));
            let material = materials.add(StandardMaterial {
                base_color: rgba(color),
                alpha_mode: alpha_mode(color),
                unlit: true,
                depth_bias: 1.0,
                ..default()
            });
            ground.with_children(|parent| {
                parent.spawn((
                    Name::new("Terrain grid"),
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    Transform::from_xyz(0.0, 0.002, 0.0),
                ));
            });
        }
    }
    spawn_objects(commands, level, &mut assets, server);
    let mut characters = Vec::new();
    if let Some(character) = &level.character {
        let (root, visual) = spawn_character(commands, character, &mut assets, server);
        characters.push((character, root));
        commands.entity(root).insert(Player3d {
            config: character.clone(),
            visual,
            playback: character
                .animations
                .iter()
                .map(|(&action, animation)| {
                    (
                        action,
                        Playback3d::load(animation, |asset| {
                            server.map(|server| load_gltf(server, model_path(asset)))
                        }),
                    )
                })
                .collect(),
            action: None,
            timed_action: None,
        });
    }
    for npc in &level.npcs {
        use CharacterAction3d::{Idle, Walk, Wave};
        let (root, visual) = spawn_character(commands, npc, &mut assets, server);
        characters.push((npc, root));
        commands.entity(root).insert(Npc3d);
        let animation = [Idle, Wave, Walk]
            .into_iter()
            .find_map(|action| npc.animations.get(&action));
        let playback = animation.map(|animation| {
            Playback3d::load(animation, |asset| {
                server.map(|server| load_gltf(server, model_path(asset)))
            })
        });
        commands
            .entity(visual)
            .queue(move |mut entity: EntityWorldMut| {
                if let Some(mut visual) = entity.get_mut::<ModelVisual3d>() {
                    visual.play(playback);
                }
            });
    }
    characters
}

fn spawn_character(
    commands: &mut Commands,
    character: &Character3d,
    assets: &mut Option<(&mut Assets<Mesh>, &mut Assets<StandardMaterial>)>,
    server: Option<&AssetServer>,
) -> (Entity, Entity) {
    let root = commands
        .spawn((
            #[cfg(nova_runtime_rpg)]
            super::rpg_runtime::SceneOwned,
            Name::new(if character.name.is_empty() {
                "3D character".into()
            } else {
                character.name.clone()
            }),
            model_transform(&character.transform),
            Visibility::default(),
        ))
        .id();
    let mut visual = commands.spawn((ChildOf(root), Transform::IDENTITY, Visibility::default()));
    match assets {
        Some((_, materials)) if character.model.is_some() && server.is_some() => {
            if let Some(model) = &character.model {
                attach_model(
                    &mut visual,
                    model,
                    server,
                    materials,
                    &Material3d::default(),
                );
            }
        }
        Some((meshes, materials)) if character.model.is_none() => {
            spawn_mannequin(
                &mut visual,
                meshes,
                materials,
                character.color,
                RenderLayers::default(),
            );
        }
        _ => {
            visual.insert(ModelVisual3d::empty(RenderLayers::default()));
        }
    }
    (root, visual.id())
}

fn spawn_objects(
    commands: &mut Commands,
    level: &Level3d,
    assets: &mut Option<(&mut Assets<Mesh>, &mut Assets<StandardMaterial>)>,
    server: Option<&AssetServer>,
) {
    let mut shapes = HashMap::new();
    for object in &level.objects {
        let mut entity = commands.spawn((
            #[cfg(nova_runtime_rpg)]
            super::rpg_runtime::SceneOwned,
            Name::new(object.name.clone()),
            Prop3d,
            model_transform(&object.transform),
            Visibility::default(),
        ));
        if object.collidable {
            entity.insert(Collidable3d);
        }
        if let Some((meshes, materials)) = assets {
            if let Some(model) = &object.model {
                attach_model(&mut entity, model, server, materials, &object.material);
                continue;
            }
            let mesh = shapes
                .entry(object.shape)
                .or_insert_with(|| meshes.add(primitive(object.shape)));
            entity.insert((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(materials.add(pbr_material(&object.material))),
            ));
        }
    }
}

fn attach_model(
    entity: &mut EntityCommands,
    model: &ModelAsset3d,
    server: Option<&AssetServer>,
    materials: &mut Assets<StandardMaterial>,
    material: &Material3d,
) {
    if let (Some(server), Ok(format)) = (server, model.format()) {
        ModelVisual3d::attach(
            entity,
            server,
            model_path(model),
            format,
            if format.supports_animation() {
                Handle::default()
            } else {
                materials.add(pbr_material(material))
            },
            RenderLayers::default(),
        );
    }
}

fn model_path(model: &ModelAsset3d) -> AssetPath<'static> {
    #[cfg(target_arch = "wasm32")]
    let path = super::web::url_path(&model.path);
    #[cfg(not(target_arch = "wasm32"))]
    let path = AssetPath::from(model.path.clone());
    path.with_source(super::MODEL_SOURCE)
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (
            update_player
                .after(super::input::sample_keyboard)
                .before(super::update_scripts),
            follow_player.after(super::update_scripts),
        ),
    );
}

type AnimationAssets<'w> = (
    Option<Res<'w, Assets<Gltf>>>,
    Option<Res<'w, Assets<AnimationClip>>>,
);

fn update_player(
    mut players: Query<(&mut Player3d, &mut Transform)>,
    mut visuals: Query<&mut ModelVisual3d>,
    input: Res<super::input::GameInput>,
    map: Res<super::input::GameInputMap>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    (models, clips): AnimationAssets,
) {
    use CharacterAction3d::{Attack, Idle, Interact, Jump, Run, Walk, Wave};
    let axis = |negative, positive| input.0.axis(negative, positive) as f32;
    let direction = Vec3::new(
        axis("move_left", "move_right"),
        0.0,
        axis("move_up", "move_down"),
    )
    .normalize_or_zero();
    let has_attack = map.0.bindings.contains_key("attack");
    let attack_edge =
        input.0.just_pressed("attack") || (!has_attack && keyboard.just_pressed(KeyCode::KeyF));
    let attack_held = input.0.pressed("attack") || (!has_attack && keyboard.pressed(KeyCode::KeyF));
    let interact_edge = input.0.just_pressed("interact") || input.0.just_pressed("action");
    let interact_held = input.0.pressed("interact") || input.0.pressed("action");
    let edge = |name, fallback| {
        input.0.just_pressed(name)
            || (!map.0.bindings.contains_key(name) && keyboard.just_pressed(fallback))
    };
    let held = |name, fallback| {
        input.0.pressed(name) || (!map.0.bindings.contains_key(name) && keyboard.pressed(fallback))
    };
    let running = held("run", KeyCode::ShiftLeft)
        || (!map.0.bindings.contains_key("run") && keyboard.pressed(KeyCode::ShiftRight));
    let dt = time.delta_secs();
    for (mut player, mut transform) in &mut players {
        let mut model = visuals.get_mut(player.visual).ok();
        let mut restart = false;
        if let Some((_, remaining)) = &mut player.timed_action {
            *remaining -= dt;
        }
        for (action, edge) in [
            (Attack, attack_edge),
            (Interact, interact_edge),
            (Jump, edge("jump", KeyCode::Space)),
            (Wave, edge("wave", KeyCode::KeyG)),
        ] {
            if !edge {
                continue;
            }
            let Some(animation) = player.config.animations.get(&action) else {
                continue;
            };
            let duration = model.as_deref().and_then(|model| {
                player
                    .playback
                    .get(&action)?
                    .duration(model, models.as_deref(), clips.as_deref())
            });
            if let Some(duration) = duration {
                player.timed_action = Some((action, duration / animation.speed));
                restart = true;
                break;
            }
        }
        if let Some((action, remaining)) = player.timed_action {
            let held = match action {
                Attack => attack_held,
                Interact => interact_held,
                Jump => held("jump", KeyCode::Space),
                Wave => held("wave", KeyCode::KeyG),
                _ => false,
            };
            if remaining <= 0.0 && !(held && player.config.animations[&action].repeat) {
                player.timed_action = None;
            }
        }
        let action = if let Some((action, _)) = player.timed_action {
            action
        } else if direction != Vec3::ZERO && player.config.movement_speed > 0.0 {
            let multiplier = if running { 1.6 } else { 1.0 };
            transform.translation += direction * (multiplier * player.config.movement_speed * dt);
            transform.rotation = Quat::from_rotation_y(direction.x.atan2(direction.z))
                * model_transform(&player.config.transform).rotation;
            if running && player.config.animations.contains_key(&Run) {
                Run
            } else {
                Walk
            }
        } else {
            Idle
        };
        let selected = if player.config.animations.contains_key(&action) {
            Some(action)
        } else if player.config.animations.contains_key(&Idle) {
            Some(Idle)
        } else {
            None
        };
        if selected != player.action || restart {
            player.action = selected;
            let animation = selected
                .and_then(|action| player.playback.get(&action))
                .cloned();
            if let Some(model) = &mut model {
                model.play(animation);
            }
        }
    }
}

fn follow_player(
    players: Query<&Transform, With<Player3d>>,
    mut cameras: Query<(&Follow3d, &mut Transform), Without<Player3d>>,
) {
    let Ok(player) = players.single() else { return };
    for (follow, mut camera) in &mut cameras {
        camera.translation = player.translation + follow.0;
    }
}

fn projection(config: &Camera3dConfig) -> Projection {
    let fov = config.fov_degrees.to_radians();
    match config.preset {
        Camera3dPreset::Perspective | Camera3dPreset::ThirdPerson => {
            Projection::Perspective(PerspectiveProjection { fov, ..default() })
        }
        Camera3dPreset::Isometric | Camera3dPreset::TopDown => {
            let delta =
                (Vec3::from_array(config.look_at) - Vec3::from_array(config.position)).as_dvec3();
            let height = 2.0 * delta.length() * f64::from(fov * 0.5).tan();
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: height.clamp(f64::from(f32::MIN_POSITIVE), f64::from(f32::MAX))
                        as f32,
                },
                ..OrthographicProjection::default_3d()
            })
        }
    }
}

fn facing(position: Vec3, direction: Vec3) -> Transform {
    let direction = direction.as_dvec3().normalize().as_vec3();
    let up = if direction.y.abs() > 0.999 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    Transform::from_translation(position).looking_to(direction, up)
}

fn primitive(shape: Shape3d) -> Mesh {
    match shape {
        Shape3d::Cube => Cuboid::new(1.0, 1.0, 1.0).into(),
        Shape3d::Sphere => Sphere::new(0.5).into(),
        Shape3d::Cylinder => Cylinder::new(0.5, 1.0).into(),
        Shape3d::Plane => Plane3d::default().mesh().size(1.0, 1.0).build(),
        Shape3d::Capsule => Capsule3d::new(0.25, 0.5).into(),
        Shape3d::Prism => Extrusion::new(
            Triangle2d::new(
                Vec2::new(-0.5, -0.5),
                Vec2::new(0.5, -0.5),
                Vec2::new(0.0, 0.5),
            ),
            1.0,
        )
        .into(),
    }
}

fn grid_mesh(terrain: &Terrain3d) -> Mesh {
    const MAX_LINES_PER_SIDE: f64 = 256.0;
    let half = terrain.size.map(|size| f64::from(size) * 0.5);
    let mut positions = Vec::new();
    for axis in 0..2 {
        let other = 1 - axis;
        let spacing = f64::from(terrain.grid_spacing);
        let stride = (half[axis] / spacing / MAX_LINES_PER_SIDE).ceil().max(1.0);
        let step = spacing * stride;
        let count = (half[axis] / step).floor() as i32;
        let width = (step * 0.025).min(0.02);
        for i in -count..=count {
            let center = f64::from(i) * step;
            let left = (center - width).max(-half[axis]);
            let right = (center + width).min(half[axis]);
            let point = |along: f64, across: f64| {
                if axis == 0 {
                    [along as f32, 0.0, across as f32]
                } else {
                    [across as f32, 0.0, along as f32]
                }
            };
            let a = point(left, -half[other]);
            let b = point(left, half[other]);
            let c = point(right, half[other]);
            let d = point(right, -half[other]);
            if axis == 0 {
                positions.extend([a, b, c, a, c, d]);
            } else {
                positions.extend([a, c, b, a, d, c]);
            }
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}

fn pbr_material(material: &Material3d) -> StandardMaterial {
    StandardMaterial {
        base_color: rgba(material.color),
        metallic: material.metallic,
        perceptual_roughness: material.roughness,
        emissive: rgb(material.emissive).into(),
        alpha_mode: alpha_mode(material.color),
        ..default()
    }
}

fn rgb([r, g, b]: [f32; 3]) -> Color {
    Color::srgb(r, g, b)
}

fn rgba([r, g, b, a]: [f32; 4]) -> Color {
    Color::srgba(r, g, b, a)
}

fn alpha_mode(color: [f32; 4]) -> AlphaMode {
    if color[3] < 1.0 {
        AlphaMode::Blend
    } else {
        AlphaMode::Opaque
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use nova_core::{CharacterRole3d, Object3d, Scene};

    #[test]
    fn headless_3d_level_has_camera_fog_sun_ground_and_props() {
        let mut scene = Scene::new("3D");
        let legacy_camera = scene.spawn("2D camera", None).unwrap();
        *scene.camera_mut(legacy_camera).unwrap() = Some(nova_core::Camera2D { zoom: 1.0 });
        let level = scene.level_3d.insert(Level3d::default());
        level.terrain.elevation = -3.0;
        level.lighting.fog.enabled = true;
        level.camera = Camera3dPreset::TopDown.settings();
        level.objects.push(Object3d {
            name: "Pillar".into(),
            collidable: true,
            ..default()
        });

        let mut app = crate::headless_app(scene);
        app.update();
        let world = app.world_mut();
        let (camera, projection, transform, _, _) = world
            .query_filtered::<(
                &Camera,
                &Projection,
                &Transform,
                &DistanceFog,
                &AmbientLight,
            ), With<Camera3d>>()
            .single(world)
            .unwrap();
        assert!(matches!(camera.clear_color, ClearColorConfig::Custom(_)));
        assert!(matches!(projection, Projection::Orthographic(_)));
        assert!(transform.forward().dot(Vec3::NEG_Y) > 0.999);
        assert_eq!(world.query::<&Camera2d>().iter(world).count(), 0);
        assert_eq!(world.query::<&DirectionalLight>().iter(world).count(), 1);
        assert_eq!(
            world
                .query_filtered::<&Transform, With<Ground3d>>()
                .single(world)
                .unwrap()
                .translation
                .y,
            -3.0
        );
        assert_eq!(
            world
                .query_filtered::<&Name, (With<Prop3d>, With<Collidable3d>)>()
                .single(world)
                .unwrap()
                .as_str(),
            "Pillar"
        );
        assert_eq!(world.query::<&Mesh3d>().iter(world).count(), 0);
    }

    #[test]
    fn meshes_and_materials_are_attached_when_assets_are_available() {
        let mut scene = Scene::new("3D");
        let level = scene.level_3d.insert(Level3d::default());
        level.terrain.show_grid = true;
        level.objects = [
            Shape3d::Cube,
            Shape3d::Sphere,
            Shape3d::Cylinder,
            Shape3d::Plane,
            Shape3d::Capsule,
            Shape3d::Prism,
        ]
        .into_iter()
        .map(|shape| Object3d { shape, ..default() })
        .collect();
        let mut app = crate::headless_app(scene);
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>();
        app.update();
        let world = app.world_mut();
        let handles: Vec<_> = world
            .query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>()
            .iter(world)
            .map(|(mesh, material)| (mesh.0.id(), material.0.id()))
            .collect();
        assert_eq!(handles.len(), 8);
        for (mesh, material) in handles {
            assert!(
                world
                    .resource::<Assets<Mesh>>()
                    .get(mesh)
                    .unwrap()
                    .count_vertices()
                    > 0
            );
            assert!(world
                .resource::<Assets<StandardMaterial>>()
                .get(material)
                .is_some());
        }
    }

    #[test]
    fn runs_enabled_mechanics_on_placed_3d_characters() {
        use nova_core::{MechanicAttachment, MechanicDef, MechanicScope, MechanicScriptSource};

        let mut scene = Scene::new("3D mechanics");
        scene.mechanics.push(MechanicDef {
            id: "motion".into(),
            name: "Motion".into(),
            scope: MechanicScope::Character,
            description: String::new(),
            params: Vec::new(),
            script: MechanicScriptSource::Inline(
                r#"
                    fn on_start() {
                        let p = get_position();
                        set_position(p[0] + 2.0, p[1]);
                    }
                    fn on_update(dt) {
                        let p = get_position();
                        set_position(p[0] + 1.0, p[1]);
                    }
                "#
                .into(),
            ),
        });
        let level = scene.level_3d.insert(Level3d::default());
        let mut player = Character3d::mannequin("player", CharacterRole3d::Player);
        player.transform.position = [4.0, 5.0, 6.0];
        player.transform.rotation_degrees = [15.0, 30.0, 35.0];
        player.transform.scale = [1.0, 2.0, 3.0];
        player.mechanics.push(MechanicAttachment::new("motion"));
        let initial = model_transform(&player.transform);
        let mut npc = player.clone();
        npc.name = "active NPC".into();
        npc.role = CharacterRole3d::Npc;
        npc.transform.position[0] = -3.0;
        let mut disabled = npc.clone();
        disabled.name = "disabled NPC".into();
        disabled.mechanics[0].enabled = false;
        level.character = Some(player);
        level.npcs = vec![
            npc,
            disabled,
            Character3d::mannequin("no mechanic", CharacterRole3d::Npc),
        ];

        let mut app = crate::headless_app(scene);
        for frame in 1..=2 {
            app.update();
            let world = app.world_mut();
            let mut transforms = world.query::<(&Name, &Transform)>();
            for (name, transform) in transforms.iter(world) {
                let x = match name.as_str() {
                    "player" => 4.0 + 2.0 + frame as f32,
                    "active NPC" => -3.0 + 2.0 + frame as f32,
                    "disabled NPC" => -3.0,
                    "no mechanic" => {
                        assert_eq!(*transform, Transform::IDENTITY);
                        continue;
                    }
                    _ => continue,
                };
                assert_eq!(transform.translation, Vec3::new(x, 5.0, 6.0));
                assert_eq!(transform.rotation, initial.rotation);
                assert_eq!(transform.scale, initial.scale);
            }
            assert_eq!(world.query::<&Npc3d>().iter(world).count(), 3);
        }
    }

    #[test]
    fn resetting_mechanic_roll_keeps_backward_facing_characters_upright() {
        use nova_core::{MechanicAttachment, MechanicDef, MechanicScope, MechanicScriptSource};

        let mut scene = Scene::new("3D roll");
        scene.mechanics.push(MechanicDef {
            id: "reset_roll".into(),
            name: "Reset roll".into(),
            scope: MechanicScope::Npc,
            description: String::new(),
            params: Vec::new(),
            script: MechanicScriptSource::Inline(
                "fn on_start() { set_rotation(0.0); } fn on_update(dt) { set_rotation(0.0); }"
                    .into(),
            ),
        });
        let level = scene.level_3d.insert(Level3d::default());
        for roll in [0.0, 30.0] {
            let mut npc = Character3d::mannequin("backward NPC", CharacterRole3d::Npc);
            npc.transform.rotation_degrees = [0.0, 180.0, roll];
            npc.mechanics.push(MechanicAttachment::new("reset_roll"));
            level.npcs.push(npc);
        }
        let mut app = crate::headless_app(scene);
        for _ in 0..2 {
            app.update();
            let world = app.world_mut();
            let mut npcs = world.query_filtered::<&Transform, With<Npc3d>>();
            assert_eq!(npcs.iter(world).count(), 2);
            for npc in npcs.iter(world) {
                assert!((npc.rotation * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-5));
                assert!((npc.rotation * Vec3::Z).abs_diff_eq(Vec3::NEG_Z, 1e-5));
            }
        }
    }

    #[test]
    fn spawns_player_and_each_npc_with_separate_visual_pivots() {
        let mut scene = Scene::new("3D characters");
        let level = scene.level_3d.insert(Level3d::default());
        level.character = Some(Character3d::mannequin("Hero", CharacterRole3d::Player));
        for (name, x) in [("Guide", 2.0), ("Shopkeeper", 4.0)] {
            let mut npc = Character3d::mannequin(name, CharacterRole3d::Npc);
            npc.transform.position[0] = x;
            level.npcs.push(npc);
        }
        let mut app = crate::headless_app(scene);
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>();
        app.update();
        let world = app.world_mut();
        let (player, state) = world.query::<(Entity, &Player3d)>().single(world).unwrap();
        assert_eq!(state.action, Some(CharacterAction3d::Idle));
        assert_eq!(world.get::<ChildOf>(state.visual).unwrap().parent(), player);
        let mut npcs: Vec<_> = world
            .query_filtered::<(&Transform, &Children), With<Npc3d>>()
            .iter(world)
            .map(|(transform, children)| (transform.translation.x, children[0]))
            .collect();
        npcs.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(npcs.iter().map(|(x, _)| *x).collect::<Vec<_>>(), [2.0, 4.0]);
        for (_, pivot) in npcs {
            assert!(world.get::<ModelVisual3d>(pivot).is_some());
            assert!(!world.get::<Children>(pivot).unwrap().is_empty());
        }
    }

    #[test]
    fn missing_level_keeps_the_fallback_2d_camera() {
        let mut app = crate::headless_app(Scene::new("2D"));
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Camera2d>().iter(world).count(), 1);
        assert_eq!(world.query::<&Camera3d>().iter(world).count(), 0);
        assert_eq!(world.query::<&Ground3d>().iter(world).count(), 0);
    }
}
