use crate::{
    at, bundle_path, encode_manifest, runtime, write_bundle, write_file, ExportError,
    ValidatedProject, ASSETS, EXPORT_MANIFEST, VERSION,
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
    let output = bundle_path(output, &project.root)?;
    let content = web_content(&project)?;
    let build_script = include_str!("../templates/wasm/build.sh").replace("\r\n", "\n");
    let manifest = WasmExportManifest {
        version: VERSION,
        name: project.manifest.name,
        platform: "wasm".into(),
        target: "wasm32-unknown-unknown".into(),
        entry_scene: project.manifest.entry_scene,
        assets_dir: ASSETS.into(),
        launcher: "index.html".into(),
    };
    let encoded = encode_manifest(&manifest)?;
    write_bundle(&output, || {
        project.files.copy_to(&project.root, &output)?;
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
            (
                "build/crates/nova_runtime/src/web.rs",
                include_str!("../../nova_runtime/src/web.rs"),
            ),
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

fn web_content(project: &ValidatedProject) -> Result<String, ExportError> {
    let entry = &project.manifest.entry_scene;
    let directory = entry.rsplit_once('/').expect("validated scene path").0;
    let path = project.root.join(entry);
    let scene = at(&path, Scene::load(&path))?;
    let scripts: BTreeSet<_> = scene
        .entities()
        .iter()
        .filter_map(|entity| entity.script.as_ref().map(|script| script.path.as_str()))
        .collect();
    let mut source = format!(
        "pub(super) const SCENE: &str = include_str!({:?});\npub(super) const SCENE_DIR: &str = {directory:?};\npub(super) const SCRIPTS: &[(&str, &str)] = &[\n",
        format!("../../../../{entry}"),
    );
    for script in scripts {
        let relative = format!("{directory}/{script}");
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
    Ok(source)
}
