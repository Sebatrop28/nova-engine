use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Project {
    pub name: String,
    pub scenes: Vec<Scene>,
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            scenes: Vec::new(),
        }
    }

    pub fn from_ron(source: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(source)
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Scene {
    pub name: String,
    pub entities: Vec<SceneEntity>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SceneEntity {
    pub name: String,
    pub position: [f32; 2],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_round_trips_through_ron() {
        let project = Project {
            name: "Example game".into(),
            scenes: vec![Scene {
                name: "Main scene".into(),
                entities: vec![SceneEntity {
                    name: "Player".into(),
                    position: [10.0, -4.5],
                }],
            }],
        };

        let source = project.to_ron().unwrap();
        assert_eq!(Project::from_ron(&source).unwrap(), project);
    }

    #[test]
    fn invalid_project_ron_returns_an_error() {
        assert!(Project::from_ron("(name: 5)").is_err());
    }
}
