use serde::{Deserialize, Serialize};

mod combat;
mod input;
mod scene;

pub use combat::{Damage, Health, HealthState};
pub use input::{InputKey, InputMap, InputState};
pub use scene::{
    AudioSource, Camera2D, Collider, EntityId, RigidBody, Scene, SceneEntity, SceneError, Script,
    Sprite, SpriteAnimation, SpriteClip, SpriteFrameRect, SpriteFrames, Transform2D, SCENE_VERSION,
};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Project {
    pub name: String,
    pub scenes: Vec<Scene>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_map: Option<InputMap>,
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            scenes: Vec::new(),
            input_map: None,
        }
    }

    pub fn from_ron(source: &str) -> Result<Self, ron::error::SpannedError> {
        match ron::from_str(source) {
            Ok(project) => Ok(project),
            Err(error) => LegacyProject::from_ron(source).ok_or(error),
        }
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyProject {
    name: String,
    scenes: Vec<LegacyScene>,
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
}
