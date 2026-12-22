use crate::{Script, Sprite, SpriteAnimation, Stats};
use nova_assets::{is_legacy_texture_path, AssetId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct CharacterTemplate {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<Sprite>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_animation: Option<SpriteAnimation>,
    #[serde(default)]
    pub stats: Stats,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Script>,
}

impl CharacterTemplate {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.name.trim().is_empty() {
            return Err("name must not be blank");
        }
        if self.properties.keys().any(|key| key.trim().is_empty()) {
            return Err("property names must not be blank");
        }
        if let Some(sprite) = &self.sprite {
            if !positive_size(sprite.size) || !sprite.color.into_iter().all(unit) {
                return Err("sprite needs positive finite dimensions and RGBA values in 0..=1");
            }
            validate_texture(sprite.asset_path.as_deref())?;
        }
        if let Some(animation) = &self.sprite_animation {
            if !self
                .sprite
                .as_ref()
                .is_some_and(|sprite| sprite.asset_id.is_some() || sprite.asset_path.is_some())
            {
                return Err("animation requires a textured sprite");
            }
            animation.validate()?;
        }
        if self
            .script
            .as_ref()
            .is_some_and(|script| !Script::is_valid_path(&script.path))
        {
            return Err("script must be a scene-relative .rhai or .vscript.ron file");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Stage {
    pub size: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<StageBackground>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub spawn_points: BTreeMap<String, [f32; 2]>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum StageBackground {
    Asset(AssetId),
    Path(String),
}

impl Stage {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !positive_size(self.size) {
            return Err("size must have positive finite dimensions");
        }
        if let Some(StageBackground::Path(path)) = &self.background {
            validate_texture(Some(path))?;
        }
        for (name, position) in &self.spawn_points {
            if name.trim().is_empty() {
                return Err("spawn point names must not be blank");
            }
            if !position
                .iter()
                .zip(self.size)
                .all(|(&point, size)| point.is_finite() && point.abs() <= size / 2.0)
            {
                return Err("spawn points must be finite and inside the centered stage");
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum AtmospherePreset {
    #[default]
    Default,
    Day,
    Night,
    Fog,
    Rain,
    Dusk,
}

impl AtmospherePreset {
    pub fn palette(self) -> AtmospherePalette {
        let (background_color, ambient_tint, light_intensity) = match self {
            Self::Default => ([0.04, 0.06, 0.12], [1.0; 3], 1.0),
            Self::Day => ([0.46, 0.71, 0.91], [1.0, 0.98, 0.92], 1.0),
            Self::Night => ([0.03, 0.04, 0.10], [0.56, 0.67, 1.0], 0.65),
            Self::Fog => ([0.61, 0.66, 0.68], [0.87, 0.92, 0.94], 0.90),
            Self::Rain => ([0.22, 0.28, 0.35], [0.70, 0.83, 0.96], 0.80),
            Self::Dusk => ([0.39, 0.22, 0.36], [1.0, 0.76, 0.63], 0.82),
        };
        AtmospherePalette {
            background_color,
            ambient_tint,
            light_intensity,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmospherePalette {
    pub background_color: [f32; 3],
    pub ambient_tint: [f32; 3],
    pub light_intensity: f32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Environment {
    pub preset: AtmospherePreset,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ambient_tint: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light_intensity: Option<f32>,
}

impl Environment {
    pub fn palette(&self) -> AtmospherePalette {
        let preset = self.preset.palette();
        AtmospherePalette {
            background_color: self.background_color.unwrap_or(preset.background_color),
            ambient_tint: self.ambient_tint.unwrap_or(preset.ambient_tint),
            light_intensity: self.light_intensity.unwrap_or(preset.light_intensity),
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let palette = self.palette();
        if !palette
            .background_color
            .into_iter()
            .chain(palette.ambient_tint)
            .chain([palette.light_intensity])
            .all(unit)
        {
            return Err("colors and light intensity must be finite and in 0..=1");
        }
        Ok(())
    }
}

fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}

fn positive_size(size: [f32; 2]) -> bool {
    size.into_iter()
        .all(|value| value.is_finite() && value > 0.0)
}

fn validate_texture(path: Option<&str>) -> Result<(), &'static str> {
    if path.is_some_and(|path| path.contains(['\\', ':', '\0']) || !is_legacy_texture_path(path)) {
        return Err("texture path must be relative to and stay inside the scene directory");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Scene, SceneError};

    const WORLD: &str = r#"(
        version: 2,
        name: "Harbor",
        next_entity_id: 1,
        entities: [],
        characters: {
            "captain": (
                name: "Captain",
                sprite: Some((asset_path: Some("captain.png"), color: (1.0, 1.0, 1.0, 1.0), size: (16.0, 32.0))),
                stats: (max_hp: 12),
                properties: {"faction": "sailors"},
                script: Some((path: "captain.vscript.ron")),
            ),
        },
        stage: Some((
            size: (800.0, 540.0),
            background: Some(Path("harbor.png")),
            spawn_points: {"dock": (30.0, -10.0)},
        )),
        environment: Some((preset: Night, light_intensity: Some(0.75))),
    )"#;

    #[test]
    fn world_round_trip_and_character_spawn() {
        let mut scene = Scene::from_ron(WORLD).unwrap();
        let id = scene.spawn_character("captain", Some("dock")).unwrap();
        assert!(matches!(
            scene.spawn_character("captain", Some("missing")),
            Err(SceneError::UnknownSpawnPoint(_))
        ));
        let encoded = scene.to_ron().unwrap();
        assert_eq!(Scene::from_ron(&encoded).unwrap(), scene);
        let project =
            crate::Project::from_ron(&format!("(name: \"Game\", scenes: [{encoded}])")).unwrap();
        assert_eq!(project.scenes.as_slice(), std::slice::from_ref(&scene));
        assert_eq!(
            crate::Project::from_ron(&project.to_ron().unwrap()).unwrap(),
            project
        );

        let entity = scene.entity(id).unwrap();
        assert_eq!(entity.name, "Captain");
        assert_eq!(entity.transform.translation, [30.0, -10.0]);
        let template = scene.character_template(entity).unwrap();
        assert_eq!(template.stats.max_hp, 12);
        assert_eq!(template.properties["faction"], "sailors");
        assert_eq!(scene.entity_sprite(entity).unwrap().size, [16.0, 32.0]);
        assert_eq!(
            scene.entity_script(entity).unwrap().path,
            "captain.vscript.ron"
        );
        assert_eq!(
            scene.environment.as_ref().unwrap().palette(),
            AtmospherePalette {
                light_intensity: 0.75,
                ..AtmospherePreset::Night.palette()
            }
        );
    }

    #[test]
    fn invalid_world_data_is_rejected_on_load_and_save() {
        assert!(matches!(
            Scene::from_ron(&WORLD.replace("harbor.png", "../harbor.png")),
            Err(SceneError::InvalidStage(_))
        ));
        assert!(matches!(
            Scene::from_ron(&WORLD.replace("30.0, -10.0", "401.0, -10.0")),
            Err(SceneError::InvalidStage(_))
        ));
        assert!(matches!(
            Scene::from_ron(&WORLD.replace("captain.vscript.ron", "captain.txt")),
            Err(SceneError::InvalidCharacter(_, _))
        ));
        assert!(matches!(
            Scene::from_ron(&WORLD.replace("Some(0.75)", "Some(1.25)")),
            Err(SceneError::InvalidEnvironment(_))
        ));
        let mut scene = Scene::from_ron(WORLD).unwrap();
        scene.spawn_character("captain", None).unwrap();
        let missing = scene.to_ron().unwrap().replace(
            "character: Some(\"captain\")",
            "character: Some(\"missing\")",
        );
        assert!(matches!(
            Scene::from_ron(&missing),
            Err(SceneError::UnknownCharacter(_))
        ));
        scene.characters.clear();
        assert!(matches!(
            scene.to_ron(),
            Err(SceneError::UnknownCharacter(_))
        ));
        let mut project = crate::Project::new("Game");
        project.scenes.push(scene);
        assert!(project.to_ron().is_err());
    }
}
