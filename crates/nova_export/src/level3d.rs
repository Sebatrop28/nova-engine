use crate::{at, ExportError};
use nova_core::{AnimationSource3d, Level3d, Scene};
use std::{collections::HashMap, path::Path};

pub(super) fn validate_level_3d(path: &Path, level: Option<&Level3d>) -> Result<(), ExportError> {
    if let Some(level) = level {
        at(
            path,
            level
                .validate()
                .map_err(nova_core::SceneError::InvalidLevel3d),
        )?;
    }
    Ok(())
}

pub(super) fn validate_models(
    path: &Path,
    scene: &Scene,
    assets: &Path,
) -> Result<(), ExportError> {
    let mut models = HashMap::new();
    let mut external = HashMap::new();
    let level = scene.level_3d.as_ref();
    let characters = || {
        level
            .into_iter()
            .flat_map(Level3d::characters)
            .map(|character| (character.model.as_ref(), &character.animations))
            .chain(
                scene
                    .characters_3d
                    .values()
                    .map(|template| (template.model.as_ref(), &template.animations)),
            )
    };
    let props = level.into_iter().flat_map(|level| &level.objects);
    for model in props
        .filter_map(|object| object.model.as_ref())
        .chain(characters().filter_map(|(model, _)| model))
    {
        if !models.contains_key(model) {
            let info = at(path, model.inspect(assets))?;
            models.insert(model, info.clips);
        }
    }
    for (model, animations) in characters() {
        for (action, animation) in animations {
            let (asset, index, clips) = match &animation.source {
                AnimationSource3d::Preset(_) => continue,
                AnimationSource3d::EmbeddedClip(index) => {
                    let asset = model.ok_or_else(|| {
                        ExportError(format!(
                            "{}: character {action:?} needs a model for an embedded clip",
                            path.display()
                        ))
                    })?;
                    (asset, *index, &models[asset])
                }
                AnimationSource3d::ExternalClip { asset, clip } => {
                    if !external.contains_key(asset) {
                        external.insert(asset, at(path, asset.inspect_animation(assets))?.clips);
                    }
                    (asset, *clip, &external[asset])
                }
            };
            if !clips.contains_key(&index) {
                return Err(ExportError(format!(
                    "{}: character {action:?} refers to missing clip {index} in {}",
                    path.display(),
                    asset.path
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{export_android, export_wasm, AndroidExportConfig, PROJECT_MANIFEST};
    use nova_core::{
        model3d::import_animation, Character3d, CharacterAction3d, CharacterRole3d,
        CharacterTemplate3d, ModelAsset3d, Object3d, Shape3d, SkyPreset3d,
    };

    const SCENE_PATH: &str = "scenes/level.ron";

    fn project(root: &Path, scene: &str) -> std::path::PathBuf {
        let manifest = root.join(PROJECT_MANIFEST);
        crate::write_file(
            root,
            PROJECT_MANIFEST,
            r#"(
            version: 1, name: "3D stage", entry_scene: "scenes/level.ron",
        )"#,
        )
        .unwrap();
        crate::write_file(root, SCENE_PATH, scene).unwrap();
        manifest
    }

    #[test]
    fn bundles_preserve_3d_scenes_and_runtime_modules() {
        let temp = tempfile::tempdir().unwrap();
        let mut scene = Scene::new("3D stage");
        let level = scene.level_3d.insert(Level3d::default());
        level.lighting = SkyPreset3d::Sunset.settings();
        level.objects.push(Object3d {
            shape: Shape3d::Prism,
            ..Object3d::default()
        });
        let project = project(temp.path(), &scene.to_ron().unwrap());

        let android = temp.path().join("android");
        export_android(
            &project,
            &AndroidExportConfig {
                application_id: "com.example.level".into(),
                app_name: "3D stage".into(),
                version_code: 1,
                version_name: "1.0".into(),
                min_sdk: 24,
                target_sdk: 35,
            },
            &android,
        )
        .unwrap();
        assert_eq!(
            Scene::load(android.join("src/main/assets").join(SCENE_PATH)).unwrap(),
            scene
        );

        let web = temp.path().join("web");
        export_wasm(&project, &web).unwrap();
        assert_eq!(Scene::load(web.join(SCENE_PATH)).unwrap(), scene);

        for build in [android, web.join("build")] {
            for name in ["nova_core", "nova_runtime"] {
                assert!(build
                    .join(format!("crates/{name}/src/level3d.rs"))
                    .is_file());
            }
        }
    }

    #[test]
    fn invalid_3d_scene_is_rejected_before_bundling() {
        let temp = tempfile::tempdir().unwrap();
        let project = project(
            temp.path(),
            r#"(
            version: 2, name: "Invalid level", next_entity_id: 1, entities: [],
            level_3d: Some((terrain: (size: (0.0, 16.0)))),
        )"#,
        );
        let output = temp.path().join("web");
        let error = export_wasm(&project, &output).unwrap_err().to_string();
        assert!(error.contains("level.ron"));
        assert!(error.contains("invalid 3D level: terrain"));
        assert!(!output.exists());
    }

    #[test]
    fn bundles_existing_models_and_rejects_missing_models() {
        let temp = tempfile::tempdir().unwrap();
        let mut scene = Scene::new("3D stage");
        let relative = "models/prop.obj";
        let stage = scene.level_3d.insert(Level3d::default());
        stage.objects.push(Object3d {
            model: Some(ModelAsset3d {
                path: relative.into(),
            }),
            ..Object3d::default()
        });
        let project = project(temp.path(), &scene.to_ron().unwrap());
        let output = temp.path().join("web");
        let error = export_wasm(&project, &output).unwrap_err().to_string();
        assert!(error.contains("model file not found"));
        assert!(!output.exists());
        let source = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        crate::write_file(&temp.path().join("assets"), relative, source).unwrap();
        export_wasm(&project, &output).unwrap();
        assert_eq!(
            std::fs::read_to_string(output.join("assets").join(relative)).unwrap(),
            source
        );
    }

    #[test]
    fn bundles_custom_animation_and_its_buffer_and_checks_template_clips() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let timeline = [0.0_f32, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        std::fs::write(root.join("motion.bin"), &timeline).unwrap();
        crate::write_file(root, "wave.gltf", r#"{
            "asset": {"version": "2.0"},
            "buffers": [{"byteLength": 32, "uri": "motion.bin"}],
            "bufferViews": [{"buffer": 0, "byteLength": 8}, {"buffer": 0, "byteOffset": 8, "byteLength": 24}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0], "max": [1]},
                {"bufferView": 1, "componentType": 5126, "count": 2, "type": "VEC3"}
            ],
            "nodes": [{"name": "Character"}],
            "animations": [{"name": "Wave", "samplers": [{"input": 0, "output": 1}], "channels": [
                {"sampler": 0, "target": {"node": 0, "path": "translation"}}
            ]}]
        }"#).unwrap();
        let (asset, info) =
            import_animation(&root.join("assets"), &root.join("wave.gltf")).unwrap();
        assert_eq!(info.clips[&0].as_deref(), Some("Wave"));
        let mut scene = Scene::new("Characters");
        let mut template = CharacterTemplate3d::from_character(&Character3d::mannequin(
            "Guide",
            CharacterRole3d::Npc,
        ));
        let level = scene.level_3d.insert(Level3d::default());
        level
            .npcs
            .push(template.to_character("guide", [2.0, 0.0, 0.0]));
        template
            .animations
            .get_mut(&CharacterAction3d::Wave)
            .unwrap()
            .source = AnimationSource3d::ExternalClip {
            asset: asset.clone(),
            clip: 0,
        };
        scene.characters_3d.insert("guide".into(), template);
        let manifest = project(root, &scene.to_ron().unwrap());

        let web = root.join("web");
        export_wasm(&manifest, &web).unwrap();
        let animation_path = web.join("assets").join(&asset.path);
        assert!(animation_path.is_file());
        assert_eq!(
            std::fs::read(animation_path.with_file_name("motion.bin")).unwrap(),
            timeline
        );
        assert_eq!(Scene::load(web.join(SCENE_PATH)).unwrap(), scene);

        let android = root.join("android");
        export_android(
            &manifest,
            &AndroidExportConfig {
                application_id: "com.example.characters".into(),
                app_name: "Characters".into(),
                version_code: 1,
                version_name: "1.0".into(),
                min_sdk: 24,
                target_sdk: 35,
            },
            &android,
        )
        .unwrap();
        assert!(android
            .join("src/main/assets/assets")
            .join(&asset.path)
            .is_file());

        scene
            .characters_3d
            .get_mut("guide")
            .unwrap()
            .animations
            .get_mut(&CharacterAction3d::Wave)
            .unwrap()
            .source = AnimationSource3d::ExternalClip { asset, clip: 99 };
        let output = root.join("invalid");
        crate::write_file(root, SCENE_PATH, &scene.to_ron().unwrap()).unwrap();
        assert!(export_wasm(&manifest, &output)
            .unwrap_err()
            .to_string()
            .contains("missing clip 99"));
        assert!(!output.exists());
    }

    #[test]
    fn optional_level_validation_accepts_2d_and_rejects_invalid_in_memory_level() {
        let path = Path::new(SCENE_PATH);
        validate_level_3d(path, None).unwrap();
        let mut level = Level3d::default();
        level.terrain.grid_spacing = 0.0;
        let error = validate_level_3d(path, Some(&level))
            .unwrap_err()
            .to_string();
        assert!(error.contains("grid spacing"));
    }
}
