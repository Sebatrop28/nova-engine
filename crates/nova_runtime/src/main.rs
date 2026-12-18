use bevy::{
    asset::{AssetPath, AssetPlugin},
    prelude::*,
    transform::TransformPlugin,
};
use nova_core::{Scene, Transform2D};
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
};

const SAMPLE_SCENE: &str = include_str!("../../../assets/scenes/sample.ron");

#[derive(Default)]
struct Args {
    scene: Option<PathBuf>,
    headless: bool,
}

impl Args {
    fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut options = Self::default();
        for arg in args {
            if arg == "--headless" {
                options.headless = true;
            } else if options.scene.is_none() && !arg.as_encoded_bytes().starts_with(b"-") {
                options.scene = Some(PathBuf::from(arg));
            } else {
                return Err(format!(
                    "unexpected argument {arg:?}; usage: nova_runtime [--headless] [scene.ron]"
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

    fn asset_directory(&self) -> Result<String, String> {
        let Some(path) = &self.scene else {
            return Ok("assets/scenes".into());
        };
        let path =
            std::path::absolute(path).map_err(|error| format!("{}: {error}", path.display()))?;
        path.parent()
            .and_then(Path::to_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                format!(
                    "scene asset directory must be valid UTF-8: {}",
                    path.display()
                )
            })
    }
}

fn validate_sprite_paths(scene: &Scene) -> Result<(), String> {
    for entity in scene.entities() {
        if let Some(path) = entity
            .sprite
            .as_ref()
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

fn main() -> AppExit {
    match run() {
        Ok(exit) => exit,
        Err(error) => {
            eprintln!("nova_runtime: {error}");
            AppExit::error()
        }
    }
}

fn run() -> Result<AppExit, String> {
    let args = Args::parse(std::env::args_os().skip(1))?;
    let scene = args.load_scene()?;
    if args.headless {
        headless_app(scene).update();
        return Ok(AppExit::Success);
    }

    let title = scene.name.clone();
    let file_path = args.asset_directory()?;
    Ok(runtime_app(scene)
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
                .zip(sprite.asset_path.as_ref())
                .map_or_else(Handle::default, |(server, path)| {
                    server.load(AssetPath::from_path(Path::new(path)).into_owned())
                });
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
