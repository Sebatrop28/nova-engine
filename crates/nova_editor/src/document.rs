use std::{
    env, io,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command as Process, ExitStatus, Stdio},
};

use bevy::prelude::Resource;
use nova_assets::AssetId;
use nova_core::{
    mechanics::{validate_mechanic_defs, MechanicDef, MechanicScriptSource},
    EntityId, Project, Scene, SceneEntity, SceneError, StageBackground,
};
use nova_editor::command::{Command, CommandStack};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};
use tempfile::{Builder, NamedTempFile};

use crate::console::LogBuffer;
use crate::project::{resolve_sibling_binary, ProjectManifest, MANIFEST};

const SAMPLE: &str = "assets/scenes/sample.ron";
const SAMPLE_SOURCE: &str = include_str!("../../../assets/scenes/sample.ron");
pub(crate) const HISTORY_LIMIT: usize = 128;

fn project_manifest_for_scene(path: Option<&Path>) -> Option<PathBuf> {
    path.and_then(Path::parent)
        .and_then(find_project_root)
        .map(|root| root.join(MANIFEST))
}

struct DocumentChange {
    scene: Scene,
    project_mechanics: Option<Vec<MechanicDef>>,
}

impl Command<EditState> for DocumentChange {
    fn execute(&mut self, state: &mut EditState) {
        std::mem::swap(&mut state.scene.tilemap, &mut self.scene.tilemap);
        std::mem::swap(&mut state.scene, &mut self.scene);
        if let Some(defs) = &mut self.project_mechanics {
            std::mem::swap(&mut state.project_mechanics, defs);
        }
    }

    fn undo(&mut self, state: &mut EditState) {
        self.execute(state);
    }
}

pub(crate) struct EditState {
    scene: Scene,
    project_mechanics: Vec<MechanicDef>,
}

struct ProjectMechanics {
    manifest: PathBuf,
    saved: Vec<MechanicDef>,
    editable: bool,
}

#[derive(Resource)]
pub(crate) struct Document {
    state: EditState,
    saved: Scene,
    mechanics: Option<ProjectMechanics>,
    pub(crate) history: CommandStack<EditState>,
    pub(crate) selection: Option<EntityId>,
    pub(crate) path: Option<PathBuf>,
}

impl Document {
    pub(crate) fn startup(logs: &LogBuffer) -> Self {
        let path = Path::new(SAMPLE);
        match Self::open(path) {
            Ok(document) => document,
            Err(SceneError::Io(error)) if error.kind() == io::ErrorKind::NotFound => Self::new(
                Scene::from_ron(SAMPLE_SOURCE).expect("checked-in scene"),
                None,
            ),
            Err(error) => {
                logs.warn(message!(BundledSampleFallback, SAMPLE, error));
                Self::new(
                    Scene::from_ron(SAMPLE_SOURCE).expect("checked-in scene"),
                    None,
                )
            }
        }
    }

    pub(crate) fn new(scene: Scene, path: Option<PathBuf>) -> Self {
        let mechanics = project_manifest_for_scene(path.as_deref()).and_then(|manifest| {
            let editor_manifest = ProjectManifest::read(&manifest).ok();
            let editable = editor_manifest.is_some();
            let saved = match editor_manifest {
                Some(manifest) => manifest.mechanics,
                None => {
                    Project::from_ron(&std::fs::read_to_string(&manifest).ok()?)
                        .ok()?
                        .mechanics
                }
            };
            Some(ProjectMechanics {
                editable,
                manifest,
                saved,
            })
        });
        let project_mechanics = mechanics
            .as_ref()
            .map_or_else(Vec::new, |project| project.saved.clone());
        Self {
            saved: scene.clone(),
            state: EditState {
                scene,
                project_mechanics,
            },
            mechanics,
            history: CommandStack::new(HISTORY_LIMIT),
            selection: None,
            path,
        }
    }

    pub(crate) fn open(path: &Path) -> Result<Self, SceneError> {
        let path = std::path::absolute(path).map_err(SceneError::Io)?;
        Ok(Self::new(Scene::load(&path)?, Some(path)))
    }

    pub(crate) fn save(&mut self, path: &Path) -> Result<(), SceneError> {
        let path = std::path::absolute(path).map_err(SceneError::Io)?;
        let new_manifest = project_manifest_for_scene(Some(&path));
        Self::snapshot(self.scene(), path.parent(), ".nova-save-")?
            .persist(&path)
            .map_err(|error| SceneError::Io(error.error))?;
        self.path = Some(path);
        self.saved = self.state.scene.clone();
        let old_manifest = self
            .mechanics
            .as_ref()
            .map(|project| project.manifest.as_path());
        if old_manifest != new_manifest.as_deref() {
            let replacement = Self::new(self.state.scene.clone(), self.path.clone());
            if old_manifest.is_some() {
                self.history = replacement.history;
            }
            self.state.project_mechanics = replacement.state.project_mechanics;
            self.mechanics = replacement.mechanics;
        }
        Ok(())
    }

    pub(crate) fn scene(&self) -> &Scene {
        &self.state.scene
    }

    pub(crate) fn edit_world(&mut self, edit: impl FnOnce(&mut Scene)) -> Result<(), SceneError> {
        let mut next = self.state.scene.clone();
        edit(&mut next);
        next.to_ron()?;
        self.commit(next);
        Ok(())
    }

    pub(crate) fn set_character(
        &mut self,
        key: &str,
        template: nova_core::CharacterTemplate,
    ) -> Result<(), SceneError> {
        if key.trim().is_empty() {
            return Err(SceneError::InvalidCharacter(
                key.into(),
                "template key must not be blank",
            ));
        }
        template
            .validate()
            .map_err(|reason| SceneError::InvalidCharacter(key.into(), reason))?;
        let mut next = self.state.scene.clone();
        next.characters.insert(key.into(), template);
        self.commit(next);
        Ok(())
    }

    pub(crate) fn spawn_character(
        &mut self,
        key: &str,
        spawn: Option<&str>,
    ) -> Result<(), SceneError> {
        let mut next = self.state.scene.clone();
        let id = next.spawn_character(key, spawn)?;
        self.commit(next);
        self.selection = Some(id);
        Ok(())
    }

    pub(crate) fn set_stage(&mut self, stage: nova_core::Stage) -> Result<(), SceneError> {
        stage.validate().map_err(SceneError::InvalidStage)?;
        let mut next = self.state.scene.clone();
        next.stage = Some(stage);
        self.commit(next);
        Ok(())
    }

    pub(crate) fn set_environment(
        &mut self,
        environment: Option<nova_core::Environment>,
    ) -> Result<(), SceneError> {
        if let Some(environment) = &environment {
            environment
                .validate()
                .map_err(SceneError::InvalidEnvironment)?;
        }
        let mut next = self.state.scene.clone();
        next.environment = environment;
        self.commit(next);
        Ok(())
    }

    pub(crate) fn replace_tilemap(
        &mut self,
        map: Option<nova_core::Tilemap>,
    ) -> Option<nova_core::Tilemap> {
        std::mem::replace(&mut self.state.scene.tilemap, map)
    }

    pub(crate) fn dirty(&self) -> bool {
        self.scene_dirty() || self.project_mechanics_dirty()
    }

    pub(crate) fn scene_dirty(&self) -> bool {
        self.state.scene != self.saved
    }

    pub(crate) fn scene_dir(&self) -> PathBuf {
        self.path.as_deref().and_then(Path::parent).map_or_else(
            || env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            Path::to_path_buf,
        )
    }

    pub(crate) fn asset_root(&self) -> PathBuf {
        self.asset_root_at(self.scene_dir())
    }

    fn asset_root_at(&self, dir: PathBuf) -> PathBuf {
        if let Some(root) = find_project_root(&dir) {
            return root.join("assets");
        }
        if self.path.is_none() {
            let assets = dir.join("assets");
            if assets.is_dir() {
                return assets;
            }
        }
        match dir.parent() {
            Some(parent) if dir.ends_with("scenes") && parent.ends_with("assets") => {
                parent.to_path_buf()
            }
            _ => dir,
        }
    }

    pub(crate) fn model_asset_root(&self) -> Result<PathBuf, UiMessage> {
        if let Some(root) = self.project_root() {
            if let Ok(manifest) = ProjectManifest::read(&root.join(MANIFEST)) {
                return manifest.resolve_asset_root(&root);
            }
        }
        Ok(self.asset_root())
    }

    pub(crate) fn project_manifest_path(&self) -> Option<PathBuf> {
        project_manifest_for_scene(self.path.as_deref())
    }

    pub(crate) fn project_root(&self) -> Option<PathBuf> {
        find_project_root(&self.scene_dir())
    }

    pub(crate) fn project_mechanics(&self) -> &[MechanicDef] {
        &self.state.project_mechanics
    }

    pub(crate) fn can_edit_project_mechanics(&self) -> bool {
        self.mechanics
            .as_ref()
            .is_some_and(|project| project.editable)
    }

    pub(crate) fn project_mechanics_dirty(&self) -> bool {
        self.mechanics
            .as_ref()
            .is_some_and(|project| project.saved != self.state.project_mechanics)
    }

    pub(crate) fn edit_project_mechanics(
        &mut self,
        edit: impl FnOnce(&mut Scene, &mut Vec<MechanicDef>),
    ) -> Result<(), UiMessage> {
        if !self.can_edit_project_mechanics() {
            return Err(message!(MechanicProjectUnavailable));
        }
        let mut scene = self.state.scene.clone();
        let mut defs = self.state.project_mechanics.clone();
        edit(&mut scene, &mut defs);
        validate_mechanic_defs(&defs).map_err(|error| message!(MechanicEditFailed, error))?;
        scene
            .to_ron()
            .map_err(|error| message!(MechanicEditFailed, error))?;
        if scene != self.state.scene || defs != self.state.project_mechanics {
            self.history.execute(
                DocumentChange {
                    scene,
                    project_mechanics: Some(defs),
                },
                &mut self.state,
            );
        }
        Ok(())
    }

    pub(crate) fn save_project_mechanics(&mut self) -> Result<Option<PathBuf>, UiMessage> {
        if !self.project_mechanics_dirty() {
            return Ok(None);
        }
        let project = self.mechanics.as_mut().unwrap();
        let mut manifest = ProjectManifest::read(&project.manifest)?;
        if manifest.mechanics != project.saved {
            return Err(message!(MechanicManifestChanged));
        }
        manifest.mechanics.clone_from(&self.state.project_mechanics);
        manifest.save(&project.manifest)?;
        project.saved = manifest.mechanics;
        Ok(Some(project.manifest.clone()))
    }

    pub(crate) fn selected(&self) -> Option<&SceneEntity> {
        self.selection.and_then(|id| self.state.scene.entity(id))
    }

    pub(crate) fn create(
        &mut self,
        parent: Option<EntityId>,
        locale: Locale,
    ) -> Result<(), SceneError> {
        let mut next = self.state.scene.clone();
        let id = next.spawn(tr(locale, TextKey::Entity), parent)?;
        self.commit(next);
        self.selection = Some(id);
        Ok(())
    }

    pub(crate) fn delete(&mut self, id: EntityId) -> Result<(), SceneError> {
        let mut next = self.state.scene.clone();
        next.remove_subtree(id)?;
        self.commit(next);
        Ok(())
    }

    pub(crate) fn reparent(
        &mut self,
        id: EntityId,
        parent: Option<EntityId>,
    ) -> Result<(), SceneError> {
        let mut next = self.state.scene.clone();
        next.reparent(id, parent)?;
        self.commit(next);
        Ok(())
    }

    pub(crate) fn rename(&mut self, id: EntityId, name: String) -> Result<(), SceneError> {
        let mut next = self.state.scene.clone();
        *next.name_mut(id).ok_or(SceneError::UnknownEntity(id))? = name;
        self.commit(next);
        Ok(())
    }

    pub(crate) fn edit(&mut self, entity: SceneEntity) -> Result<(), SceneError> {
        let id = entity.id();
        let mut next = self.state.scene.clone();
        *next.name_mut(id).ok_or(SceneError::UnknownEntity(id))? = entity.name;
        *next.transform_mut(id).unwrap() = entity.transform;
        *next.sprite_mut(id).unwrap() = entity.sprite;
        *next.camera_mut(id).unwrap() = entity.camera;
        *next.rigid_body_mut(id).unwrap() = entity.rigid_body;
        *next.collider_mut(id).unwrap() = entity.collider;
        *next.is_trigger_mut(id).unwrap() = entity.is_trigger;
        *next.health_mut(id).unwrap() = entity.health;
        *next.damage_mut(id).unwrap() = entity.damage;
        *next.script_mut(id).unwrap() = entity.script;
        *next.sprite_animation_mut(id).unwrap() = entity.sprite_animation;
        *next.audio_source_mut(id).unwrap() = entity.audio_source;
        *next.mechanics_mut(id).unwrap() = entity.mechanics;
        // Use the same component validation as opening the document.
        Scene::from_ron(&next.to_ron()?)?;
        self.commit(next);
        Ok(())
    }

    pub(crate) fn assign_sprite_asset(&mut self, asset: AssetId) -> Result<(), UiMessage> {
        let mut entity = self
            .selected()
            .cloned()
            .ok_or(message!(SelectEntityFirst))?;
        let sprite = entity.sprite.as_mut().ok_or(message!(AddSpriteFirst))?;
        sprite.asset_id = Some(asset);
        self.edit(entity)
            .map_err(|error| UiMessage::from(error.to_string()))
    }

    pub(crate) fn assign_audio_asset(&mut self, asset: AssetId) -> Result<(), UiMessage> {
        let mut entity = self
            .selected()
            .cloned()
            .ok_or(message!(SelectEntityFirst))?;
        let source = entity
            .audio_source
            .as_mut()
            .ok_or(message!(AddAudioFirst))?;
        source.asset_id = asset;
        self.edit(entity)
            .map_err(|error| UiMessage::from(error.to_string()))
    }

    pub(crate) fn move_entity(
        &mut self,
        id: EntityId,
        translation: [f32; 2],
    ) -> Result<(), SceneError> {
        let mut entity = self
            .state
            .scene
            .entity(id)
            .cloned()
            .ok_or(SceneError::UnknownEntity(id))?;
        entity.transform.translation = translation;
        self.edit(entity)
    }

    pub(crate) fn navigate(&mut self, redo: bool) {
        if redo {
            self.history.redo(&mut self.state);
        } else {
            self.history.undo(&mut self.state);
        }
        self.validate_selection();
    }

    pub(crate) fn history_target(&mut self) -> (&mut CommandStack<EditState>, &mut EditState) {
        (&mut self.history, &mut self.state)
    }

    fn commit(&mut self, next: Scene) {
        if next != self.state.scene {
            self.history.execute(
                DocumentChange {
                    scene: next,
                    project_mechanics: None,
                },
                &mut self.state,
            );
            self.validate_selection();
        }
    }

    pub(crate) fn validate_selection(&mut self) {
        if self.selected().is_none() {
            self.selection = None;
        }
    }

    fn snapshot(
        scene: &Scene,
        dir: Option<&Path>,
        prefix: &str,
    ) -> Result<NamedTempFile, SceneError> {
        let mut builder = Builder::new();
        builder.prefix(prefix).suffix(".ron");
        let mut file = match dir {
            Some(dir) => builder.tempfile_in(dir),
            None => builder.tempfile(),
        }
        .map_err(SceneError::Io)?;
        file.write_all(scene.to_ron()?.as_bytes())
            .map_err(SceneError::Io)?;
        file.as_file().sync_all().map_err(SceneError::Io)?;
        Ok(file)
    }

    fn play_source(&self) -> Result<PlaySource, UiMessage> {
        if let Some(path) = self.path.as_ref().filter(|path| {
            !self.scene_dirty()
                && Scene::load(path).is_ok_and(|on_disk| on_disk == self.state.scene)
        }) {
            return Ok(PlaySource::Saved(path.clone()));
        }
        self.play_snapshot(self.scene()).map(PlaySource::Snapshot)
    }

    pub(crate) fn play_manifest(&self) -> Result<Option<NamedTempFile>, UiMessage> {
        if !self.project_mechanics_dirty() {
            return Ok(None);
        }
        let path = &self.mechanics.as_ref().unwrap().manifest;
        let mut manifest = ProjectManifest::read(path)?;
        manifest.mechanics.clone_from(&self.state.project_mechanics);
        let write_error = |error: io::Error| message!(CouldNotWritePath, path.display(), error);
        let mut file = Builder::new()
            .prefix(".nova-play-project-")
            .suffix(".ron")
            .tempfile()
            .map_err(write_error)?;
        let text = ron::to_string(&manifest)
            .map_err(|error| message!(InvalidProjectManifest, path.display(), error))?;
        file.write_all(text.as_bytes()).map_err(write_error)?;
        Ok(Some(file))
    }

    fn play_snapshot(&self, scene: &Scene) -> Result<NamedTempFile, UiMessage> {
        let dir = self.scene_dir();
        let game_root = self.project_root().unwrap_or_else(|| dir.clone());
        let needs_scene_dir = game_root.join(nova_core::DATABASE_FILE_NAME).is_file()
            || game_root.join("tilemap.ron").is_file()
            || scene
                .tilemap
                .iter()
                .flat_map(|map| &map.tilesets)
                .any(|set| set.asset_id.is_none() && set.asset_path.is_some())
            || scene
                .mechanics
                .iter()
                .chain(self.project_mechanics())
                .any(|def| matches!(def.script, MechanicScriptSource::File(_)))
            || scene
                .stage
                .as_ref()
                .is_some_and(|stage| matches!(&stage.background, Some(StageBackground::Path(_))))
            || scene.entities().iter().any(|entity| {
                scene.entity_script(entity).is_some()
                    || scene.entity_sprite(entity).is_some_and(|sprite| {
                        sprite.asset_id.is_none() && sprite.asset_path.is_some()
                    })
            });
        Self::snapshot(
            scene,
            needs_scene_dir.then_some(dir.as_path()),
            ".nova-play-",
        )
        .map_err(|error| {
            if needs_scene_dir {
                message!(WriteAdjacentSnapshotFailed, dir.display(), error)
            } else {
                message!(WritePlaySnapshotFailed, error)
            }
        })
    }
}

pub(crate) fn find_project_root(from: &Path) -> Option<PathBuf> {
    from.ancestors()
        .find(|dir| dir.join(MANIFEST).is_file())
        .map(Path::to_path_buf)
}

enum PlaySource {
    Saved(PathBuf),
    Snapshot(NamedTempFile),
}

impl PlaySource {
    fn path(&self) -> &Path {
        match self {
            Self::Saved(path) => path,
            Self::Snapshot(file) => file.path(),
        }
    }
}

pub(crate) struct Playback {
    child: Child,
    source: PlaySource,
    _project_manifest: Option<NamedTempFile>,
}

impl Playback {
    pub(crate) fn launch(
        document: &Document,
        embedded_map: Option<&nova_core::Tilemap>,
        logs: &LogBuffer,
        ctx: &egui::Context,
    ) -> Result<Self, UiMessage> {
        let editor = env::current_exe().map_err(|error| UiMessage::from(error.to_string()))?;
        let search_path = env::var_os("PATH");
        let runtime = resolve_sibling_binary(&editor, "nova_runtime", search_path.as_deref())?;
        let source = if let Some(map) =
            embedded_map.filter(|map| Some(*map) != document.scene().tilemap.as_ref())
        {
            let mut preview = document.scene().clone();
            preview.tilemap = Some(map.clone());
            PlaySource::Snapshot(document.play_snapshot(&preview)?)
        } else {
            document.play_source()?
        };
        let project_manifest = document.play_manifest()?;
        let mut command = Process::new(&runtime);
        if let Some(root) = document.project_root() {
            command.arg("--project").arg(root);
        } else {
            command.current_dir(document.scene_dir());
        }
        if let Some(manifest) = &project_manifest {
            command.arg("--project-manifest").arg(manifest.path());
        }
        if document.scene().level_3d.is_some() {
            command
                .arg("--model-assets")
                .arg(document.model_asset_root()?);
        }
        let child = command
            .arg("--assets")
            .arg(document.asset_root())
            .arg(source.path())
            .env("NO_COLOR", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| message!(LaunchRuntimeFailed, runtime.display(), error))?;
        let mut playback = Self {
            child,
            source,
            _project_manifest: project_manifest,
        };
        let stdout = playback
            .child
            .stdout
            .take()
            .ok_or(message!(CaptureRuntimeStdoutFailed))?;
        let stderr = playback
            .child
            .stderr
            .take()
            .ok_or(message!(CaptureRuntimeStderrFailed))?;
        logs.forward_runtime(stdout, false, ctx)
            .and_then(|_| logs.forward_runtime(stderr, true, ctx))
            .map_err(|error| message!(StartRuntimeLogReaderFailed, error))?;
        Ok(playback)
    }

    pub(crate) fn snapshot_path(&self) -> Option<&Path> {
        match &self.source {
            PlaySource::Snapshot(file) => Some(file.path()),
            PlaySource::Saved(_) => None,
        }
    }

    pub(crate) fn poll(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) && self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_core::{
        AudioSource, Camera2D, Collider, Damage, Health, RigidBody, Script, Sprite,
        SpriteAnimation, SpriteClip, SpriteFrames,
    };

    #[test]
    fn moved_source_project_cannot_restore_shared_definitions_in_destination() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let destination = root.path().join("destination");
        let (_, original) = crate::project::create_project(&source, "Source").unwrap();
        let (_, entry) = crate::project::create_project(&destination, "Destination").unwrap();
        let source_def = nova_scripting::mechanics::find_mechanic_template("world_event")
            .unwrap()
            .to_mechanic_def();
        let dest_def = nova_scripting::mechanics::find_mechanic_template("world_weather")
            .unwrap()
            .to_mechanic_def();
        let dest_manifest = destination.join(MANIFEST);
        let mut manifest = ProjectManifest::read(&dest_manifest).unwrap();
        manifest.mechanics.push(dest_def.clone());
        manifest.save(&dest_manifest).unwrap();

        let mut doc = Document::open(&original).unwrap();
        doc.edit_project_mechanics(|_, defs| defs.push(source_def))
            .unwrap();
        doc.save_project_mechanics().unwrap();
        assert!(doc.history.can_undo());
        std::fs::rename(&source, root.path().join("moved")).unwrap();
        doc.save(&entry.with_file_name("copy.ron")).unwrap();
        assert!(!doc.history.can_undo());
        doc.navigate(false);
        assert_eq!(doc.project_mechanics(), std::slice::from_ref(&dest_def));
        assert!(doc.save_project_mechanics().unwrap().is_none());
        assert_eq!(
            ProjectManifest::read(&dest_manifest).unwrap().mechanics,
            vec![dest_def]
        );
    }

    #[test]
    fn first_project_save_retains_scene_undo_and_redo() {
        let root = tempfile::tempdir().unwrap();
        let (_, entry) = crate::project::create_project(root.path(), "Project").unwrap();
        let mut doc = Document::new(Scene::new("Test"), None);
        doc.create(None, Locale::En).unwrap();
        let entity = doc.selection.unwrap();
        doc.rename(entity, "Hero".into()).unwrap();
        doc.navigate(false);
        doc.save(&entry).unwrap();
        assert!(doc.history.can_undo());
        assert!(doc.history.can_redo());
        doc.navigate(true);
        assert_eq!(doc.scene().entity(entity).unwrap().name, "Hero");
        doc.navigate(false);
        doc.navigate(false);
        assert!(doc.scene().entity(entity).is_none());
        assert!(doc.can_edit_project_mechanics());
    }

    #[test]
    fn untitled_scene_loads_project_mechanics_on_first_save() {
        let root = tempfile::tempdir().unwrap();
        let manifest_path = root.path().join(MANIFEST);
        let def = nova_scripting::mechanics::find_mechanic_template("world_event")
            .unwrap()
            .to_mechanic_def();
        ProjectManifest {
            version: 1,
            name: "Project".into(),
            entry_scene: "scenes/test.ron".into(),
            asset_root: None,
            input_map: None,
            mechanics: vec![def.clone()],
            display: None,
        }
        .save(&manifest_path)
        .unwrap();
        assert_eq!(project_manifest_for_scene(None), None);
        let mut doc = Document::new(Scene::new("Test"), None);
        assert!(doc.project_mechanics().is_empty());
        let scenes = root.path().join("scenes");
        std::fs::create_dir(&scenes).unwrap();
        doc.save(&scenes.join("test.ron")).unwrap();
        assert_eq!(doc.project_mechanics(), &[def]);
        assert!(doc.can_edit_project_mechanics());
    }

    #[test]
    fn display_settings_can_be_saved_without_losing_the_project_input_map() {
        use nova_core::{DisplayOrientation, DisplaySettings, InputKey};

        let root = tempfile::tempdir().unwrap();
        let (_, entry) = crate::project::create_project(root.path(), "Game").unwrap();
        let path = entry.parent().unwrap().parent().unwrap().join(MANIFEST);
        std::fs::remove_file(&path).unwrap();
        let doc = Document::new(Scene::load(&entry).unwrap(), Some(entry));
        assert!(!doc.can_edit_project_mechanics());
        std::fs::write(
            &path,
            r#"(version: 1, name: "Game", entry_scene: "scenes/main.ron", input_map: Some((bindings: {"jump": [KeyJ]})))"#,
        )
        .unwrap();
        assert_eq!(doc.project_manifest_path().as_deref(), Some(path.as_path()));
        let mut manifest = ProjectManifest::read(&path).unwrap();
        let display = DisplaySettings {
            orientation: DisplayOrientation::Portrait,
            resolution: (1080, 1920),
        };
        manifest.display = Some(display);
        manifest.save(&path).unwrap();
        let saved = ProjectManifest::read(&path).unwrap();
        assert_eq!(saved.display, Some(display));
        assert_eq!(saved.input_map.unwrap().bindings["jump"], [InputKey::KeyJ]);
    }

    #[test]
    fn moving_an_entity_undoes_the_entire_move_and_skips_unchanged_positions() {
        let mut scene = Scene::new("Test");
        let id = scene.spawn("Entity", None).unwrap();
        scene.transform_mut(id).unwrap().translation = [13.0, -8.0];
        let mut doc = Document::new(scene.clone(), None);
        doc.move_entity(id, [13.0, -8.0]).unwrap();
        assert!(!doc.history.can_undo());
        doc.move_entity(id, [-32.0, 64.0]).unwrap();
        let moved = doc.scene().clone();
        assert_eq!(
            moved.entity(id).unwrap().transform.translation,
            [-32.0, 64.0]
        );
        doc.navigate(false);
        assert_eq!(doc.scene(), &scene);
        assert!(!doc.history.can_undo());
        doc.navigate(true);
        assert_eq!(doc.scene(), &moved);
    }

    #[test]
    fn audio_source_add_edit_assignment_and_removal_are_undoable() {
        let mut scene = Scene::new("Test");
        let id = scene.spawn("Speaker", None).unwrap();
        let mut doc = Document::new(scene.clone(), None);
        let assigned = AssetId::new("imported-chime").unwrap();
        assert!(doc.assign_audio_asset(assigned.clone()).is_err());
        doc.selection = Some(id);
        assert!(doc.assign_audio_asset(assigned.clone()).is_err());
        assert!(!doc.history.can_undo());

        let mut entity = doc.selected().unwrap().clone();
        entity.audio_source = Some(AudioSource {
            asset_id: AssetId::new("first-chime").unwrap(),
            volume: 1.0,
            looping: false,
            autoplay: true,
        });
        doc.edit(entity.clone()).unwrap();
        let added = doc.scene().clone();
        let audio = entity.audio_source.as_mut().unwrap();
        audio.asset_id = AssetId::new("second-chime").unwrap();
        audio.volume = 0.25;
        audio.looping = true;
        audio.autoplay = false;
        doc.edit(entity.clone()).unwrap();
        let edited = doc.scene().clone();
        entity.audio_source.as_mut().unwrap().volume = 2.0;
        assert!(doc.edit(entity).is_err());

        doc.assign_audio_asset(assigned.clone()).unwrap();
        let assigned_scene = doc.scene().clone();
        let mut expected = edited.entity(id).unwrap().audio_source.clone().unwrap();
        expected.asset_id = assigned;
        assert_eq!(
            doc.selected().unwrap().audio_source.as_ref(),
            Some(&expected)
        );
        let mut entity = doc.selected().unwrap().clone();
        entity.audio_source = None;
        doc.edit(entity).unwrap();
        assert_eq!(doc.scene(), &scene);

        for previous in [&assigned_scene, &edited, &added, &scene] {
            doc.navigate(false);
            assert_eq!(doc.scene(), previous);
        }
        assert!(!doc.history.can_undo());
        for next in [&added, &edited, &assigned_scene, &scene] {
            doc.navigate(true);
            assert_eq!(doc.scene(), next);
        }
    }

    #[test]
    fn a_new_scene_uses_the_working_directories_assets_folder() {
        let checkout = tempfile::tempdir().unwrap();
        let assets = checkout.path().join("assets");
        std::fs::create_dir(&assets).unwrap();
        let doc = Document::new(Scene::new("New"), None);
        assert_eq!(doc.asset_root_at(checkout.path().into()), assets);
    }

    #[test]
    fn a_sibling_assets_directory_only_takes_precedence_in_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scenes = root.join("scenes");
        let assets = root.join("assets");
        std::fs::create_dir(&scenes).unwrap();
        std::fs::create_dir(&assets).unwrap();
        let doc = Document::new(Scene::new("Test"), Some(scenes.join("entry.ron")));
        assert_eq!(doc.asset_root(), scenes);
        std::fs::write(root.join("project.ron"), "").unwrap();
        assert_eq!(doc.asset_root(), assets);
    }

    #[test]
    fn configured_model_root_keeps_existing_sprite_assets_available_to_play() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scene = root.join("scenes/main.ron");
        let assets = root.join("assets");
        std::fs::create_dir_all(scene.parent().unwrap()).unwrap();
        std::fs::create_dir(&assets).unwrap();
        std::fs::create_dir(root.join("media")).unwrap();
        std::fs::write(
            root.join(MANIFEST),
            r#"(version: 1, name: "Test", entry_scene: "scenes/main.ron", asset_root: "media")"#,
        )
        .unwrap();
        std::fs::write(
            assets.join("sprite.png"),
            include_bytes!("../../../assets/textures/orbital-relay.png"),
        )
        .unwrap();
        let record = nova_assets::AssetRegistry::import_file(&assets, "sprite.png").unwrap();
        let mut game = Scene::new("Test");
        let id = game.spawn("Actor", None).unwrap();
        *game.sprite_mut(id).unwrap() = Some(Sprite {
            asset_id: Some(record.id.clone()),
            asset_path: None,
            color: [1.0; 4],
            size: [32.0; 2],
        });
        game.save(&scene).unwrap();
        let doc = Document::open(&scene).unwrap();
        let registry = nova_assets::AssetRegistry::load_imported_dir(doc.asset_root()).unwrap();
        assert!(registry.get(&record.id).is_some());
    }

    #[test]
    fn opens_projects_with_a_configured_asset_root_that_does_not_exist_yet() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scene = root.join("scenes/main.ron");
        std::fs::create_dir_all(scene.parent().unwrap()).unwrap();
        Scene::new("Test").save(&scene).unwrap();
        std::fs::write(
            root.join(MANIFEST),
            r#"(version: 1, name: "Test", entry_scene: "scenes/main.ron", asset_root: "media/models-and-textures")"#,
        )
        .unwrap();
        assert!(crate::project::open_project(root).is_ok());
        assert!(!root.join("media").exists());
    }

    #[test]
    fn imports_models_under_the_projects_configured_asset_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scene = root.join("scenes/main.ron");
        let assets = root.join("media/models-and-textures");
        std::fs::create_dir_all(scene.parent().unwrap()).unwrap();
        std::fs::write(&scene, Scene::new("Test").to_ron().unwrap()).unwrap();
        std::fs::write(
            root.join(MANIFEST),
            r#"(version: 1, name: "Test", entry_scene: "scenes/main.ron", asset_root: "media/models-and-textures")"#,
        )
        .unwrap();
        let doc = Document::open(&scene).unwrap();
        let source = root.join("triangle.obj");
        std::fs::write(&source, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();

        let (model, _) =
            nova_core::model3d::import_model(&doc.model_asset_root().unwrap(), &source).unwrap();
        assert!(assets.join(&model.path).is_file());
        assert!(!root.join("assets").exists());
        assert!(crate::project::open_project(root).is_ok());
    }

    #[test]
    fn script_and_animation_add_edit_and_remove_are_undoable() {
        let mut scene = Scene::new("Test");
        let id = scene.spawn("Actor", None).unwrap();
        *scene.sprite_mut(id).unwrap() = Some(Sprite {
            asset_id: None,
            asset_path: Some("atlas.png".into()),
            color: [1.0; 4],
            size: [32.0; 2],
        });
        let mut doc = Document::new(scene.clone(), None);
        let mut draft = scene.entity(id).unwrap().clone();
        draft.script = Some(Script {
            path: "actor.rhai".into(),
        });
        draft.sprite_animation = Some(SpriteAnimation {
            frames: SpriteFrames::Grid {
                frame_size: [16, 16],
                columns: 2,
                rows: 1,
            },
            clips: [(
                "idle".into(),
                SpriteClip {
                    frames: vec![0],
                    fps: 6,
                    looping: true,
                },
            )]
            .into(),
            initial_clip: "idle".into(),
            triggers: Vec::new(),
        });
        doc.edit(draft.clone()).unwrap();
        let added = doc.scene().clone();
        draft.script.as_mut().unwrap().path = "scripts/move.rhai".into();
        let animation = draft.sprite_animation.as_mut().unwrap();
        animation.clips.insert(
            "move".into(),
            SpriteClip {
                frames: vec![1, 0],
                fps: 12,
                looping: false,
            },
        );
        animation.initial_clip = "move".into();
        doc.edit(draft.clone()).unwrap();
        let edited = doc.scene().clone();
        assert_eq!(Scene::from_ron(&edited.to_ron().unwrap()).unwrap(), edited);

        let mut invalid = draft.clone();
        invalid.script.as_mut().unwrap().path = "../bad.rhai".into();
        assert!(doc.edit(invalid).is_err());
        draft
            .sprite_animation
            .as_mut()
            .unwrap()
            .clips
            .get_mut("move")
            .unwrap()
            .fps = 0;
        assert!(doc.edit(draft.clone()).is_err());
        assert_eq!(doc.scene(), &edited);

        draft.script = None;
        draft.sprite_animation = None;
        doc.edit(draft).unwrap();
        assert_eq!(doc.scene(), &scene);
        for previous in [&edited, &added, &scene] {
            doc.navigate(false);
            assert_eq!(doc.scene(), previous);
        }
        for next in [&added, &edited, &scene] {
            doc.navigate(true);
            assert_eq!(doc.scene(), next);
        }
    }

    #[test]
    fn inspector_edits_preserve_audio_source_through_undo_and_save() {
        let scene = Scene::from_ron(include_str!("../../../assets/scenes/audio.ron")).unwrap();
        let mut draft = scene.entities()[0].clone();
        let id = draft.id();
        let audio = draft.audio_source.clone().unwrap();
        let mut doc = Document::new(scene, None);
        draft.script = Some(Script {
            path: "chime.rhai".into(),
        });
        doc.edit(draft).unwrap();
        doc.navigate(false);
        doc.navigate(true);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        doc.save(&path).unwrap();
        let saved = Document::open(&path).unwrap();
        let entity = saved.scene().entity(id).unwrap();
        assert_eq!(entity.audio_source.as_ref(), Some(&audio));
        assert_eq!(entity.script.as_ref().unwrap().path, "chime.rhai");
    }

    #[test]
    fn assigning_a_sprite_asset_undoes_and_redoes_without_changing_the_legacy_path() {
        let mut scene = Scene::new("Test");
        let id = scene.spawn("Sprite", None).unwrap();
        *scene.sprite_mut(id).unwrap() = Some(Sprite {
            asset_id: Some(AssetId::new("previous").unwrap()),
            asset_path: Some("legacy.png".into()),
            color: [1.0; 4],
            size: [32.0; 2],
        });
        let mut doc = Document::new(scene.clone(), None);
        let imported = AssetId::new("imported").unwrap();
        assert!(doc.assign_sprite_asset(imported.clone()).is_err());
        assert!(!doc.history.can_undo());
        doc.selection = Some(id);
        doc.assign_sprite_asset(imported.clone()).unwrap();
        let assigned = doc.selected().unwrap().sprite.as_ref().unwrap();
        assert_eq!(assigned.asset_id.as_ref(), Some(&imported));
        assert_eq!(assigned.asset_path.as_deref(), Some("legacy.png"));
        let edited = doc.scene().clone();
        doc.navigate(false);
        assert_eq!(doc.scene(), &scene);
        doc.navigate(true);
        assert_eq!(doc.scene(), &edited);
    }

    #[test]
    fn hierarchy_commands_restore_ids_order_and_subtrees() {
        let mut doc = Document::new(Scene::new("Test"), None);
        doc.create(None, Locale::En).unwrap();
        let root = doc.selection.unwrap();
        doc.create(Some(root), Locale::En).unwrap();
        let child = doc.selection.unwrap();
        doc.rename(child, "Child".into()).unwrap();
        let tree = doc.scene().clone();
        assert!(matches!(
            doc.reparent(root, Some(child)),
            Err(SceneError::Cycle(_))
        ));
        doc.reparent(child, None).unwrap();
        assert_eq!(doc.selected().unwrap().parent(), None);
        doc.navigate(false);
        assert_eq!(doc.scene(), &tree);
        doc.delete(root).unwrap();
        assert!(doc.scene().entities().is_empty());
        assert_eq!(doc.selection, None);
        doc.navigate(false);
        assert_eq!(doc.scene(), &tree);
        doc.navigate(false);
        assert_eq!(doc.scene().entity(child).unwrap().name, "Entity");
        doc.navigate(false);
        assert!(doc.scene().entity(child).is_none());
        for _ in 0..3 {
            doc.navigate(true);
        }
        assert!(doc.scene().entities().is_empty());
    }

    #[test]
    fn inspector_commit_updates_and_restores_all_editable_fields() {
        let mut scene = Scene::new("Test");
        let id = scene.spawn("Entity", None).unwrap();
        let mut doc = Document::new(scene, None);
        let old = doc.scene().entity(id).unwrap().clone();
        let mut draft = old.clone();
        draft.name = "Player".into();
        draft.transform.translation = [5.0, -8.0];
        draft.transform.rotation = 0.5;
        draft.transform.scale = [2.0, 1.0];
        draft.sprite = Some(Sprite {
            color: [1.0; 4],
            size: [8.0, 8.0],
            asset_id: None,
            asset_path: None,
        });
        draft.camera = Some(Camera2D {
            zoom: 1.5,
            ..Camera2D::default()
        });
        draft.rigid_body = Some(RigidBody::Dynamic {
            velocity: [1.0, 2.0],
        });
        draft.collider = Some(Collider::Circle { radius: 4.0 });
        doc.edit(draft.clone()).unwrap();
        let mut invalid = draft.clone();
        invalid.collider = Some(Collider::Circle { radius: 0.0 });
        assert!(doc.edit(invalid).is_err());
        assert_eq!(doc.scene().entity(id), Some(&draft));
        assert!(doc.dirty());
        doc.navigate(false);
        assert_eq!(doc.scene().entity(id), Some(&old));
        assert!(!doc.dirty());
        doc.navigate(true);
        assert_eq!(doc.scene().entity(id), Some(&draft));
    }

    #[test]
    fn combat_components_and_trigger_toggle_are_undoable() {
        let mut scene = Scene::new("Test");
        let id = scene.spawn("Entity", None).unwrap();
        *scene.collider_mut(id).unwrap() = Some(Collider::Circle { radius: 4.0 });
        let mut doc = Document::new(scene, None);
        let original = doc.scene().entity(id).unwrap().clone();
        let mut added = original.clone();
        added.is_trigger = true;
        added.health = Some(Health {
            current: 80.0,
            max: 100.0,
            invulnerable_secs: 0.25,
        });
        added.damage = Some(Damage {
            amount: 5.0,
            knockback: 10.0,
        });
        doc.edit(added.clone()).unwrap();

        let mut edited = added.clone();
        edited.health.as_mut().unwrap().current = 50.0;
        edited.damage.as_mut().unwrap().knockback = 20.0;
        doc.edit(edited.clone()).unwrap();

        let mut invalid = edited.clone();
        invalid.health.as_mut().unwrap().max = 40.0;
        assert!(matches!(
            doc.edit(invalid),
            Err(SceneError::InvalidHealth(_))
        ));
        let mut invalid = edited.clone();
        invalid.damage.as_mut().unwrap().amount = -1.0;
        assert!(matches!(
            doc.edit(invalid),
            Err(SceneError::InvalidDamage(_))
        ));
        assert_eq!(doc.scene().entity(id), Some(&edited));

        doc.edit(original.clone()).unwrap();
        assert_eq!(doc.scene().entity(id), Some(&original));
        for state in [&edited, &added, &original] {
            doc.navigate(false);
            assert_eq!(doc.scene().entity(id), Some(state));
        }
        for state in [&added, &edited, &original] {
            doc.navigate(true);
            assert_eq!(doc.scene().entity(id), Some(state));
        }
    }

    #[test]
    fn inspector_edits_and_save_preserve_sprite_animation() {
        let scene = Scene::from_ron(include_str!("../../../assets/scenes/animated.ron")).unwrap();
        let mut doc = Document::new(scene, None);
        let mut draft = doc
            .scene()
            .entities()
            .iter()
            .find(|entity| entity.sprite_animation.is_some())
            .unwrap()
            .clone();
        let id = draft.id();
        let animation = draft.sprite_animation.clone();
        draft.name = "Edited animated sprite".into();
        doc.edit(draft).unwrap();
        doc.navigate(false);
        doc.navigate(true);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        doc.save(&path).unwrap();
        let saved = Scene::load(path).unwrap();
        let entity = saved.entity(id).unwrap();
        assert_eq!(entity.name, "Edited animated sprite");
        assert_eq!(entity.sprite_animation, animation);
    }

    #[test]
    fn undo_and_redo_entity_edits_preserve_the_saved_tilemap() {
        let mut doc = Document::new(Scene::new("Map"), None);
        doc.create(None, Locale::En).unwrap();
        let map = nova_core::Tilemap::new([16, 16], 2, 2);
        doc.replace_tilemap(Some(map.clone()));
        for redo in [false, true] {
            doc.navigate(redo);
            assert_eq!(doc.scene().tilemap, Some(map.clone()));
        }
    }

    #[test]
    fn play_reuses_a_clean_saved_scripted_scene_without_writing_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        let scene = Scene::from_ron(include_str!("../../../assets/scenes/scripted.ron")).unwrap();
        scene.save(&path).unwrap();
        let mut doc = Document::open(&path).unwrap();
        let source = doc.play_source().unwrap();
        assert!(matches!(&source, PlaySource::Saved(_)));
        assert_eq!(source.path(), path);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        doc.create(None, Locale::En).unwrap();
        assert!(matches!(
            doc.play_source().unwrap(),
            PlaySource::Snapshot(_)
        ));
        doc.path = Some(dir.path().join("missing").join("scene.ron"));
        let Err(error) = doc.play_source() else {
            panic!("expected a sibling snapshot error")
        };
        assert!(error
            .to_string()
            .contains("Relative scripts and textures require a writable scene directory"));
    }

    #[test]
    fn play_snapshots_the_open_scene_when_the_saved_file_has_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        let scene = Scene::from_ron(include_str!("../../../assets/scenes/scripted.ron")).unwrap();
        scene.save(&path).unwrap();
        let doc = Document::open(&path).unwrap();
        let replacement = Scene::new("Edited outside this window");
        replacement.save(&path).unwrap();

        assert!(!doc.dirty());
        let source = doc.play_source().unwrap();
        assert!(matches!(&source, PlaySource::Snapshot(_)));
        assert_ne!(source.path(), path);
        assert_eq!(source.path().parent(), path.parent());
        assert_eq!(Scene::load(source.path()).unwrap(), scene);
        assert_eq!(Scene::load(&path).unwrap(), replacement);
    }

    #[test]
    fn play_snapshot_keeps_scripted_scenes_beside_the_authored_scene() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        let scene = Scene::from_ron(include_str!("../../../assets/scenes/scripted.ron")).unwrap();
        let mut doc = Document::new(scene, Some(path.clone()));
        let mut draft = doc
            .scene()
            .entities()
            .iter()
            .find(|entity| entity.script.is_some())
            .unwrap()
            .clone();
        let id = draft.id();
        let script = draft.script.clone();
        draft.name = "Edited scripted entity".into();
        doc.edit(draft).unwrap();
        let snapshot = doc.play_snapshot(doc.scene()).unwrap();
        assert_eq!(snapshot.path().parent(), path.parent());
        let playback = Scene::load(snapshot.path()).unwrap();
        let entity = playback.entity(id).unwrap();
        assert_eq!(entity.name, "Edited scripted entity");
        assert_eq!(entity.script, script);
    }

    #[test]
    fn play_snapshot_preserves_mechanic_file_resolution_and_attachment_edits() {
        use nova_core::mechanics::{MechanicAttachment, MechanicScope};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        let mut scene = Scene::new("Mechanics");
        let id = scene.spawn("Player", None).unwrap();
        scene.mechanics.push(MechanicDef {
            id: "ability".into(),
            name: "Ability".into(),
            scope: MechanicScope::Character,
            description: String::new(),
            params: Vec::new(),
            script: MechanicScriptSource::File("ability.rhai".into()),
        });
        let mut doc = Document::new(scene, Some(path.clone()));
        let mut edited = doc.scene().entity(id).unwrap().clone();
        edited.mechanics.push(MechanicAttachment::new("ability"));
        doc.edit(edited).unwrap();
        let snapshot = doc.play_snapshot(doc.scene()).unwrap();
        assert_eq!(snapshot.path().parent(), path.parent());
        assert_eq!(&Scene::load(snapshot.path()).unwrap(), doc.scene());
        doc.navigate(false);
        assert!(doc.scene().entity(id).unwrap().mechanics.is_empty());
    }

    #[test]
    fn unsaved_play_keeps_each_scene_relative_world_asset_beside_the_scene() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        for (character, stage) in [
            ("script: Some((path: \"guide.rhai\"))", ""),
            (
                "sprite: Some((asset_path: Some(\"guide.png\"), color: (1.0, 1.0, 1.0, 1.0), size: (8.0, 8.0)))",
                "",
            ),
            (
                "",
                "stage: Some((size: (12.0, 12.0), background: Some(Path(\"forest.png\")))),",
            ),
        ] {
            let mut scene = Scene::from_ron(&format!(
                "(version: 2, name: \"Scene\", next_entity_id: 1, entities: [], {stage}
                 characters: {{\"guide\": (name: \"Guide\", {character})}})"
            ))
            .unwrap();
            if !character.is_empty() {
                scene.spawn_character("guide", None).unwrap();
            }
            scene.save(&path).unwrap();
            let mut doc = Document::open(&path).unwrap();
            doc.create(None, Locale::En).unwrap();
            let source = doc.play_source().unwrap();
            assert!(matches!(source, PlaySource::Snapshot(_)));
            assert_eq!(source.path().parent(), path.parent(), "{character}{stage}");
            assert_eq!(&Scene::load(source.path()).unwrap(), doc.scene());
        }
    }

    #[test]
    fn save_open_and_play_snapshot_keep_unsaved_changes_separate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        let mut doc = Document::new(Scene::new("Test"), None);
        doc.create(None, Locale::En).unwrap();
        doc.save(&path).unwrap();
        let id = doc.selection.unwrap();
        let mut sprite = doc.selected().unwrap().clone();
        sprite.sprite = Some(Sprite {
            asset_id: None,
            asset_path: Some("sprite.png".into()),
            color: [1.0; 4],
            size: [4.0; 2],
        });
        doc.edit(sprite).unwrap();
        doc.rename(id, "Unsaved".into()).unwrap();
        let snapshot = doc.play_snapshot(doc.scene()).unwrap();
        assert_eq!(snapshot.path().parent(), path.parent());
        assert_eq!(&Scene::load(snapshot.path()).unwrap(), doc.scene());
        assert!(doc.dirty());
        let reopened = Document::open(&path).unwrap();
        assert_eq!(reopened.scene().entity(id).unwrap().name, "Entity");
        assert!(!reopened.history.can_undo());
        assert_eq!(reopened.selection, None);
        doc.save(&path).unwrap();
        assert_eq!(Document::open(&path).unwrap().scene(), doc.scene());
        assert!(!doc.dirty());
    }
}
