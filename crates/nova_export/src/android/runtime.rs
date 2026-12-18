use super::{write_file, AndroidExportManifest};
use crate::{ExportError, ProjectFiles, EXPORT_MANIFEST};
use std::path::Path;

const RUNTIME_MAIN: &str = include_str!("../../../nova_runtime/src/main.rs");

pub(super) fn packaged_files(project: &ProjectFiles) -> Result<Vec<String>, ExportError> {
    let mut files = vec![EXPORT_MANIFEST.into()];
    for file in &project.files {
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
    let runtime = RUNTIME_MAIN.replace("\r\n", "\n");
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
    let runtime = format!("mod android;\n{runtime}");
    let content = format!(
        "const ENTRY_SCENE: &str = {:?};\nconst ASSETS_DIR: &str = {:?};\nconst FILES: &[&str] = &{files:#?};\n",
        manifest.entry_scene, manifest.assets_dir,
    );

    macro_rules! snapshot {
        ($($relative:literal),+ $(,)?) => {
            $(write_file(output, $relative, include_str!(concat!("../../../../", $relative)))?;)+
        };
    }
    snapshot!(
        "Cargo.lock",
        "rust-toolchain.toml",
        "assets/scenes/sample.ron",
        "crates/nova_assets/Cargo.toml",
        "crates/nova_assets/src/error.rs",
        "crates/nova_assets/src/format.rs",
        "crates/nova_assets/src/lib.rs",
        "crates/nova_assets/src/registry.rs",
        "crates/nova_core/Cargo.toml",
        "crates/nova_core/src/input.rs",
        "crates/nova_core/src/lib.rs",
        "crates/nova_core/src/scene.rs",
        "crates/nova_scripting/Cargo.toml",
        "crates/nova_scripting/src/lib.rs",
        "crates/nova_scripting/src/visual.rs",
        "crates/nova_scripting/src/visual/compiler.rs",
        "crates/nova_runtime/src/animation.rs",
        "crates/nova_runtime/src/audio.rs",
        "crates/nova_runtime/src/input.rs",
        "crates/nova_runtime/src/physics.rs",
        "crates/nova_runtime/src/scripting.rs",
    );

    let runtime_cargo = concat!(
        include_str!("../../../nova_runtime/Cargo.toml"),
        "\n[lib]\npath = \"src/lib.rs\"\ncrate-type = [\"cdylib\"]\n",
    );
    for (relative, contents) in [
        (
            "Cargo.toml",
            include_str!("../../templates/android/workspace.toml"),
        ),
        ("crates/nova_runtime/Cargo.toml", runtime_cargo),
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
