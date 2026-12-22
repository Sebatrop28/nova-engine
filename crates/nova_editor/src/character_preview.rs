use bevy::{
    asset::{
        io::{AssetReader, AssetReaderError, AssetSource, PathStream, VecReader},
        AssetMetaCheck, AssetPath, AssetPlugin,
    },
    camera::{visibility::RenderLayers, ClearColorConfig, RenderTarget},
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
    render::render_resource::TextureFormat,
};
use nova_core::{ActionAnimation3d, ModelAsset3d, Transform3d};
use nova_runtime::model3d::{
    load_gltf, model_transform, spawn_mannequin, ModelPlugin, ModelVisual3d, Playback3d,
};
use std::{
    fs,
    path::{Component, Path, PathBuf},
    sync::{Arc, RwLock},
};

const SOURCE: &str = "character-preview";
const LAYER: usize = 8;
pub(crate) const ASPECT: f32 = 16.0 / 9.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PreviewRequest {
    pub(crate) asset_root: PathBuf,
    pub(crate) model: Option<ModelAsset3d>,
    pub(crate) color: [f32; 4],
    pub(crate) transform: Transform3d,
    pub(crate) bounds: [Vec3; 2],
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) zoom: f32,
    pub(crate) playback: Option<ActionAnimation3d>,
    pub(crate) playback_revision: u64,
}

#[derive(Default, Resource)]
pub(crate) struct CharacterPreview {
    pub(crate) texture: Option<Handle<Image>>,
    pub(crate) request: Option<PreviewRequest>,
}

#[derive(Clone, Default, Resource)]
struct PreviewSource(Arc<RwLock<Vec<PathBuf>>>);

impl PreviewSource {
    fn mount(&self, root: &Path, model: &ModelAsset3d) -> AssetPath<'static> {
        let model = root.join(&model.path);
        let parent = model.parent().expect("model has a containing directory");
        let mut roots = self.0.write().unwrap();
        let index = roots
            .iter()
            .position(|root| root == parent)
            .unwrap_or_else(|| {
                roots.push(parent.to_owned());
                roots.len() - 1
            });
        let path = PathBuf::from(index.to_string()).join(model.file_name().unwrap());
        AssetPath::from(path).with_source(SOURCE)
    }
}

impl AssetReader for PreviewSource {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<VecReader, AssetReaderError> {
        let mut parts = path.components();
        let Some(Component::Normal(index)) = parts.next() else {
            return Err(AssetReaderError::NotFound(path.into()));
        };
        let index = index.to_str().and_then(|index| index.parse::<usize>().ok());
        let roots = self.0.read().unwrap();
        let root = index
            .and_then(|index| roots.get(index))
            .ok_or_else(|| AssetReaderError::NotFound(path.into()))?;
        let file = parts
            .as_path()
            .to_str()
            .and_then(|relative| nova_assets::resolve_legacy_texture_path(root, relative).ok())
            .ok_or_else(|| AssetReaderError::NotFound(path.into()))?;
        fs::read(file).map(VecReader::new).map_err(Into::into)
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<VecReader, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.into()))
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.into()))
    }

    async fn is_directory<'a>(&'a self, _: &'a Path) -> Result<bool, AssetReaderError> {
        Ok(false)
    }
}

pub(crate) fn register_source(app: &mut App) {
    let source = PreviewSource::default();
    let reader = source.clone();
    app.insert_resource(source).register_asset_source(
        SOURCE,
        AssetSource::build().with_reader(move || Box::new(reader.clone())),
    );
}

pub(crate) fn asset_plugin() -> AssetPlugin {
    AssetPlugin {
        meta_check: AssetMetaCheck::Never,
        ..default()
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<CharacterPreview>()
        .add_plugins(ModelPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, sync);
}

#[derive(Component)]
struct PreviewCamera;

#[derive(Component)]
struct PreviewModel(Entity);

fn setup(
    mut commands: Commands,
    mut preview: ResMut<CharacterPreview>,
    mut images: ResMut<Assets<Image>>,
) {
    let texture = images.add(Image::new_target_texture(
        512,
        288,
        TextureFormat::Rgba8UnormSrgb,
    ));
    commands.spawn((
        PreviewCamera,
        Camera3d::default(),
        Camera {
            is_active: false,
            order: -1,
            target: RenderTarget::Image(texture.clone().into()),
            clear_color: ClearColorConfig::Custom(Color::srgb(0.13, 0.17, 0.22)),
            ..default()
        },
        Tonemapping::SomewhatBoringDisplayTransform,
        AmbientLight {
            brightness: 300.0,
            ..default()
        },
        RenderLayers::layer(LAYER),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.9, -0.55, 0.0)),
        RenderLayers::layer(LAYER),
    ));
    preview.texture = Some(texture);
}

type PreviewEntities<'w, 's> = (
    Query<
        'w,
        's,
        (&'static mut Camera, &'static mut Transform),
        (With<PreviewCamera>, Without<PreviewModel>),
    >,
    Query<'w, 's, (Entity, &'static mut Transform, &'static PreviewModel), With<PreviewModel>>,
);

fn sync(
    mut commands: Commands,
    preview: Res<CharacterPreview>,
    source: Res<PreviewSource>,
    server: Res<AssetServer>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    (mut cameras, mut models): PreviewEntities,
    mut previous: Local<Option<PreviewRequest>>,
) {
    if *previous == preview.request {
        return;
    }
    let Ok((mut camera, mut camera_transform)) = cameras.single_mut() else {
        return;
    };
    camera.is_active = preview.request.is_some();
    let current = models.single_mut().ok();
    let next = preview.request.as_ref();
    let replaced = previous.as_ref().zip(next).is_none_or(|(old, new)| {
        old.asset_root != new.asset_root || old.model != new.model || old.color != new.color
    });
    let previous_play = previous
        .as_ref()
        .map(|old| (old.playback.clone(), old.playback_revision));
    previous.clone_from(&preview.request);
    if let Some(next) = next {
        let transform = model_transform(&next.transform);
        let center = (next.bounds[0] + next.bounds[1]) * 0.5;
        let center = transform.transform_point(center);
        let radius = ((next.bounds[1] - next.bounds[0]) * transform.scale).length() * 0.5;
        let distance = radius.clamp(0.05, 100_000.0) * 2.8 * next.zoom.exp();
        let orbit = Quat::from_rotation_y(next.yaw) * Quat::from_rotation_x(next.pitch);
        *camera_transform = Transform::from_translation(center + orbit * Vec3::Z * distance)
            .looking_at(center, Vec3::Y);
        if let Some((entity, mut old_transform, visual)) = current {
            if !replaced {
                *old_transform = transform;
                if previous_play != Some((next.playback.clone(), next.playback_revision)) {
                    play(&mut commands.entity(visual.0), next, &source, &server);
                }
                return;
            }
            commands.entity(entity).despawn();
        }
        let root = commands.spawn((transform, Visibility::default())).id();
        let mut pivot = commands.spawn((ChildOf(root), Transform::IDENTITY, Visibility::default()));
        let layers = RenderLayers::layer(LAYER);
        if let Some(model) = &next.model {
            if let Ok(format) = model.format() {
                ModelVisual3d::attach(
                    &mut pivot,
                    &server,
                    source.mount(&next.asset_root, model),
                    format,
                    if format.supports_animation() {
                        Handle::default()
                    } else {
                        materials.add(Color::srgb(0.78, 0.78, 0.82))
                    },
                    layers,
                );
            }
        } else {
            spawn_mannequin(&mut pivot, &mut meshes, &mut materials, next.color, layers);
        }
        play(&mut pivot, next, &source, &server);
        let pivot = pivot.id();
        commands.entity(root).insert(PreviewModel(pivot));
    } else if let Some((entity, _, _)) = current {
        commands.entity(entity).despawn();
    }
}

fn play(
    entity: &mut EntityCommands,
    next: &PreviewRequest,
    source: &PreviewSource,
    server: &AssetServer,
) {
    let playback = next.playback.as_ref().map(|animation| {
        Playback3d::load(animation, |asset| {
            asset
                .format()
                .ok()
                .filter(|format| format.supports_animation())?;
            Some(load_gltf(server, source.mount(&next.asset_root, asset)))
        })
    });
    entity.queue(move |mut entity: EntityWorldMut| {
        if let Some(mut visual) = entity.get_mut::<ModelVisual3d>() {
            visual.play(playback);
        }
    });
}
