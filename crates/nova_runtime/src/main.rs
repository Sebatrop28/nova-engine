mod animation;
mod audio;
mod camera;
mod input;
mod level3d;
mod mechanics;
mod physics;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod playback_tests;
#[cfg(nova_runtime_rpg)]
mod rpg_runtime;
mod scripting;
mod tiles;
#[cfg(target_arch = "wasm32")]
mod web;

use audio::AudioAssets;
use bevy::{
    asset::{io::AssetSource, AssetPath},
    math::Affine3A,
    prelude::*,
};
#[cfg(not(target_arch = "wasm32"))]
use bevy::{
    asset::{AssetMetaCheck, AssetPlugin},
    transform::TransformPlugin,
};
#[cfg(not(target_arch = "wasm32"))]
use nova_assets::{resolve_legacy_texture_path, AssetRegistry};
use nova_assets::{AssetId, AssetKind};
use nova_core::{
    AtmospherePreset, Damage, EntityId, Health, HealthState, RigidBody, Scene, StageBackground,
    Transform2D,
};
#[cfg(not(target_arch = "wasm32"))]
use nova_core::{InputKey, InputMap, Project};
#[cfg(not(target_arch = "wasm32"))]
use std::{collections::BTreeMap, ffi::OsString, fs, io::ErrorKind, path::Path};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    path::PathBuf,
};

#[cfg(not(target_arch = "wasm32"))]
const SAMPLE_SCENE: &str = include_str!("../../../assets/scenes/sample.ron");
const IMPORTED_SOURCE: &str = "imported";
#[cfg(not(target_arch = "wasm32"))]
const MODEL_SOURCE: &str = "models";
#[cfg(target_arch = "wasm32")]
const MODEL_SOURCE: &str = IMPORTED_SOURCE;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Args {
    project: Option<PathBuf>,
    project_manifest: Option<PathBuf>,
    #[cfg(target_os = "android")]
    save_root: Option<PathBuf>,
    scene: Option<PathBuf>,
    assets: Option<PathBuf>,
    model_assets: Option<PathBuf>,
    input_map: Option<PathBuf>,
    input_replay: Option<PathBuf>,
    headless: bool,
    ticks: Option<u32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Args {
    fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--headless" {
                options.headless = true;
            } else if arg == "--ticks" && options.ticks.is_none() {
                options.ticks = Some(
                    args.next()
                        .and_then(|ticks| ticks.to_str()?.parse().ok())
                        .ok_or("--ticks requires a nonnegative integer")?,
                );
            } else if arg == "--assets" && options.assets.is_none() {
                options.assets = Some(PathBuf::from(
                    args.next()
                        .filter(|dir| !dir.as_encoded_bytes().starts_with(b"-"))
                        .ok_or("--assets requires a directory")?,
                ));
            } else if arg == "--project" && options.project.is_none() {
                options.project = Some(PathBuf::from(
                    args.next()
                        .filter(|dir| !dir.as_encoded_bytes().starts_with(b"-"))
                        .ok_or("--project requires a directory")?,
                ));
            } else if arg == "--model-assets" && options.model_assets.is_none() {
                options.model_assets = Some(PathBuf::from(
                    args.next()
                        .filter(|dir| !dir.as_encoded_bytes().starts_with(b"-"))
                        .ok_or("--model-assets requires a directory")?,
                ));
            } else if arg == "--project-manifest" && options.project_manifest.is_none() {
                options.project_manifest = Some(PathBuf::from(
                    args.next()
                        .filter(|path| !path.as_encoded_bytes().starts_with(b"-"))
                        .ok_or("--project-manifest requires a path")?,
                ));
            } else if arg == "--input-map" && options.input_map.is_none() {
                options.input_map = Some(PathBuf::from(
                    args.next()
                        .filter(|path| !path.as_encoded_bytes().starts_with(b"-"))
                        .ok_or("--input-map requires a path")?,
                ));
            } else if arg == "--input-replay" && options.input_replay.is_none() {
                options.input_replay = Some(PathBuf::from(
                    args.next()
                        .filter(|path| !path.as_encoded_bytes().starts_with(b"-"))
                        .ok_or("--input-replay requires a path")?,
                ));
            } else if options.scene.is_none() && !arg.as_encoded_bytes().starts_with(b"-") {
                options.scene = Some(PathBuf::from(arg));
            } else {
                return Err(format!(
                    "unexpected argument {arg:?}; usage: nova_runtime [--headless [--ticks N [--input-replay FILE]]] [--project DIR [--project-manifest FILE]] [--assets DIR] [--model-assets DIR] [--input-map FILE] [scene.ron]"
                ));
            }
        }
        if options.project_manifest.is_some() && options.project.is_none() {
            return Err("--project-manifest requires --project".into());
        }
        if options.ticks.is_some() && !options.headless {
            return Err("--ticks requires --headless".into());
        }
        if options.input_replay.is_some() && options.ticks.is_none() {
            return Err("--input-replay requires --headless --ticks N".into());
        }
        Ok(options)
    }

    fn load_project(&self) -> Result<Option<(PathBuf, Project)>, String> {
        let root = match &self.project {
            Some(dir) => absolute_path(dir)?,
            None => {
                std::env::current_dir().map_err(|error| format!("working directory: {error}"))?
            }
        };
        let path = self
            .project_manifest
            .clone()
            .unwrap_or_else(|| root.join("project.ron"));
        let source = match fs::read_to_string(&path) {
            Ok(source) => source,
            Err(error) if self.project.is_none() && error.kind() == ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(error) => return Err(format!("project manifest {}: {error}", path.display())),
        };
        let project = Project::from_ron(&source)
            .map_err(|error| format!("project manifest {}: {error}", path.display()))?;
        Ok(Some((root, project)))
    }

    fn load_input_map(&self, project_map: Option<InputMap>) -> Result<InputMap, String> {
        let Some(path) = &self.input_map else {
            return Ok(project_map.unwrap_or_default());
        };
        let source = std::fs::read_to_string(path)
            .map_err(|error| format!("input map {}: {error}", path.display()))?;
        InputMap::from_ron(&source)
            .map_err(|error| format!("input map {}: {error}", path.display()))
    }

    fn load_input_replay(&self) -> Result<BTreeMap<u32, Vec<InputKey>>, String> {
        let Some(path) = &self.input_replay else {
            return Ok(BTreeMap::new());
        };
        let source = std::fs::read_to_string(path)
            .map_err(|error| format!("input replay {}: {error}", path.display()))?;
        ron::from_str(&source).map_err(|error| format!("input replay {}: {error}", path.display()))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn absolute_path(path: &Path) -> Result<PathBuf, String> {
    std::path::absolute(path).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(not(target_arch = "wasm32"))]
fn load_scene(
    path: Option<&Path>,
    project: Option<&mut (PathBuf, Project)>,
) -> Result<(Scene, PathBuf), String> {
    let (scene, directory, source) = if let Some(path) = path {
        let path = absolute_path(path)?;
        let directory = path
            .parent()
            .ok_or_else(|| format!("scene has no parent directory: {}", path.display()))?;
        let scene = Scene::load(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        (scene, directory.to_path_buf(), path.display().to_string())
    } else if let Some((root, project)) = project {
        let source = root.join("project.ron").display().to_string();
        if project.scenes.is_empty() {
            return Err(format!("{source}: no entry_scene or embedded scenes"));
        }
        (project.scenes.remove(0), root.clone(), source)
    } else {
        let scene =
            Scene::from_ron(SAMPLE_SCENE).map_err(|error| format!("sample scene: {error}"))?;
        (scene, PathBuf::from("assets/scenes"), "sample scene".into())
    };
    validate_sprite_paths(&scene, |path| {
        resolve_legacy_texture_path(&directory, path).is_ok()
    })
    .map_err(|error| format!("{source}: {error}"))?;
    Ok((scene, directory))
}

#[cfg(not(target_arch = "wasm32"))]
fn asset_root(
    assets: Option<&Path>,
    project: Option<&(PathBuf, Project)>,
    standalone_scene_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let root = if let Some(assets) = assets {
        assets.to_path_buf()
    } else if let Some((root, project)) = project {
        if let Some(asset_root) = &project.asset_root {
            let path = root.join(asset_root);
            let metadata = fs::metadata(&path)
                .map_err(|error| format!("assets directory {}: {error}", path.display()))?;
            if asset_root.as_os_str().is_empty() || !metadata.is_dir() {
                return Err(format!(
                    "assets directory {}: expected a directory",
                    path.display()
                ));
            }
            path
        } else {
            root.join("assets")
        }
    } else {
        standalone_scene_dir
            .unwrap_or_else(|| Path::new("assets"))
            .to_path_buf()
    };
    absolute_path(&root)
}

fn validate_sprite_paths(scene: &Scene, is_valid: impl Fn(&str) -> bool) -> Result<(), String> {
    for entity in scene.entities() {
        if let Some(path) = scene
            .entity_sprite(entity)
            .filter(|sprite| sprite.asset_id.is_none())
            .and_then(|sprite| sprite.asset_path.as_deref())
        {
            if !is_valid(path) {
                return Err(format!(
                    "sprite texture path {path:?} for entity {} must be relative to and stay inside the scene directory",
                    entity.id()
                ));
            }
        }
    }
    for set in scene.tilemap.iter().flat_map(|map| &map.tilesets) {
        if let Some(path) = set.asset_path.as_deref().filter(|_| set.asset_id.is_none()) {
            if !is_valid(path) {
                return Err(format!("tileset texture path {path:?} for tileset {} must stay inside the scene directory", set.id));
            }
        }
    }
    if let Some(StageBackground::Path(path)) = scene
        .stage
        .as_ref()
        .and_then(|stage| stage.background.as_ref())
    {
        if !is_valid(path) {
            return Err(format!(
                "stage background path {path:?} must stay inside the scene directory"
            ));
        }
    }
    Ok(())
}

#[derive(Resource)]
struct GameScene(Scene);

#[derive(Resource, Default)]
struct GamePhysics {
    bodies: Vec<physics::Body>,
    bindings: Vec<BodyBinding>,
    previous_contacts: BTreeSet<(usize, usize)>,
}

struct BodyBinding {
    entity: Entity,
    name: String,
    damage: Option<Damage>,
    initial_local: Vec2,
    last_local: Vec2,
    initial_world: Vec2,
    parent_world: Affine3A,
    world_to_parent: Affine3A,
    ancestor_body: Option<usize>,
}

#[derive(Component)]
struct Vitality(HealthState);

fn initial_health(health: Health) -> HealthState {
    HealthState::new(health, physics::TICKS_PER_SECOND as f32)
}

#[derive(Default, Resource)]
struct SpriteTextures(
    HashMap<EntityId, AssetPath<'static>>,
    HashMap<u32, AssetPath<'static>>,
    Option<AssetPath<'static>>,
);

impl SpriteTextures {
    #[cfg(not(target_arch = "wasm32"))]
    fn resolve(scene: &Scene, root: &Path) -> Result<Self, String> {
        let mut registry = None;
        Self::resolve_with(
            scene,
            |id, kind| imported_path(&mut registry, root, id, kind),
            |path| AssetPath::from_path(Path::new(path)).into_owned(),
        )
    }

    fn resolve_with(
        scene: &Scene,
        mut imported: impl FnMut(&AssetId, AssetKind) -> Result<AssetPath<'static>, String>,
        legacy: impl Fn(&str) -> AssetPath<'static>,
    ) -> Result<Self, String> {
        let mut paths = HashMap::new();
        for entity in scene.entities() {
            let Some(sprite) = scene.entity_sprite(entity) else {
                continue;
            };
            let path = if let Some(id) = &sprite.asset_id {
                imported(id, AssetKind::Texture2d)
                    .map_err(|error| format!("sprite on entity {} {error}", entity.id()))?
            } else if let Some(path) = &sprite.asset_path {
                legacy(path)
            } else {
                continue;
            };
            paths.insert(entity.id(), path);
        }
        let mut tilesets = HashMap::new();
        for set in scene.tilemap.iter().flat_map(|map| &map.tilesets) {
            let path = if let Some(id) = &set.asset_id {
                imported(id, AssetKind::Texture2d)
                    .map_err(|error| format!("tileset {} {error}", set.id))?
            } else if let Some(path) = &set.asset_path {
                legacy(path)
            } else {
                continue;
            };
            tilesets.insert(set.id, path);
        }
        let background = match scene
            .stage
            .as_ref()
            .and_then(|stage| stage.background.as_ref())
        {
            Some(StageBackground::Asset(id)) => Some(
                imported(id, AssetKind::Texture2d)
                    .map_err(|error| format!("stage background {error}"))?,
            ),
            Some(StageBackground::Path(path)) => Some(legacy(path)),
            None => None,
        };
        Ok(Self(paths, tilesets, background))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn imported_path(
    registry: &mut Option<AssetRegistry>,
    root: &Path,
    id: &AssetId,
    kind: AssetKind,
) -> Result<AssetPath<'static>, String> {
    if registry.is_none() {
        *registry = Some(
            AssetRegistry::load_imported_dir(root)
                .map_err(|error| format!("assets directory {}: {error}", root.display()))?,
        );
    }
    let record = registry
        .as_ref()
        .and_then(|registry| registry.get(id))
        .ok_or_else(|| format!("references missing asset {id}"))?;
    if record.kind != kind {
        let label = match kind {
            AssetKind::Texture2d => "texture",
            AssetKind::Audio => "audio",
        };
        return Err(format!("references non-{label} asset {id}"));
    }
    Ok(AssetPath::from_path(Path::new(&record.relative_path))
        .into_owned()
        .with_source(IMPORTED_SOURCE))
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> AppExit {
    match Args::parse(std::env::args_os().skip(1)).and_then(run) {
        Ok(exit) => exit,
        Err(error) => {
            eprintln!("nova_runtime: {error}");
            AppExit::error()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_project_tilemap(scene: &mut Scene, game_root: &Path) -> Result<(), String> {
    if scene.tilemap.is_none() {
        let path = game_root.join("tilemap.ron");
        match fs::read_to_string(&path) {
            Ok(source) => {
                scene.tilemap = Some(
                    nova_core::Tilemap::from_ron(&source)
                        .map_err(|error| format!("{}: {error}", path.display()))?,
                );
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn run(args: Args) -> Result<AppExit, String> {
    let mut project = args.load_project()?;
    let entry_path = if args.scene.is_none() {
        project
            .as_ref()
            .and_then(|(root, project)| project.entry_scene.as_ref().map(|path| root.join(path)))
    } else {
        None
    };
    let scene_path = args.scene.as_deref().or(entry_path.as_deref());
    let (mut scene, file_path) = load_scene(scene_path, project.as_mut())?;
    let game_root = project
        .as_ref()
        .map_or_else(
            || {
                file_path
                    .ancestors()
                    .find(|path| path.join("project.ron").is_file())
                    .unwrap_or(&file_path)
            },
            |(root, _)| root,
        )
        .to_path_buf();
    load_project_tilemap(&mut scene, &game_root)?;
    validate_sprite_paths(&scene, |path| {
        resolve_legacy_texture_path(&file_path, path).is_ok()
    })?;
    #[cfg(nova_runtime_rpg)]
    let game_root_for_maps = game_root.clone();
    #[cfg(nova_runtime_rpg)]
    let (rpg_database, rpg_state) = rpg_runtime::load_database(&game_root)?;
    #[cfg(all(nova_runtime_rpg, target_os = "android"))]
    let save_root = args.save_root.unwrap_or(game_root);
    #[cfg(all(nova_runtime_rpg, not(target_os = "android")))]
    let save_root = game_root;
    let root = asset_root(
        args.assets.as_deref(),
        project.as_ref(),
        args.scene.as_ref().map(|_| file_path.as_path()),
    )?;
    #[cfg(nova_runtime_rpg)]
    let map_loader =
        rpg_runtime::native_map_loader(file_path.clone(), root.clone(), game_root_for_maps);
    let display = project.as_ref().and_then(|(_, project)| project.display);
    let (project_input_map, project_mechanics) = match project {
        Some((project_root, project)) => (
            project.input_map,
            mechanics::ProjectMechanics::new(Some(project_root), project.mechanics),
        ),
        None => (None, mechanics::ProjectMechanics::default()),
    };
    let input_map = input::GameInputMap(args.load_input_map(project_input_map)?);
    let textures = SpriteTextures::resolve(&scene, &root)?;
    let audio = AudioAssets::resolve(&scene, &root)?;
    if args.headless {
        let mut app = headless_app_with_script_root(scene, file_path.clone());
        app.insert_resource(textures)
            .insert_resource(audio)
            .insert_resource(input_map)
            .insert_resource(project_mechanics);
        #[cfg(nova_runtime_rpg)]
        app.insert_resource(map_loader)
            .insert_resource(rpg_runtime::SaveRoot(save_root))
            .insert_resource(rpg_database)
            .insert_resource(rpg_state);
        if let Some(ticks) = args.ticks {
            let replay = args.load_input_replay()?;
            let tick = app.world().resource::<Time<Fixed>>().timestep();
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(tick))
                .add_plugins(bevy::log::LogPlugin::default());
            app.update();
            for frame in 0..ticks {
                if let Some(keys) = replay.get(&frame) {
                    let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                    keyboard.reset_all();
                    for &key in keys {
                        keyboard.press(input::key_code(key));
                    }
                }
                app.update();
            }
        } else {
            app.update();
        }
        return Ok(AppExit::Success);
    }

    let title = scene.name.clone();
    let resolution = camera::window_resolution(&scene, display);
    let script_root = file_path.clone();
    let file_path = file_path
        .to_str()
        .ok_or_else(|| {
            format!(
                "scene asset directory must be valid UTF-8: {}",
                file_path.display()
            )
        })?
        .to_owned();
    let root = root
        .to_str()
        .ok_or_else(|| format!("assets directory must be valid UTF-8: {}", root.display()))?;
    let model_root = args
        .model_assets
        .as_deref()
        .map(absolute_path)
        .transpose()?;
    let model_root = match model_root.as_deref() {
        Some(path) => path.to_str().ok_or_else(|| {
            format!(
                "model assets directory must be valid UTF-8: {}",
                path.display()
            )
        })?,
        None => root,
    };
    let mut app = runtime_app(scene, script_root);
    #[cfg(nova_runtime_rpg)]
    app.insert_resource(map_loader)
        .insert_resource(rpg_runtime::SaveRoot(save_root))
        .insert_resource(rpg_database)
        .insert_resource(rpg_state);
    Ok(app
        .insert_resource(textures)
        .insert_resource(audio)
        .insert_resource(input_map)
        .insert_resource(project_mechanics)
        .register_asset_source(
            IMPORTED_SOURCE,
            AssetSource::build().with_reader(AssetSource::get_default_reader(root.into())),
        )
        .register_asset_source(
            MODEL_SOURCE,
            AssetSource::build().with_reader(AssetSource::get_default_reader(model_root.into())),
        )
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path,
                    meta_check: AssetMetaCheck::Never,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title,
                        resolution: resolution.into(),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(nova_runtime::model3d::ModelPlugin)
        .run())
}

fn runtime_app(scene: Scene, script_root: PathBuf) -> App {
    let mut app = App::new();
    app.insert_resource(GameScene(scene));
    app.insert_resource(Time::<Fixed>::from_hz(physics::TICKS_PER_SECOND));
    app.init_resource::<GamePhysics>();
    app.init_resource::<ClearColor>();
    app.init_resource::<SpriteTextures>();
    app.init_resource::<AudioAssets>();
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<input::GameInputMap>();
    app.init_resource::<input::GameInput>();
    app.init_resource::<mechanics::ProjectMechanics>();
    app.insert_non_send_resource(mechanics::GameMechanics::new(script_root.clone()));
    app.insert_non_send_resource(scripting::GameScripts::new(script_root));
    app.add_systems(
        Startup,
        (
            spawn_scene,
            start_scripts,
            scripting::apply_playback_commands,
            mechanics::apply_playback_commands,
            animation::evaluate_startup_triggers,
        )
            .chain(),
    );
    app.add_systems(
        FixedUpdate,
        (
            step_physics,
            animation::evaluate_animation_triggers,
            animation::advance_animations,
            scripting::apply_playback_commands,
            mechanics::apply_playback_commands,
        )
            .chain(),
    );
    app.add_systems(
        Update,
        (
            input::sample_keyboard,
            update_scripts,
            scripting::apply_playback_commands,
            mechanics::apply_playback_commands,
            audio::sync_audio,
        )
            .chain(),
    );
    app.add_systems(
        PostUpdate,
        camera::follow.before(TransformSystems::Propagate),
    );
    #[cfg(nova_runtime_rpg)]
    rpg_runtime::install(&mut app);
    level3d::install(&mut app);
    app
}

#[cfg(not(target_arch = "wasm32"))]
fn headless_app_with_script_root(scene: Scene, script_root: PathBuf) -> App {
    let mut app = runtime_app(scene, script_root);
    app.add_plugins((MinimalPlugins, TransformPlugin));
    app
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn headless_app(scene: Scene) -> App {
    headless_app_with_script_root(scene, PathBuf::from("assets/scenes"))
}

fn spawn_scene(
    mut commands: Commands,
    scene: Res<GameScene>,
    (textures, audio, mut clear_color): (Res<SpriteTextures>, Res<AudioAssets>, ResMut<ClearColor>),
    (asset_server, assets_3d): (Option<Res<AssetServer>>, level3d::RenderAssets3d),
    mut physics: ResMut<GamePhysics>,
    (mut scripts, mut mechanics, project_mechanics): (
        NonSendMut<scripting::GameScripts>,
        NonSendMut<mechanics::GameMechanics>,
        Res<mechanics::ProjectMechanics>,
    ),
    #[cfg(nova_runtime_rpg)] rpg_state: Res<nova_runtime::rpg::RpgState>,
) {
    info!("Starting scene: {}", scene.0.name);
    let palette = scene.0.environment.as_ref().map_or_else(
        || AtmospherePreset::Default.palette(),
        nova_core::Environment::palette,
    );
    let [r, g, b] = palette.background_color;
    clear_color.0 = Color::srgb(r, g, b);
    let tint = palette
        .ambient_tint
        .map(|channel| channel * palette.light_intensity);
    if let Some(stage) = scene
        .0
        .stage
        .as_ref()
        .filter(|stage| stage.background.is_some())
    {
        let image = asset_server
            .as_ref()
            .zip(textures.2.as_ref())
            .map_or_else(Handle::default, |(server, path)| server.load(path.clone()));
        let [r, g, b] = tint;
        let mut background = commands.spawn((
            Name::new("Stage background"),
            Sprite {
                image,
                color: Color::srgb(r, g, b),
                custom_size: Some(Vec2::from_array(stage.size)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, -2.0),
        ));
        #[cfg(nova_runtime_rpg)]
        background.insert(rpg_runtime::SceneOwned);
        let _ = &mut background;
    }
    let mut entities = HashMap::new();
    let mut camera_id = None;
    let mut has_camera = scene.0.level_3d.is_some();
    let characters_3d = scene.0.level_3d.as_ref().map_or_else(Vec::new, |level| {
        level3d::spawn(&mut commands, level, assets_3d, asset_server.as_deref())
    });
    for entity in scene.0.entities() {
        let mut spawned = commands.spawn((
            Name::new(entity.name.clone()),
            local_transform(entity.transform),
        ));
        #[cfg(nova_runtime_rpg)]
        spawned.insert(rpg_runtime::SceneOwned);
        if let Some(health) = entity.health {
            spawned.insert(Vitality(initial_health(health)));
        }
        if let Some(sprite) = scene.0.entity_sprite(entity) {
            let [r, g, b, a] = sprite.color;
            let image = asset_server
                .as_ref()
                .zip(textures.0.get(&entity.id()))
                .map_or_else(Handle::default, |(server, path)| server.load(path.clone()));
            let mut rendered = Sprite {
                image,
                color: tint_color(Color::srgba(r, g, b, a), tint),
                custom_size: Some(Vec2::from_array(sprite.size)),
                ..default()
            };
            if let Some(playback) = scene
                .0
                .entity_animation(entity)
                .filter(|_| sprite.asset_id.is_some() || sprite.asset_path.is_some())
                .and_then(animation::SpritePlayback::new)
            {
                rendered.rect = playback.frame_rect();
                spawned.insert(playback);
            }
            spawned.insert(rendered);
        }
        if let Some(source) = &entity.audio_source {
            spawned.insert(audio.playback(entity.id(), source));
        }
        if let Some(camera) = entity.camera.as_ref().filter(|_| !has_camera) {
            spawned.insert((
                Camera2d,
                Projection::Orthographic(OrthographicProjection {
                    scale: camera.zoom.recip(),
                    ..OrthographicProjection::default_2d()
                }),
            ));
            has_camera = true;
            camera_id = Some((spawned.id(), Some(camera)));
        }
        entities.insert(entity.id(), spawned.id());
    }
    for entity in scene.0.entities() {
        if let Some(parent) = entity.parent() {
            commands
                .entity(entities[&entity.id()])
                .insert(ChildOf(entities[&parent]));
        }
    }
    if !has_camera {
        let mut camera = commands.spawn(Camera2d);
        #[cfg(nova_runtime_rpg)]
        camera.insert(rpg_runtime::SceneOwned);
        camera_id = Some((camera.id(), None));
        let _ = &mut camera;
    }
    if let Some((id, explicit)) = camera_id {
        let map = scene.0.tilemap.as_ref();
        let target_name = explicit
            .and_then(|camera| camera.follow_target.as_deref())
            .or_else(|| map.filter(|map| map.camera.follow_player).map(|_| "Player"));
        let target = target_name.and_then(|name| {
            scene
                .0
                .entities()
                .iter()
                .find(|entity| entity.name == name)
                .map(|entity| entities[&entity.id()])
        });
        if let Some(follow) = camera::MapCamera::new(map, explicit, target) {
            commands.entity(id).insert(follow);
        }
    }
    physics.attach(&scene.0, &entities);
    if let Some(map) = &scene.0.tilemap {
        tiles::spawn(
            &mut commands,
            map,
            &textures.1,
            asset_server.as_deref(),
            tint,
        );
    }
    #[cfg(nova_runtime_rpg)]
    {
        let state = rpg_runtime::script_state(&rpg_state);
        scripts.sync_rpg_state(state.clone());
        mechanics.sync_rpg_state(state);
    }
    scripts.attach(&scene.0, &entities);
    #[cfg(nova_runtime_rpg)]
    mechanics.sync_rpg_state(scripts.rpg_state().clone());
    mechanics.attach(&scene.0, &entities, &characters_3d, &project_mechanics);
}

fn tint_color(color: Color, tint: [f32; 3]) -> Color {
    if tint == [1.0; 3] {
        return color;
    }
    let color = color.to_srgba();
    Color::srgba(
        color.red * tint[0],
        color.green * tint[1],
        color.blue * tint[2],
        color.alpha,
    )
}

fn start_scripts(
    mut scripts: NonSendMut<scripting::GameScripts>,
    mut mechanics: NonSendMut<mechanics::GameMechanics>,
    mut transforms: Query<&mut Transform>,
    mut health: Query<&mut Vitality>,
) {
    scripts.run_start(&mut transforms, &mut health);
    #[cfg(nova_runtime_rpg)]
    mechanics.sync_rpg_state(scripts.rpg_state().clone());
    mechanics.run_start(&mut transforms, &mut health);
}

fn update_scripts(
    time: Res<Time>,
    input: Res<input::GameInput>,
    mut scripts: NonSendMut<scripting::GameScripts>,
    mut mechanics: NonSendMut<mechanics::GameMechanics>,
    mut transforms: Query<&mut Transform>,
    mut health: Query<&mut Vitality>,
) {
    let dt = time.delta_secs_f64();
    scripts.run_update(dt, &input.0, &mut transforms, &mut health);
    #[cfg(nova_runtime_rpg)]
    mechanics.sync_rpg_state(scripts.rpg_state().clone());
    mechanics.run_update(dt, &input.0, &mut transforms, &mut health);
    #[cfg(nova_runtime_rpg)]
    scripts.sync_rpg_state(mechanics.rpg_state().clone());
}

impl GamePhysics {
    fn attach(&mut self, scene: &Scene, entities: &HashMap<EntityId, Entity>) {
        if !scene
            .entities()
            .iter()
            .any(|entity| entity.rigid_body.is_some() || entity.collider.is_some())
        {
            return;
        }
        let mut children = HashMap::<_, Vec<_>>::new();
        for entity in scene.entities() {
            children.entry(entity.parent()).or_default().push(entity);
        }
        let mut queue: VecDeque<_> = children[&None]
            .iter()
            .map(|&entity| (entity, Affine3A::IDENTITY, None))
            .collect();
        while let Some((entity, parent_world, mut ancestor_body)) = queue.pop_front() {
            let world = parent_world * local_transform(entity.transform).compute_affine();
            if entity.rigid_body.is_some() || entity.collider.is_some() {
                let world_to_parent = parent_world.inverse();
                if world_to_parent.is_finite() && world.is_finite() {
                    let velocity = match entity.rigid_body {
                        Some(RigidBody::Dynamic { velocity }) => Some(Vec2::from_array(velocity)),
                        _ => None,
                    };
                    let initial_local = Vec2::from_array(entity.transform.translation);
                    let initial_world = Vec3::from(world.translation).truncate();
                    self.bindings.push(BodyBinding {
                        entity: entities[&entity.id()],
                        name: entity.name.clone(),
                        damage: entity.damage,
                        initial_local,
                        last_local: initial_local,
                        initial_world,
                        parent_world,
                        world_to_parent,
                        ancestor_body,
                    });
                    ancestor_body = Some(self.bodies.len());
                    self.bodies.push(physics::Body {
                        position: initial_world,
                        velocity: velocity.unwrap_or_default(),
                        dynamic: velocity.is_some(),
                        collider: entity.collider,
                        is_trigger: entity.is_trigger,
                    });
                } else {
                    warn!(
                        "Ignoring physics for entity {}: invalid world or parent transform",
                        entity.id()
                    );
                }
            }
            if let Some(children) = children.get(&Some(entity.id())) {
                queue.extend(children.iter().map(|&child| (child, world, ancestor_body)));
            }
        }
    }
}

fn step_physics(
    scene: Res<GameScene>,
    mut physics: ResMut<GamePhysics>,
    mut transforms: Query<&mut Transform>,
    mut health: Query<&mut Vitality>,
    mut playbacks: Query<&mut animation::SpritePlayback>,
    mut scripts: NonSendMut<scripting::GameScripts>,
    mut mechanics: NonSendMut<mechanics::GameMechanics>,
) {
    let GamePhysics {
        bodies,
        bindings,
        previous_contacts,
    } = &mut *physics;
    for (body, binding) in bodies.iter_mut().zip(bindings.iter()) {
        if let Ok(transform) = transforms.get(binding.entity) {
            let current_local = transform.translation.truncate();
            if current_local != binding.last_local {
                let delta_local = current_local - binding.last_local;
                let delta_world = binding
                    .parent_world
                    .transform_vector3(delta_local.extend(0.0))
                    .truncate();
                let previous = body.position;
                body.position += delta_world;
                if let Some(map) = &scene.0.tilemap {
                    physics::resolve_tiles(body, map, previous);
                }
            }
        }
    }
    let contacts = physics::step_with_tilemap(bodies, scene.0.tilemap.as_ref());
    for i in 0..bodies.len() {
        let binding = &bindings[i];
        let ancestor_delta = binding.ancestor_body.map_or(Vec2::ZERO, |index| {
            bodies[index].position - bindings[index].initial_world
        });
        let relative_delta = bodies[i].position - binding.initial_world - ancestor_delta;
        let local = binding.initial_local
            + binding
                .world_to_parent
                .transform_vector3(relative_delta.extend(0.0))
                .truncate();
        if let Ok(mut transform) = transforms.get_mut(binding.entity) {
            transform.translation.x = local.x;
            transform.translation.y = local.y;
            bindings[i].last_local = local;
        }
    }
    for mut target in &mut health {
        target.0.advance_tick();
    }
    for contact in &contacts {
        let (a, b) = contact.pair;
        if apply_contact_damage(
            bindings[a].damage,
            &bindings[b],
            &mut bodies[b],
            contact.normal,
            &mut health,
        ) {
            if let Ok(mut playback) = playbacks.get_mut(bindings[a].entity) {
                playback.push_event(animation::AnimationRuntimeEvent::Attack);
            }
        }
        if apply_contact_damage(
            bindings[b].damage,
            &bindings[a],
            &mut bodies[a],
            -contact.normal,
            &mut health,
        ) {
            if let Ok(mut playback) = playbacks.get_mut(bindings[b].entity) {
                playback.push_event(animation::AnimationRuntimeEvent::Attack);
            }
        }
    }
    let mut current_contacts = BTreeSet::new();
    for contact in contacts {
        current_contacts.insert(contact.pair);
        if !previous_contacts.contains(&contact.pair) {
            let (a, b) = contact.pair;
            for (receiver, other) in [(&bindings[a], &bindings[b]), (&bindings[b], &bindings[a])] {
                if let Ok(mut playback) = playbacks.get_mut(receiver.entity) {
                    let event = if contact.is_trigger {
                        animation::AnimationRuntimeEvent::TriggerEnter(other.name.clone())
                    } else {
                        animation::AnimationRuntimeEvent::CollisionEnter(other.name.clone())
                    };
                    playback.push_event(event);
                }
                scripts.run_contact(
                    receiver.entity,
                    &other.name,
                    contact.is_trigger,
                    &mut transforms,
                    &mut health,
                );
                #[cfg(nova_runtime_rpg)]
                mechanics.sync_rpg_state(scripts.rpg_state().clone());
                mechanics.run_contact(
                    receiver.entity,
                    &other.name,
                    contact.is_trigger,
                    &mut transforms,
                    &mut health,
                );
                #[cfg(nova_runtime_rpg)]
                scripts.sync_rpg_state(mechanics.rpg_state().clone());
            }
        }
    }
    *previous_contacts = current_contacts;
}

fn apply_contact_damage(
    damage: Option<Damage>,
    target: &BodyBinding,
    body: &mut physics::Body,
    normal: Vec2,
    health: &mut Query<&mut Vitality>,
) -> bool {
    if let (Some(damage), Ok(mut health)) = (damage, health.get_mut(target.entity)) {
        if health.0.apply_damage(damage.amount.into()) {
            if body.dynamic {
                body.velocity += normal * damage.knockback;
            }
            return true;
        }
    }
    false
}

fn local_transform(transform: Transform2D) -> Transform {
    Transform {
        translation: Vec2::from_array(transform.translation).extend(0.0),
        rotation: Quat::from_rotation_z(transform.rotation),
        scale: Vec2::from_array(transform.scale).extend(1.0),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use nova_assets::is_legacy_texture_path;

    #[test]
    fn project_manifest_override_keeps_original_project_root() {
        let dir = std::env::temp_dir().join(AssetId::generate().as_str());
        fs::create_dir(&dir).unwrap();
        let manifest = dir.join("preview.ron");
        fs::write(
            &manifest,
            "(version:1,name:\"Preview\",entry_scene:\"scene.ron\")",
        )
        .unwrap();
        let args = Args::parse([
            OsString::from("--project"),
            dir.as_os_str().to_owned(),
            OsString::from("--project-manifest"),
            manifest.into_os_string(),
        ])
        .unwrap();
        let (root, project) = args.load_project().unwrap().unwrap();
        assert_eq!(root, dir);
        assert_eq!(project.name, "Preview");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn accepts_separate_sprite_and_model_asset_directories() {
        let args = Args::parse([
            "--assets".into(),
            "assets".into(),
            "--model-assets".into(),
            "media".into(),
            "level.ron".into(),
        ])
        .unwrap();
        assert_eq!(args.assets.as_deref(), Some(Path::new("assets")));
        assert_eq!(args.model_assets.as_deref(), Some(Path::new("media")));
        assert_eq!(args.scene.as_deref(), Some(Path::new("level.ron")));
    }

    #[test]
    fn headless_runtime_updates_without_a_window_plugin() {
        let mut app = headless_app(Scene::new("Headless test"));
        app.update();
        assert!(!app.is_plugin_added::<WindowPlugin>());
        assert_eq!(app.world().resource::<GameScene>().0.name, "Headless test");
        let world = app.world_mut();
        assert_eq!(world.query::<&Camera2d>().iter(world).count(), 1);
    }

    #[test]
    fn loads_scene_from_cli_path_or_builtin_sample() {
        let sample = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/scenes/sample.ron"
        );
        let args = Args::parse(["--headless".into(), sample.into()]).unwrap();
        assert!(args.headless);
        assert_eq!(
            load_scene(args.scene.as_deref(), None).unwrap().0,
            load_scene(None, None).unwrap().0
        );
        assert!(Args::parse(["one.ron".into(), "two.ron".into()]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn headless_runtime_loads_scene_in_non_utf8_directory() {
        use std::os::unix::ffi::OsStrExt;

        let mut directory =
            format!("nova-runtime-{}-", nova_assets::AssetId::generate()).into_bytes();
        directory.push(0xff);
        let directory = std::env::temp_dir().join(std::ffi::OsStr::from_bytes(&directory));
        std::fs::create_dir(&directory).unwrap();
        let scene = directory.join("scene.ron");
        std::fs::write(&scene, SAMPLE_SCENE).unwrap();

        let args = Args::parse(["--headless".into(), scene.into_os_string()]).unwrap();
        let result = run(args);
        std::fs::remove_dir_all(directory).unwrap();
        assert!(matches!(result, Ok(AppExit::Success)), "{result:?}");
    }

    #[test]
    fn sprite_texture_paths_must_stay_inside_the_scene_directory() {
        let mut scene = Scene::new("Textures");
        let sprite = scene.spawn("Ship", None).unwrap();
        for (path, valid) in [
            ("textures/ship.png", true),
            ("./textures/ship.png", true),
            ("textures/../../ship.png", false),
            ("textures/../ship.png", false),
            ("../textures/ship.png", false),
            ("/textures/ship.png", false),
        ] {
            *scene.sprite_mut(sprite).unwrap() = Some(nova_core::Sprite {
                asset_id: None,
                asset_path: Some(path.into()),
                color: [1.0; 4],
                size: [32.0; 2],
            });
            if valid {
                validate_sprite_paths(&scene, is_legacy_texture_path).unwrap();
            } else {
                let error = validate_sprite_paths(&scene, is_legacy_texture_path).unwrap_err();
                assert!(error.contains(path));
                assert!(error.contains("must be relative to and stay inside the scene directory"));
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn scene_loader_rejects_linked_legacy_textures() {
        use std::{fs, os::unix::fs::symlink};

        let root = std::env::temp_dir().join(AssetId::generate().as_str());
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("textures")).unwrap();
        fs::write(root.join("textures/ship.png"), []).unwrap();
        symlink("textures", root.join("linked")).unwrap();
        symlink("textures/ship.png", root.join("ship.png")).unwrap();
        let scene_path = root.join("scene.ron");
        let args = Args {
            scene: Some(scene_path.clone()),
            ..Args::default()
        };
        let mut scene = Scene::new("Textures");
        let entity = scene.spawn("Ship", None).unwrap();
        for (path, valid) in [
            ("./textures/ship.png", true),
            ("linked/ship.png", false),
            ("ship.png", false),
        ] {
            *scene.sprite_mut(entity).unwrap() = Some(nova_core::Sprite {
                asset_id: None,
                asset_path: Some(path.into()),
                color: [1.0; 4],
                size: [1.0; 2],
            });
            scene.save(&scene_path).unwrap();
            if valid {
                load_scene(args.scene.as_deref(), None).unwrap();
            } else {
                let error = load_scene(args.scene.as_deref(), None).unwrap_err();
                assert!(
                    error.contains(path) && error.contains("stay inside"),
                    "{error}"
                );
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn imported_sprite_resolves_after_png_and_sidecar_move() {
        let id = nova_assets::AssetId::generate();
        let root = std::env::temp_dir().join(format!("nova-runtime-{id}"));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(
            root.join("original.png"),
            include_bytes!("../../../assets/textures/orbital-relay.png"),
        )
        .unwrap();
        std::fs::write(root.join("unimported.png"), []).unwrap();

        let record = AssetRegistry::import_file(&root, "original.png").unwrap();
        let mut registry = AssetRegistry::load_imported_dir(&root).unwrap();
        assert_eq!(registry.len(), 1);
        assert!(!root.join("unimported.png.meta.ron").exists());
        let mut scene = Scene::new("Textures");
        let entity = scene.spawn("Patch", None).unwrap();
        *scene.sprite_mut(entity).unwrap() = Some(nova_core::Sprite {
            asset_id: Some(record.id.clone()),
            asset_path: None,
            color: [1.0; 4],
            size: [32.0; 2],
        });
        let scene = Scene::from_ron(&scene.to_ron().unwrap()).unwrap();
        let original = SpriteTextures::resolve(&scene, &root).unwrap();
        assert_eq!(
            original.0[&entity],
            AssetPath::from("imported://original.png")
        );

        registry
            .move_asset(&root, "original.png", "new/patch.png")
            .unwrap();
        let moved = SpriteTextures::resolve(&scene, &root).unwrap();
        assert_eq!(
            moved.0[&entity],
            AssetPath::from("imported://new/patch.png")
        );

        std::fs::remove_file(root.join("new/patch.png.meta.ron")).unwrap();
        let error = SpriteTextures::resolve(&scene, &root).err().unwrap();
        assert!(error.contains(&format!("missing asset {}", record.id)));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scene_spawns_sprites_and_camera_with_inherited_transforms() {
        let mut scene = Scene::new("Hierarchy");
        let sprite = scene.spawn("Sprite", None).unwrap();
        let parent = scene.spawn("Parent", None).unwrap();
        let camera = scene.spawn("Camera", Some(parent)).unwrap();
        scene.reparent(sprite, Some(parent)).unwrap();
        *scene.transform_mut(parent).unwrap() = Transform2D {
            translation: [10.0, 20.0],
            rotation: std::f32::consts::FRAC_PI_2,
            scale: [2.0, 3.0],
        };
        scene.transform_mut(sprite).unwrap().translation = [4.0, -2.0];
        scene.transform_mut(camera).unwrap().translation = [2.0, 0.0];
        *scene.sprite_mut(sprite).unwrap() = Some(nova_core::Sprite {
            asset_id: None,
            asset_path: None,
            color: [0.4, 0.2, 1.0, 1.0],
            size: [12.0, 30.0],
        });
        *scene.camera_mut(camera).unwrap() = Some(nova_core::Camera2D {
            zoom: 2.0,
            ..nova_core::Camera2D::default()
        });

        let mut app = headless_app(scene);
        app.update();
        let world = app.world_mut();
        let (sprite, transform) = world
            .query::<(&Sprite, &GlobalTransform)>()
            .single(world)
            .unwrap();
        assert_eq!(sprite.custom_size, Some(Vec2::new(12.0, 30.0)));
        assert!(transform
            .translation()
            .abs_diff_eq(Vec3::new(16.0, 28.0, 0.0), 1e-5));
        assert!(transform
            .affine()
            .transform_vector3(Vec3::X)
            .abs_diff_eq(Vec3::Y * 2.0, 1e-5));
        let (_, projection, transform) = world
            .query::<(&Camera2d, &Projection, &GlobalTransform)>()
            .single(world)
            .unwrap();
        assert!(
            matches!(projection, Projection::Orthographic(projection) if projection.scale == 0.5)
        );
        assert!(transform
            .translation()
            .abs_diff_eq(Vec3::new(10.0, 24.0, 0.0), 1e-5));
    }

    #[test]
    fn animated_scene_updates_sprite_rects_at_fixed_ticks() {
        let scene = Scene::from_ron(include_str!("../../../assets/scenes/animated.ron")).unwrap();
        let simulate = |frame_ticks| {
            let mut app = headless_app(scene.clone());
            let tick = app.world().resource::<Time<Fixed>>().timestep();
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                tick * frame_ticks,
            ));
            let sprite_rects = |world: &mut World| {
                world
                    .query::<(&Name, &Sprite)>()
                    .iter(world)
                    .map(|(name, sprite)| (name.as_str().to_owned(), sprite.rect))
                    .collect::<HashMap<_, _>>()
            };
            app.update();
            let initial = sprite_rects(app.world_mut());
            let first = Some(Rect::new(0.0, 0.0, 64.0, 64.0));
            assert_eq!(initial["Looping signal"], first);
            assert_eq!(initial["One-shot signal"], first);
            for _ in 0..(16 / frame_ticks) {
                app.update();
            }
            let advanced = sprite_rects(app.world_mut());
            let second = Some(Rect::new(64.0, 0.0, 128.0, 64.0));
            assert_eq!(advanced["Looping signal"], second);
            assert_eq!(advanced["One-shot signal"], first);
            for _ in 0..(48 / frame_ticks) {
                app.update();
            }
            let wrapped = sprite_rects(app.world_mut());
            assert_eq!(wrapped["Looping signal"], first);
            assert_eq!(wrapped["One-shot signal"], second);
            wrapped
        };
        assert_eq!(simulate(1), simulate(4));
    }

    #[test]
    fn fixed_steps_repeat_and_land_bodies_on_static_geometry() {
        let mut scene = Scene::new("Deterministic physics");
        let floor = scene.spawn("Floor", None).unwrap();
        *scene.collider_mut(floor).unwrap() = Some(nova_core::Collider::Box { size: [80.0, 10.0] });
        let parent = scene.spawn("Transformed parent", None).unwrap();
        *scene.transform_mut(parent).unwrap() = Transform2D {
            translation: [0.0, 60.0],
            rotation: std::f32::consts::FRAC_PI_2,
            scale: [2.0, 3.0],
        };
        let ball = scene.spawn("Ball", Some(parent)).unwrap();
        *scene.rigid_body_mut(ball).unwrap() = Some(RigidBody::Dynamic { velocity: [0.0; 2] });
        *scene.collider_mut(ball).unwrap() = Some(nova_core::Collider::Circle { radius: 5.0 });
        let follow = scene.spawn("Follower", Some(ball)).unwrap();
        scene.transform_mut(follow).unwrap().translation = [2.0, 0.0];

        let simulate = |scene: Scene, frame_ticks: u32| {
            let mut app = headless_app(scene);
            let tick = app.world().resource::<Time<Fixed>>().timestep();
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                tick * frame_ticks,
            ));
            app.update();
            let initial_y = app.world().resource::<GamePhysics>().bodies[1].position.y;
            assert_eq!(initial_y, 60.0);
            for _ in 0..(240 / frame_ticks) {
                app.update();
            }
            assert_eq!(app.world().resource::<Time<Fixed>>().elapsed(), tick * 240);
            let state = app.world().resource::<GamePhysics>().bodies.clone();
            let world = app.world_mut();
            let positions = world
                .query::<(&Name, &GlobalTransform)>()
                .iter(world)
                .map(|(name, transform)| (name.as_str().to_owned(), transform.translation()))
                .collect::<HashMap<_, _>>();
            assert!(positions["Ball"].abs_diff_eq(Vec3::new(0.0, 10.0, 0.0), 1e-4));
            assert!(positions["Follower"].abs_diff_eq(Vec3::new(0.0, 14.0, 0.0), 1e-4));
            (state, positions)
        };

        let first = simulate(scene.clone(), 1);
        let second = simulate(scene, 4);
        assert_eq!(first, second);
        assert_eq!(first.0[0].position, Vec2::ZERO);
        assert_eq!(first.0[1].position, Vec2::new(0.0, 10.0));
        assert_eq!(first.0[1].velocity, Vec2::ZERO);
    }

    #[test]
    fn child_collider_stays_aligned_after_a_parent_contact_teleport() {
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-teleport-{}",
            nova_assets::AssetId::generate()
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("teleport.rhai"),
            r#"fn on_trigger(other) { if other == "Portal" { set_position(20.0, 0.0); } }"#,
        )
        .unwrap();
        let mut scene = Scene::new("Collider teleport");
        let portal = scene.spawn("Portal", None).unwrap();
        let parent = scene.spawn("Parent", None).unwrap();
        let child = scene.spawn("Child", Some(parent)).unwrap();
        for id in [portal, parent, child] {
            *scene.collider_mut(id).unwrap() = Some(nova_core::Collider::Circle { radius: 2.0 });
        }
        *scene.is_trigger_mut(portal).unwrap() = true;
        *scene.script_mut(parent).unwrap() = Some(nova_core::Script {
            path: "teleport.rhai".into(),
        });
        scene.transform_mut(child).unwrap().translation[1] = 10.0;

        let mut app = headless_app_with_script_root(scene, dir.clone());
        app.update();
        std::fs::remove_dir_all(dir).unwrap();
        let world = app.world_mut();
        world.run_schedule(FixedUpdate);
        world.run_schedule(FixedUpdate);
        world.run_schedule(PostUpdate);

        let physics = world.resource::<GamePhysics>();
        assert_eq!(physics.bodies[1].position, Vec2::new(20.0, 0.0));
        assert_eq!(physics.bodies[2].position, Vec2::new(0.0, 10.0));
        let child_world = world
            .get::<GlobalTransform>(physics.bindings[2].entity)
            .unwrap();
        assert_eq!(
            child_world.translation().truncate(),
            physics.bodies[2].position
        );
    }

    #[test]
    fn combat_is_ordered_by_pair_and_uses_fixed_tick_cooldowns() {
        let mut scene = Scene::new("Contact damage");
        let player = scene.spawn("Player", None).unwrap();
        *scene.collider_mut(player).unwrap() = Some(nova_core::Collider::Circle { radius: 4.0 });
        *scene.rigid_body_mut(player).unwrap() = Some(RigidBody::Dynamic { velocity: [0.0; 2] });
        *scene.health_mut(player).unwrap() = Some(Health {
            current: 10.0,
            max: 10.0,
            invulnerable_secs: 0.025,
        });
        for (name, x, amount, knockback) in [("Near", -2.0, 3.0, 2.0), ("Far", 2.0, 8.0, 5.0)] {
            let id = scene.spawn(name, None).unwrap();
            *scene.collider_mut(id).unwrap() = Some(nova_core::Collider::Circle { radius: 10.0 });
            scene.transform_mut(id).unwrap().translation[0] = x;
            *scene.is_trigger_mut(id).unwrap() = true;
            *scene.damage_mut(id).unwrap() = Some(Damage { amount, knockback });
        }
        let simulate = |frame_ticks| {
            let mut app = headless_app(scene.clone());
            let tick = app.world().resource::<Time<Fixed>>().timestep();
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                tick * frame_ticks,
            ));
            app.update();
            let mut states = Vec::new();
            for _ in 0..(4 / frame_ticks) {
                app.update();
                let world = app.world_mut();
                let health = world
                    .query::<&Vitality>()
                    .single(world)
                    .unwrap()
                    .0
                    .current();
                states.push((health, world.resource::<GamePhysics>().bodies[0].velocity.x));
            }
            states
        };
        let single = simulate(1);
        assert_eq!(single[0].0, 7.0);
        assert!((single[0].1 - 2.0).abs() < 0.01);
        assert_eq!(single[1], single[0]);
        assert_eq!(single[2], single[0]);
        assert_eq!(single[3].0, 4.0);
        assert_eq!(simulate(4), [single[3]]);
    }

    #[test]
    fn contact_scripts_mutate_own_health_on_both_sides_and_reenter_after_separation() {
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-contact-{}",
            nova_assets::AssetId::generate()
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("contact.rhai"),
            r#"
            fn on_trigger(other) {
                if other == "A" { apply_damage(1); }
                if other == "B" { apply_damage(2.0); }
            }
            "#,
        )
        .unwrap();
        let mut scene = Scene::new("Trigger hooks");
        for name in ["A", "B"] {
            let id = scene.spawn(name, None).unwrap();
            *scene.collider_mut(id).unwrap() = Some(nova_core::Collider::Circle { radius: 2.0 });
            *scene.is_trigger_mut(id).unwrap() = name == "A";
            *scene.health_mut(id).unwrap() = Some(Health {
                current: 10.0,
                max: 10.0,
                invulnerable_secs: 0.0,
            });
            *scene.script_mut(id).unwrap() = Some(nova_core::Script {
                path: "contact.rhai".into(),
            });
        }
        let mut app = headless_app_with_script_root(scene, dir.clone());
        app.update();
        std::fs::remove_dir_all(dir).unwrap();
        let world = app.world_mut();
        let physics = world.resource::<GamePhysics>();
        let a = physics.bindings[0].entity;
        let b = physics.bindings[1].entity;
        let health =
            |world: &World| [a, b].map(|entity| world.get::<Vitality>(entity).unwrap().0.current());

        world.run_schedule(FixedUpdate);
        assert_eq!(health(world), [8.0, 9.0]);
        world.run_schedule(FixedUpdate);
        assert_eq!(health(world), [8.0, 9.0]);
        world.get_mut::<Transform>(b).unwrap().translation.x = 10.0;
        world.run_schedule(FixedUpdate);
        world.get_mut::<Transform>(b).unwrap().translation.x = 0.0;
        world.run_schedule(FixedUpdate);
        assert_eq!(health(world), [6.0, 8.0]);
    }

    #[test]
    fn scripted_entities_run_on_start_and_on_update_and_mutate_transforms() {
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-script-ok-{}",
            nova_assets::AssetId::generate()
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("mover.rhai"),
            r#"
            fn on_start() {
                let p = get_position();
                set_position(p[0] + 10.0, p[1] - 5.0);
                set_rotation(0.25);
                log_info("started");
            }

            fn on_update(dt) {
                let p = get_position();
                set_position(p[0] + 20.0 * dt, p[1]);
                set_rotation(get_rotation() + dt);
                if dt > 0.0 {
                    set_scale(2.0, 0.5);
                }
            }
            "#,
        )
        .unwrap();

        let mut scene = Scene::new("Scripted");
        let ship = scene.spawn("Ship", None).unwrap();
        scene.transform_mut(ship).unwrap().translation = [2.0, 8.0];
        *scene.script_mut(ship).unwrap() = Some(nova_core::Script {
            path: "mover.rhai".into(),
        });
        let child = scene.spawn("Thruster", Some(ship)).unwrap();
        scene.transform_mut(child).unwrap().translation = [1.0, 0.0];

        let mut app = headless_app_with_script_root(scene, dir.clone());
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(200),
        ));
        app.update();
        app.update();

        let errors = app
            .world()
            .non_send_resource::<scripting::GameScripts>()
            .errors()
            .to_vec();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(errors.is_empty(), "unexpected script errors: {errors:?}");

        let world = app.world_mut();
        let transforms = world
            .query::<(&Name, &Transform)>()
            .iter(world)
            .map(|(name, transform)| (name.as_str().to_owned(), *transform))
            .collect::<HashMap<_, _>>();
        let ship_transform = transforms["Ship"];
        assert!(
            (ship_transform.translation.x - 16.0).abs() < 1e-4,
            "ship_transform={ship_transform:?}"
        );
        assert!(
            (ship_transform.translation.y - 3.0).abs() < 1e-4,
            "ship_transform={ship_transform:?}"
        );
        let z_rot = ship_transform.rotation.to_euler(EulerRot::ZYX).0;
        assert!((z_rot - 0.45).abs() < 1e-4, "z_rot={z_rot}");
        assert!(
            (ship_transform.scale.x - 2.0).abs() < 1e-4,
            "ship_transform={ship_transform:?}"
        );
        assert!(
            (ship_transform.scale.y - 0.5).abs() < 1e-4,
            "ship_transform={ship_transform:?}"
        );
    }

    #[test]
    fn script_errors_report_cleanly_without_panicking_or_stopping_healthy_entities() {
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-script-err-{}",
            nova_assets::AssetId::generate()
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("syntax.rhai"), "fn on_start( {").unwrap();
        std::fs::write(
            dir.join("start_fail.rhai"),
            r#"
            fn on_start() {
                set_position(3.0, 4.0);
                throw "start boom";
            }
            fn on_update(dt) {
                set_position(999.0, 999.0);
            }
            "#,
        )
        .unwrap();
        std::fs::write(
            dir.join("update_fail.rhai"),
            r#"
            fn on_update(dt) {
                if dt > 0.0 {
                    loop {}
                }
            }
            "#,
        )
        .unwrap();
        std::fs::write(
            dir.join("healthy.rhai"),
            r#"
            fn on_start() {
                set_position(5.0, 0.0);
            }
            fn on_update(dt) {
                let p = get_position();
                set_position(p[0] + 10.0 * dt, p[1]);
            }
            "#,
        )
        .unwrap();

        let mut scene = Scene::new("Errors");
        for (name, path) in [
            ("Missing", "missing.rhai"),
            ("Syntax", "syntax.rhai"),
            ("StartFail", "start_fail.rhai"),
            ("UpdateFail", "update_fail.rhai"),
            ("Healthy", "healthy.rhai"),
        ] {
            let id = scene.spawn(name, None).unwrap();
            *scene.script_mut(id).unwrap() = Some(nova_core::Script { path: path.into() });
        }

        let mut app = headless_app_with_script_root(scene, dir.clone());
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(200),
        ));
        app.update();
        app.update();
        app.update();

        let errors = app
            .world()
            .non_send_resource::<scripting::GameScripts>()
            .errors()
            .to_vec();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(errors.len(), 4, "errors: {errors:?}");
        assert!(errors
            .iter()
            .any(|e| e.entity_name == "Missing" && e.phase == scripting::ScriptPhase::Load));
        assert!(errors
            .iter()
            .any(|e| e.entity_name == "Syntax" && e.phase == scripting::ScriptPhase::Load));
        assert!(errors
            .iter()
            .any(|e| e.entity_name == "StartFail" && e.phase == scripting::ScriptPhase::Start));
        assert!(errors
            .iter()
            .any(|e| e.entity_name == "UpdateFail" && e.phase == scripting::ScriptPhase::Update));

        let world = app.world_mut();
        let positions = world
            .query::<(&Name, &Transform)>()
            .iter(world)
            .map(|(name, transform)| (name.as_str().to_owned(), transform.translation))
            .collect::<HashMap<_, _>>();
        assert!(
            positions["Healthy"].abs_diff_eq(Vec3::new(9.0, 0.0, 0.0), 1e-4),
            "healthy={:?}",
            positions["Healthy"]
        );
        assert!(
            positions["StartFail"].abs_diff_eq(Vec3::new(3.0, 4.0, 0.0), 1e-4),
            "start_fail={:?}",
            positions["StartFail"]
        );
    }

    #[test]
    fn checked_in_scripted_sample_runs_and_moves_orbiter() {
        let scene_path = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/scenes/scripted.ron"
        ));
        let scene = Scene::load(&scene_path).unwrap();
        let script_root = scene_path.parent().unwrap().to_path_buf();

        let mut app = headless_app_with_script_root(scene, script_root);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(200),
        ));
        app.update();
        app.update();

        let errors = app
            .world()
            .non_send_resource::<scripting::GameScripts>()
            .errors()
            .to_vec();
        assert!(errors.is_empty(), "unexpected script errors: {errors:?}");

        let world = app.world_mut();
        let transforms = world
            .query::<(&Name, &GlobalTransform)>()
            .iter(world)
            .map(|(name, transform)| (name.as_str().to_owned(), transform.translation()))
            .collect::<HashMap<_, _>>();
        let orbiter = transforms["Orbiter"];
        let radius = orbiter.truncate().length();
        assert!((radius - 140.0).abs() < 1e-3, "orbiter={orbiter}");
        assert!(orbiter.y > 0.0, "orbiter should advance along orbit");
        assert!(
            transforms["Satellite"].distance(orbiter) > 10.0,
            "child satellite should follow orbiter with offset"
        );
    }

    #[test]
    fn playable_sample_moves_and_observes_action_edges_headlessly() {
        let scene_path = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/scenes/playable.ron"
        ));
        let scene = Scene::load(&scene_path).unwrap();
        let script_root = scene_path.parent().unwrap().to_path_buf();
        let simulate = |mut app: App, right: KeyCode| {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(125),
            ));
            app.update();
            let mut frame = |keys: &[KeyCode], x: f32, y: f32, scale: f32, turns: f32| {
                let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keyboard.reset_all();
                for &key in keys {
                    keyboard.press(key);
                }
                app.update();
                let errors = app
                    .world()
                    .non_send_resource::<scripting::GameScripts>()
                    .errors();
                assert!(errors.is_empty(), "unexpected script errors: {errors:?}");
                let world = app.world_mut();
                let (_, player) = world
                    .query::<(&Name, &Transform)>()
                    .iter(world)
                    .find(|(name, _)| name.as_str() == "Player")
                    .unwrap();
                assert_eq!(player.translation, Vec3::new(x, y, 0.0));
                assert_eq!(player.scale, Vec3::new(scale, scale, 1.0));
                let facing = player.rotation * Vec3::X;
                let expected = Quat::from_rotation_z(turns * std::f32::consts::FRAC_PI_2) * Vec3::X;
                assert!(facing.abs_diff_eq(expected, 1e-5), "facing={facing}");
            };
            frame(
                &[right, KeyCode::KeyW, KeyCode::Space, KeyCode::KeyE],
                20.0,
                20.0,
                1.4,
                1.0,
            );
            frame(
                &[right, KeyCode::Space, KeyCode::KeyE],
                40.0,
                20.0,
                1.4,
                1.0,
            );
            frame(
                &[right, KeyCode::ArrowLeft, KeyCode::Enter],
                40.0,
                20.0,
                1.0,
                1.0,
            );
            frame(
                &[KeyCode::ArrowLeft, KeyCode::ArrowDown],
                20.0,
                0.0,
                1.0,
                1.0,
            );
            frame(&[KeyCode::Enter], 20.0, 0.0, 1.0, 2.0);
            frame(&[], 20.0, 0.0, 1.0, 2.0);
        };
        let default_app = headless_app_with_script_root(scene.clone(), script_root.clone());
        simulate(default_app, KeyCode::KeyD);

        let mut remapped_app = headless_app_with_script_root(scene, script_root);
        let mut map = InputMap::default();
        map.bindings
            .insert("move_right".into(), vec![nova_core::InputKey::KeyL]);
        remapped_app.insert_resource(input::GameInputMap(map));
        simulate(remapped_app, KeyCode::KeyL);
    }

    #[test]
    fn non_regular_script_path_is_rejected_without_blocking() {
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-script-nonfile-{}",
            nova_assets::AssetId::generate()
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(dir.join("not_a_file.rhai")).unwrap();

        let err = scripting::resolve_script_path(&dir, "not_a_file.rhai").unwrap_err();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(err.contains("regular file"), "err={err}");
    }

    #[test]
    fn scripted_player_movement_respects_directional_tile_collision() {
        use nova_core::{TileCell, TileFlags, TilePassability, Tilemap, Tileset};
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-script-wall-{}",
            nova_assets::AssetId::generate()
        ));
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("move.rhai"),
            "fn on_start() { set_position(16.0, -8.0); }",
        )
        .unwrap();
        let mut map = Tilemap::new([16, 16], 2, 1);
        let mut tileset = Tileset::nova_palette(map.tile_size);
        tileset.flags.insert(
            1,
            TileFlags {
                passability: TilePassability {
                    west: false,
                    ..TilePassability::default()
                },
                ..TileFlags::default()
            },
        );
        map.tilesets.push(tileset);
        map.set(
            2,
            1,
            0,
            TileCell {
                tileset_id: 0,
                tile_id: 1,
            },
        )
        .unwrap();
        let mut scene = Scene::new("Directional barrier");
        scene.tilemap = Some(map);
        let player = scene.spawn("Player", None).unwrap();
        scene.transform_mut(player).unwrap().translation = [14.0, -8.0];
        *scene.rigid_body_mut(player).unwrap() = Some(RigidBody::Dynamic { velocity: [0.0; 2] });
        *scene.collider_mut(player).unwrap() = Some(nova_core::Collider::Box { size: [2.0; 2] });
        *scene.script_mut(player).unwrap() = Some(nova_core::Script {
            path: "move.rhai".into(),
        });
        let mut app = headless_app_with_script_root(scene, dir.clone());
        let tick = app.world().resource::<Time<Fixed>>().timestep();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(tick));
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<GamePhysics>().bodies[0].position.x,
            15.0
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scripted_platform_movement_updates_physics_collider() {
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-script-phys-{}",
            nova_assets::AssetId::generate()
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("lift.rhai"),
            r#"
            fn on_start() {
                set_position(0.0, 30.0);
            }
            "#,
        )
        .unwrap();

        let mut scene = Scene::new("Scripted platform");
        let platform = scene.spawn("Platform", None).unwrap();
        *scene.collider_mut(platform).unwrap() =
            Some(nova_core::Collider::Box { size: [80.0, 10.0] });
        *scene.script_mut(platform).unwrap() = Some(nova_core::Script {
            path: "lift.rhai".into(),
        });
        let ball = scene.spawn("Ball", None).unwrap();
        scene.transform_mut(ball).unwrap().translation = [0.0, 60.0];
        *scene.rigid_body_mut(ball).unwrap() = Some(RigidBody::Dynamic { velocity: [0.0; 2] });
        *scene.collider_mut(ball).unwrap() = Some(nova_core::Collider::Circle { radius: 5.0 });

        let mut app = headless_app_with_script_root(scene, dir.clone());
        let tick = app.world().resource::<Time<Fixed>>().timestep();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(tick * 4));
        for _ in 0..=60 {
            app.update();
        }
        std::fs::remove_dir_all(&dir).unwrap();

        let world = app.world_mut();
        let positions = world
            .query::<(&Name, &GlobalTransform)>()
            .iter(world)
            .map(|(name, transform)| (name.as_str().to_owned(), transform.translation()))
            .collect::<HashMap<_, _>>();
        assert!(
            positions["Ball"].abs_diff_eq(Vec3::new(0.0, 40.0, 0.0), 1e-3),
            "ball={:?}",
            positions["Ball"]
        );
    }

    #[test]
    fn script_rotation_preserves_unwrapped_turns_across_updates() {
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-script-rot-{}",
            nova_assets::AssetId::generate()
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("spinner.rhai"),
            r#"
            fn on_update(dt) {
                let next = get_rotation() + dt * 10.0;
                set_rotation(next);
                if next >= 6.283185 {
                    set_position(1.0, 0.0);
                }
            }
            "#,
        )
        .unwrap();

        let mut scene = Scene::new("Spinner");
        let spinner = scene.spawn("Spinner", None).unwrap();
        *scene.script_mut(spinner).unwrap() = Some(nova_core::Script {
            path: "spinner.rhai".into(),
        });

        let mut app = headless_app_with_script_root(scene, dir.clone());
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(200),
        ));
        // 1st update has dt=0; 4 more updates at 0.2s * 10.0 = 8.0 rad > 2*PI
        for _ in 0..5 {
            app.update();
        }
        std::fs::remove_dir_all(&dir).unwrap();

        let world = app.world_mut();
        let (_, transform) = world.query::<(&Name, &Transform)>().single(world).unwrap();
        assert!(
            transform
                .translation
                .abs_diff_eq(Vec3::new(1.0, 0.0, 0.0), 1e-4),
            "expected spinner to reach full turn threshold, got {transform:?}"
        );
    }

    #[test]
    fn character_templates_render_and_run_rhai_and_visual_scripts_on_a_stage() {
        let root = std::env::temp_dir().join(AssetId::generate().as_str());
        fs::create_dir(&root).unwrap();
        fs::write(
            root.join("guide.rhai"),
            "fn on_start() { step_forward(); } fn step_forward() { let p = get_position(); set_position(p[0] + 5.0, p[1]); }",
        )
        .unwrap();
        fs::write(
            root.join("runner.vscript.ron"),
            include_str!("../../../assets/scenes/visual_scripted.vscript.ron"),
        )
        .unwrap();
        let mut scene = Scene::from_ron(
            r#"(
                version: 2, name: "Stage", next_entity_id: 1, entities: [],
                characters: {
                    "guide": (name: "Guide", script: Some((path: "guide.rhai")),
                        sprite: Some((asset_path: None, color: (1.0, 1.0, 1.0, 0.75), size: (16.0, 32.0)))),
                    "runner": (name: "Runner", script: Some((path: "runner.vscript.ron"))),
                },
                stage: Some((size: (800.0, 540.0), background: Some(Asset("stage-art")),
                    spawn_points: {"entry": (10.0, 20.0)})),
                environment: Some((preset: Night, ambient_tint: Some((0.5, 0.75, 1.0)),
                    light_intensity: Some(0.5))),
            )"#,
        )
        .unwrap();
        scene.spawn_character("guide", Some("entry")).unwrap();
        scene.spawn_character("runner", None).unwrap();
        let textures = SpriteTextures::resolve_with(
            &scene,
            |id, kind| {
                assert_eq!(id.as_str(), "stage-art");
                assert_eq!(kind, AssetKind::Texture2d);
                Ok(AssetPath::from_path(Path::new("stage.png")).into_owned())
            },
            |_| unreachable!(),
        )
        .unwrap();
        assert_eq!(textures.2.as_ref().unwrap().path(), Path::new("stage.png"));
        let mut app = headless_app_with_script_root(scene, root.clone());
        app.insert_resource(textures);
        app.update();
        fs::remove_dir_all(root).unwrap();
        assert!(app
            .world()
            .non_send_resource::<scripting::GameScripts>()
            .errors()
            .is_empty());
        let world = app.world_mut();
        assert_eq!(
            world.resource::<ClearColor>().0,
            Color::srgb(0.03, 0.04, 0.10)
        );
        let mut query = world.query::<(&Name, &Transform, Option<&Sprite>)>();
        let entries: HashMap<_, _> = query
            .iter(world)
            .map(|(name, transform, sprite)| (name.as_str(), (transform.translation, sprite)))
            .collect();
        let (position, guide) = entries["Guide"];
        assert_eq!(position, Vec3::new(15.0, 20.0, 0.0));
        assert_eq!(guide.unwrap().color, Color::srgba(0.25, 0.375, 0.5, 0.75));
        assert_eq!(entries["Runner"].0, Vec3::new(48.0, 0.0, 0.0));
        let (position, background) = entries["Stage background"];
        assert_eq!(position, Vec3::new(0.0, 0.0, -2.0));
        assert_eq!(
            background.unwrap().custom_size,
            Some(Vec2::new(800.0, 540.0))
        );
        assert_eq!(background.unwrap().color, Color::srgb(0.25, 0.375, 0.5));
    }

    #[test]
    fn checked_in_visual_scripted_sample_runs_and_moves_runner() {
        let scene_path = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/scenes/visual_scripted.ron"
        ));
        let scene = Scene::load(&scene_path).unwrap();
        let script_root = scene_path.parent().unwrap().to_path_buf();

        let mut app = headless_app_with_script_root(scene, script_root);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(200),
        ));
        app.update();
        app.update();

        let errors = app
            .world()
            .non_send_resource::<scripting::GameScripts>()
            .errors()
            .to_vec();
        assert!(errors.is_empty(), "unexpected script errors: {errors:?}");

        let world = app.world_mut();
        let transforms = world
            .query::<(&Name, &Transform, &GlobalTransform)>()
            .iter(world)
            .map(|(name, local, global)| (name.as_str().to_owned(), (*local, global.translation())))
            .collect::<HashMap<_, _>>();
        let (runner_local, runner_world) = transforms["Runner"];
        assert!(
            runner_local
                .translation
                .abs_diff_eq(Vec3::new(66.0, 0.0, 0.0), 1e-3),
            "runner={runner_local:?}"
        );
        let (angle, _, _) = runner_local.rotation.to_euler(EulerRot::ZYX);
        assert!((angle - 0.3).abs() < 1e-3, "runner angle={angle}");
        let (_, wingman_world) = transforms["Wingman"];
        assert!(
            (wingman_world.distance(runner_world) - 40.0).abs() < 1e-2,
            "wingman={wingman_world:?}, runner={runner_world:?}"
        );
    }

    #[test]
    fn visual_script_errors_isolate_invalid_graphs_without_stopping_healthy_entities() {
        let dir = std::env::temp_dir().join(format!(
            "nova-runtime-vscript-errors-{}",
            nova_assets::AssetId::generate()
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("healthy.vscript.ron"),
            r#"(
                version: 1,
                nodes: [
                    (id: 1, kind: OnStart),
                    (id: 2, kind: Number(10.0)),
                    (id: 3, kind: Number(20.0)),
                    (id: 4, kind: SetPosition),
                    (id: 5, kind: OnUpdate),
                    (id: 6, kind: Number(50.0)),
                    (id: 7, kind: Mul),
                    (id: 8, kind: Number(0.0)),
                    (id: 9, kind: Translate),
                ],
                connections: [
                    (from: (node: 1, port: "out"), to: (node: 4, port: "in")),
                    (from: (node: 2, port: "value"), to: (node: 4, port: "x")),
                    (from: (node: 3, port: "value"), to: (node: 4, port: "y")),
                    (from: (node: 5, port: "out"), to: (node: 9, port: "in")),
                    (from: (node: 5, port: "dt"), to: (node: 7, port: "a")),
                    (from: (node: 6, port: "value"), to: (node: 7, port: "b")),
                    (from: (node: 7, port: "value"), to: (node: 9, port: "x")),
                    (from: (node: 8, port: "value"), to: (node: 9, port: "y")),
                ],
            )"#,
        )
        .unwrap();
        std::fs::write(dir.join("malformed.vscript.ron"), "(version: 1, nodes: [").unwrap();
        std::fs::write(
            dir.join("cycle.vscript.ron"),
            r#"(
                version: 1,
                nodes: [(id: 1, kind: Log(message: "loop"))],
                connections: [(from: (node: 1, port: "out"), to: (node: 1, port: "in"))],
            )"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("too_large.vscript.ron"),
            format!(
                r#"(
                    version: 1,
                    nodes: [(id: 1, kind: OnStart), (id: 2, kind: Log(message: {:?}))],
                    connections: [(from: (node: 1, port: "out"), to: (node: 2, port: "in"))],
                )"#,
                "x".repeat(4097)
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("nan_transform.vscript.ron"),
            r#"(
                version: 1,
                nodes: [
                    (id: 1, kind: OnStart),
                    (id: 2, kind: Number(1.7976931348623157e308)),
                    (id: 3, kind: Number(2.0)),
                    (id: 4, kind: Number(0.0)),
                    (id: 5, kind: Mul),
                    (id: 6, kind: Mul),
                    (id: 7, kind: SetPosition),
                ],
                connections: [
                    (from: (node: 1, port: "out"), to: (node: 7, port: "in")),
                    (from: (node: 2, port: "value"), to: (node: 5, port: "a")),
                    (from: (node: 3, port: "value"), to: (node: 5, port: "b")),
                    (from: (node: 5, port: "value"), to: (node: 6, port: "a")),
                    (from: (node: 4, port: "value"), to: (node: 6, port: "b")),
                    (from: (node: 6, port: "value"), to: (node: 7, port: "x")),
                    (from: (node: 4, port: "value"), to: (node: 7, port: "y")),
                ],
            )"#,
        )
        .unwrap();

        let mut scene = Scene::new("Visual Script Errors");
        for (name, path) in [
            ("Healthy", "healthy.vscript.ron"),
            ("Missing", "missing.vscript.ron"),
            ("Malformed", "malformed.vscript.ron"),
            ("Cycle", "cycle.vscript.ron"),
            ("TooLarge", "too_large.vscript.ron"),
            ("NanTransform", "nan_transform.vscript.ron"),
        ] {
            let id = scene.spawn(name, None).unwrap();
            *scene.script_mut(id).unwrap() = Some(nova_core::Script { path: path.into() });
        }

        let mut app = headless_app_with_script_root(scene, dir.clone());
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(200),
        ));
        app.update();
        app.update();
        std::fs::remove_dir_all(&dir).unwrap();

        let errors = app
            .world()
            .non_send_resource::<scripting::GameScripts>()
            .errors()
            .to_vec();
        for (entity, phase) in [
            ("Missing", scripting::ScriptPhase::Load),
            ("Malformed", scripting::ScriptPhase::Load),
            ("Cycle", scripting::ScriptPhase::Load),
            ("TooLarge", scripting::ScriptPhase::Load),
            ("NanTransform", scripting::ScriptPhase::Start),
        ] {
            assert!(
                errors
                    .iter()
                    .any(|err| err.entity_name == entity && err.phase == phase),
                "expected {phase:?} error for {entity}: {errors:?}"
            );
        }
        assert!(
            !errors.iter().any(|err| err.entity_name == "Healthy"),
            "healthy entity should not fail: {errors:?}"
        );

        let world = app.world_mut();
        let positions = world
            .query::<(&Name, &Transform)>()
            .iter(world)
            .map(|(name, transform)| (name.as_str().to_owned(), transform.translation))
            .collect::<HashMap<_, _>>();
        assert!(
            positions["Healthy"].abs_diff_eq(Vec3::new(20.0, 20.0, 0.0), 1e-4),
            "healthy={:?}",
            positions["Healthy"]
        );
    }
}
