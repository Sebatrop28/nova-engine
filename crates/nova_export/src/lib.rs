//! Validate NOVA projects and package them for desktop, Android, or web without
//! linking the runtime.

mod android;
mod level3d;
mod mechanics;
mod runtime;
mod wasm;

pub use android::{export_android, AndroidExportConfig, AndroidExportManifest};
pub use wasm::{export_wasm, WasmExportManifest};

use nova_assets::{is_legacy_texture_path, AssetId, AssetKind, AssetRegistry};
use nova_core::{DisplaySettings, InputMap, MechanicDef, Scene, Script};
use nova_scripting::visual::RpgVisualScriptGraph;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fmt,
    fs::{self, Metadata},
    io,
    path::{Path, PathBuf},
    process::Command,
};

const VERSION: u32 = 1;
const SCENES: &str = "scenes";
const ASSETS: &str = "assets";
const SCRIPTS: &str = "scripts";
const MECHANICS: &str = "mechanics";
const EXPORT_MANIFEST: &str = "export.ron";
const PROJECT_MANIFEST: &str = "project.ron";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectManifest {
    pub version: u32,
    pub name: String,
    pub entry_scene: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "manifest_path"
    )]
    pub asset_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_map: Option<InputMap>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanics: Vec<MechanicDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<DisplaySettings>,
}

mod manifest_path {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<String>, D::Error> {
        String::deserialize(deserializer).map(Some)
    }

    pub(super) fn serialize<S: Serializer>(
        path: &Option<String>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match path {
            Some(path) => path.serialize(serializer),
            None => serializer.serialize_none(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ExportManifest {
    pub version: u32,
    pub name: String,
    pub platform: String,
    pub architecture: String,
    pub runtime: String,
    pub launcher: String,
    pub entry_scene: String,
    pub assets_dir: String,
}

#[derive(Debug)]
pub struct ExportError(String);

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ExportError {}

/// Exports for the current Linux or Windows host using a trusted, runnable
/// `nova_runtime` binary. The output directory must not already exist.
/// Returns only after the copied runtime has loaded the bundle headlessly.
pub fn export(
    project_manifest: &Path,
    runtime: &Path,
    output: &Path,
) -> Result<ExportManifest, ExportError> {
    let (runtime_name, launcher) = match std::env::consts::OS {
        "linux" => ("nova_runtime", "launch.sh"),
        "windows" => ("nova_runtime.exe", "launch.cmd"),
        other => {
            return Err(ExportError(format!(
                "unsupported desktop platform: {other}"
            )))
        }
    };
    let project = ValidatedProject::load(project_manifest, None)?;
    require_file(runtime, "runtime binary")?;

    let output = project.bundle_path(output)?;
    let manifest = ExportManifest {
        version: VERSION,
        name: project.manifest.name.clone(),
        platform: std::env::consts::OS.into(),
        architecture: std::env::consts::ARCH.into(),
        runtime: runtime_name.into(),
        launcher: launcher.into(),
        entry_scene: project.manifest.entry_scene.clone(),
        assets_dir: ASSETS.into(),
    };
    let encoded = encode_manifest(&manifest)?;
    write_bundle(&output, || {
        project.write_content(&output)?;
        let executable = output.join(runtime_name);
        at(&executable, fs::copy(runtime, &executable))?;
        let manifest_path = output.join(EXPORT_MANIFEST);
        at(&manifest_path, fs::write(&manifest_path, encoded))?;
        write_launcher(&output, &manifest)?;
        verify(&output, &manifest)
    })?;
    Ok(manifest)
}

struct ValidatedProject {
    root: PathBuf,
    asset_root: PathBuf,
    manifest: ProjectManifest,
    files: ProjectFiles,
    asset_files: ProjectFiles,
    registry: AssetRegistry,
}

impl ValidatedProject {
    fn load(project_manifest: &Path, packaged_target: Option<&str>) -> Result<Self, ExportError> {
        require_file(project_manifest, "project manifest")?;
        let project_path = at(project_manifest, fs::canonicalize(project_manifest))?;
        let root = project_path.parent().expect("manifest is a file");
        let source = at(&project_path, fs::read_to_string(&project_path))?;
        let project: ProjectManifest = at(&project_path, ron::from_str(&source))?;
        validate_manifest(&project).map_err(|error| {
            ExportError(format!(
                "project manifest {}: {error}",
                project_path.display()
            ))
        })?;
        let entry = root.join(&project.entry_scene);
        let mut files = ProjectFiles::default();
        files.collect(root, Path::new(SCENES))?;
        if metadata_if_present(&root.join(SCRIPTS))?.is_some() {
            files.collect(root, Path::new(SCRIPTS))?;
        }
        if metadata_if_present(&root.join(MECHANICS))?.is_some() {
            files.collect(root, Path::new(MECHANICS))?;
        }
        for name in [nova_core::DATABASE_FILE_NAME, "tilemap.ron"] {
            let path = root.join(name);
            if let Some(metadata) = metadata_if_present(&path)? {
                if !metadata.is_file() {
                    return Err(ExportError(format!(
                        "{}: expected a regular file",
                        path.display()
                    )));
                }
                if name == nova_core::DATABASE_FILE_NAME {
                    at(&path, nova_core::RpgDatabase::load(&path))?;
                } else {
                    at(
                        &path,
                        nova_core::Tilemap::from_ron(&at(&path, fs::read_to_string(&path))?),
                    )?;
                }
                files.files.push(PathBuf::from(name));
            }
        }
        require_file(&entry, "entry scene")?;
        let asset_root = match &project.asset_root {
            Some(relative) => resolve_asset_root(root, relative)?,
            None => root.join(ASSETS),
        };
        let mut asset_files = ProjectFiles::default();
        let registry =
            if project.asset_root.is_some() || metadata_if_present(&asset_root)?.is_some() {
                asset_files.collect(&asset_root, Path::new(""))?;
                at(&asset_root, AssetRegistry::load_imported_dir(&asset_root))?
            } else {
                asset_files.directories.push(PathBuf::new());
                AssetRegistry::default()
            };
        let mut copied_files: HashSet<PathBuf> =
            files.files.iter().map(|path| root.join(path)).collect();
        if asset_root == root.join(ASSETS) {
            copied_files.extend(asset_files.files.iter().map(|path| asset_root.join(path)));
        }
        let packaged = packaged_target.map(|target| PackagedPaths {
            files: files
                .files
                .iter()
                .map(|path| root.join(path))
                .chain(asset_files.files.iter().map(|path| asset_root.join(path)))
                .collect(),
            target,
        });
        if let Some(paths) = &packaged {
            paths.require_exact_path(&entry, "entry scene")?;
        }
        mechanics::validate_project_mechanics(
            root,
            &project.mechanics,
            &copied_files,
            packaged.as_ref(),
        )?;
        for relative in files.files.iter().filter(|path| is_scene(path)) {
            validate_scene(
                &root.join(relative),
                root,
                &asset_root,
                &registry,
                &project.mechanics,
                &copied_files,
                packaged.as_ref(),
            )?;
        }
        Ok(Self {
            root: root.to_owned(),
            asset_root,
            manifest: project,
            files,
            asset_files,
            registry,
        })
    }

    fn bundle_path(&self, output: &Path) -> Result<PathBuf, ExportError> {
        let output = output_path(output)?;
        for directory in [
            self.root.join(SCENES),
            self.root.join(SCRIPTS),
            self.root.join(MECHANICS),
            self.root.join(ASSETS),
            self.asset_root.clone(),
        ] {
            if output.starts_with(&directory) {
                return Err(ExportError(format!(
                    "output directory {} cannot be inside project {}/",
                    output.display(),
                    directory
                        .strip_prefix(&self.root)
                        .unwrap_or(&directory)
                        .display(),
                )));
            }
        }
        Ok(output)
    }

    fn write_content(&self, output: &Path) -> Result<(), ExportError> {
        self.files.copy_to(&self.root, output)?;
        self.asset_files
            .copy_to(&self.asset_root, &output.join(ASSETS))?;
        let manifest = ProjectManifest {
            version: self.manifest.version,
            name: self.manifest.name.clone(),
            entry_scene: self.manifest.entry_scene.clone(),
            asset_root: self.manifest.asset_root.as_ref().map(|_| ASSETS.into()),
            input_map: self.manifest.input_map.clone(),
            mechanics: self.manifest.mechanics.clone(),
            display: self.manifest.display,
        };
        write_file(output, PROJECT_MANIFEST, &encode_manifest(&manifest)?)
    }
}

struct PackagedPaths<'a> {
    files: HashSet<PathBuf>,
    target: &'a str,
}

impl PackagedPaths<'_> {
    fn require_exact_path(&self, path: &Path, context: &str) -> Result<(), ExportError> {
        if self.files.contains(path) {
            Ok(())
        } else {
            Err(ExportError(format!(
                "{context}: {} does not match a packaged path exactly ({} paths are case-sensitive)",
                path.display(),
                self.target,
            )))
        }
    }
}

fn encode_manifest(manifest: &impl Serialize) -> Result<String, ExportError> {
    ron::ser::to_string_pretty(manifest, ron::ser::PrettyConfig::default())
        .map_err(|error| ExportError(format!("could not encode export manifest: {error}")))
}

fn write_file(output: &Path, relative: &str, contents: &str) -> Result<(), ExportError> {
    let path = output.join(relative);
    let parent = path.parent().expect("file has a parent");
    at(parent, fs::create_dir_all(parent))?;
    at(&path, fs::write(&path, contents))
}

fn write_bundle(
    output: &Path,
    write: impl FnOnce() -> Result<(), ExportError>,
) -> Result<(), ExportError> {
    at(output, fs::create_dir(output))?;
    if let Err(error) = write() {
        return match fs::remove_dir_all(output) {
            Ok(()) => Err(error),
            Err(cleanup) => Err(ExportError(format!(
                "{error}; could not remove incomplete bundle {}: {cleanup}",
                output.display()
            ))),
        };
    }
    Ok(())
}

fn validate_manifest(project: &ProjectManifest) -> Result<(), ExportError> {
    if project.version != VERSION {
        return Err(ExportError(format!(
            "unsupported version {}; expected {VERSION}",
            project.version
        )));
    }
    if project.name.trim().is_empty() {
        return Err(ExportError("project name cannot be blank".into()));
    }
    let entry = &project.entry_scene;
    if !relative_path(entry)
        || !entry.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-' | b' ')
        })
        || !is_scene(Path::new(entry))
    {
        return Err(ExportError(format!(
            "invalid entry scene {entry:?}: expected a .ron scene under scenes/ with a portable ASCII path"
        )));
    }
    if let Some(root) = &project.asset_root {
        if !relative_path(root) || root.split('/').any(|part| part.ends_with(['.', ' '])) {
            return Err(ExportError(format!(
                "invalid asset_root {root:?}: expected a project-relative directory path"
            )));
        }
    }
    Ok(())
}

fn resolve_asset_root(root: &Path, relative: &str) -> Result<PathBuf, ExportError> {
    let mut path = root.to_owned();
    for part in relative.split('/') {
        path.push(part);
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| ExportError(format!("asset_root {}: {error}", path.display())))?;
        if !metadata.is_dir() {
            return Err(ExportError(format!(
                "asset_root {}: expected a directory, not a symlink or file",
                path.display()
            )));
        }
    }
    let resolved = at(&path, fs::canonicalize(&path))?;
    if !resolved.starts_with(root) {
        return Err(ExportError(format!(
            "asset_root {}: must stay inside the project directory",
            path.display()
        )));
    }
    Ok(resolved)
}

fn relative_path(path: &str) -> bool {
    !path.contains(['\\', ':', '\0'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn is_scene(path: &Path) -> bool {
    path.starts_with(SCENES)
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name.ends_with(".ron")
                    && !name.ends_with(".meta.ron")
                    && !name.to_ascii_lowercase().ends_with(".vscript.ron")
            })
}

fn validate_scene(
    path: &Path,
    project_root: &Path,
    assets: &Path,
    registry: &AssetRegistry,
    project_mechanics: &[MechanicDef],
    copied_files: &HashSet<PathBuf>,
    packaged: Option<&PackagedPaths<'_>>,
) -> Result<(), ExportError> {
    let scene = at(path, Scene::load(path))?;
    mechanics::validate_scene_mechanics(
        path,
        project_root,
        &scene,
        project_mechanics,
        copied_files,
        packaged,
    )?;
    level3d::validate_level_3d(path, scene.level_3d.as_ref())?;
    level3d::validate_models(path, &scene, assets)?;
    let directory = path.parent().expect("scene has a parent");
    if let Some(background) = scene
        .stage
        .as_ref()
        .and_then(|stage| stage.background.as_ref())
    {
        let context = format!("scene {}, stage background", path.display());
        match background {
            nova_core::StageBackground::Asset(id) => {
                validate_imported_asset(
                    registry,
                    assets,
                    packaged,
                    id,
                    AssetKind::Texture2d,
                    &context,
                )?;
            }
            nova_core::StageBackground::Path(relative) => {
                let texture = at(
                    directory,
                    nova_assets::resolve_legacy_texture_path(directory, relative),
                )?;
                require_file(&texture, &context)?;
                nova_assets::validate_png(&texture)
                    .map_err(|error| ExportError(format!("{context}: expected a PNG: {error}")))?;
                if let Some(paths) = packaged {
                    paths.require_exact_path(&texture, &context)?;
                }
            }
        }
    }
    for set in scene.tilemap.iter().flat_map(|map| &map.tilesets) {
        let context = format!("scene {}, tileset {}", path.display(), set.id);
        if let Some(id) = &set.asset_id {
            validate_imported_asset(
                registry,
                assets,
                packaged,
                id,
                AssetKind::Texture2d,
                &context,
            )?;
        } else if let Some(relative) = &set.asset_path {
            if !is_legacy_texture_path(relative)
                || (packaged.is_some() && relative.contains(['\\', ':']))
            {
                return Err(ExportError(format!(
                    "{context}: invalid texture path {relative:?}"
                )));
            }
            let texture = directory.join(relative);
            require_file(&texture, &context)?;
            if let Some(paths) = packaged {
                paths.require_exact_path(&texture, &context)?;
            }
        }
    }
    for entity in scene.entities() {
        if let Some(script) = scene.entity_script(entity) {
            let context = format!("scene {}, script on entity {}", path.display(), entity.id());
            let script_path = directory.join(&script.path);
            require_file(&script_path, &context)?;
            if let Some(paths) = packaged {
                paths.require_exact_path(&script_path, &context)?;
            }
            if Script::is_visual_script_path(&script.path) {
                let source = at(&script_path, fs::read_to_string(&script_path))?;
                let graph = RpgVisualScriptGraph::from_ron_draft(&source).map_err(|error| {
                    ExportError(format!(
                        "{context}: invalid visual script {}: {error}",
                        script_path.display()
                    ))
                })?;
                graph.compile_rhai().map_err(|error| {
                    ExportError(format!(
                        "{context}: could not compile visual script {}: {error}",
                        script_path.display()
                    ))
                })?;
            } else if packaged.is_some() {
                at(&script_path, fs::read_to_string(&script_path))?;
            }
        }
        if let Some(audio) = &entity.audio_source {
            let context = format!(
                "scene {}, audio source on entity {}",
                path.display(),
                entity.id()
            );
            validate_imported_asset(
                registry,
                assets,
                packaged,
                &audio.asset_id,
                AssetKind::Audio,
                &context,
            )?;
        }
        let Some(sprite) = scene.entity_sprite(entity) else {
            continue;
        };
        let context = format!("scene {}, sprite on entity {}", path.display(), entity.id());
        if let Some(id) = &sprite.asset_id {
            validate_imported_asset(
                registry,
                assets,
                packaged,
                id,
                AssetKind::Texture2d,
                &context,
            )?;
            if let Some(animation) = scene.entity_animation(entity) {
                validate_animation_bounds(registry, id, animation, &context)?;
            }
        } else if let Some(relative) = &sprite.asset_path {
            if !is_legacy_texture_path(relative)
                || (packaged.is_some() && relative.contains(['\\', ':']))
            {
                return Err(ExportError(format!(
                    "{context}: invalid texture path {relative:?}; expected a file inside the scene directory"
                )));
            }
            let texture = directory.join(relative);
            require_file(&texture, &context)?;
            if let Some(paths) = packaged {
                paths.require_exact_path(&texture, &context)?;
            }
        }
    }
    for (name, template) in &scene.characters {
        if let (Some(sprite), Some(animation)) = (&template.sprite, &template.sprite_animation) {
            if let Some(id) = &sprite.asset_id {
                let context = format!("scene {}, character {name:?}", path.display());
                validate_imported_asset(
                    registry,
                    assets,
                    packaged,
                    id,
                    AssetKind::Texture2d,
                    &context,
                )?;
                validate_animation_bounds(registry, id, animation, &context)?;
            }
        }
    }
    Ok(())
}

fn validate_animation_bounds(
    registry: &AssetRegistry,
    id: &AssetId,
    animation: &nova_core::SpriteAnimation,
    context: &str,
) -> Result<(), ExportError> {
    animation
        .validate()
        .map_err(|reason| ExportError(format!("{context}: invalid sprite animation: {reason}")))?;
    let Some(record) = registry.get(id) else {
        return Ok(());
    };
    let nova_assets::AssetMetadata::Texture2d { width, height, .. } = record.metadata else {
        return Ok(());
    };
    for (clip_name, clip) in &animation.clips {
        for &frame in &clip.frames {
            let rect = animation.frames.rect(frame).ok_or_else(|| {
                ExportError(format!(
                    "{context}: animation clip {clip_name:?} references invalid frame {frame}"
                ))
            })?;
            if rect.origin[0].saturating_add(rect.size[0]) > width
                || rect.origin[1].saturating_add(rect.size[1]) > height
            {
                return Err(ExportError(format!(
                    "{context}: animation clip {clip_name:?} frame {frame} exceeds texture bounds ({width}x{height})"
                )));
            }
        }
    }
    Ok(())
}

fn validate_imported_asset(
    registry: &AssetRegistry,
    assets: &Path,
    packaged: Option<&PackagedPaths<'_>>,
    id: &AssetId,
    expected: AssetKind,
    context: &str,
) -> Result<(), ExportError> {
    let record = registry.get(id).ok_or_else(|| {
        ExportError(format!(
            "{context}: missing asset ID {id} in {}",
            assets.display()
        ))
    })?;
    if record.kind != expected {
        let kind = match expected {
            AssetKind::Texture2d => "a texture",
            AssetKind::Audio => "an audio asset",
        };
        return Err(ExportError(format!(
            "{context}: asset ID {id} is not {kind}"
        )));
    }
    if let Some(paths) = packaged {
        let mut sidecar = assets.join(&record.relative_path).into_os_string();
        sidecar.push(".meta.ron");
        paths.require_exact_path(
            Path::new(&sidecar),
            &format!("{context}, sidecar for asset ID {id}"),
        )?;
    }
    Ok(())
}

#[derive(Default)]
struct ProjectFiles {
    directories: Vec<PathBuf>,
    files: Vec<PathBuf>,
}

impl ProjectFiles {
    fn collect(&mut self, root: &Path, relative: &Path) -> Result<(), ExportError> {
        let path = if relative.as_os_str().is_empty() {
            root.to_owned()
        } else {
            root.join(relative)
        };
        let metadata = at(&path, fs::symlink_metadata(&path))?;
        if !metadata.is_dir() {
            return Err(ExportError(format!(
                "{}: expected a directory, not a symlink or file",
                path.display()
            )));
        }
        self.directories.push(relative.into());
        for entry in at(&path, fs::read_dir(&path))? {
            let entry = at(&path, entry)?;
            let entry_path = entry.path();
            let dest = relative.join(entry.file_name());
            let kind = at(&entry_path, entry.file_type())?;
            if kind.is_dir() {
                self.collect(root, &dest)?;
            } else if kind.is_file() {
                self.files.push(dest);
            } else {
                return Err(ExportError(format!(
                    "{}: symlinks and special files are not supported in bundles",
                    entry_path.display()
                )));
            }
        }
        Ok(())
    }

    fn copy_to(&self, root: &Path, output: &Path) -> Result<(), ExportError> {
        for directory in &self.directories {
            let destination = output.join(directory);
            at(&destination, fs::create_dir(&destination))?;
        }
        for file in &self.files {
            let source = root.join(file);
            let destination = output.join(file);
            fs::copy(&source, &destination).map_err(|error| {
                ExportError(format!(
                    "copy {} to {}: {error}",
                    source.display(),
                    destination.display()
                ))
            })?;
        }
        Ok(())
    }
}

fn write_launcher(bundle: &Path, manifest: &ExportManifest) -> Result<(), ExportError> {
    let runtime = &manifest.runtime;
    let entry = &manifest.entry_scene;
    let script = if cfg!(windows) {
        let entry = entry.replace('/', "\\");
        format!(
            "@echo off\r\nsetlocal DisableDelayedExpansion\r\npushd \"%~dp0\" || exit /b 1\r\n.\\{runtime} --assets assets \"{entry}\" %*\r\nset \"code=%ERRORLEVEL%\"\r\npopd\r\nexit /b %code%\r\n"
        )
    } else {
        format!(
            "#!/bin/sh\ncd -- \"$(dirname -- \"$0\")\" || exit 1\nexec ./{runtime} --assets assets '{entry}' \"$@\"\n"
        )
    };
    let path = bundle.join(&manifest.launcher);
    at(&path, fs::write(&path, script))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        at(
            &path,
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)),
        )?;
    }
    Ok(())
}

fn verify(bundle: &Path, manifest: &ExportManifest) -> Result<(), ExportError> {
    let runtime = bundle.join(&manifest.runtime);
    let result = at(
        &runtime,
        Command::new(&runtime)
            .current_dir(bundle)
            .args([
                "--headless",
                "--assets",
                &manifest.assets_dir,
                &manifest.entry_scene,
            ])
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .output(),
    )?;
    if !result.status.success() {
        return Err(ExportError(format!(
            "headless verification failed for {} ({}): {}{}",
            runtime.display(),
            result.status,
            String::from_utf8_lossy(&result.stderr),
            String::from_utf8_lossy(&result.stdout)
        )));
    }
    Ok(())
}

fn output_path(output: &Path) -> Result<PathBuf, ExportError> {
    let absolute = at(output, std::path::absolute(output))?;
    let name = absolute
        .file_name()
        .ok_or_else(|| ExportError(format!("invalid output directory: {}", output.display())))?;
    let parent = absolute.parent().expect("absolute path has a parent");
    Ok(at(parent, fs::canonicalize(parent))?.join(name))
}

fn require_file(path: &Path, context: &str) -> Result<(), ExportError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(ExportError(format!(
            "{context}: {} is not a file",
            path.display()
        ))),
        Err(error) => Err(ExportError(format!(
            "{context}: {}: {error}",
            path.display()
        ))),
    }
}

fn metadata_if_present(path: &Path) -> Result<Option<Metadata>, ExportError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => at(path, Err(error)),
    }
}

fn at<T>(path: &Path, result: Result<T, impl fmt::Display>) -> Result<T, ExportError> {
    result.map_err(|error| ExportError(format!("{}: {error}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_dot_prefixed_legacy_texture_but_rejects_absolute_and_parent_paths() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("scene.ron");
        fs::create_dir(temp.path().join("textures")).unwrap();
        let texture = temp.path().join("textures/ship.png");
        fs::write(&texture, b"texture").unwrap();
        let mut scene = Scene::new("Legacy sprite");
        let entity = scene.spawn("Ship", None).unwrap();
        let assets = temp.path().join("assets");
        let registry = AssetRegistry::default();

        for (relative, valid) in [
            ("./textures/ship.png", true),
            ("./textures/ship.png/", false),
            #[cfg(windows)]
            (".\\textures\\ship.png\\", false),
            ("./textures/../textures/ship.png", false),
            (texture.to_str().unwrap(), false),
        ] {
            *scene.sprite_mut(entity).unwrap() = Some(nova_core::Sprite {
                asset_id: None,
                asset_path: Some(relative.into()),
                color: [1.0; 4],
                size: [1.0; 2],
            });
            scene.save(&path).unwrap();
            let result = validate_scene(
                &path,
                temp.path(),
                &assets,
                &registry,
                &[],
                &HashSet::new(),
                None,
            );
            if valid {
                result.unwrap();
            } else {
                let error = result.unwrap_err().to_string();
                assert!(error.contains("invalid texture path"), "{error}");
            }
        }
    }

    #[test]
    fn validates_script_file_relative_to_a_scene_without_sprites() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("scene.ron");
        let mut scene = Scene::new("Script only");
        let entity = scene.spawn("Actor", None).unwrap();
        let script = "scripts/actor.rhai";
        *scene.script_mut(entity).unwrap() = Some(nova_core::Script {
            path: script.into(),
        });
        scene.save(&path).unwrap();
        let assets = temp.path().join("assets");
        let registry = AssetRegistry::default();

        let error = validate_scene(
            &path,
            temp.path(),
            &assets,
            &registry,
            &[],
            &HashSet::new(),
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("scene.ron") && error.contains("script on entity"),
            "{error}"
        );
        assert!(error.contains("actor.rhai"), "{error}");

        fs::create_dir(temp.path().join("scripts")).unwrap();
        fs::write(temp.path().join(script), "fn on_start() {}").unwrap();
        validate_scene(
            &path,
            temp.path(),
            &assets,
            &registry,
            &[],
            &HashSet::new(),
            None,
        )
        .unwrap();
    }

    #[test]
    fn validates_project_manifest_version_name_and_entry_path() {
        let mut manifest = ProjectManifest {
            version: VERSION,
            name: "Orbital Relay".into(),
            entry_scene: "scenes/Nested folder/Entry scene.ron".into(),
            asset_root: None,
            input_map: None,
            mechanics: Vec::new(),
            display: None,
        };
        assert!(validate_manifest(&manifest).is_ok());
        manifest.version = 99;
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .to_string()
            .contains("version 99"));
        manifest.version = VERSION;
        manifest.name = " ".into();
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .to_string()
            .contains("blank"));
        manifest.name = "Orbital Relay".into();

        for invalid in [
            "scenes/../escaped.ron",
            "scenes/hello%PATH%.ron",
            "/scenes/absolute.ron",
            "scenes\\invalid.ron",
            "assets/wrong-root.ron",
            "scenes/image.png.meta.ron",
        ] {
            manifest.entry_scene = invalid.into();
            assert!(validate_manifest(&manifest).is_err(), "{invalid}");
        }
    }
}
