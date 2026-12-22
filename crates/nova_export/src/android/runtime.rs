use super::{write_file, AndroidExportManifest};
use crate::{ExportError, ValidatedProject, ASSETS, EXPORT_MANIFEST, PROJECT_MANIFEST};
use std::path::Path;

pub(super) fn packaged_files(project: &ValidatedProject) -> Result<Vec<String>, ExportError> {
    let mut files = vec![EXPORT_MANIFEST.into(), PROJECT_MANIFEST.into()];
    let assets = project
        .asset_files
        .files
        .iter()
        .map(|file| Path::new(ASSETS).join(file));
    for file in project.files.files.iter().cloned().chain(assets) {
        let parts = file
            .iter()
            .map(|part| part.to_str().filter(|part| !part.contains('\\')))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                ExportError(format!(
                    "{}: Android asset paths must be UTF-8 and cannot contain backslashes",
                    file.display()
                ))
            })?;
        files.push(parts.join("/"));
    }
    files.sort_unstable();
    Ok(files)
}

pub(super) fn write(
    output: &Path,
    manifest: &AndroidExportManifest,
    files: &[String],
) -> Result<(), ExportError> {
    let reader = "AssetSource::build().with_reader(AssetSource::get_default_reader(root.into()))";
    let plugins = "        .add_plugins(\n            DefaultPlugins";
    let runtime = crate::runtime::MAIN_SOURCE.replace("\r\n", "\n");
    if runtime.matches(reader).count() != 1 || runtime.matches(plugins).count() != 1 {
        return Err(ExportError(
            "Android asset reader hooks no longer match nova_runtime".into(),
        ));
    }
    let runtime = runtime
        .replacen(reader, "android::file_source(AssetSource::build(), root)", 1)
        .replacen(
            plugins,
            "        .register_asset_source(None::<&str>, android::file_source(AssetSource::build(), &file_path))\n        .add_plugins(\n            DefaultPlugins",
            1,
        );
    let runtime =
        format!("extern crate self as nova_runtime;\npub mod model3d;\npub mod rpg;\nmod android;\n{runtime}");
    let content = format!(
        "const ENTRY_SCENE: &str = {:?};\nconst ASSETS_DIR: &str = {:?};\nconst FILES: &[&str] = &{files:#?};\n",
        manifest.entry_scene, manifest.assets_dir,
    );

    crate::runtime::snapshot(output)?;

    let runtime_cargo = format!(
        "{}\n[lib]\npath = \"src/lib.rs\"\ncrate-type = [\"cdylib\"]\n",
        crate::runtime::MANIFEST,
    );
    for (relative, contents) in [
        (
            "Cargo.toml",
            include_str!("../../templates/android/workspace.toml"),
        ),
        ("crates/nova_runtime/Cargo.toml", &runtime_cargo),
        ("crates/nova_runtime/src/lib.rs", &runtime),
        (
            "crates/nova_runtime/src/android.rs",
            include_str!("../../templates/android/runtime.rs"),
        ),
        ("crates/nova_runtime/src/packaged.rs", &content),
    ] {
        write_file(output, relative, contents)?;
    }
    Ok(())
}
