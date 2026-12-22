use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
};

/// Scope where a programmable mechanic can be attached and executed.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum MechanicScope {
    Character,
    Npc,
    World,
}

impl MechanicScope {
    pub fn is_entity_scope(self) -> bool {
        matches!(self, Self::Character | Self::Npc)
    }

    pub fn is_world_scope(self) -> bool {
        matches!(self, Self::World)
    }
}

impl fmt::Display for MechanicScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Character => f.write_str("Character"),
            Self::Npc => f.write_str("Npc"),
            Self::World => f.write_str("World"),
        }
    }
}

/// Discriminant for typed mechanic parameters.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum MechanicParamKind {
    Float,
    Int,
    Bool,
    String,
}

impl fmt::Display for MechanicParamKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Float => f.write_str("float"),
            Self::Int => f.write_str("int"),
            Self::Bool => f.write_str("bool"),
            Self::String => f.write_str("string"),
        }
    }
}

/// Typed configurable parameter value for a mechanic definition or attachment override.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum MechanicParamValue {
    Float(f64),
    Int(i64),
    Bool(bool),
    String(String),
}

impl MechanicParamValue {
    pub fn kind(&self) -> MechanicParamKind {
        match self {
            Self::Float(_) => MechanicParamKind::Float,
            Self::Int(_) => MechanicParamKind::Int,
            Self::Bool(_) => MechanicParamKind::Bool,
            Self::String(_) => MechanicParamKind::String,
        }
    }

    pub fn validate(&self, param_name: &str) -> Result<(), MechanicError> {
        if let Self::Float(value) = self {
            if !value.is_finite() {
                return Err(MechanicError::NonFiniteFloat(param_name.into()));
            }
        }
        Ok(())
    }
}

/// Declared parameter on a reusable mechanic definition.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MechanicParamDef {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub default: MechanicParamValue,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

impl MechanicParamDef {
    pub fn new(name: impl Into<String>, default: MechanicParamValue) -> Self {
        Self {
            name: name.into(),
            label: String::new(),
            default,
            description: String::new(),
        }
    }

    pub fn validate(&self) -> Result<(), MechanicError> {
        if !is_valid_param_name(&self.name) {
            return Err(MechanicError::InvalidParamName(self.name.clone()));
        }
        self.default.validate(&self.name)
    }
}

/// Rhai source for a mechanic: either stored inline in RON or referenced as a relative `.rhai` file.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum MechanicScriptSource {
    Inline(String),
    File(String),
}

impl MechanicScriptSource {
    pub fn is_valid_file_path(path: &str) -> bool {
        if path.is_empty()
            || path.contains(['\\', ':', '\0'])
            || path
                .split('/')
                .any(|component| matches!(component, "" | "." | ".."))
        {
            return false;
        }
        let file_name = path.rsplit('/').next().unwrap_or("");
        let suffix = ".rhai";
        file_name.len() > suffix.len()
            && file_name.is_char_boundary(file_name.len() - suffix.len())
            && file_name[file_name.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
    }

    pub fn validate(&self) -> Result<(), MechanicError> {
        match self {
            Self::Inline(_) => Ok(()),
            Self::File(path) => {
                if Self::is_valid_file_path(path) {
                    Ok(())
                } else {
                    Err(MechanicError::InvalidScriptPath(path.clone()))
                }
            }
        }
    }
}

/// Reusable programmable mechanic definition stored in a project or scene.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MechanicDef {
    pub id: String,
    pub name: String,
    pub scope: MechanicScope,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<MechanicParamDef>,
    pub script: MechanicScriptSource,
}

impl MechanicDef {
    pub fn validate(&self) -> Result<(), MechanicError> {
        if self.id.trim().is_empty() {
            return Err(MechanicError::BlankId);
        }
        if !is_valid_mechanic_id(&self.id) {
            return Err(MechanicError::InvalidId(self.id.clone()));
        }
        if self.name.trim().is_empty() {
            return Err(MechanicError::BlankName(self.id.clone()));
        }
        let mut seen = HashSet::new();
        for param in &self.params {
            param.validate()?;
            if !seen.insert(param.name.as_str()) {
                return Err(MechanicError::DuplicateParamName(
                    self.id.clone(),
                    param.name.clone(),
                ));
            }
        }
        self.script.validate()
    }
}

fn default_enabled() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// Attachment of a reusable mechanic to an entity (Character/Npc) or scene (World) with parameter overrides.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MechanicAttachment {
    pub mechanic_id: String,
    #[serde(default = "default_enabled", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, MechanicParamValue>,
}

impl MechanicAttachment {
    pub fn new(mechanic_id: impl Into<String>) -> Self {
        Self {
            mechanic_id: mechanic_id.into(),
            enabled: true,
            params: BTreeMap::new(),
        }
    }

    pub fn validate_standalone(&self) -> Result<(), MechanicError> {
        if self.mechanic_id.trim().is_empty() {
            return Err(MechanicError::BlankId);
        }
        if !is_valid_mechanic_id(&self.mechanic_id) {
            return Err(MechanicError::InvalidId(self.mechanic_id.clone()));
        }
        for (name, value) in &self.params {
            if !is_valid_param_name(name) {
                return Err(MechanicError::InvalidParamName(name.clone()));
            }
            value.validate(name)?;
        }
        Ok(())
    }

    /// Merges definition defaults with attachment overrides after checking parameter names and types.
    pub fn resolve_params(
        &self,
        def: &MechanicDef,
    ) -> Result<BTreeMap<String, MechanicParamValue>, MechanicError> {
        let mut resolved = BTreeMap::new();
        for param in &def.params {
            param.validate()?;
            resolved.insert(param.name.clone(), param.default.clone());
        }
        for (name, value) in &self.params {
            value.validate(name)?;
            let Some(expected) = resolved.get(name) else {
                return Err(MechanicError::UnknownParam {
                    mechanic_id: def.id.clone(),
                    param: name.clone(),
                });
            };
            if expected.kind() != value.kind() {
                return Err(MechanicError::ParamTypeMismatch {
                    mechanic_id: def.id.clone(),
                    param: name.clone(),
                    expected: expected.kind(),
                    actual: value.kind(),
                });
            }
            resolved.insert(name.clone(), value.clone());
        }
        Ok(resolved)
    }
}

/// Validates a slice of mechanic definitions for structural correctness and unique IDs.
pub fn validate_mechanic_defs(defs: &[MechanicDef]) -> Result<(), MechanicError> {
    let mut seen = HashSet::new();
    for def in defs {
        def.validate()?;
        if !seen.insert(def.id.as_str()) {
            return Err(MechanicError::DuplicateMechanicId(def.id.clone()));
        }
    }
    Ok(())
}

/// Looks up a mechanic definition by ID, giving scene-local definitions precedence over project definitions.
pub fn resolve_mechanic_def<'a>(
    id: &str,
    scene_defs: &'a [MechanicDef],
    project_defs: &'a [MechanicDef],
) -> Option<&'a MechanicDef> {
    scene_defs
        .iter()
        .find(|def| def.id == id)
        .or_else(|| project_defs.iter().find(|def| def.id == id))
}

/// Validates an attachment against its resolved definition and expected scope (world vs entity).
pub fn validate_attachment_against_def(
    attachment: &MechanicAttachment,
    def: &MechanicDef,
    expect_world: bool,
) -> Result<BTreeMap<String, MechanicParamValue>, MechanicError> {
    attachment.validate_standalone()?;
    if expect_world && !def.scope.is_world_scope() {
        return Err(MechanicError::ScopeMismatch {
            mechanic_id: def.id.clone(),
            expected: "World",
            actual: def.scope,
        });
    }
    if !expect_world && !def.scope.is_entity_scope() {
        return Err(MechanicError::ScopeMismatch {
            mechanic_id: def.id.clone(),
            expected: "Character or Npc",
            actual: def.scope,
        });
    }
    attachment.resolve_params(def)
}

pub fn is_valid_mechanic_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

pub fn is_valid_param_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MechanicError {
    BlankId,
    InvalidId(String),
    BlankName(String),
    DuplicateMechanicId(String),
    InvalidParamName(String),
    DuplicateParamName(String, String),
    NonFiniteFloat(String),
    InvalidScriptPath(String),
    UnknownMechanic(String),
    ScopeMismatch {
        mechanic_id: String,
        expected: &'static str,
        actual: MechanicScope,
    },
    UnknownParam {
        mechanic_id: String,
        param: String,
    },
    ParamTypeMismatch {
        mechanic_id: String,
        param: String,
        expected: MechanicParamKind,
        actual: MechanicParamKind,
    },
}

impl fmt::Display for MechanicError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankId => f.write_str("mechanic ID must not be blank"),
            Self::InvalidId(id) => write!(
                f,
                "invalid mechanic ID {id:?}: use ASCII letters, digits, '_', '-', or '.'"
            ),
            Self::BlankName(id) => write!(f, "mechanic {id:?} name must not be blank"),
            Self::DuplicateMechanicId(id) => write!(f, "duplicate mechanic ID {id:?}"),
            Self::InvalidParamName(name) => write!(
                f,
                "invalid mechanic parameter name {name:?}: expected an ASCII identifier"
            ),
            Self::DuplicateParamName(id, name) => {
                write!(f, "duplicate parameter {name:?} on mechanic {id:?}")
            }
            Self::NonFiniteFloat(name) => {
                write!(f, "mechanic parameter {name:?} float value must be finite")
            }
            Self::InvalidScriptPath(path) => write!(
                f,
                "invalid mechanic script path {path:?}: expected a safe relative .rhai path"
            ),
            Self::UnknownMechanic(id) => write!(f, "unknown mechanic ID {id:?}"),
            Self::ScopeMismatch {
                mechanic_id,
                expected,
                actual,
            } => write!(
                f,
                "mechanic {mechanic_id:?} has scope {actual}, expected {expected}"
            ),
            Self::UnknownParam { mechanic_id, param } => {
                write!(
                    f,
                    "unknown parameter {param:?} for mechanic {mechanic_id:?}"
                )
            }
            Self::ParamTypeMismatch {
                mechanic_id,
                param,
                expected,
                actual,
            } => write!(
                f,
                "parameter {param:?} on mechanic {mechanic_id:?} expects {expected}, got {actual}"
            ),
        }
    }
}

impl std::error::Error for MechanicError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Project, Scene, SceneError};

    fn sample_dash_def() -> MechanicDef {
        MechanicDef {
            id: "player_dash".into(),
            name: "Player Dash".into(),
            scope: MechanicScope::Character,
            description: "Quick burst of speed".into(),
            params: vec![
                MechanicParamDef::new("speed", MechanicParamValue::Float(220.0)),
                MechanicParamDef::new("charges", MechanicParamValue::Int(2)),
                MechanicParamDef::new("allow_air", MechanicParamValue::Bool(true)),
                MechanicParamDef::new("action", MechanicParamValue::String("dash".into())),
            ],
            script: MechanicScriptSource::Inline("fn on_update(dt) {}".into()),
        }
    }

    #[test]
    fn mechanic_def_and_attachment_round_trip_in_project_and_scene() {
        let mut project = Project::new("Mechanics Demo");
        let dash = sample_dash_def();
        let weather = MechanicDef {
            id: "world_rain".into(),
            name: "Rain Cycle".into(),
            scope: MechanicScope::World,
            description: String::new(),
            params: vec![MechanicParamDef::new(
                "interval",
                MechanicParamValue::Float(5.0),
            )],
            script: MechanicScriptSource::File("mechanics/rain.rhai".into()),
        };
        project.mechanics.push(dash.clone());

        let mut scene = Scene::new("Plaza");
        scene.mechanics.push(weather);
        scene
            .world_mechanics
            .push(MechanicAttachment::new("world_rain"));
        let hero = scene.spawn("Hero", None).unwrap();
        let mut attach = MechanicAttachment::new("player_dash");
        attach
            .params
            .insert("speed".into(), MechanicParamValue::Float(300.0));
        scene.mechanics_mut(hero).unwrap().push(attach);
        project.scenes.push(scene);

        let encoded = project.to_ron().unwrap();
        let decoded = Project::from_ron(&encoded).unwrap();
        assert_eq!(decoded, project);

        let resolved = decoded.scenes[0].entities()[0].mechanics[0]
            .resolve_params(&dash)
            .unwrap();
        assert_eq!(resolved["speed"], MechanicParamValue::Float(300.0));
        assert_eq!(resolved["charges"], MechanicParamValue::Int(2));
        assert_eq!(resolved["allow_air"], MechanicParamValue::Bool(true));
        assert_eq!(
            resolved["action"],
            MechanicParamValue::String("dash".into())
        );
    }

    #[test]
    fn legacy_projects_and_scenes_without_mechanics_deserialize_cleanly() {
        let project = Project::from_ron(r#"(name: "Old", scenes: [])"#).unwrap();
        assert!(project.mechanics.is_empty());
        assert!(!project.to_ron().unwrap().contains("mechanics"));

        let scene =
            Scene::from_ron(r#"(version: 2, name: "Old", next_entity_id: 1, entities: [])"#)
                .unwrap();
        assert!(scene.mechanics.is_empty());
        assert!(scene.world_mechanics.is_empty());
        let encoded = scene.to_ron().unwrap();
        assert!(!encoded.contains("mechanics"));
        assert!(!encoded.contains("world_mechanics"));
    }

    #[test]
    fn invalid_mechanics_and_mismatched_attachments_are_rejected() {
        let mut bad_path = sample_dash_def();
        bad_path.script = MechanicScriptSource::File("../escape.rhai".into());
        assert!(matches!(
            bad_path.validate(),
            Err(MechanicError::InvalidScriptPath(_))
        ));

        let mut bad_param = sample_dash_def();
        bad_param
            .params
            .push(MechanicParamDef::new("123bad", MechanicParamValue::Int(1)));
        assert!(matches!(
            bad_param.validate(),
            Err(MechanicError::InvalidParamName(_))
        ));

        let def = sample_dash_def();
        let mut wrong_type = MechanicAttachment::new("player_dash");
        wrong_type
            .params
            .insert("speed".into(), MechanicParamValue::Bool(false));
        assert!(matches!(
            wrong_type.resolve_params(&def),
            Err(MechanicError::ParamTypeMismatch { .. })
        ));

        let mut scene = Scene::new("Level");
        scene.mechanics.push(def);
        scene
            .world_mechanics
            .push(MechanicAttachment::new("player_dash"));
        assert!(matches!(
            scene.to_ron(),
            Err(SceneError::InvalidMechanic(_))
        ));
    }
}
