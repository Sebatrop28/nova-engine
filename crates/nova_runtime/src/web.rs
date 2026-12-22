use super::input::GameInputMap;
use super::{
    runtime_app, validate_sprite_paths, AssetPath, AssetSource, AudioAssets, Scene, SpriteTextures,
    IMPORTED_SOURCE,
};
use bevy::{asset::AssetMetaCheck, prelude::*};
use nova_assets::{is_legacy_texture_path, AssetId, AssetKind};
use std::path::Path;
use wasm_bindgen::prelude::*;

mod content {
    use nova_assets::AssetKind;

    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/web_content.rs"));
}

pub(super) fn script_source(path: &Path) -> Option<&'static str> {
    content::SCRIPTS
        .iter()
        .find_map(|(name, source)| (Path::new(name) == path).then_some(*source))
}

#[wasm_bindgen]
pub fn start_game() -> Result<(), JsError> {
    let mut scene =
        Scene::from_ron(content::SCENE).map_err(|error| JsError::new(&error.to_string()))?;
    if scene.tilemap.is_none() {
        scene.tilemap = content::TILEMAP
            .map(nova_core::Tilemap::from_ron)
            .transpose()
            .map_err(|error| JsError::new(&error.to_string()))?;
    }
    validate_sprite_paths(&scene, |path| {
        !path.contains(['\\', ':']) && is_legacy_texture_path(path)
    })
    .map_err(|error| JsError::new(&error))?;
    let textures = SpriteTextures::resolve_with(&scene, imported_path, url_path)
        .map_err(|error| JsError::new(&error))?;
    let audio =
        AudioAssets::resolve_with(&scene, imported_path).map_err(|error| JsError::new(&error))?;
    let title = scene.name.clone();
    let project = nova_core::Project::from_ron(content::PROJECT)
        .map_err(|error| JsError::new(&error.to_string()))?;
    let resolution = super::camera::window_resolution(&scene, project.display);
    let database = nova_core::RpgDatabase::from_ron(content::DATABASE.unwrap_or("(version: 1)"))
        .map_err(|error| JsError::new(&error.to_string()))?;
    let (database, state) = super::rpg_runtime::database_state(database);
    runtime_app(scene, content::SCENE_DIR.into())
        .insert_resource(GameInputMap(project.input_map.unwrap_or_default()))
        .insert_resource(super::mechanics::ProjectMechanics {
            project_root: None,
            definitions: project.mechanics,
        })
        .insert_resource(database)
        .insert_resource(state)
        .insert_resource(textures)
        .insert_resource(audio)
        .register_asset_source(
            IMPORTED_SOURCE,
            AssetSource::build().with_reader(AssetSource::get_default_reader("assets".into())),
        )
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: content::SCENE_DIR.into(),
                    meta_check: AssetMetaCheck::Never,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title,
                        resolution: resolution.into(),
                        canvas: Some("#nova-game".into()),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(nova_runtime::model3d::ModelPlugin)
        .run();
    Ok(())
}

fn imported_path(id: &AssetId, expected: AssetKind) -> Result<AssetPath<'static>, String> {
    let (_, path, kind) = content::IMPORTED
        .iter()
        .find(|(name, _, _)| *name == id.as_str())
        .ok_or_else(|| format!("references missing asset {id}"))?;
    if *kind != expected {
        return Err(format!("references asset {id} with the wrong kind"));
    }
    Ok(url_path(path).with_source(IMPORTED_SOURCE))
}

pub(super) fn url_path(path: &str) -> AssetPath<'static> {
    use std::fmt::Write;

    let mut url = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-' | b'~') {
            url.push(char::from(byte));
        } else {
            write!(url, "%{byte:02X}").unwrap();
        }
    }
    AssetPath::from_path_buf(url.into())
}
