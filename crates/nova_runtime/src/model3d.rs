use bevy::{
    animation::{graph::AnimationNodeIndex, AnimationTarget, RepeatAnimation},
    asset::{io::Reader, AssetLoader, LoadContext, RenderAssetUsages},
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
use nova_core::{model3d::obj_meshes, ActionAnimation3d, ModelFormat3d, Transform3d};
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
            .add_systems(Update, (attach_scenes, update_players).chain());
    }
}

#[derive(Component)]
pub struct ModelVisual3d {
    gltf: Handle<Gltf>,
    layers: RenderLayers,
    request: Option<ActionAnimation3d>,
    revision: u64,
}

impl ModelVisual3d {
    pub fn attach(
        entity: &mut EntityCommands,
        server: &AssetServer,
        path: bevy::asset::AssetPath<'static>,
        format: ModelFormat3d,
        material: Handle<StandardMaterial>,
        layers: RenderLayers,
    ) {
        if format.supports_animation() {
            let gltf = server.load_with_settings(path, |settings: &mut GltfLoaderSettings| {
                settings.load_cameras = false;
                settings.load_lights = false;
            });
            entity
                .insert(Self {
                    gltf,
                    layers,
                    request: None,
                    revision: 0,
                })
                .observe(scene_ready);
        } else {
            entity.insert((Mesh3d(server.load(path)), MeshMaterial3d(material), layers));
        }
    }

    pub fn play(&mut self, animation: Option<ActionAnimation3d>) {
        self.request = animation;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn duration(
        &self,
        index: usize,
        models: &Assets<Gltf>,
        clips: &Assets<AnimationClip>,
    ) -> Option<f32> {
        let model = models.get(&self.gltf)?;
        let clip = clips.get(model.animations.get(index)?)?;
        Some(clip.duration())
    }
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
        let Some(model) = models.get(&visual.gltf) else {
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
    nodes: Vec<AnimationNodeIndex>,
    revision: Option<u64>,
}

fn scene_ready(
    ready: On<SceneInstanceReady>,
    mut commands: Commands,
    models: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    visuals: Query<&ModelVisual3d>,
    children: Query<&Children>,
    players: Query<(), With<AnimationPlayer>>,
) {
    let Ok(visual) = visuals.get(ready.entity) else {
        return;
    };
    let Some(model) = models.get(&visual.gltf) else {
        return;
    };
    let mut roots = Vec::new();
    for entity in children.iter_descendants(ready.entity) {
        commands.entity(entity).insert(visual.layers.clone());
        if players.contains(entity) {
            roots.push(entity);
        }
    }
    if roots.is_empty() || model.animations.is_empty() {
        return;
    }
    let (graph, nodes) = AnimationGraph::from_clips(model.animations.iter().cloned());
    let graph = graphs.add(graph);
    for &entity in &roots {
        commands
            .entity(entity)
            .insert(AnimationGraphHandle(graph.clone()));
    }
    commands.entity(ready.entity).insert(ModelPlayers {
        roots,
        nodes,
        revision: None,
    });
}

fn update_players(
    mut models: Query<(&ModelVisual3d, &mut ModelPlayers)>,
    mut players: Query<&mut AnimationPlayer>,
) {
    for (visual, mut state) in &mut models {
        if state.revision == Some(visual.revision) {
            continue;
        }
        state.revision = Some(visual.revision);
        let animation = visual.request.and_then(|request| {
            state
                .nodes
                .get(request.clip)
                .copied()
                .map(|node| (node, request))
        });
        for &root in &state.roots {
            if let Ok(mut player) = players.get_mut(root) {
                player.stop_all();
                if let Some((node, request)) = animation {
                    player
                        .start(node)
                        .set_speed(request.speed)
                        .set_repeat(if request.repeat {
                            RepeatAnimation::Forever
                        } else {
                            RepeatAnimation::Never
                        });
                }
            }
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
        app.add_systems(Update, update_players);
        let first = AnimationNodeIndex::new(1);
        let second = AnimationNodeIndex::new(2);
        let player = app.world_mut().spawn(AnimationPlayer::default()).id();
        let mut visual = ModelVisual3d {
            gltf: Handle::default(),
            layers: RenderLayers::default(),
            request: None,
            revision: 0,
        };
        visual.play(Some(ActionAnimation3d {
            clip: 0,
            repeat: true,
            speed: 1.5,
        }));
        let model = app
            .world_mut()
            .spawn((
                visual,
                ModelPlayers {
                    roots: vec![player],
                    nodes: vec![first, second],
                    revision: None,
                },
            ))
            .id();
        app.update();
        let current = app
            .world()
            .get::<AnimationPlayer>(player)
            .unwrap()
            .animation(first)
            .unwrap();
        assert!(matches!(current.repeat_mode(), RepeatAnimation::Forever));
        assert_eq!(current.speed(), 1.5);
        app.world_mut()
            .get_mut::<ModelVisual3d>(model)
            .unwrap()
            .play(Some(ActionAnimation3d {
                clip: 1,
                repeat: false,
                speed: 0.5,
            }));
        app.update();
        let active = app.world().get::<AnimationPlayer>(player).unwrap();
        assert!(active.animation(first).is_none());
        assert!(matches!(
            active.animation(second).unwrap().repeat_mode(),
            RepeatAnimation::Never
        ));
        assert_eq!(active.animation(second).unwrap().speed(), 0.5);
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
