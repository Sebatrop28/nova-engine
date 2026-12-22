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
    ActionAnimation3d, Camera3dConfig, Camera3dPreset, Character3d, CharacterAction3d, Level3d,
    Material3d, ModelAsset3d, Shape3d, Terrain3d,
};
use nova_runtime::model3d::{model_transform, ModelVisual3d};
use nova_scripting::InputSnapshot;
use std::collections::HashMap;

#[derive(Component)]
struct Ground3d;

#[derive(Component)]
struct Prop3d;

#[derive(Component)]
struct Collidable3d;

#[derive(Component)]
struct Player3d {
    config: Character3d,
    action: Option<CharacterAction3d>,
    timed_action: Option<(CharacterAction3d, f32)>,
}

#[derive(Component)]
struct Follow3d(Vec3);

#[derive(SystemParam)]
pub(super) struct RenderAssets3d<'w> {
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
}

pub(super) fn spawn(
    commands: &mut Commands,
    level: &Level3d,
    mut assets: RenderAssets3d,
    server: Option<&AssetServer>,
) {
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
    if let Some(character) = &level.character {
        let mut entity = commands.spawn((
            #[cfg(nova_runtime_rpg)]
            super::rpg_runtime::SceneOwned,
            Name::new("3D character"),
            model_transform(&character.transform),
            Visibility::default(),
            Player3d {
                config: character.clone(),
                action: None,
                timed_action: None,
            },
        ));
        if let Some((_, materials)) = assets {
            attach_model(
                &mut entity,
                &character.model,
                server,
                materials,
                &Material3d::default(),
            );
        }
    }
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
            AssetPath::from(model.path.clone()).with_source(super::IMPORTED_SOURCE),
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

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (update_player, follow_player)
            .chain()
            .after(super::input::sample_keyboard),
    );
}

type AnimationAssets<'w> = (
    Option<Res<'w, Assets<Gltf>>>,
    Option<Res<'w, Assets<AnimationClip>>>,
);

fn update_player(
    mut players: Query<(&mut Player3d, &mut Transform, Option<&mut ModelVisual3d>)>,
    input: Res<super::input::GameInput>,
    map: Res<super::input::GameInputMap>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    (models, clips): AnimationAssets,
) {
    use CharacterAction3d::{Attack, Idle, Interact, Walk};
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
    let dt = time.delta_secs();
    for (mut player, mut transform, mut model) in &mut players {
        let mut restart = false;
        if let Some((_, remaining)) = &mut player.timed_action {
            *remaining -= dt;
        }
        for (action, edge) in [(Attack, attack_edge), (Interact, interact_edge)] {
            if !edge {
                continue;
            }
            let Some(animation) = player.config.animations.get(&action) else {
                continue;
            };
            let duration = model.as_ref().and_then(|model| {
                model.duration(animation.clip, models.as_deref()?, clips.as_deref()?)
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
                _ => false,
            };
            if remaining <= 0.0 && !(held && player.config.animations[&action].repeat) {
                player.timed_action = None;
            }
        }
        let action = if let Some((action, _)) = player.timed_action {
            action
        } else if direction != Vec3::ZERO && player.config.movement_speed > 0.0 {
            transform.translation += direction * (player.config.movement_speed * dt);
            transform.rotation = Quat::from_rotation_y(direction.x.atan2(direction.z))
                * model_transform(&player.config.transform).rotation;
            Walk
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
            let animation: Option<ActionAnimation3d> =
                selected.map(|action| player.config.animations[&action]);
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
    use nova_core::{Object3d, Scene};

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
    fn missing_level_keeps_the_fallback_2d_camera() {
        let mut app = crate::headless_app(Scene::new("2D"));
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Camera2d>().iter(world).count(), 1);
        assert_eq!(world.query::<&Camera3d>().iter(world).count(), 0);
        assert_eq!(world.query::<&Ground3d>().iter(world).count(), 0);
    }
}
