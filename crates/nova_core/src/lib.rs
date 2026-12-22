use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod combat;
pub mod database;
mod input;
pub mod level3d;
pub mod mechanics;
pub mod model3d;
mod scene;
pub mod tilemap;
mod world;

pub use combat::{Damage, Health, HealthState};
pub use database::{
    Actor, Armor, Class, DatabaseError, DialogueAction, DialogueChoice, DialogueCondition,
    DialogueNode, DialogueTree, Enemy, EnemyTroop, EquipmentRef, Item, ItemEffect, Quest,
    QuestObjective, QuestReward, QuestStatus, RpgDatabase, RpgId, SaveLocation, SaveSlotData,
    SavedActor, Skill, Stats, SwitchDef, TargetScope, TroopMember, VariableDef, Weapon,
    DATABASE_FILE_NAME, DATABASE_VERSION, SAVE_SLOT_VERSION,
};
pub use input::{InputKey, InputMap, InputState};
pub use level3d::{
    ActionAnimation3d, AnimationSource3d, Camera3dConfig, Camera3dPreset, Character3d,
    CharacterAction3d, CharacterRole3d, CharacterTemplate3d, Fog3d, Level3d, Material3d, Object3d,
    PresetAnimation3d, PresetPose3d, Shape3d, SkyLighting3d, SkyPreset3d, Terrain3d, Transform3d,
};
pub use mechanics::{
    resolve_mechanic_def, validate_attachment_against_def, validate_mechanic_defs,
    MechanicAttachment, MechanicDef, MechanicError, MechanicParamDef, MechanicParamKind,
    MechanicParamValue, MechanicScope, MechanicScriptSource,
};
pub use model3d::{ModelAsset3d, ModelFormat3d};
pub use scene::{
    AnimationTrigger, AnimationTriggerCondition, AudioSource, Camera2D, Collider, EntityId,
    RigidBody, Scene, SceneEntity, SceneError, Script, Sprite, SpriteAnimation, SpriteClip,
    SpriteFrameRect, SpriteFrames, Transform2D, SCENE_VERSION,
};
pub use tilemap::{
    TileCell, TileCells, TileDirection, TileFlags, TileLayer, TileLayerKind, TilePassability,
    Tilemap, TilemapCamera, TilemapError, Tileset,
};
pub use world::{
    AtmospherePalette, AtmospherePreset, CharacterTemplate, Environment, Stage, StageBackground,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum DisplayOrientation {
    #[default]
    Sensor,
    Landscape,
    Portrait,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DisplaySettings {
    #[serde(default)]
    pub orientation: DisplayOrientation,
    pub resolution: (u32, u32),
}

impl DisplaySettings {
    pub fn oriented_resolution(self) -> (u32, u32) {
        let (width, height) = self.resolution;
        let (width, height) = (width.max(1), height.max(1));
        match self.orientation {
            DisplayOrientation::Landscape if width < height => (height, width),
            DisplayOrientation::Portrait if height < width => (height, width),
            _ => (width, height),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Project {
    pub name: String,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "manifest_path"
    )]
    pub entry_scene: Option<PathBuf>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "manifest_path"
    )]
    pub asset_root: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_map: Option<InputMap>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanics: Vec<MechanicDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<DisplaySettings>,
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            scenes: Vec::new(),
            entry_scene: None,
            asset_root: None,
            input_map: None,
            mechanics: Vec::new(),
            display: None,
        }
    }

    pub fn from_ron(source: &str) -> Result<Self, ron::error::SpannedError> {
        match ron::from_str(source) {
            Ok(project) => Ok(project),
            Err(error) => LegacyProject::from_ron(source).ok_or(error),
        }
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        validate_mechanic_defs(&self.mechanics)
            .map_err(|error| ron::Error::Message(format!("project mechanics: {error}")))?;
        for scene in &self.scenes {
            scene
                .validate_world()
                .map_err(|error| ron::Error::Message(format!("scene {:?}: {error}", scene.name)))?;
        }
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }
}

mod manifest_path {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::path::PathBuf;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<PathBuf>, D::Error> {
        PathBuf::deserialize(deserializer).map(Some)
    }

    pub fn serialize<S: Serializer>(
        path: &Option<PathBuf>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match path {
            Some(path) => path.serialize(serializer),
            None => serializer.serialize_none(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyProject {
    name: String,
    scenes: Vec<LegacyScene>,
    #[serde(default, deserialize_with = "manifest_path::deserialize")]
    entry_scene: Option<PathBuf>,
    #[serde(default, deserialize_with = "manifest_path::deserialize")]
    asset_root: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyScene {
    name: String,
    entities: Vec<LegacyEntity>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyEntity {
    name: String,
    position: [f32; 2],
}

impl LegacyProject {
    fn from_ron(source: &str) -> Option<Project> {
        let legacy: Self = ron::from_str(source).ok()?;
        let mut project = Project::new(legacy.name);
        project.entry_scene = legacy.entry_scene;
        project.asset_root = legacy.asset_root;
        for legacy_scene in legacy.scenes {
            let mut scene = Scene::new(legacy_scene.name);
            for entity in legacy_scene.entities {
                let id = scene.spawn(entity.name, None).ok()?;
                scene.transform_mut(id)?.translation = entity.position;
            }
            project.scenes.push(scene);
        }
        Some(project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_settings_are_optional_in_old_projects_and_round_trip() {
        let mut project =
            Project::from_ron(r#"(version: 1, name: "Old", entry_scene: "scenes/main.ron")"#)
                .unwrap();
        assert_eq!(project.display, None);
        let display = DisplaySettings {
            orientation: DisplayOrientation::Portrait,
            resolution: (1920, 1080),
        };
        assert_eq!(display.oriented_resolution(), (1080, 1920));
        project.display = Some(display);
        assert_eq!(
            Project::from_ron(&project.to_ron().unwrap()).unwrap(),
            project
        );
    }

    #[test]
    fn project_round_trips_through_ron() {
        let mut project = Project::new("Example game");
        let mut scene = Scene::new("Main scene");
        let player = scene.spawn("Player", None).unwrap();
        scene.transform_mut(player).unwrap().translation = [10.0, -4.5];
        project.scenes.push(scene);

        let source = project.to_ron().unwrap();
        assert_eq!(Project::from_ron(&source).unwrap(), project);
    }

    #[test]
    fn invalid_project_ron_returns_an_error() {
        assert!(Project::from_ron("(name: 5)").is_err());
    }

    #[test]
    fn project_manifest_paths_are_optional_and_round_trip_as_strings() {
        let legacy = Project::from_ron(r#"(name: "Game", scenes: [])"#).unwrap();
        assert_eq!(legacy.entry_scene, None);
        assert_eq!(legacy.asset_root, None);
        let output = legacy.to_ron().unwrap();
        assert!(!output.contains("entry_scene"));
        assert!(!output.contains("asset_root"));

        let manifest = Project::from_ron(
            r#"(version: 1, name: "Game", entry_scene: "scenes/main.ron", asset_root: "media")"#,
        )
        .unwrap();
        assert!(manifest.scenes.is_empty());
        assert_eq!(manifest.entry_scene, Some("scenes/main.ron".into()));
        assert_eq!(manifest.asset_root, Some("media".into()));
        let output = manifest.to_ron().unwrap();
        assert!(output.contains(r#"entry_scene: "scenes/main.ron""#));
        assert!(output.contains(r#"asset_root: "media""#));
        assert_eq!(Project::from_ron(&output).unwrap(), manifest);
    }

    #[test]
    fn project_input_map_is_optional_and_round_trips() {
        let previous = Project::from_ron(r#"(name: "Game", scenes: [])"#).unwrap();
        assert_eq!(previous.input_map, None);
        assert!(!previous.to_ron().unwrap().contains("input_map"));
        let project = Project::from_ron(
            r#"(name: "Game", scenes: [], input_map: Some((bindings: {"jump": [KeyJ]})))"#,
        )
        .unwrap();
        assert_eq!(
            project.input_map.as_ref().unwrap().bindings["jump"],
            [InputKey::KeyJ]
        );
        assert_eq!(
            Project::from_ron(&project.to_ron().unwrap()).unwrap(),
            project
        );
    }

    #[test]
    fn project_loads_bootstrap_scene_data() {
        let source = r#"(name: "Game", scenes: [(name: "Level", entities: [
            (name: "Player", position: (10.0, -4.5)),
        ])])"#;
        let project = Project::from_ron(source).unwrap();
        let player = &project.scenes[0].entities()[0];
        assert_eq!(player.name, "Player");
        assert_eq!(player.transform.translation, [10.0, -4.5]);
        assert_eq!(
            Project::from_ron(&project.to_ron().unwrap()).unwrap(),
            project
        );
    }

    #[test]
    fn bootstrap_project_accepts_runtime_manifest_paths() {
        let source = r#"(
            name: "Game",
            scenes: [(name: "Level", entities: [(name: "Player", position: (10.0, -4.5))])],
            entry_scene: "scenes/main.ron",
            asset_root: "media",
        )"#;
        let project = Project::from_ron(source).unwrap();
        assert_eq!(project.entry_scene, Some("scenes/main.ron".into()));
        assert_eq!(project.asset_root, Some("media".into()));
        assert_eq!(
            project.scenes[0].entities()[0].transform.translation,
            [10.0, -4.5]
        );
    }
}
