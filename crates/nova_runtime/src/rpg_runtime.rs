use super::{
    scripting::GameScripts, spawn_scene, start_scripts, AudioAssets, GamePhysics, GameScene,
    SpriteTextures,
};
use bevy::prelude::*;
use nova_core::Scene;
use nova_runtime::rpg::{Dialogue, DialogueEvent, MapTransfer, MapTransferQueue, RpgState};
use nova_scripting::InputSnapshot;
use std::path::PathBuf;

#[derive(Component)]
pub(super) struct SceneOwned;

struct LoadedMap {
    scene: Scene,
    script_root: PathBuf,
    textures: SpriteTextures,
    audio: AudioAssets,
}

type LoadMap = dyn Fn(&MapTransfer) -> Result<LoadedMap, String> + Send + Sync;

#[derive(Resource)]
pub(super) struct MapLoader(Box<LoadMap>);

pub(super) fn install(app: &mut App) {
    app.init_resource::<RpgState>()
        .init_resource::<Dialogue>()
        .init_resource::<MapTransferQueue>()
        .add_message::<DialogueEvent>()
        .add_systems(
            Update,
            (advance_dialogue, apply_map_transfer)
                .chain()
                .after(super::input::sample_keyboard)
                .before(super::update_scripts),
        );
}

fn advance_dialogue(
    input: Res<super::input::GameInput>,
    mut dialogue: ResMut<Dialogue>,
    mut events: MessageWriter<DialogueEvent>,
) {
    if let Some(event) = dialogue.input(
        input.0.just_pressed("move_up"),
        input.0.just_pressed("move_down"),
        input.0.just_pressed("action"),
    ) {
        events.write(event);
    }
}

fn apply_map_transfer(world: &mut World) {
    if !world.contains_resource::<MapLoader>() {
        return;
    }
    let Some(request) = world.resource_mut::<MapTransferQueue>().pop_next() else {
        return;
    };
    let loaded = match (world.resource::<MapLoader>().0)(&request) {
        Ok(loaded) => loaded,
        Err(error) => {
            warn!(
                "Map transfer to {} failed: {error}",
                request.scene.display()
            );
            return;
        }
    };
    let mut roots = world.query_filtered::<Entity, (With<SceneOwned>, Without<ChildOf>)>();
    let roots: Vec<_> = roots.iter(world).collect();
    for root in roots {
        world.despawn(root);
    }
    world.insert_resource(GameScene(loaded.scene));
    world.insert_resource(GamePhysics::default());
    world.insert_resource(loaded.textures);
    world.insert_resource(loaded.audio);
    world.insert_non_send_resource(GameScripts::new(loaded.script_root));
    world
        .run_system_cached(spawn_scene)
        .expect("runtime scene spawn systems have all required resources");
    world
        .run_system_cached(start_scripts)
        .expect("runtime scene script startup systems have all required resources");
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn native_map_loader(scene_root: PathBuf, asset_root: PathBuf) -> MapLoader {
    use std::{fs, path::Component};

    MapLoader(Box::new(move |request| {
        if !request
            .scene
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
            || request
                .scene
                .extension()
                .is_none_or(|extension| extension != "ron")
        {
            return Err("destination must be a relative .ron scene path".into());
        }
        let root = fs::canonicalize(&scene_root).map_err(|error| error.to_string())?;
        let path =
            fs::canonicalize(root.join(&request.scene)).map_err(|error| error.to_string())?;
        let directory = path.parent().ok_or("destination has no parent directory")?;
        let asset_prefix = directory
            .strip_prefix(root)
            .map_err(|_| "destination is outside the scene root")?;
        let scene =
            request.load(|_| fs::read_to_string(&path).map_err(|error| error.to_string()))?;
        super::validate_sprite_paths(&scene, |path| {
            nova_assets::resolve_legacy_texture_path(directory, path).is_ok()
        })?;
        let mut registry = None;
        let textures = SpriteTextures::resolve_with(
            &scene,
            |id, kind| super::imported_path(&mut registry, &asset_root, id, kind),
            |path| bevy::asset::AssetPath::from_path_buf(asset_prefix.join(path)),
        )?;
        let audio = AudioAssets::resolve(&scene, &asset_root)?;
        Ok(LoadedMap {
            scene,
            script_root: directory.to_path_buf(),
            textures,
            audio,
        })
    }))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn swaps_the_active_scene_and_keeps_progress_on_a_headless_tick() {
        let scene_root =
            std::env::temp_dir().join(format!("nova-runtime-maps-{}", std::process::id()));
        std::fs::create_dir(&scene_root).unwrap();
        let mut origin = Scene::new("Origin");
        let root = origin.spawn("Old Root", None).unwrap();
        origin.spawn("Old Child", Some(root)).unwrap();
        let mut destination = Scene::new("Destination");
        let player = destination.spawn("Player", None).unwrap();
        destination
            .save(scene_root.join("destination.ron"))
            .unwrap();
        let mut app = crate::headless_app(origin);
        app.insert_resource(native_map_loader(scene_root.clone(), scene_root.clone()));
        app.world_mut()
            .resource_mut::<RpgState>()
            .switches
            .insert("gate".into(), true);
        app.update();

        let mut queue = app.world_mut().resource_mut::<MapTransferQueue>();
        for path in ["missing.ron", "destination.ron"] {
            queue.enqueue(MapTransfer {
                scene: path.into(),
                player,
                position: [4.0, -3.0],
            });
        }
        app.update();
        assert_eq!(app.world().resource::<GameScene>().0.name, "Origin");
        app.update();
        assert_eq!(app.world().resource::<GameScene>().0.name, "Destination");
        assert!(app.world().resource::<RpgState>().switch("gate"));

        let world = app.world_mut();
        let mut entities = world.query_filtered::<(&Name, &Transform), With<SceneOwned>>();
        let (name, transform) = entities.single(world).unwrap();
        assert_eq!(name.as_str(), "Player");
        assert_eq!(transform.translation, Vec3::new(4.0, -3.0, 0.0));
        let mut cameras = world.query_filtered::<Entity, With<Camera2d>>();
        assert_eq!(cameras.iter(world).count(), 1);
        std::fs::remove_dir_all(scene_root).unwrap();
    }
}
