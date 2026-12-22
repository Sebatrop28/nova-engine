use bevy::{
    animation::{AnimationTarget, AnimationTargetId, RepeatAnimation},
    asset::{io::Reader, AssetLoader, AssetPath, LoadContext, RenderAssetUsages},
    camera::{
        primitives::Aabb,
        visibility::{InheritedVisibility, RenderLayers, ViewVisibility},
    },
    gltf::{
        Gltf, GltfExtras, GltfLoaderSettings, GltfMaterialExtras, GltfMaterialName, GltfMeshExtras,
        GltfMeshName, GltfSceneExtras,
    },
    mesh::{morph::MeshMorphWeights, skinning::SkinnedMesh, Indices, PrimitiveTopology},
    prelude::*,
    scene::SceneInstanceReady,
    transform::components::TransformTreeChanged,
};
use nova_core::{
    model3d::obj_meshes, ActionAnimation3d, AnimationSource3d, ModelFormat3d, PresetAnimation3d,
    Transform3d,
};
use std::io;

pub struct ModelPlugin;

impl Plugin for ModelPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<Transform>()
            .register_type::<GlobalTransform>()
            .register_type::<TransformTreeChanged>()
            .register_type::<Visibility>()
            .register_type::<InheritedVisibility>()
            .register_type::<ViewVisibility>()
            .register_type::<ChildOf>()
            .register_type::<Children>()
            .register_type::<Name>()
            .register_type::<Mesh3d>()
            .register_type::<MeshMaterial3d<StandardMaterial>>()
            .register_type::<Aabb>()
            .register_type::<AnimationPlayer>()
            .register_type::<AnimationTarget>()
            .register_type::<SkinnedMesh>()
            .register_type::<MorphWeights>()
            .register_type::<MeshMorphWeights>()
            .register_type::<GltfExtras>()
            .register_type::<GltfSceneExtras>()
            .register_type::<GltfMeshExtras>()
            .register_type::<GltfMeshName>()
            .register_type::<GltfMaterialExtras>()
            .register_type::<GltfMaterialName>()
            .register_asset_loader(ObjLoader)
            .add_systems(
                Update,
                (attach_scenes, update_players, update_procedural).chain(),
            );
    }
}

#[derive(Component)]
pub struct ModelVisual3d {
    gltf: Option<Handle<Gltf>>,
    layers: RenderLayers,
    request: Option<Playback3d>,
    revision: u64,
}

#[derive(Component)]
struct ProceduralAnim3d {
    preset: PresetAnimation3d,
    elapsed: f32,
    repeat: bool,
    speed: f32,
}

#[derive(Clone)]
pub struct Playback3d {
    animation: ActionAnimation3d,
    external: Option<Handle<Gltf>>,
}

impl Playback3d {
    pub fn load(
        animation: &ActionAnimation3d,
        external: impl FnOnce(&nova_core::ModelAsset3d) -> Option<Handle<Gltf>>,
    ) -> Self {
        Self {
            external: match &animation.source {
                AnimationSource3d::ExternalClip { asset, .. } => external(asset),
                _ => None,
            },
            animation: animation.clone(),
        }
    }

    fn clip(&self, visual: &ModelVisual3d, models: &Assets<Gltf>) -> Option<Handle<AnimationClip>> {
        let (model, index) = match &self.animation.source {
            AnimationSource3d::Preset(_) => return None,
            AnimationSource3d::EmbeddedClip(index) => (visual.gltf.as_ref()?, *index),
            AnimationSource3d::ExternalClip { clip, .. } => (self.external.as_ref()?, *clip),
        };
        models.get(model)?.animations.get(index).cloned()
    }

    pub fn duration(
        &self,
        visual: &ModelVisual3d,
        models: Option<&Assets<Gltf>>,
        clips: Option<&Assets<AnimationClip>>,
    ) -> Option<f32> {
        if let AnimationSource3d::Preset(preset) = self.animation.source {
            return Some(preset.duration());
        }
        let clip = self.clip(visual, models?)?;
        Some(clips?.get(&clip)?.duration())
    }
}

pub fn load_gltf(server: &AssetServer, path: AssetPath<'static>) -> Handle<Gltf> {
    server.load_with_settings(path, |settings: &mut GltfLoaderSettings| {
        settings.load_cameras = false;
        settings.load_lights = false;
    })
}

impl ModelVisual3d {
    pub fn empty(layers: RenderLayers) -> Self {
        Self {
            gltf: None,
            layers,
            request: None,
            revision: 0,
        }
    }

    pub fn attach(
        entity: &mut EntityCommands,
        server: &AssetServer,
        path: AssetPath<'static>,
        format: ModelFormat3d,
        material: Handle<StandardMaterial>,
        layers: RenderLayers,
    ) {
        if format.supports_animation() {
            entity
                .insert(Self {
                    gltf: Some(load_gltf(server, path)),
                    ..Self::empty(layers)
                })
                .observe(scene_ready);
        } else {
            entity.insert((
                Mesh3d(server.load(path)),
                MeshMaterial3d(material),
                layers.clone(),
                Self::empty(layers),
            ));
        }
    }

    pub fn play(&mut self, animation: Option<Playback3d>) {
        self.request = animation;
        self.revision = self.revision.wrapping_add(1);
    }
}

pub const MANNEQUIN_BOUNDS: [[f32; 3]; 2] = [[-0.5, 0.0, -0.3], [0.5, 1.8, 0.3]];

pub fn spawn_mannequin(
    pivot: &mut EntityCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    [r, g, b, a]: [f32; 4],
    layers: RenderLayers,
) {
    let body = materials.add(StandardMaterial {
        base_color: Color::srgba(r, g, b, a),
        alpha_mode: if a < 1.0 {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        },
        ..default()
    });
    let trim = materials.add(Color::srgb(0.16, 0.20, 0.28));
    let face = materials.add(Color::srgb(0.88, 0.93, 0.96));
    let torso = meshes.add(Capsule3d::new(0.25, 0.37));
    let head = meshes.add(Sphere::new(0.24));
    let leg = meshes.add(Capsule3d::new(0.11, 0.43));
    let arm = meshes.add(Capsule3d::new(0.085, 0.44));
    let eye = meshes.add(Sphere::new(0.037));
    pivot.insert((ModelVisual3d::empty(layers.clone()), layers.clone()));
    pivot.with_children(|parent| {
        let mut part = |mesh, material, transform| {
            parent.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material),
                transform,
                layers.clone(),
            ));
        };
        part(torso, body.clone(), Transform::from_xyz(0.0, 0.96, 0.0));
        part(head, face, Transform::from_xyz(0.0, 1.53, 0.0));
        for side in [-1.0, 1.0] {
            part(
                leg.clone(),
                trim.clone(),
                Transform::from_xyz(side * 0.12, 0.325, 0.0),
            );
            part(
                arm.clone(),
                body.clone(),
                Transform::from_xyz(side * 0.33, 0.95, 0.0)
                    .with_rotation(Quat::from_rotation_z(side * 0.22)),
            );
            part(
                eye.clone(),
                trim.clone(),
                Transform::from_xyz(side * 0.08, 1.57, 0.22),
            );
        }
    });
}

pub fn model_transform(transform: &Transform3d) -> Transform {
    let [x, y, z] = transform.rotation_degrees.map(f32::to_radians);
    Transform {
        translation: Vec3::from_array(transform.position),
        rotation: Quat::from_euler(EulerRot::XYZ, x, y, z),
        scale: Vec3::from_array(transform.scale),
    }
}

fn attach_scenes(
    mut commands: Commands,
    models: Res<Assets<Gltf>>,
    pending: Query<(Entity, &ModelVisual3d), Without<SceneRoot>>,
) {
    for (entity, visual) in &pending {
        let Some(model) = visual.gltf.as_ref().and_then(|gltf| models.get(gltf)) else {
            continue;
        };
        if let Some(scene) = model
            .default_scene
            .as_ref()
            .or_else(|| model.scenes.first())
        {
            commands.entity(entity).insert(SceneRoot(scene.clone()));
        }
    }
}

#[derive(Component)]
struct ModelPlayers {
    roots: Vec<Entity>,
    rest_pose: Vec<(Entity, Transform, Option<MorphWeights>)>,
    revision: Option<u64>,
    active: bool,
}

fn scene_ready(
    ready: On<SceneInstanceReady>,
    mut commands: Commands,
    visuals: Query<&ModelVisual3d>,
    children: Query<&Children>,
    players: Query<(), With<AnimationPlayer>>,
    nodes: Query<(&Name, &Transform, Option<&MorphWeights>)>,
) {
    let Ok(visual) = visuals.get(ready.entity) else {
        return;
    };
    for entity in children.iter_descendants(ready.entity) {
        commands.entity(entity).insert(visual.layers.clone());
    }
    let mut roots = Vec::new();
    let mut rest_pose = Vec::new();
    // Bevy wraps each glTF scene in an unnamed entity. Its children are the glTF node roots.
    for container in children.get(ready.entity).into_iter().flatten() {
        for root in children.get(*container).into_iter().flatten().copied() {
            if !nodes.contains(root) {
                continue;
            }
            roots.push(root);
            if !players.contains(root) {
                commands.entity(root).insert(AnimationPlayer::default());
            }
            let mut pending = vec![(root, Vec::new())];
            while let Some((entity, mut path)) = pending.pop() {
                let Ok((name, transform, weights)) = nodes.get(entity) else {
                    continue;
                };
                path.push(name.clone());
                rest_pose.push((entity, *transform, weights.cloned()));
                commands.entity(entity).insert(AnimationTarget {
                    id: AnimationTargetId::from_names(path.iter()),
                    player: root,
                });
                for child in children.get(entity).into_iter().flatten().copied() {
                    pending.push((child, path.clone()));
                }
            }
        }
    }
    commands.entity(ready.entity).insert(ModelPlayers {
        roots,
        rest_pose,
        revision: None,
        active: false,
    });
}

fn update_players(
    mut commands: Commands,
    assets: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut models: Query<(&ModelVisual3d, &mut ModelPlayers)>,
    mut players: Query<&mut AnimationPlayer>,
    mut transforms: Query<&mut Transform>,
    mut weights: Query<&mut MorphWeights>,
) {
    for (visual, mut state) in &mut models {
        if state.revision == Some(visual.revision) {
            continue;
        }
        let animation = visual
            .request
            .as_ref()
            .filter(|request| !matches!(request.animation.source, AnimationSource3d::Preset(_)));
        let clip = animation.and_then(|request| request.clip(visual, &assets));
        if state.active {
            for (entity, rest, rest_weights) in &state.rest_pose {
                if let Ok(mut transform) = transforms.get_mut(*entity) {
                    *transform = *rest;
                }
                if let (Some(rest), Ok(mut current)) = (rest_weights, weights.get_mut(*entity)) {
                    *current = rest.clone();
                }
            }
        }
        let graph = clip.map(|clip| {
            let (graph, node) = AnimationGraph::from_clip(clip);
            (graphs.add(graph), node)
        });
        for &root in &state.roots {
            if let Ok(mut player) = players.get_mut(root) {
                player.stop_all();
                if let (Some((graph, node)), Some(request)) = (&graph, animation) {
                    commands
                        .entity(root)
                        .insert(AnimationGraphHandle(graph.clone()));
                    player
                        .start(*node)
                        .set_speed(request.animation.speed)
                        .set_repeat(if request.animation.repeat {
                            RepeatAnimation::Forever
                        } else {
                            RepeatAnimation::Never
                        });
                }
            }
        }
        state.active = graph.is_some();
        if state.active || animation.is_none() {
            state.revision = Some(visual.revision);
        }
    }
}

fn update_procedural(
    mut commands: Commands,
    time: Res<Time>,
    mut visuals: Query<(
        Entity,
        Ref<ModelVisual3d>,
        &mut Transform,
        Option<&mut ProceduralAnim3d>,
    )>,
) {
    for (entity, visual, mut transform, mut animation) in &mut visuals {
        if visual.is_changed() {
            if animation.is_some() {
                *transform = Transform::IDENTITY;
            }
            if let Some(playback) = &visual.request {
                if let AnimationSource3d::Preset(preset) = playback.animation.source {
                    commands.entity(entity).insert(ProceduralAnim3d {
                        preset,
                        elapsed: 0.0,
                        repeat: playback.animation.repeat,
                        speed: playback.animation.speed,
                    });
                    continue;
                }
            }
            if animation.is_some() {
                commands.entity(entity).remove::<ProceduralAnim3d>();
            }
        } else if let Some(animation) = &mut animation {
            let duration = animation.preset.duration();
            let elapsed = animation.elapsed + time.delta_secs() * animation.speed;
            animation.elapsed = if animation.repeat {
                elapsed.rem_euclid(duration)
            } else {
                elapsed.min(duration)
            };
            let pose = animation.preset.sample(animation.elapsed);
            *transform = model_transform(&Transform3d {
                position: pose.translation,
                rotation_degrees: pose.rotation_degrees,
                scale: pose.scale,
            });
        }
    }
}

struct ObjLoader;

impl AssetLoader for ObjLoader {
    type Asset = Mesh;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _: &(),
        _: &mut LoadContext<'_>,
    ) -> Result<Mesh, io::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        build_obj(&bytes)
    }

    fn extensions(&self) -> &[&str] {
        &["obj"]
    }
}

fn build_obj(bytes: &[u8]) -> Result<Mesh, io::Error> {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for mesh in obj_meshes(bytes).map_err(io::Error::other)? {
        let offset = u32::try_from(positions.len()).map_err(io::Error::other)?;
        for index in mesh.indices {
            indices.push(
                index
                    .checked_add(offset)
                    .ok_or_else(|| io::Error::other("OBJ index overflow"))?,
            );
        }
        positions.extend_from_slice(mesh.positions.as_chunks::<3>().0);
        normals.extend_from_slice(mesh.normals.as_chunks::<3>().0);
    }
    let use_normals =
        normals.len() == positions.len() && normals.iter().flatten().all(|value| value.is_finite());
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices));
    Ok(if use_normals {
        mesh.with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    } else {
        mesh.with_computed_smooth_normals()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_plugin_instantiates_gltf_scene_components_without_auto_registration() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), ModelPlugin));
        let mut world = World::new();
        let player = world
            .spawn((
                Transform::default(),
                Visibility::default(),
                Name::new("model"),
                AnimationPlayer::default(),
                MorphWeights::new(vec![0.0], None).unwrap(),
                GltfSceneExtras { value: "{}".into() },
            ))
            .id();
        world.spawn((
            ChildOf(player),
            Transform::default(),
            Visibility::default(),
            Mesh3d::default(),
            MeshMaterial3d::<StandardMaterial>::default(),
            Aabb::default(),
            AnimationTarget {
                id: bevy::animation::AnimationTargetId::from_name(&Name::new("model")),
                player,
            },
            SkinnedMesh {
                inverse_bindposes: Handle::default(),
                joints: vec![player],
            },
            MeshMorphWeights::new(vec![0.0]).unwrap(),
            GltfExtras { value: "{}".into() },
            GltfMeshExtras { value: "{}".into() },
            GltfMaterialExtras { value: "{}".into() },
            GltfMeshName("mesh".into()),
            GltfMaterialName("material".into()),
        ));
        let cloned = Scene::new(world)
            .clone_with(app.world().resource::<AppTypeRegistry>())
            .unwrap();
        assert_eq!(cloned.world.entities().len(), 2);
    }

    #[test]
    fn playback_applies_loop_and_speed_and_switches_clips() {
        let mut app = App::new();
        app.init_resource::<Assets<Gltf>>()
            .init_resource::<Assets<AnimationGraph>>()
            .init_resource::<Assets<AnimationClip>>()
            .add_systems(Update, update_players);
        let (first, second) = {
            let mut clips = app.world_mut().resource_mut::<Assets<AnimationClip>>();
            (
                clips.add(AnimationClip::default()),
                clips.add(AnimationClip::default()),
            )
        };
        let rest_weights = MorphWeights::new(vec![0.25], None).unwrap();
        let player = app
            .world_mut()
            .spawn((AnimationPlayer::default(), rest_weights.clone()))
            .id();
        let mut visual = ModelVisual3d {
            gltf: Some(
                app.world_mut()
                    .resource_mut::<Assets<Gltf>>()
                    .add(gltf_with_clips(vec![first])),
            ),
            ..ModelVisual3d::empty(RenderLayers::default())
        };
        visual.play(Some(Playback3d::load(
            &ActionAnimation3d {
                source: AnimationSource3d::EmbeddedClip(0),
                repeat: true,
                speed: 1.5,
            },
            |_| None,
        )));
        let model = app
            .world_mut()
            .spawn((
                visual,
                ModelPlayers {
                    roots: vec![player],
                    rest_pose: vec![(player, Transform::IDENTITY, Some(rest_weights))],
                    revision: None,
                    active: false,
                },
            ))
            .id();
        app.update();
        let first_graph = app
            .world()
            .get::<AnimationGraphHandle>(player)
            .unwrap()
            .0
            .clone();
        let current = app
            .world()
            .get::<AnimationPlayer>(player)
            .unwrap()
            .playing_animations()
            .next()
            .map(|(_, active)| active)
            .unwrap();
        assert!(matches!(current.repeat_mode(), RepeatAnimation::Forever));
        assert_eq!(current.speed(), 1.5);
        app.world_mut()
            .get_mut::<MorphWeights>(player)
            .unwrap()
            .weights_mut()[0] = 0.8;
        let external = app.world().resource::<Assets<Gltf>>().reserve_handle();
        app.world_mut()
            .get_mut::<ModelVisual3d>(model)
            .unwrap()
            .play(Some(Playback3d::load(
                &ActionAnimation3d {
                    source: AnimationSource3d::ExternalClip {
                        asset: nova_core::ModelAsset3d {
                            path: "models/wave.gltf".into(),
                        },
                        clip: 0,
                    },
                    repeat: false,
                    speed: 0.5,
                },
                |_| Some(external.clone()),
            )));
        app.update();
        assert_eq!(
            app.world()
                .get::<AnimationPlayer>(player)
                .unwrap()
                .playing_animations()
                .count(),
            0
        );
        assert_eq!(
            app.world().get::<MorphWeights>(player).unwrap().weights(),
            &[0.25]
        );
        app.world_mut()
            .resource_mut::<Assets<Gltf>>()
            .insert(external.id(), gltf_with_clips(vec![second.clone()]))
            .unwrap();
        app.update();
        let second_graph = &app.world().get::<AnimationGraphHandle>(player).unwrap().0;
        assert_ne!(&first_graph, second_graph);
        let active = app.world().get::<AnimationPlayer>(player).unwrap();
        let (index, active) = active.playing_animations().next().unwrap();
        let graph = app
            .world()
            .resource::<Assets<AnimationGraph>>()
            .get(second_graph)
            .unwrap();
        assert!(matches!(
            &graph.get(*index).unwrap().node_type,
            bevy::animation::graph::AnimationNodeType::Clip(clip) if clip == &second
        ));
        assert!(matches!(active.repeat_mode(), RepeatAnimation::Never));
        assert_eq!(active.speed(), 0.5);
        app.world_mut()
            .get_mut::<MorphWeights>(player)
            .unwrap()
            .weights_mut()[0] = 0.4;
        app.world_mut()
            .get_mut::<ModelVisual3d>(model)
            .unwrap()
            .play(None);
        app.update();
        assert_eq!(
            app.world().get::<MorphWeights>(player).unwrap().weights(),
            &[0.25]
        );
    }

    fn gltf_with_clips(animations: Vec<Handle<AnimationClip>>) -> Gltf {
        Gltf {
            scenes: vec![],
            named_scenes: default(),
            meshes: vec![],
            named_meshes: default(),
            materials: vec![],
            named_materials: default(),
            nodes: vec![],
            named_nodes: default(),
            skins: vec![],
            named_skins: default(),
            default_scene: None,
            animations,
            named_animations: default(),
            source: None,
        }
    }

    #[test]
    fn preset_moves_the_visual_pivot_and_stop_restores_it() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_systems(Update, update_procedural);
        let root = app
            .world_mut()
            .spawn(Transform::from_xyz(3.0, 0.0, 2.0))
            .id();
        let mut visual = ModelVisual3d::empty(RenderLayers::default());
        visual.play(Some(Playback3d::load(
            &ActionAnimation3d::preset(nova_core::CharacterAction3d::Jump),
            |_| None,
        )));
        let pivot = app
            .world_mut()
            .spawn((ChildOf(root), Transform::IDENTITY, visual))
            .id();
        app.update();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(360));
        app.update();
        assert!(app.world().get::<Transform>(pivot).unwrap().translation.y > 0.9);
        assert_eq!(
            app.world().get::<Transform>(root).unwrap().translation,
            Vec3::new(3.0, 0.0, 2.0)
        );
        app.world_mut()
            .get_mut::<ModelVisual3d>(pivot)
            .unwrap()
            .play(None);
        app.update();
        assert_eq!(
            *app.world().get::<Transform>(pivot).unwrap(),
            Transform::IDENTITY
        );
    }

    #[test]
    fn builds_obj_mesh_from_multiple_groups() {
        let mesh =
            build_obj(b"o First\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\no Second\nv 1 1 0\nf 2 3 4\n")
                .unwrap();
        assert_eq!(mesh.count_vertices(), 6);
        assert_eq!(
            mesh.indices().unwrap().iter().collect::<Vec<_>>(),
            (0..6).collect::<Vec<_>>()
        );
        assert!(mesh.attribute(Mesh::ATTRIBUTE_NORMAL).is_some());
    }
}
