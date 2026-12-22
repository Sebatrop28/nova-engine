#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    env,
    ffi::OsStr,
    fs, io,
    io::Write,
    path::{Component, Path, PathBuf},
};

use nova_core::{DisplaySettings, InputMap, MechanicDef, Scene};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::console::LogBuffer;
use crate::document::Document;
use crate::layout::config_dir;
use crate::path_picker::{PathField, Pick};

pub(crate) const MANIFEST: &str = "project.ron";
const VERSION: u32 = 1;
const MAIN_SCENE: &str = "scenes/main.ron";
const RECENT_LIMIT: usize = 10;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectManifest {
    pub(crate) version: u32,
    pub(crate) name: String,
    pub(crate) entry_scene: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "manifest_path"
    )]
    pub(crate) asset_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) input_map: Option<InputMap>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) mechanics: Vec<MechanicDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) display: Option<DisplaySettings>,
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

impl ProjectManifest {
    pub(crate) fn read(path: &Path) -> Result<Self, UiMessage> {
        let source = fs::read_to_string(path)
            .map_err(|error| message!(CouldNotReadPath, path.display(), error))?;
        ron::from_str(&source)
            .map_err(|error| message!(InvalidProjectManifest, path.display(), error))
    }

    pub(crate) fn save(&self, path: &Path) -> Result<(), UiMessage> {
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|error| message!(CouldNotWritePath, path.display(), error))?;
        write_file(path, &text, true)
            .map_err(|error| message!(CouldNotWritePath, path.display(), error))
    }

    pub(crate) fn resolve_asset_root(&self, root: &Path) -> Result<PathBuf, UiMessage> {
        let Some(relative) = &self.asset_root else {
            return Ok(root.join("assets"));
        };
        let invalid = || {
            message!(
                CouldNotResolvePath,
                relative,
                "invalid asset_root directory"
            )
        };
        if relative.contains(['\\', ':', '\0'])
            || relative
                .split('/')
                .any(|part| part.is_empty() || part.ends_with(['.', ' ']))
        {
            return Err(invalid());
        }
        let mut path = root.to_owned();
        for part in relative.split('/') {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => return Err(invalid()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(message!(CouldNotResolvePath, relative, error)),
            }
        }
        Ok(path)
    }
}

#[derive(Debug)]
pub(crate) struct ActiveProject {
    root: PathBuf,
    manifest: ProjectManifest,
}

impl ActiveProject {
    fn from_document(document: &Document) -> Option<Self> {
        document.path.as_ref()?;
        open_project(&document.project_root()?)
            .ok()
            .map(|(project, _)| project)
    }
}

pub(crate) fn create_project(
    root: &Path,
    name: &str,
) -> Result<(ActiveProject, PathBuf), UiMessage> {
    let name = name.trim();
    if name.is_empty() {
        return Err(message!(BlankProjectName));
    }
    if root.as_os_str().is_empty() {
        return Err(message!(EnterProjectDirectory));
    }
    fs::create_dir_all(root)
        .map_err(|error| message!(CouldNotCreatePath, root.display(), error))?;
    let root = fs::canonicalize(root)
        .map_err(|error| message!(CouldNotResolvePath, root.display(), error))?;
    let manifest_path = root.join(MANIFEST);
    let entry = root.join(MAIN_SCENE);
    for path in [&manifest_path, &entry] {
        match fs::symlink_metadata(path) {
            Ok(_) => return Err(message!(PathAlreadyExists, path.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(message!(CouldNotCheckPath, path.display(), error)),
        }
    }
    for folder in ["scenes", "assets", "scripts"] {
        let path = root.join(folder);
        match fs::create_dir(&path) {
            Ok(()) => (),
            Err(error)
                if error.kind() == io::ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir()) => {}
            Err(error) => return Err(message!(CouldNotCreatePath, path.display(), error)),
        }
    }
    let manifest = ProjectManifest {
        version: VERSION,
        name: name.into(),
        entry_scene: MAIN_SCENE.into(),
        asset_root: None,
        input_map: None,
        mechanics: Vec::new(),
        display: None,
    };
    let manifest_text =
        ron::to_string(&manifest).map_err(|error| UiMessage::from(error.to_string()))?;
    let scene_text = Scene::new(name)
        .to_ron()
        .map_err(|error| UiMessage::from(error.to_string()))?;
    write_file(&entry, &scene_text, false)
        .map_err(|error| message!(CouldNotWritePath, entry.display(), error))?;
    write_file(&manifest_path, &manifest_text, false)
        .map_err(|error| message!(CouldNotWritePath, manifest_path.display(), error))?;
    Ok((ActiveProject { root, manifest }, entry))
}

pub(crate) fn open_project(path: &Path) -> Result<(ActiveProject, PathBuf), UiMessage> {
    if path.as_os_str().is_empty() {
        return Err(message!(EnterProjectPath));
    }
    let directory = if !path.is_dir() && path.file_name() == Some(OsStr::new(MANIFEST)) {
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    } else {
        path
    };
    if !directory.is_dir() {
        return Err(message!(ProjectDirectoryNotFound, directory.display()));
    }
    let root = fs::canonicalize(directory)
        .map_err(|error| message!(CouldNotResolvePath, directory.display(), error))?;
    let manifest = ProjectManifest::read(&root.join(MANIFEST))?;
    manifest.resolve_asset_root(&root)?;
    if manifest.version != VERSION {
        return Err(message!(
            UnsupportedProjectVersion,
            manifest.version,
            VERSION
        ));
    }
    if manifest.name.trim().is_empty() {
        return Err(message!(BlankProjectName));
    }
    let entry = &manifest.entry_scene;
    if !entry.starts_with("scenes/")
        || entry.split('/').any(|part| matches!(part, "" | "." | ".."))
        || !entry.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-' | b' ')
        })
        || !entry.ends_with(".ron")
        || entry.ends_with(".meta.ron")
        || entry.to_ascii_lowercase().ends_with(".vscript.ron")
    {
        return Err(message!(InvalidEntryScene, format!("{entry:?}")));
    }
    let entry = root.join(entry);
    if !entry.is_file() {
        return Err(message!(EntrySceneNotFound, entry.display()));
    }
    let resolved = fs::canonicalize(&entry)
        .map_err(|error| message!(CouldNotResolvePath, entry.display(), error))?;
    if !resolved.starts_with(root.join("scenes")) {
        return Err(message!(EntrySceneOutsideScenes, entry.display()));
    }
    Ok((ActiveProject { root, manifest }, entry))
}

fn write_file(path: &Path, text: &str, replace: bool) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    if replace {
        file.persist(path)
    } else {
        file.persist_noclobber(path)
    }
    .map_err(|error| error.error)?;
    Ok(())
}

#[derive(Deserialize, Serialize)]
struct RecentProject {
    root: PathBuf,
    name: String,
}

#[derive(Default, Deserialize, Serialize)]
struct RecentProjects {
    entries: Vec<RecentProject>,
}

impl RecentProjects {
    fn load_from(path: &Path, logs: &LogBuffer) -> Self {
        let result = fs::read_to_string(path)
            .and_then(|text| ron::from_str::<Self>(&text).map_err(io::Error::other));
        match result {
            Ok(list) => {
                let mut recents = Self::default();
                for recent in list.entries.into_iter().rev() {
                    recents.record(&recent.root, &recent.name);
                }
                recents
            }
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    logs.warn(message!(LoadRecentProjectsFailed, path.display(), error));
                }
                Self::default()
            }
        }
    }

    fn save_to(&self, path: &Path) -> io::Result<()> {
        let text = ron::to_string(self).map_err(io::Error::other)?;
        write_file(path, &text, true)
    }

    fn record(&mut self, root: &Path, name: &str) {
        let root = normalize_root(root);
        self.remove(&root);
        self.entries.insert(
            0,
            RecentProject {
                root,
                name: name.into(),
            },
        );
        self.entries.truncate(RECENT_LIMIT);
    }

    fn remove(&mut self, root: &Path) {
        let normalized = normalize_root(root);
        self.entries.retain(|project| {
            project.root != root
                && project.root != normalized
                && normalize_root(&project.root) != normalized
        });
    }
}

fn normalize_root(root: &Path) -> PathBuf {
    if let Ok(path) = fs::canonicalize(root) {
        return path;
    }
    let Ok(absolute) = std::path::absolute(root) else {
        return root.to_path_buf();
    };
    let mut normalized = PathBuf::new();
    for part in absolute.components() {
        if part == Component::ParentDir {
            normalized.pop();
        } else {
            normalized.push(part);
        }
    }
    normalized
}

pub(crate) fn resolve_sibling_binary(
    exe_path: &Path,
    name: &str,
    path_env: Option<&OsStr>,
) -> Result<PathBuf, UiMessage> {
    let name = format!("{name}{}", env::consts::EXE_SUFFIX);
    let sibling = exe_path.with_file_name(&name);
    let nested = exe_path.with_file_name("bin").join(&name);
    [sibling, nested]
        .into_iter()
        .chain(
            path_env
                .into_iter()
                .flat_map(env::split_paths)
                .map(|dir| dir.join(&name)),
        )
        .find(|path| is_executable_file(path))
        .map(|path| std::path::absolute(&path).unwrap_or(path))
        .ok_or_else(|| message!(ToolNotFound, name))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    if metadata.permissions().mode() & 0o111 == 0 {
        return false;
    }
    metadata.is_file()
}

#[derive(Clone, Copy)]
pub(crate) enum ProjectSection {
    Overview,
    New,
    Open,
}

enum ProjectAction {
    Create { root: PathBuf, name: String },
    Open(PathBuf),
}

impl ProjectAction {
    fn load(self) -> Result<(ActiveProject, Document), UiMessage> {
        let (project, entry) = match self {
            Self::Create { root, name } => create_project(&root, &name),
            Self::Open(path) => open_project(&path),
        }?;
        let document = Document::open(&entry)
            .map_err(|error| message!(CouldNotOpenPath, entry.display(), error))?;
        Ok((project, document))
    }
}

#[derive(bevy::prelude::Resource)]
pub(crate) struct ProjectManager {
    active: Option<ActiveProject>,
    scene_path: Option<PathBuf>,
    recents_path: Option<PathBuf>,
    recents: RecentProjects,
    dialog: Option<ProjectDialog>,
}

#[derive(Default)]
struct ProjectDialog {
    name: String,
    directory: PathField,
    open_path: PathField,
    focus: Option<ProjectSection>,
    pending: Option<ProjectAction>,
    error: Option<UiMessage>,
}

impl ProjectManager {
    pub(crate) fn load(document: &Document, logs: &LogBuffer) -> Self {
        let recents_path = config_dir().map(|dir| dir.join("recent_projects.ron"));
        Self::load_from(document, recents_path, logs)
    }

    fn load_from(document: &Document, recents_path: Option<PathBuf>, logs: &LogBuffer) -> Self {
        let mut manager = Self {
            active: ActiveProject::from_document(document),
            scene_path: document.path.clone(),
            recents: recents_path
                .as_deref()
                .map_or_else(RecentProjects::default, |path| {
                    RecentProjects::load_from(path, logs)
                }),
            recents_path,
            dialog: None,
        };
        manager.record_active(logs);
        manager
    }

    pub(crate) fn sync_document(&mut self, document: &Document, logs: &LogBuffer) {
        if self.scene_path != document.path {
            self.scene_path.clone_from(&document.path);
            let active = ActiveProject::from_document(document);
            let switched = active.as_ref().is_some_and(|project| {
                self.active
                    .as_ref()
                    .is_none_or(|previous| previous.root != project.root)
            });
            self.active = active;
            if switched {
                self.record_active(logs);
            }
        }
    }

    fn record_active(&mut self, logs: &LogBuffer) {
        if let Some(project) = &self.active {
            self.recents.record(&project.root, &project.manifest.name);
            if let Err(error) = self.save_recents() {
                logs.warn(error);
            }
        }
    }

    fn save_recents(&self) -> Result<(), UiMessage> {
        if let Some(path) = &self.recents_path {
            self.recents
                .save_to(path)
                .map_err(|error| message!(SaveRecentProjectsFailed, path.display(), error))?;
        }
        Ok(())
    }

    pub(crate) fn status(&mut self, ui: &mut egui::Ui, locale: Locale) {
        let t = |key| tr(locale, key);
        let button = match &self.active {
            Some(project) => ui
                .button(format!(
                    "{}: {}",
                    t(TextKey::Project),
                    project.manifest.name
                ))
                .on_hover_text(project.root.display().to_string()),
            None => ui.button(t(TextKey::NoProjectStatus)),
        };
        if button.clicked() {
            self.show(ProjectSection::Overview);
        }
    }

    pub(crate) fn show(&mut self, section: ProjectSection) {
        self.dialog = Some(ProjectDialog {
            focus: Some(section),
            ..Default::default()
        });
    }

    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub(crate) fn close(&mut self) {
        self.dialog = None;
    }

    pub(crate) fn modal(
        &mut self,
        ctx: &egui::Context,
        dirty: bool,
        locale: Locale,
        logs: &LogBuffer,
    ) -> Option<Document> {
        let t = |key| tr(locale, key);
        let mut dialog = self.dialog.take()?;
        let mut action = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("project_manager")).show(ctx, |ui| {
            ui.set_width(490.0);
            ui.heading(t(TextKey::ProjectManager));
            if dialog.pending.is_some() {
                ui.label(t(TextKey::DiscardToSwitchProject));
                ui.horizontal(|ui| {
                    if ui.button(t(TextKey::DiscardChanges)).clicked() {
                        action = dialog.pending.take();
                    }
                    if ui.button(t(TextKey::Cancel)).clicked() {
                        dialog.pending = None;
                    }
                });
                return;
            }

            ui.strong(t(TextKey::ActiveProject));
            if let Some(project) = &self.active {
                ui.label(&project.manifest.name);
                ui.label(format!("{}: {}", t(TextKey::Root), project.root.display()));
                ui.label(format!(
                    "{}: {}",
                    t(TextKey::EntryScene),
                    project.manifest.entry_scene
                ));
            } else {
                ui.label(t(TextKey::NoActiveProject));
            }
            ui.separator();
            let start = self
                .active
                .as_ref()
                .map_or(Path::new("."), |project| project.root.as_path());
            ui.strong(t(TextKey::NewProject));
            ui.label(t(TextKey::ProjectName));
            let name = ui.text_edit_singleline(&mut dialog.name);
            if matches!(dialog.focus, Some(ProjectSection::New)) {
                name.request_focus();
            }
            ui.label(t(TextKey::Directory));
            dialog
                .directory
                .show(ui, Pick::Folder, TextKey::NewProject, start, locale);
            if ui.button(t(TextKey::CreateProject)).clicked() {
                action = dialog.request(
                    ProjectAction::Create {
                        root: dialog.directory.path().to_path_buf(),
                        name: dialog.name.clone(),
                    },
                    dirty,
                );
            }
            ui.separator();
            ui.strong(t(TextKey::OpenProject));
            ui.label(t(TextKey::ProjectPath));
            let path = dialog.open_path.show(
                ui,
                Pick::Open(&["ron"]),
                TextKey::OpenProject,
                start,
                locale,
            );
            if matches!(dialog.focus, Some(ProjectSection::Open)) {
                path.request_focus();
            }
            dialog.focus = None;
            if ui.button(t(TextKey::OpenProject)).clicked() {
                action = dialog.request(
                    ProjectAction::Open(dialog.open_path.path().to_path_buf()),
                    dirty,
                );
            }
            ui.separator();
            ui.strong(t(TextKey::RecentProjects));
            if self.recents.entries.is_empty() {
                ui.label(t(TextKey::NoRecentProjects));
            }
            let mut remove = None;
            egui::ScrollArea::vertical()
                .max_height(140.0)
                .show(ui, |ui| {
                    for project in &self.recents.entries {
                        ui.push_id(&project.root, |ui| {
                            ui.horizontal(|ui| {
                                let exists = project.root.join(MANIFEST).is_file();
                                if ui
                                    .add_enabled(exists, egui::Button::new(t(TextKey::Open)))
                                    .clicked()
                                {
                                    action = dialog
                                        .request(ProjectAction::Open(project.root.clone()), dirty);
                                }
                                if ui.button(t(TextKey::Remove)).clicked() {
                                    remove = Some(project.root.clone());
                                }
                                ui.label(&project.name);
                                if !exists {
                                    ui.weak(t(TextKey::Missing));
                                }
                            });
                            ui.weak(project.root.display().to_string());
                        });
                    }
                });
            if let Some(root) = remove {
                self.recents.remove(&root);
                dialog.error = self.save_recents().err();
            }
            if let Some(error) = &dialog.error {
                ui.colored_label(ui.visuals().error_fg_color, error.render(locale));
            }
            close = ui.button(t(TextKey::Close)).clicked();
        });
        if close || (modal.should_close() && dialog.pending.take().is_none()) {
            return None;
        }
        if let Some(action) = action {
            match action.load() {
                Ok((project, document)) => {
                    logs.info(message!(
                        OpenedProject,
                        project.manifest.name,
                        project.root.display()
                    ));
                    self.scene_path.clone_from(&document.path);
                    self.active = Some(project);
                    self.record_active(logs);
                    return Some(document);
                }
                Err(error) => dialog.error = Some(error),
            }
        }
        self.dialog = Some(dialog);
        None
    }
}

impl ProjectDialog {
    fn request(&mut self, action: ProjectAction, dirty: bool) -> Option<ProjectAction> {
        self.error = None;
        if dirty {
            self.pending = Some(action);
            None
        } else {
            Some(action)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_scene_in_another_project_updates_persisted_recents() {
        let dir = tempfile::tempdir().unwrap();
        let (_, first_scene) = create_project(&dir.path().join("first"), "First").unwrap();
        let (second, second_scene) = create_project(&dir.path().join("second"), "Second").unwrap();
        let alternate = second_scene.with_file_name("alternate.ron");
        Scene::new("Alternate").save(&alternate).unwrap();
        let recents = dir.path().join("recent_projects.ron");
        let mut manager = ProjectManager::load_from(
            &Document::open(&first_scene).unwrap(),
            Some(recents.clone()),
            &LogBuffer::default(),
        );
        manager.sync_document(&Document::open(&alternate).unwrap(), &LogBuffer::default());
        let loaded = RecentProjects::load_from(&recents, &LogBuffer::default());
        assert_eq!(loaded.entries[0].root, second.root);
        assert_eq!(loaded.entries[0].name, "Second");
        assert_eq!(loaded.entries[1].name, "First");

        manager.recents.remove(&second.root);
        manager.save_recents().unwrap();
        manager.sync_document(
            &Document::open(&second_scene).unwrap(),
            &LogBuffer::default(),
        );
        assert_eq!(
            RecentProjects::load_from(&recents, &LogBuffer::default())
                .entries
                .len(),
            1
        );
    }

    #[test]
    fn startup_records_the_active_project_and_unsaved_scenes_have_no_project() {
        let dir = tempfile::tempdir().unwrap();
        let (project, entry) = create_project(&dir.path().join("game"), "Game").unwrap();
        let recents = dir.path().join("config").join("recent_projects.ron");
        let document = Document::open(&entry).unwrap();
        let mut manager =
            ProjectManager::load_from(&document, Some(recents.clone()), &LogBuffer::default());
        assert_eq!(manager.active.as_ref().unwrap().root, project.root);
        assert_eq!(
            RecentProjects::load_from(&recents, &LogBuffer::default()).entries[0].name,
            "Game"
        );
        manager.sync_document(
            &Document::new(Scene::new("Standalone"), None),
            &LogBuffer::default(),
        );
        assert!(manager.active.is_none());
        manager.sync_document(&document, &LogBuffer::default());
        assert_eq!(manager.active.unwrap().root, project.root);
    }

    #[test]
    fn dirty_switch_waits_for_confirmation_before_touching_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("game");
        let mut dialog = ProjectDialog::default();
        let action = || ProjectAction::Create {
            root: root.clone(),
            name: "Game".into(),
        };
        assert!(dialog.request(action(), true).is_none());
        assert!(!root.exists());
        dialog.pending = None;
        assert!(!root.exists());
        assert!(dialog.request(action(), true).is_none());
        let (_, document) = dialog.pending.take().unwrap().load().unwrap();
        assert_eq!(document.scene().name, "Game");
        assert!(!document.dirty());
        let (_, entry) = open_project(&root).unwrap();
        fs::write(entry, "not a scene").unwrap();
        let open = dialog.request(ProjectAction::Open(root), false).unwrap();
        assert!(open
            .load()
            .err()
            .unwrap()
            .to_string()
            .contains("Could not open"));
    }

    #[test]
    fn creates_a_project_without_overwriting_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("new");
        assert!(create_project(&root, " ")
            .unwrap_err()
            .to_string()
            .contains("blank"));
        assert!(!root.exists());
        assert!(create_project(Path::new(""), "Game").is_err());
        let file = dir.path().join("file");
        fs::write(&file, []).unwrap();
        assert!(create_project(&file, "Game").is_err());
        let (project, scene) = create_project(&root, " Game ").unwrap();
        assert_eq!(project.root, root.canonicalize().unwrap());
        for folder in ["scenes", "assets", "scripts"] {
            assert!(root.join(folder).is_dir());
        }
        let manifest = ProjectManifest::read(&root.join(MANIFEST)).unwrap();
        assert_eq!(manifest.version, VERSION);
        assert_eq!(manifest.name, "Game");
        assert_eq!(manifest.entry_scene, MAIN_SCENE);
        assert_eq!(scene, project.root.join(MAIN_SCENE));
        assert_eq!(Scene::load(scene).unwrap(), Scene::new("Game"));
        assert!(create_project(&root, "Other")
            .unwrap_err()
            .to_string()
            .contains("project.ron"));
        fs::remove_file(root.join(MANIFEST)).unwrap();
        assert!(create_project(&root, "Other")
            .unwrap_err()
            .to_string()
            .contains("main.ron"));
        assert_eq!(Scene::load(root.join(MAIN_SCENE)).unwrap().name, "Game");
    }

    #[test]
    fn opens_a_directory_or_manifest_and_validates_the_entry() {
        let dir = tempfile::tempdir().unwrap();
        let (created, scene) = create_project(dir.path(), "Game").unwrap();
        let manifest_path = dir.path().join(MANIFEST);
        for path in [dir.path(), manifest_path.as_path()] {
            let (project, entry) = open_project(path).unwrap();
            assert_eq!(project.root, created.root);
            assert_eq!(project.manifest.name, "Game");
            assert_eq!(entry, scene);
        }
        for (version, name, entry, message) in [
            (2, "Game", MAIN_SCENE, "version"),
            (1, " ", MAIN_SCENE, "blank"),
            (1, "Game", "/scenes/main.ron", "Invalid entry"),
            (1, "Game", "scenes/../main.ron", "Invalid entry"),
            (1, "Game", "assets/main.ron", "Invalid entry"),
            (1, "Game", "scenes/C:/main.ron", "Invalid entry"),
            (1, "Game", "scenes/", "Invalid entry"),
            (1, "Game", "scenes/café.ron", "Invalid entry"),
            (1, "Game", "scenes/main.RON", "Invalid entry"),
            (1, "Game", "scenes/main.meta.ron", "Invalid entry"),
            (1, "Game", "scenes/main.vscript.ron", "Invalid entry"),
            (1, "Game", "scenes/main.VSCRIPT.ron", "Invalid entry"),
            (1, "Game", "scenes/missing.ron", "Entry scene not found"),
        ] {
            fs::write(
                &manifest_path,
                ron::to_string(&ProjectManifest {
                    version,
                    name: name.into(),
                    entry_scene: entry.into(),
                    asset_root: None,
                    input_map: None,
                    mechanics: Vec::new(),
                    display: None,
                })
                .unwrap(),
            )
            .unwrap();
            assert!(open_project(dir.path())
                .unwrap_err()
                .to_string()
                .contains(message));
        }
        fs::write(
            &manifest_path,
            "(version:1,name:\"Game\",entry_scene:\"scenes/main.ron\",extra:true)",
        )
        .unwrap();
        assert!(open_project(dir.path())
            .unwrap_err()
            .to_string()
            .contains("Invalid project manifest"));
        assert!(open_project(Path::new("")).is_err());
    }

    #[test]
    fn recents_are_deduplicated_capped_and_persisted_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config").join("recent_projects.ron");
        let mut recents = RecentProjects::load_from(&path, &LogBuffer::default());
        assert!(recents.entries.is_empty());
        for index in 0..=RECENT_LIMIT {
            recents.record(&dir.path().join(index.to_string()), &index.to_string());
        }
        let root = dir.path().join("2");
        fs::create_dir(&root).unwrap();
        recents.record(&root.join("..").join("2"), "Reopened");
        assert_eq!(recents.entries.len(), RECENT_LIMIT);
        assert_eq!(recents.entries[0].name, "Reopened");
        assert_eq!(recents.entries[1].name, RECENT_LIMIT.to_string());
        assert_eq!(recents.entries.last().unwrap().name, "1");
        assert!(recents.entries.iter().all(|recent| recent.name != "2"));
        recents.save_to(&path).unwrap();
        let mut loaded = RecentProjects::load_from(&path, &LogBuffer::default());
        assert_eq!(loaded.entries.len(), RECENT_LIMIT);
        assert_eq!(loaded.entries[0].root, root.canonicalize().unwrap());
        assert_eq!(loaded.entries[0].name, "Reopened");
        loaded.remove(&root);
        loaded.save_to(&path).unwrap();
        assert_eq!(
            RecentProjects::load_from(&path, &LogBuffer::default())
                .entries
                .len(),
            RECENT_LIMIT - 1
        );
        loaded.remove(&dir.path().join("missing").join("..").join("3"));
        assert_eq!(loaded.entries.len(), RECENT_LIMIT - 2);
        fs::write(&path, "not RON").unwrap();
        assert!(RecentProjects::load_from(&path, &LogBuffer::default())
            .entries
            .is_empty());
        assert!(recents.save_to(&path.join("not-a-file")).is_err());
    }

    #[test]
    fn prefers_the_sibling_then_bin_then_path() {
        let dir = tempfile::tempdir().unwrap();
        let editor = dir.path().join("nova_editor");
        let nested = dir.path().join("bin");
        let on_path = dir.path().join("on-path");
        let extra = dir.path().join("extra");
        let path = env::join_paths([&extra, &on_path]).unwrap();
        for folder in [&nested, &on_path, &extra] {
            fs::create_dir(folder).unwrap();
        }
        let name = "nova_runtime";
        let filename = format!("{name}{}", env::consts::EXE_SUFFIX);
        fs::create_dir(extra.join(&filename)).unwrap();
        for folder in [dir.path(), &nested, &on_path] {
            fs::write(folder.join(&filename), []).unwrap();
            #[cfg(unix)]
            fs::set_permissions(folder.join(&filename), fs::Permissions::from_mode(0o755)).unwrap();
        }
        for folder in [dir.path(), &nested, &on_path] {
            let executable = folder.join(&filename);
            assert_eq!(
                resolve_sibling_binary(&editor, name, Some(&path)).unwrap(),
                executable
            );
            fs::remove_file(executable).unwrap();
        }
        let error = resolve_sibling_binary(&editor, name, Some(&path)).unwrap_err();
        for word in [&filename, "nova_editor", "PATH"] {
            assert!(error.to_string().contains(word));
        }
        assert!(resolve_sibling_binary(&editor, name, None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn skips_non_executable_binary_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let editor = dir.path().join("nova_editor");
        let sibling = dir.path().join("nova_runtime");
        let fallback_dir = dir.path().join("bin");
        let fallback = fallback_dir.join("nova_runtime");
        fs::write(&sibling, []).unwrap();
        fs::set_permissions(&sibling, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(resolve_sibling_binary(&editor, "nova_runtime", None).is_err());
        fs::create_dir(&fallback_dir).unwrap();
        fs::write(&fallback, []).unwrap();
        fs::set_permissions(&fallback, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            resolve_sibling_binary(&editor, "nova_runtime", None).unwrap(),
            fallback
        );
    }
}
