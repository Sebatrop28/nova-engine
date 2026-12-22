use crate::model3d::ModelAsset3d;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Level3d {
    pub terrain: Terrain3d,
    pub lighting: SkyLighting3d,
    pub camera: Camera3dConfig,
    pub objects: Vec<Object3d>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<Character3d>,
}

impl Level3d {
    pub fn validate(&self) -> Result<(), String> {
        let terrain = &self.terrain;
        if !terrain.size.into_iter().all(positive)
            || !terrain.elevation.is_finite()
            || !positive(terrain.grid_spacing)
            || !terrain.grid_color.into_iter().all(unit)
        {
            return Err("terrain needs positive finite size and grid spacing, finite elevation, and grid color in 0..=1".into());
        }
        terrain
            .material
            .validate()
            .map_err(|e| format!("terrain: {e}"))?;

        let lighting = &self.lighting;
        let fog = &lighting.fog;
        if !lighting
            .sky_color
            .into_iter()
            .chain(lighting.sun_color)
            .chain(lighting.ambient_color)
            .chain(fog.color)
            .all(unit)
        {
            return Err("sky, sun, ambient and fog colors must be in 0..=1".into());
        }
        if !nonzero_vector(lighting.sun_direction)
            || ![lighting.sun_intensity, lighting.ambient_brightness]
                .into_iter()
                .all(|value| value.is_finite() && value >= 0.0)
        {
            return Err(
                "lighting needs a finite nonzero sun direction and finite nonnegative intensities"
                    .into(),
            );
        }
        if !fog.start.is_finite()
            || !fog.end.is_finite()
            || (fog.enabled && (fog.start < 0.0 || fog.end <= fog.start))
        {
            return Err(
                "fog distances must be finite and satisfy 0 <= start < end when enabled".into(),
            );
        }

        let camera = &self.camera;
        let direction = std::array::from_fn(|i| camera.look_at[i] - camera.position[i]);
        if !nonzero_vector(direction) {
            return Err("camera needs finite, distinct position and look-at points".into());
        }
        if !positive(camera.fov_degrees) || camera.fov_degrees >= 180.0 {
            return Err("camera FOV must be between 0 and 180 degrees (exclusive)".into());
        }

        for (index, object) in self.objects.iter().enumerate() {
            if object.name.trim().is_empty() {
                return Err(format!("object {index} name must not be blank"));
            }
            object
                .transform
                .validate()
                .map_err(|e| format!("object {index}: {e}"))?;
            if let Some(model) = &object.model {
                model.format().map_err(|e| format!("object {index}: {e}"))?;
            }
            object
                .material
                .validate()
                .map_err(|e| format!("object {index}: {e}"))?;
        }
        if let Some(character) = &self.character {
            character
                .validate()
                .map_err(|e| format!("character: {e}"))?;
        }
        Ok(())
    }

    pub fn models(&self) -> impl Iterator<Item = &ModelAsset3d> {
        self.objects
            .iter()
            .filter_map(|object| object.model.as_ref())
            .chain(self.character.iter().map(|character| &character.model))
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Terrain3d {
    pub size: [f32; 2],
    pub material: Material3d,
    pub elevation: f32,
    pub show_grid: bool,
    pub grid_spacing: f32,
    pub grid_color: [f32; 4],
}

impl Default for Terrain3d {
    fn default() -> Self {
        Self {
            size: [32.0, 32.0],
            material: Material3d {
                color: [0.33, 0.53, 0.31, 1.0],
                ..Material3d::default()
            },
            elevation: 0.0,
            show_grid: false,
            grid_spacing: 1.0,
            grid_color: [0.12, 0.17, 0.12, 0.7],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum SkyPreset3d {
    #[default]
    Day,
    Sunset,
    Night,
    Overcast,
    Custom,
}

impl SkyPreset3d {
    pub fn settings(self) -> SkyLighting3d {
        let (sky_color, sun_direction, sun_color, sun_intensity, ambient_color, ambient_brightness) =
            match self {
                Self::Day | Self::Custom => (
                    [0.46, 0.71, 0.91],
                    [-1.0, -2.0, -1.0],
                    [1.0, 0.97, 0.9],
                    14_000.0,
                    [1.0; 3],
                    100.0,
                ),
                Self::Sunset => (
                    [0.77, 0.38, 0.27],
                    [-1.0, -0.25, -0.5],
                    [1.0, 0.64, 0.37],
                    6_000.0,
                    [0.87, 0.65, 0.73],
                    85.0,
                ),
                Self::Night => (
                    [0.02, 0.03, 0.09],
                    [1.0, -1.0, 0.5],
                    [0.59, 0.69, 1.0],
                    150.0,
                    [0.48, 0.58, 1.0],
                    25.0,
                ),
                Self::Overcast => (
                    [0.61, 0.66, 0.69],
                    [-0.5, -2.0, -1.0],
                    [0.89, 0.94, 1.0],
                    2_500.0,
                    [0.87, 0.93, 1.0],
                    140.0,
                ),
            };
        SkyLighting3d {
            preset: self,
            sky_color,
            sun_direction,
            sun_color,
            sun_intensity,
            ambient_color,
            ambient_brightness,
            fog: Fog3d {
                color: sky_color,
                ..Fog3d::default()
            },
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(from = "SkyLightingFields")]
pub struct SkyLighting3d {
    pub preset: SkyPreset3d,
    pub sky_color: [f32; 3],
    pub sun_direction: [f32; 3],
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub ambient_color: [f32; 3],
    pub ambient_brightness: f32,
    pub fog: Fog3d,
}

impl Default for SkyLighting3d {
    fn default() -> Self {
        SkyPreset3d::default().settings()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(from = "FogFields")]
pub struct Fog3d {
    pub enabled: bool,
    pub color: [f32; 3],
    pub start: f32,
    pub end: f32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct FogFields {
    #[serde(deserialize_with = "present")]
    enabled: Option<bool>,
    #[serde(deserialize_with = "present")]
    color: Option<[f32; 3]>,
    #[serde(deserialize_with = "present")]
    start: Option<f32>,
    #[serde(deserialize_with = "present")]
    end: Option<f32>,
}

impl FogFields {
    fn with_defaults(self, defaults: Fog3d) -> Fog3d {
        Fog3d {
            enabled: self.enabled.unwrap_or(defaults.enabled),
            color: self.color.unwrap_or(defaults.color),
            start: self.start.unwrap_or(defaults.start),
            end: self.end.unwrap_or(defaults.end),
        }
    }
}

impl From<FogFields> for Fog3d {
    fn from(fields: FogFields) -> Self {
        fields.with_defaults(Self::default())
    }
}

impl Default for Fog3d {
    fn default() -> Self {
        Self {
            enabled: false,
            color: [0.46, 0.71, 0.91],
            start: 16.0,
            end: 64.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum Camera3dPreset {
    #[default]
    Perspective,
    Isometric,
    ThirdPerson,
    TopDown,
}

impl Camera3dPreset {
    pub fn settings(self) -> Camera3dConfig {
        Camera3dConfig {
            preset: self,
            position: match self {
                Self::Perspective => [8.0, 7.0, 12.0],
                Self::Isometric => [12.0, 12.0, 12.0],
                Self::ThirdPerson => [0.0, 3.0, 6.0],
                Self::TopDown => [0.0, 20.0, 0.0],
            },
            look_at: match self {
                Self::ThirdPerson => [0.0, 1.0, 0.0],
                _ => [0.0; 3],
            },
            fov_degrees: 50.0,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(from = "Camera3dFields")]
pub struct Camera3dConfig {
    pub preset: Camera3dPreset,
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub fov_degrees: f32,
}

impl Default for Camera3dConfig {
    fn default() -> Self {
        Camera3dPreset::default().settings()
    }
}

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SkyLightingFields {
    preset: SkyPreset3d,
    #[serde(deserialize_with = "present")]
    sky_color: Option<[f32; 3]>,
    #[serde(deserialize_with = "present")]
    sun_direction: Option<[f32; 3]>,
    #[serde(deserialize_with = "present")]
    sun_color: Option<[f32; 3]>,
    #[serde(deserialize_with = "present")]
    sun_intensity: Option<f32>,
    #[serde(deserialize_with = "present")]
    ambient_color: Option<[f32; 3]>,
    #[serde(deserialize_with = "present")]
    ambient_brightness: Option<f32>,
    fog: FogFields,
}

impl From<SkyLightingFields> for SkyLighting3d {
    fn from(fields: SkyLightingFields) -> Self {
        let defaults = fields.preset.settings();
        Self {
            preset: fields.preset,
            sky_color: fields.sky_color.unwrap_or(defaults.sky_color),
            sun_direction: fields.sun_direction.unwrap_or(defaults.sun_direction),
            sun_color: fields.sun_color.unwrap_or(defaults.sun_color),
            sun_intensity: fields.sun_intensity.unwrap_or(defaults.sun_intensity),
            ambient_color: fields.ambient_color.unwrap_or(defaults.ambient_color),
            ambient_brightness: fields
                .ambient_brightness
                .unwrap_or(defaults.ambient_brightness),
            fog: fields.fog.with_defaults(defaults.fog),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Camera3dFields {
    preset: Camera3dPreset,
    #[serde(deserialize_with = "present")]
    position: Option<[f32; 3]>,
    #[serde(deserialize_with = "present")]
    look_at: Option<[f32; 3]>,
    #[serde(deserialize_with = "present")]
    fov_degrees: Option<f32>,
}

impl From<Camera3dFields> for Camera3dConfig {
    fn from(fields: Camera3dFields) -> Self {
        let defaults = fields.preset.settings();
        Self {
            preset: fields.preset,
            position: fields.position.unwrap_or(defaults.position),
            look_at: fields.look_at.unwrap_or(defaults.look_at),
            fov_degrees: fields.fov_degrees.unwrap_or(defaults.fov_degrees),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Object3d {
    pub name: String,
    pub shape: Shape3d,
    pub transform: Transform3d,
    pub material: Material3d,
    pub collidable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelAsset3d>,
}

impl Default for Object3d {
    fn default() -> Self {
        Self {
            name: "Object".into(),
            shape: Shape3d::default(),
            transform: Transform3d::default(),
            material: Material3d::default(),
            collidable: false,
            model: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Character3d {
    pub model: ModelAsset3d,
    #[serde(default)]
    pub transform: Transform3d,
    #[serde(default = "default_movement_speed")]
    pub movement_speed: f32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub animations: BTreeMap<CharacterAction3d, ActionAnimation3d>,
}

impl Character3d {
    pub fn new(model: ModelAsset3d) -> Self {
        Self {
            model,
            transform: Transform3d::default(),
            movement_speed: default_movement_speed(),
            animations: BTreeMap::new(),
        }
    }

    fn validate(&self) -> Result<(), String> {
        let format = self.model.format()?;
        self.transform.validate()?;
        if !self.movement_speed.is_finite() || self.movement_speed < 0.0 {
            return Err("movement speed must be finite and nonnegative".into());
        }
        if !format.supports_animation() && !self.animations.is_empty() {
            return Err("only glTF and GLB models support animations".into());
        }
        if !self
            .animations
            .values()
            .all(|animation| positive(animation.speed))
        {
            return Err("animation speeds must be positive and finite".into());
        }
        Ok(())
    }
}

fn default_movement_speed() -> f32 {
    4.0
}

#[cfg(test)]
#[test]
fn character_models_and_action_settings_round_trip() {
    let mut level: Level3d = ron::from_str("()").unwrap();
    assert!(level.character.is_none());
    let character = level.character.insert(Character3d::new(ModelAsset3d {
        path: "models/hero.glb".into(),
    }));
    character.transform.scale = [2.0; 3];
    character.animations.insert(
        CharacterAction3d::Walk,
        ActionAnimation3d {
            clip: 2,
            repeat: true,
            speed: 0.8,
        },
    );
    level.validate().unwrap();
    let encoded = ron::to_string(&level).unwrap();
    assert_eq!(ron::from_str::<Level3d>(&encoded).unwrap(), level);
    level.character.as_mut().unwrap().model.path = "models/hero.obj".into();
    assert!(level.validate().unwrap_err().contains("support animations"));
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum CharacterAction3d {
    Idle,
    Walk,
    Attack,
    Interact,
}

impl CharacterAction3d {
    pub const ALL: [Self; 4] = [Self::Idle, Self::Walk, Self::Attack, Self::Interact];

    pub fn repeats_by_default(self) -> bool {
        matches!(self, Self::Idle | Self::Walk)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct ActionAnimation3d {
    pub clip: usize,
    pub repeat: bool,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum Shape3d {
    #[default]
    Cube,
    Sphere,
    Cylinder,
    Plane,
    Capsule,
    Prism,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Transform3d {
    pub position: [f32; 3],
    pub rotation_degrees: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Transform3d {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation_degrees: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

impl Transform3d {
    fn validate(&self) -> Result<(), String> {
        if !self
            .position
            .into_iter()
            .chain(self.rotation_degrees)
            .all(f32::is_finite)
            || !self.scale.into_iter().all(positive)
        {
            return Err("needs finite position and rotation and positive finite scale".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Material3d {
    pub color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
}

impl Default for Material3d {
    fn default() -> Self {
        Self {
            color: [0.8, 0.8, 0.8, 1.0],
            metallic: 0.0,
            roughness: 0.75,
            emissive: [0.0; 3],
        }
    }
}

impl Material3d {
    fn validate(&self) -> Result<(), &'static str> {
        if self
            .color
            .into_iter()
            .chain(self.emissive)
            .chain([self.metallic, self.roughness])
            .all(unit)
        {
            Ok(())
        } else {
            Err("material colors, metallic and roughness must be in 0..=1")
        }
    }
}

fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}

fn positive(value: f32) -> bool {
    value.is_finite() && value > 0.0
}

fn nonzero_vector(vector: [f32; 3]) -> bool {
    vector.into_iter().all(f32::is_finite) && vector != [0.0; 3]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Project, Scene, SceneError};

    #[test]
    fn existing_scenes_omit_the_optional_level() {
        for version in [1, 2] {
            let scene = Scene::from_ron(&format!(
                r#"(version: {version}, name: "2D", next_entity_id: 1, entities: [])"#
            ))
            .unwrap();
            assert_eq!(scene.level_3d, None);
            assert!(!scene.to_ron().unwrap().contains("level_3d"));
        }
    }

    #[test]
    fn level_round_trips_in_scenes_and_manifests() {
        let mut scene = Scene::new("3D");
        scene.level_3d = Some(
            ron::from_str(
                r#"(
            terrain: (show_grid: true, elevation: -0.5),
            lighting: (preset: Sunset, fog: (enabled: true)),
            camera: (preset: Isometric, fov_degrees: 60.0),
            objects: [(name: "Pillar", shape: Cylinder, collidable: true)],
        )"#,
            )
            .unwrap(),
        );
        let level = scene.level_3d.as_ref().unwrap();
        assert_eq!(level.lighting.fog.color, level.lighting.sky_color);
        assert_eq!(level.camera.fov_degrees, 60.0);
        assert_eq!(Scene::from_ron(&scene.to_ron().unwrap()).unwrap(), scene);
        let mut project = Project::new("3D");
        project.scenes.push(scene);
        assert_eq!(
            Project::from_ron(&project.to_ron().unwrap()).unwrap(),
            project
        );
    }

    #[test]
    fn preset_defaults_apply_when_ron_omits_overrides() {
        for preset in [
            SkyPreset3d::Day,
            SkyPreset3d::Sunset,
            SkyPreset3d::Night,
            SkyPreset3d::Overcast,
            SkyPreset3d::Custom,
        ] {
            let level: Level3d =
                ron::from_str(&format!("(lighting: (preset: {preset:?}))")).unwrap();
            assert_eq!(level.lighting, preset.settings());
            level.validate().unwrap();
        }
        for preset in [
            Camera3dPreset::Perspective,
            Camera3dPreset::Isometric,
            Camera3dPreset::ThirdPerson,
            Camera3dPreset::TopDown,
        ] {
            let level: Level3d = ron::from_str(&format!("(camera: (preset: {preset:?}))")).unwrap();
            assert_eq!(level.camera, preset.settings());
            level.validate().unwrap();
        }
    }

    #[test]
    fn rejects_invalid_3d_level_values() {
        for (settings, field) in [
            ("terrain: (size: (0.0, 4.0))", "terrain"),
            ("terrain: (grid_spacing: 0.0)", "grid spacing"),
            ("lighting: (sun_direction: (0.0, 0.0, 0.0))", "lighting"),
            ("lighting: (ambient_brightness: -1.0)", "intensities"),
            (
                "lighting: (fog: (enabled: true, start: 8.0, end: 4.0))",
                "fog",
            ),
            ("camera: (position: (0.0, 0.0, 0.0))", "look-at"),
            ("camera: (fov_degrees: 180.0)", "FOV"),
            (r#"objects: [(name: "  ")]"#, "name"),
            ("objects: [(transform: (scale: (1.0, -1.0, 1.0)))]", "scale"),
            ("objects: [(material: (metallic: 1.1))]", "material"),
        ] {
            let level: Level3d = ron::from_str(&format!("({settings})")).unwrap();
            assert!(level.validate().unwrap_err().contains(field));
            let source = format!(
                r#"(version: 2, name: "3D", next_entity_id: 1, entities: [], level_3d: Some(({settings})))"#
            );
            assert!(matches!(
                Scene::from_ron(&source),
                Err(SceneError::InvalidLevel3d(_))
            ));
        }
        let mut scene = Scene::new("3D");
        let level = scene.level_3d.insert(Level3d::default());
        level.terrain.elevation = f32::NAN;
        assert!(matches!(scene.to_ron(), Err(SceneError::InvalidLevel3d(_))));
    }
}
