use crate::{
    at, encode_manifest, runtime, write_bundle, write_file, ExportError, ValidatedProject, ASSETS,
    EXPORT_MANIFEST, VERSION,
};
use nova_assets::AssetKind;
use nova_core::Scene;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt::Write, path::Path};

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WasmExportManifest {
    pub version: u32,
    pub name: String,
    pub platform: String,
    pub target: String,
    pub entry_scene: String,
    pub assets_dir: String,
    pub launcher: String,
}

/// Generates a standalone web build project without invoking Cargo or wasm-bindgen.
/// The output directory must not already exist.
pub fn export_wasm(
    project_manifest: &Path,
    output: &Path,
) -> Result<WasmExportManifest, ExportError> {
    let project = ValidatedProject::load(project_manifest, Some("web"))?;
    let output = project.bundle_path(output)?;
    let content = web_content(&project)?;
    let web = web_runtime()?;
    let build_script = include_str!("../templates/wasm/build.sh").replace("\r\n", "\n");
    let manifest = WasmExportManifest {
        version: VERSION,
        name: project.manifest.name.clone(),
        platform: "wasm".into(),
        target: "wasm32-unknown-unknown".into(),
        entry_scene: project.manifest.entry_scene.clone(),
        assets_dir: ASSETS.into(),
        launcher: "index.html".into(),
    };
    let encoded = encode_manifest(&manifest)?;
    write_bundle(&output, || {
        project.write_content(&output)?;
        let build = output.join("build");
        runtime::snapshot(&build)?;
        for (relative, contents) in [
            (
                "build/Cargo.toml",
                include_str!("../templates/wasm/workspace.toml"),
            ),
            ("build/crates/nova_runtime/Cargo.toml", runtime::MANIFEST),
            (
                "build/crates/nova_runtime/src/main.rs",
                runtime::MAIN_SOURCE,
            ),
            ("build/crates/nova_runtime/src/web.rs", &web),
            ("build/crates/nova_runtime/src/web_content.rs", &content),
            ("index.html", include_str!("../templates/wasm/index.html")),
            (
                "bootstrap.js",
                include_str!("../templates/wasm/bootstrap.js"),
            ),
            ("build.sh", &build_script),
            ("README.md", include_str!("../templates/wasm/README.md")),
            (EXPORT_MANIFEST, &encoded),
        ] {
            write_file(&output, relative, contents)?;
        }
        Ok(())
    })?;
    Ok(manifest)
}

fn web_runtime() -> Result<String, ExportError> {
    let source = include_str!("../../nova_runtime/src/web.rs");
    let hook = "    runtime_app(scene, content::SCENE_DIR.into())";
    if source.matches(hook).count() != 1 {
        return Err(ExportError(
            "web input map hook no longer matches nova_runtime".into(),
        ));
    }
    Ok(source.replacen(
        hook,
        r#"    let project = nova_core::Project::from_ron(content::PROJECT)
        .map_err(|error| JsError::new(&error.to_string()))?;
    runtime_app(scene, content::SCENE_DIR.into())
        .insert_resource(super::input::GameInputMap(project.input_map.unwrap_or_default()))
        .insert_resource(super::mechanics::ProjectMechanics {
            project_root: None,
            definitions: project.mechanics,
        })"#,
        1,
    ))
}

fn web_content(project: &ValidatedProject) -> Result<String, ExportError> {
    let entry = &project.manifest.entry_scene;
    let directory = entry.rsplit_once('/').expect("validated scene path").0;
    let path = project.root.join(entry);
    let scene = at(&path, Scene::load(&path))?;
    let mut scripts: BTreeSet<String> = scene
        .entities()
        .iter()
        .filter_map(|entity| {
            scene
                .entity_script(entity)
                .map(|script| format!("{directory}/{}", script.path))
        })
        .collect();
    scripts.extend(crate::mechanics::collect_wasm_mechanic_scripts(
        &project.root,
        directory,
        &scene,
        &project.manifest.mechanics,
    ));
    let mut source = format!(
        "pub(super) const SCENE: &str = include_str!({:?});\npub(super) const SCENE_DIR: &str = {directory:?};\npub(super) const SCRIPTS: &[(&str, &str)] = &[\n",
        format!("../../../../{entry}"),
    );
    for relative in scripts {
        writeln!(
            source,
            "    ({relative:?}, include_str!({:?})),",
            format!("../../../../{relative}")
        )
        .unwrap();
    }
    source.push_str("];\npub(super) const IMPORTED: &[(&str, &str, AssetKind)] = &[\n");
    for record in project.registry.records() {
        let kind = match record.kind {
            AssetKind::Texture2d => "Texture2d",
            AssetKind::Audio => "Audio",
        };
        writeln!(
            source,
            "    ({:?}, {:?}, AssetKind::{kind}),",
            record.id.as_str(),
            record.relative_path,
        )
        .unwrap();
    }
    source.push_str("];\n");
    source
        .push_str("pub(super) const PROJECT: &str = include_str!(\"../../../../project.ron\");\n");
    for (name, path) in [
        ("DATABASE", nova_core::DATABASE_FILE_NAME),
        ("TILEMAP", "tilemap.ron"),
    ] {
        let value = if project.root.join(path).is_file() {
            format!("Some(include_str!({:?}))", format!("../../../../{path}"))
        } else {
            "None".into()
        };
        writeln!(source, "pub(super) const {name}: Option<&str> = {value};").unwrap();
    }
    Ok(source)
}
