use bevy::{
    asset::{io::AssetSource, AssetPath, AssetPlugin},
    prelude::*,
    transform::TransformPlugin,
};
use nova_assets::{AssetKind, AssetRegistry};
use nova_core::{EntityId, Scene, Transform2D};
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
};

const SAMPLE_SCENE: &str = include_str!("../../../assets/scenes/sample.ron");
const IMPORTED_SOURCE: &str = "imported";

#[derive(Default)]
struct Args {
    scene: Option<PathBuf>,
    assets: Option<PathBuf>,
    headless: bool,
}

impl Args {
    fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--headless" {
                options.headless = true;
            } else if arg == "--assets" && options.assets.is_none() {
                options.assets = Some(PathBuf::from(
                    args.next()
                        .filter(|dir| !dir.as_encoded_bytes().starts_with(b"-"))
                        .ok_or("--assets requires a directory")?,
                ));
            } else if options.scene.is_none() && !arg.as_encoded_bytes().starts_with(b"-") {
                options.scene = Some(PathBuf::from(arg));
            } else {
                return Err(format!(
                    "unexpected argument {arg:?}; usage: nova_runtime [--headless] [--assets DIR] [scene.ron]"
                ));
            }
        }
        Ok(options)
    }

    fn load_scene(&self) -> Result<Scene, String> {
        let (scene, source) = match &self.scene {
            Some(path) => (Scene::load(path), path.display().to_string()),
            None => (Scene::from_ron(SAMPLE_SCENE), "sample scene".into()),
        };
        let scene = scene.map_err(|error| format!("{source}: {error}"))?;
        validate_sprite_paths(&scene).map_err(|error| format!("{source}: {error}"))?;
        Ok(scene)
    }

    fn asset_directory(&self) -> Result<PathBuf, String> {
        let Some(path) = &self.scene else {
            return Ok("assets/scenes".into());
        };
        let path =
            std::path::absolute(path).map_err(|error| format!("{}: {error}", path.display()))?;
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("scene has no parent directory: {}", path.display()))
    }
}

fn validate_sprite_paths(scene: &Scene) -> Result<(), String> {
    for entity in scene.entities() {
        if let Some(path) = entity
            .sprite
            .as_ref()
            .filter(|sprite| sprite.asset_id.is_none())
            .and_then(|sprite| sprite.asset_path.as_deref())
        {
            if AssetPath::from_path(Path::new(path)).is_unapproved() {
                return Err(format!(
                    "sprite texture path {path:?} for entity {} must be relative to and stay inside the scene directory",
                    entity.id()
                ));
            }
        }
    }
    Ok(())
}

#[derive(Resource)]
struct GameScene(Scene);

#[derive(Default, Resource)]
struct SpriteTextures(HashMap<EntityId, AssetPath<'static>>);

impl SpriteTextures {
    fn resolve(scene: &Scene, root: &Path) -> Result<Self, String> {
        let mut registry = None;
        let mut paths = HashMap::new();
        for entity in scene.entities() {
            let Some(sprite) = &entity.sprite else {
                continue;
            };
            let path = if let Some(id) = &sprite.asset_id {
                if registry.is_none() {
                    registry = Some(AssetRegistry::load_imported_dir(root).map_err(|error| {
                        format!("assets directory {}: {error}", root.display())
                    })?);
                }
                let record = registry
                    .as_ref()
                    .and_then(|registry| registry.get(id))
                    .ok_or_else(|| {
                        format!(
                            "sprite on entity {} references missing asset {id}",
                            entity.id()
                        )
                    })?;
                if record.kind != AssetKind::Texture2d {
                    return Err(format!(
                        "sprite on entity {} references non-texture asset {id}",
                        entity.id()
                    ));
                }
                AssetPath::from_path(Path::new(&record.relative_path))
                    .into_owned()
                    .with_source(IMPORTED_SOURCE)
            } else if let Some(path) = &sprite.asset_path {
                AssetPath::from_path(Path::new(path)).into_owned()
            } else {
                continue;
            };
            paths.insert(entity.id(), path);
        }
        Ok(Self(paths))
    }
}

fn main() -> AppExit {
    match Args::parse(std::env::args_os().skip(1)).and_then(run) {
        Ok(exit) => exit,
        Err(error) => {
            eprintln!("nova_runtime: {error}");
            AppExit::error()
        }
    }
}

fn run(args: Args) -> Result<AppExit, String> {
    let scene = args.load_scene()?;
    let file_path = args.asset_directory()?;
    let root = args.assets.as_deref().unwrap_or_else(|| {
        if args.scene.is_some() {
            file_path.as_path()
        } else {
            Path::new("assets")
        }
    });
    let root = std::path::absolute(root).map_err(|error| format!("{}: {error}", root.display()))?;
    let textures = SpriteTextures::resolve(&scene, &root)?;
    if args.headless {
        headless_app(scene).insert_resource(textures).update();
        return Ok(AppExit::Success);
    }

    let title = scene.name.clone();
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
    Ok(runtime_app(scene)
        .insert_resource(textures)
        .register_asset_source(
            IMPORTED_SOURCE,
            AssetSource::build().with_reader(AssetSource::get_default_reader(root.into())),
        )
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title,
                        resolution: (800, 540).into(),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .insert_resource(ClearColor(Color::srgb(0.04, 0.06, 0.12)))
        .run())
}

fn runtime_app(scene: Scene) -> App {
    let mut app = App::new();
    app.insert_resource(GameScene(scene));
    app.init_resource::<SpriteTextures>();
    app.add_systems(Startup, spawn_scene);
    app
}

fn headless_app(scene: Scene) -> App {
    let mut app = runtime_app(scene);
    app.add_plugins((MinimalPlugins, TransformPlugin));
    app
}

fn spawn_scene(
    mut commands: Commands,
    scene: Res<GameScene>,
    textures: Res<SpriteTextures>,
    asset_server: Option<Res<AssetServer>>,
) {
    info!("Starting scene: {}", scene.0.name);
    let mut entities = HashMap::new();
    let mut has_camera = false;
    for entity in scene.0.entities() {
        let mut spawned = commands.spawn((
            Name::new(entity.name.clone()),
            local_transform(entity.transform),
        ));
        if let Some(sprite) = &entity.sprite {
            let [r, g, b, a] = sprite.color;
            let image = asset_server
                .as_ref()
                .zip(textures.0.get(&entity.id()))
                .map_or_else(Handle::default, |(server, path)| server.load(path.clone()));
            spawned.insert(Sprite {
                image,
                color: Color::srgba(r, g, b, a),
                custom_size: Some(Vec2::from_array(sprite.size)),
                ..default()
            });
        }
        if let Some(camera) = entity.camera.filter(|_| !has_camera) {
            spawned.insert((
                Camera2d,
                Projection::Orthographic(OrthographicProjection {
                    scale: camera.zoom.recip(),
                    ..OrthographicProjection::default_2d()
                }),
            ));
            has_camera = true;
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
        commands.spawn(Camera2d);
    }
}

fn local_transform(transform: Transform2D) -> Transform {
    Transform {
        translation: Vec2::from_array(transform.translation).extend(0.0),
        rotation: Quat::from_rotation_z(transform.rotation),
        scale: Vec2::from_array(transform.scale).extend(1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            args.load_scene().unwrap(),
            Args::default().load_scene().unwrap()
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
            ("textures/../../ship.png", false),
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
                validate_sprite_paths(&scene).unwrap();
            } else {
                let error = validate_sprite_paths(&scene).unwrap_err();
                assert!(error.contains(path));
                assert!(error.contains("must be relative to and stay inside the scene directory"));
            }
        }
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
        *scene.camera_mut(camera).unwrap() = Some(nova_core::Camera2D { zoom: 2.0 });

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
}
