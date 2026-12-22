use std::{
    env,
    io::Write,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver},
    thread,
};

use nova_core::Scene;
use nova_editor::i18n::{TextKey, UiMessage};

use crate::document::Document;
use crate::path_picker::PathField;
use crate::project::{resolve_sibling_binary, ProjectManifest};

pub(crate) type ExportResult = Result<String, UiMessage>;

pub(crate) enum Target {
    Desktop,
    Android(PathField),
    Wasm,
}

impl Target {
    pub(crate) fn label_key(&self) -> TextKey {
        match self {
            Self::Desktop => TextKey::ExportDesktop,
            Self::Android(_) => TextKey::ExportAndroid,
            Self::Wasm => TextKey::ExportWasm,
        }
    }

    pub(crate) fn default_directory(&self) -> &'static str {
        match self {
            Self::Desktop => "desktop-bundle",
            Self::Android(_) => "android-project",
            Self::Wasm => "wasm-bundle",
        }
    }

    fn command(
        &self,
        editor: &Path,
        search_path: Option<&std::ffi::OsStr>,
        manifest: &Path,
        output: &Path,
    ) -> Result<Command, UiMessage> {
        let exporter = resolve_sibling_binary(editor, "nova_export", search_path)?;
        let mut command = Command::new(exporter);
        match self {
            Self::Desktop => {
                let runtime = resolve_sibling_binary(editor, "nova_runtime", search_path)?;
                command.args([manifest, &runtime, output]);
            }
            Self::Android(config) => {
                command
                    .args(["--target", "android"])
                    .args([manifest, config.path(), output]);
            }
            Self::Wasm => {
                command.args(["--target", "wasm"]).args([manifest, output]);
            }
        }
        Ok(command)
    }
}

pub(crate) fn start(
    document: &Document,
    target: Target,
    output: PathBuf,
    play_snapshot: Option<PathBuf>,
) -> Result<Receiver<ExportResult>, UiMessage> {
    let scene_path = document
        .path
        .clone()
        .filter(|_| !document.dirty())
        .ok_or(message!(SaveSceneBeforeExport))?;
    let scene = document.scene().clone();
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .name("nova-export".into())
        .spawn(move || {
            let _ = send.send(run(
                &scene_path,
                &scene,
                &output,
                play_snapshot.as_deref(),
                &target,
            ));
        })
        .map_err(|error| message!(StartExportWorkerFailed, error))?;
    Ok(receive)
}

fn run(
    scene_path: &Path,
    scene: &Scene,
    output: &Path,
    play_snapshot: Option<&Path>,
    target: &Target,
) -> ExportResult {
    let scene_on_disk =
        Scene::load(scene_path).map_err(|error| UiMessage::from(error.to_string()))?;
    if scene_on_disk != *scene {
        return Err(message!(ExportSceneChanged));
    }
    let root = crate::document::find_project_root(scene_path.parent().unwrap_or(Path::new(".")))
        .ok_or(message!(ExportProjectMissing))?;
    let entry = scene_entry(&root, scene_path)?;
    if let Some(snapshot) = play_snapshot {
        let project = root.canonicalize().unwrap_or_else(|_| root.clone());
        let snapshot = snapshot
            .canonicalize()
            .unwrap_or_else(|_| snapshot.to_path_buf());
        if ["scenes", "assets", "scripts"]
            .iter()
            .any(|dir| snapshot.starts_with(project.join(dir)))
        {
            return Err(message!(StopPlayBeforeExport));
        }
    }
    let manifest_path = root.join("project.ron");
    let mut manifest = ProjectManifest::read(&manifest_path)?;

    let override_manifest = if manifest.entry_scene == entry {
        None
    } else {
        manifest.entry_scene = entry;
        let text = ron::to_string(&manifest).map_err(|error| UiMessage::from(error.to_string()))?;
        let mut file = tempfile::Builder::new()
            .prefix(".nova-export-")
            .suffix(".ron")
            .tempfile_in(&root)
            .map_err(|error| message!(WriteExportManifestFailed, error))?;
        file.write_all(text.as_bytes())
            .map_err(|error| UiMessage::from(error.to_string()))?;
        Some(file.into_temp_path())
    };
    let manifest_path = override_manifest.as_deref().unwrap_or(&manifest_path);
    let editor = env::current_exe().map_err(|error| UiMessage::from(error.to_string()))?;
    let search_path = env::var_os("PATH");
    let mut command = target.command(&editor, search_path.as_deref(), manifest_path, output)?;
    let result = command.output().map_err(|error| {
        message!(
            RunToolFailed,
            Path::new(command.get_program()).display(),
            error
        )
    })?;
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    if result.status.success() {
        Ok(stdout.trim().to_owned())
    } else {
        Err(message!(ExporterExited, result.status, stderr.trim()))
    }
}

fn scene_entry(root: &Path, scene_path: &Path) -> Result<String, UiMessage> {
    let invalid = || message!(ExportScenePath, scene_path.display(), root.display());
    let relative = scene_path.strip_prefix(root).map_err(|_| invalid())?;
    if !relative.starts_with("scenes") {
        return Err(invalid());
    }
    relative
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str().ok_or_else(invalid),
            _ => Err(invalid()),
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|parts| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn tool(dir: &Path, name: &str) -> PathBuf {
        let tool = dir.join(format!("{name}{}", env::consts::EXE_SUFFIX));
        fs::write(&tool, []).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        tool
    }

    #[test]
    fn export_rejects_unsaved_and_dirty_documents() {
        let mut doc = Document::new(Scene::new("Test"), None);
        assert!(start(&doc, Target::Desktop, "bundle".into(), None).is_err());
        assert!(start(&doc, Target::Wasm, "bundle".into(), None).is_err());
        assert!(start(
            &doc,
            Target::Android("android.ron".into()),
            "bundle".into(),
            None
        )
        .is_err());
        let dir = tempfile::tempdir().unwrap();
        doc.save(&dir.path().join("scene.ron")).unwrap();
        doc.create(None, nova_editor::i18n::Locale::En).unwrap();
        assert!(start(&doc, Target::Desktop, "bundle".into(), None).is_err());
        assert!(start(&doc, Target::Wasm, "bundle".into(), None).is_err());
        assert!(start(
            &doc,
            Target::Android("android.ron".into()),
            "bundle".into(),
            None
        )
        .is_err());
    }

    #[test]
    fn a_play_snapshot_inside_the_project_prevents_export() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scenes = root.join("scenes");
        fs::create_dir(&scenes).unwrap();
        fs::write(root.join("project.ron"), "").unwrap();
        let scene = Scene::new("Test");
        let entry = scenes.join("entry.ron");
        scene.save(&entry).unwrap();
        let snapshot = scenes.join(".nova-play-test.ron");
        scene.save(&snapshot).unwrap();
        let output = root.join("bundle");
        assert!(
            run(&entry, &scene, &output, Some(&snapshot), &Target::Desktop)
                .unwrap_err()
                .to_string()
                .starts_with("Stop Play")
        );
        assert!(!output.exists());
    }

    #[test]
    fn nested_scene_paths_become_portable_manifest_entries() {
        let root = Path::new("game");
        assert_eq!(
            scene_entry(root, &root.join("scenes").join("levels").join("one.ron")).unwrap(),
            "scenes/levels/one.ron"
        );
        assert!(scene_entry(root, &root.join("assets").join("one.ron")).is_err());
    }

    #[test]
    fn android_invokes_the_exporter_with_the_config_instead_of_a_runtime() {
        let dir = tempfile::tempdir().unwrap();
        tool(dir.path(), "nova_export");
        let command = Target::Android("game config.ron".into())
            .command(
                &dir.path().join("nova_editor"),
                None,
                Path::new("project.ron"),
                Path::new("android project"),
            )
            .unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [
                "--target",
                "android",
                "project.ron",
                "game config.ron",
                "android project"
            ]
        );
    }

    #[test]
    fn wasm_invokes_the_exporter_with_only_the_manifest_and_output() {
        let dir = tempfile::tempdir().unwrap();
        tool(dir.path(), "nova_export");
        let command = Target::Wasm
            .command(
                &dir.path().join("nova_editor"),
                None,
                Path::new("project.ron"),
                Path::new("web bundle"),
            )
            .unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["--target", "wasm", "project.ron", "web bundle"]
        );
    }

    #[test]
    fn desktop_resolves_the_exporter_and_runtime_independently() {
        let dir = tempfile::tempdir().unwrap();
        let editor = dir.path().join("nova_editor");
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let exporter = tool(&bin, "nova_export");
        let manifest = Path::new("project.ron");
        let output = Path::new("bundle");
        assert!(Target::Desktop
            .command(&editor, None, manifest, output)
            .unwrap_err()
            .to_string()
            .contains("nova_runtime"));
        let runtime = tool(dir.path(), "nova_runtime");
        let command = Target::Desktop
            .command(&editor, None, manifest, output)
            .unwrap();
        assert_eq!(command.get_program(), exporter.as_os_str());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [
                manifest.as_os_str(),
                runtime.as_os_str(),
                output.as_os_str()
            ]
        );
    }

    #[test]
    fn wasm_worker_reports_missing_saved_scene() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("removed.ron");
        let mut doc = Document::new(Scene::new("Test"), None);
        doc.save(&path).unwrap();
        fs::remove_file(path).unwrap();
        let result = start(&doc, Target::Wasm, dir.path().join("bundle"), None)
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(result.is_err());
    }
}
