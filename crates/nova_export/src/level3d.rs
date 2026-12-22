use crate::{at, ExportError};
use nova_core::Level3d;
use std::path::Path;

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
    level: Option<&Level3d>,
    assets: &Path,
) -> Result<(), ExportError> {
    let Some(level) = level else { return Ok(()) };
    let mut models = std::collections::HashMap::new();
    for model in level.models() {
        if !models.contains_key(model) {
            let info = at(path, model.inspect(assets))?;
            models.insert(model, info.clips);
        }
    }
    if let Some(character) = &level.character {
        for (action, animation) in &character.animations {
            if !models[&character.model].contains_key(&animation.clip) {
                return Err(ExportError(format!(
                    "{}: character {action:?} refers to missing clip {} in {}",
                    path.display(),
                    animation.clip,
                    character.model.path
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
    use nova_core::{ModelAsset3d, Object3d, Scene, Shape3d, SkyPreset3d};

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
