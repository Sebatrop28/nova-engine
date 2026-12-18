use std::{
    env, fs,
    io::Write,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver},
    thread,
};

use nova_core::Scene;
use serde::{Deserialize, Serialize};

use crate::document::Document;

pub(crate) type ExportResult = Result<String, String>;

pub(crate) enum Target {
    Desktop,
    Android(String),
    Wasm,
}

impl Target {
    pub(crate) const DESKTOP_LABEL: &str = "Export Desktop Bundle";
    pub(crate) const ANDROID_LABEL: &str = "Export Android Project";
    pub(crate) const WASM_LABEL: &str = "Export WebAssembly Bundle";

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Desktop => Self::DESKTOP_LABEL,
            Self::Android(_) => Self::ANDROID_LABEL,
            Self::Wasm => Self::WASM_LABEL,
        }
    }

    fn command(&self, exporter: &Path, manifest: &Path, output: &Path) -> Command {
        let mut command = Command::new(exporter);
        match self {
            Self::Desktop => {
                let runtime =
                    exporter.with_file_name(format!("nova_runtime{}", env::consts::EXE_SUFFIX));
                command.args([manifest, &runtime, output]);
            }
            Self::Android(config) => {
                command.args(["--target", "android"]).args([
                    manifest,
                    Path::new(config.trim()),
                    output,
                ]);
            }
            Self::Wasm => {
                command.args(["--target", "wasm"]).args([manifest, output]);
            }
        }
        command
    }

    fn required_tools(&self) -> &'static str {
        match self {
            Self::Desktop => "nova_export and nova_runtime",
            Self::Android(_) | Self::Wasm => "nova_export",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ProjectManifest {
    version: u32,
    name: String,
    entry_scene: String,
}

pub(crate) fn start(
    document: &Document,
    target: Target,
    output: PathBuf,
    play_snapshot: Option<PathBuf>,
) -> Result<Receiver<ExportResult>, String> {
    let scene_path = document
        .path
        .clone()
        .filter(|_| !document.dirty())
        .ok_or("Save the current scene before exporting.")?;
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
        .map_err(|error| format!("Could not start the export worker: {error}"))?;
    Ok(receive)
}

fn run(
    scene_path: &Path,
    scene: &Scene,
    output: &Path,
    play_snapshot: Option<&Path>,
    target: &Target,
) -> ExportResult {
    let scene_on_disk = Scene::load(scene_path).map_err(|error| error.to_string())?;
    if scene_on_disk != *scene {
        return Err("The scene changed on disk. Reopen or save it before exporting.".into());
    }
    let root = crate::document::find_project_root(scene_path.parent().unwrap_or(Path::new(".")))
        .ok_or("No project.ron found. Save the scene under a project’s scenes/ directory.")?;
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
            return Err(
                "Stop Play before exporting. Its temporary scene is inside this project.".into(),
            );
        }
    }
    let manifest_path = root.join("project.ron");
    let source = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("Could not read {}: {error}", manifest_path.display()))?;
    let mut manifest: ProjectManifest = ron::from_str(&source).map_err(|error| {
        format!(
            "Invalid project manifest {}: {error}",
            manifest_path.display()
        )
    })?;

    let override_manifest = if manifest.entry_scene == entry {
        None
    } else {
        manifest.entry_scene = entry;
        let text = ron::to_string(&manifest).map_err(|error| error.to_string())?;
        let mut file = tempfile::Builder::new()
            .prefix(".nova-export-")
            .suffix(".ron")
            .tempfile_in(&root)
            .map_err(|error| format!("Could not write a temporary export manifest: {error}"))?;
        file.write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
        Some(file.into_temp_path())
    };
    let manifest_path = override_manifest.as_deref().unwrap_or(&manifest_path);
    let editor = env::current_exe().map_err(|error| error.to_string())?;
    let exporter = editor.with_file_name(format!("nova_export{}", env::consts::EXE_SUFFIX));
    let result = target
        .command(&exporter, manifest_path, output)
        .output()
        .map_err(|error| {
            format!(
                "Could not run {}: {error}. Build {} alongside nova_editor.",
                exporter.display(),
                target.required_tools()
            )
        })?;
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    if result.status.success() {
        Ok(stdout.trim().to_owned())
    } else {
        Err(format!(
            "nova_export exited with {}: {}",
            result.status,
            stderr.trim()
        ))
    }
}

fn scene_entry(root: &Path, scene_path: &Path) -> Result<String, String> {
    let invalid = || {
        format!(
            "{} must be a .ron scene under {}/scenes/.",
            scene_path.display(),
            root.display()
        )
    };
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
        doc.create(None).unwrap();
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
        let command = Target::Android("game config.ron".into()).command(
            Path::new("nova_export"),
            Path::new("project.ron"),
            Path::new("android project"),
        );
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
        let command = Target::Wasm.command(
            Path::new("nova_export"),
            Path::new("project.ron"),
            Path::new("web bundle"),
        );
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["--target", "wasm", "project.ron", "web bundle"]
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
