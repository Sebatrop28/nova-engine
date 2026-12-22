use crate::model3d::ModelAsset3d;
use crate::MechanicAttachment;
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub npcs: Vec<Character3d>,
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
        for (index, npc) in self.npcs.iter().enumerate() {
            npc.validate().map_err(|e| format!("NPC {index}: {e}"))?;
        }
        Ok(())
    }

    pub fn models(&self) -> impl Iterator<Item = &ModelAsset3d> {
        self.objects
            .iter()
            .filter_map(|object| object.model.as_ref())
            .chain(self.characters().flat_map(Character3d::models))
    }

    pub fn characters(&self) -> impl Iterator<Item = &Character3d> {
        self.character.iter().chain(&self.npcs)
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
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: CharacterRole3d,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_model"
    )]
    pub model: Option<ModelAsset3d>,
    #[serde(default = "default_mannequin_color")]
    pub color: [f32; 4],
    #[serde(default)]
    pub transform: Transform3d,
    #[serde(default = "default_movement_speed")]
    pub movement_speed: f32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub animations: BTreeMap<CharacterAction3d, ActionAnimation3d>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanics: Vec<MechanicAttachment>,
}

impl Character3d {
    pub fn new(model: ModelAsset3d) -> Self {
        Self {
            model: Some(model),
            ..Self::mannequin("", CharacterRole3d::Player)
        }
    }

    pub fn mannequin(name: impl Into<String>, role: CharacterRole3d) -> Self {
        Self {
            name: name.into(),
            role,
            template_id: None,
            model: None,
            color: default_mannequin_color(),
            transform: Transform3d::default(),
            movement_speed: default_movement_speed(),
            animations: CharacterAction3d::ALL
                .into_iter()
                .map(|action| (action, ActionAnimation3d::preset(action)))
                .collect(),
            mechanics: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let format = self.model.as_ref().map(ModelAsset3d::format).transpose()?;
        self.transform.validate()?;
        if !self.color.into_iter().all(unit) {
            return Err("character color must be in 0..=1".into());
        }
        if !self.movement_speed.is_finite() || self.movement_speed < 0.0 {
            return Err("movement speed must be finite and nonnegative".into());
        }
        for animation in self.animations.values() {
            if !positive(animation.speed) {
                return Err("animation speeds must be positive and finite".into());
            }
            match &animation.source {
                AnimationSource3d::EmbeddedClip(_)
                    if !format.is_some_and(|f| f.supports_animation()) =>
                {
                    return Err(
                        "only glTF and GLB models support animations from embedded clips".into(),
                    );
                }
                AnimationSource3d::ExternalClip { asset, .. }
                    if !asset.format()?.supports_animation() =>
                {
                    return Err("external animation clips must use a glTF or GLB asset".into());
                }
                _ => {}
            }
        }
        for attachment in &self.mechanics {
            attachment
                .validate_standalone()
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn models(&self) -> impl Iterator<Item = &ModelAsset3d> {
        self.model
            .iter()
            .chain(
                self.animations
                    .values()
                    .filter_map(|animation| match &animation.source {
                        AnimationSource3d::ExternalClip { asset, .. } => Some(asset),
                        _ => None,
                    }),
            )
    }
}

fn deserialize_optional_model<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ModelAsset3d>, D::Error> {
    use serde::de::{value::MapAccessDeserializer, MapAccess, Visitor};

    struct OptionalModel;
    impl<'de> Visitor<'de> for OptionalModel {
        type Value = Option<ModelAsset3d>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a model, Some(model), or None")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            ModelAsset3d::deserialize(MapAccessDeserializer::new(map)).map(Some)
        }

        fn visit_some<D: serde::Deserializer<'de>>(self, de: D) -> Result<Self::Value, D::Error> {
            ModelAsset3d::deserialize(de).map(Some)
        }

        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
    }
    deserializer.deserialize_any(OptionalModel)
}

fn default_mannequin_color() -> [f32; 4] {
    [0.24, 0.66, 0.88, 1.0]
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum CharacterRole3d {
    #[default]
    Player,
    Npc,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct CharacterTemplate3d {
    pub name: String,
    pub role: CharacterRole3d,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_model"
    )]
    pub model: Option<ModelAsset3d>,
    pub color: [f32; 4],
    pub transform: Transform3d,
    pub movement_speed: f32,
    pub animations: BTreeMap<CharacterAction3d, ActionAnimation3d>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mechanics: Vec<MechanicAttachment>,
}

impl Default for CharacterTemplate3d {
    fn default() -> Self {
        Self::from_character(&Character3d::mannequin(
            "Character",
            CharacterRole3d::Player,
        ))
    }
}

impl CharacterTemplate3d {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("template name must not be blank".into());
        }
        self.to_character("", [0.0; 3]).validate()
    }

    pub fn to_character(&self, template_id: impl Into<String>, position: [f32; 3]) -> Character3d {
        let mut transform = self.transform.clone();
        transform.position = std::array::from_fn(|i| transform.position[i] + position[i]);
        Character3d {
            name: self.name.clone(),
            role: self.role,
            template_id: Some(template_id.into()),
            model: self.model.clone(),
            color: self.color,
            transform,
            movement_speed: self.movement_speed,
            animations: self.animations.clone(),
            mechanics: self.mechanics.clone(),
        }
    }

    pub fn from_character(character: &Character3d) -> Self {
        Self {
            name: character.name.clone(),
            role: character.role,
            model: character.model.clone(),
            color: character.color,
            transform: character.transform.clone(),
            movement_speed: character.movement_speed,
            animations: character.animations.clone(),
            mechanics: character.mechanics.clone(),
        }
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
            source: AnimationSource3d::EmbeddedClip(2),
            repeat: true,
            speed: 0.8,
        },
    );
    level.validate().unwrap();
    let encoded = ron::to_string(&level).unwrap();
    assert_eq!(ron::from_str::<Level3d>(&encoded).unwrap(), level);
    level
        .character
        .as_mut()
        .unwrap()
        .model
        .as_mut()
        .unwrap()
        .path = "models/hero.obj".into();
    assert!(level.validate().unwrap_err().contains("support animations"));
}

#[cfg(test)]
#[test]
fn legacy_character_model_and_clip_are_read_without_option_wrappers() {
    let character: Character3d = ron::from_str(
        r#"(model: (path: "models/hero.glb"), animations: {Walk: (clip: 2, repeat: true, speed: 0.8)})"#,
    )
    .unwrap();
    assert_eq!(character.model.as_ref().unwrap().path, "models/hero.glb");
    assert_eq!(character.role, CharacterRole3d::Player);
    assert_eq!(
        character.animations[&CharacterAction3d::Walk],
        ActionAnimation3d {
            source: AnimationSource3d::EmbeddedClip(2),
            repeat: true,
            speed: 0.8
        }
    );
    assert!(ron::from_str::<Character3d>("(model: None)")
        .unwrap()
        .model
        .is_none());
    assert!(ron::from_str::<ActionAnimation3d>("(repeat: true, speed: 1.0)").is_err());
}

#[cfg(test)]
#[test]
fn scene_round_trips_templates_and_multiple_placements() {
    let mut scene = crate::Scene::new("3D library");
    let mut template =
        CharacterTemplate3d::from_character(&Character3d::mannequin("Guide", CharacterRole3d::Npc));
    template.transform.position = [1.0, 0.0, 0.0];
    template.model = Some(ModelAsset3d {
        path: "models/static.obj".into(),
    });
    template
        .animations
        .get_mut(&CharacterAction3d::Wave)
        .unwrap()
        .source = AnimationSource3d::ExternalClip {
        asset: ModelAsset3d {
            path: "models/wave.glb".into(),
        },
        clip: 0,
    };
    scene.characters_3d.insert("guide".into(), template.clone());
    let level = scene.level_3d.insert(Level3d::default());
    level
        .npcs
        .push(template.to_character("guide", [0.0, 0.0, 2.0]));
    level
        .npcs
        .push(template.to_character("guide", [3.0, 0.0, 0.0]));
    assert_eq!(level.npcs[1].transform.position, [4.0, 0.0, 0.0]);
    assert_eq!(
        level
            .models()
            .map(|model| model.path.as_str())
            .collect::<Vec<_>>(),
        [
            "models/static.obj",
            "models/wave.glb",
            "models/static.obj",
            "models/wave.glb"
        ]
    );
    assert_eq!(
        crate::Scene::from_ron(&scene.to_ron().unwrap()).unwrap(),
        scene
    );
    let invalid = scene.characters_3d.get_mut("guide").unwrap();
    invalid.name.clear();
    assert!(scene
        .to_ron()
        .unwrap_err()
        .to_string()
        .contains("template name"));
}

#[cfg(test)]
#[test]
fn all_presets_move_and_have_a_neutral_boundary() {
    let mut poses = Vec::new();
    for (action, preset) in CharacterAction3d::ALL
        .into_iter()
        .zip(PresetAnimation3d::ALL)
    {
        assert_eq!(PresetAnimation3d::default_for(action), preset);
        assert_eq!(preset.sample(0.0), PresetPose3d::default());
        assert_eq!(preset.sample(preset.duration()), PresetPose3d::default());
        let sample = preset.sample(preset.duration() * 0.36);
        assert_ne!(sample, PresetPose3d::default());
        assert!(!poses.contains(&sample));
        poses.push(sample);
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum CharacterAction3d {
    Idle,
    Walk,
    Run,
    Jump,
    Attack,
    Interact,
    Wave,
}

impl CharacterAction3d {
    pub const ALL: [Self; 7] = [
        Self::Idle,
        Self::Walk,
        Self::Run,
        Self::Jump,
        Self::Attack,
        Self::Interact,
        Self::Wave,
    ];

    pub fn repeats_by_default(self) -> bool {
        matches!(self, Self::Idle | Self::Walk | Self::Run | Self::Wave)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum AnimationSource3d {
    Preset(PresetAnimation3d),
    EmbeddedClip(usize),
    ExternalClip { asset: ModelAsset3d, clip: usize },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(try_from = "ActionAnimation3dWire")]
pub struct ActionAnimation3d {
    pub source: AnimationSource3d,
    pub repeat: bool,
    pub speed: f32,
}

impl ActionAnimation3d {
    pub fn preset(action: CharacterAction3d) -> Self {
        Self {
            source: AnimationSource3d::Preset(PresetAnimation3d::default_for(action)),
            repeat: action.repeats_by_default(),
            speed: 1.0,
        }
    }
}

#[derive(Deserialize)]
struct ActionAnimation3dWire {
    #[serde(default, deserialize_with = "present")]
    source: Option<AnimationSource3d>,
    #[serde(default, deserialize_with = "present")]
    clip: Option<usize>,
    repeat: bool,
    speed: f32,
}

impl TryFrom<ActionAnimation3dWire> for ActionAnimation3d {
    type Error = &'static str;

    fn try_from(wire: ActionAnimation3dWire) -> Result<Self, Self::Error> {
        let source = wire
            .source
            .or_else(|| wire.clip.map(AnimationSource3d::EmbeddedClip))
            .ok_or("animation must specify a source or a legacy clip index")?;
        Ok(Self {
            source,
            repeat: wire.repeat,
            speed: wire.speed,
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PresetAnimation3d {
    Idle,
    Walk,
    Run,
    Jump,
    Attack,
    Interact,
    Wave,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresetPose3d {
    pub translation: [f32; 3],
    pub rotation_degrees: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for PresetPose3d {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation_degrees: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

impl PresetAnimation3d {
    pub const ALL: [Self; 7] = [
        Self::Idle,
        Self::Walk,
        Self::Run,
        Self::Jump,
        Self::Attack,
        Self::Interact,
        Self::Wave,
    ];

    pub fn default_for(action: CharacterAction3d) -> Self {
        match action {
            CharacterAction3d::Idle => Self::Idle,
            CharacterAction3d::Walk => Self::Walk,
            CharacterAction3d::Run => Self::Run,
            CharacterAction3d::Jump => Self::Jump,
            CharacterAction3d::Attack => Self::Attack,
            CharacterAction3d::Interact => Self::Interact,
            CharacterAction3d::Wave => Self::Wave,
        }
    }

    pub fn duration(self) -> f32 {
        match self {
            Self::Idle => 2.4,
            Self::Walk => 0.86,
            Self::Run => 0.52,
            Self::Jump => 0.72,
            Self::Attack => 0.60,
            Self::Interact => 0.90,
            Self::Wave => 1.20,
        }
    }

    pub fn sample(self, time_secs: f32) -> PresetPose3d {
        if !time_secs.is_finite() || time_secs <= 0.0 || time_secs >= self.duration() {
            return PresetPose3d::default();
        }
        let t = time_secs / self.duration();
        let phase = t * std::f32::consts::TAU;
        let sway = phase.sin();
        let envelope = (0.5 - 0.5 * phase.cos()).max(0.0);
        let stride = sway * sway;
        let mut pose = PresetPose3d::default();
        match self {
            Self::Idle => {
                pose.translation[1] = 0.04 * envelope;
                pose.scale[1] += 0.025 * envelope;
                pose.rotation_degrees[2] = 3.0 * sway;
            }
            Self::Walk => {
                pose.translation = [0.05 * sway, 0.13 * stride, 0.0];
                pose.rotation_degrees = [5.0 * stride, -6.0 * sway, 7.0 * sway];
            }
            Self::Run => {
                pose.translation = [0.06 * sway, 0.24 * stride, 0.05 * stride];
                pose.rotation_degrees = [14.0 * stride, -10.0 * sway, 9.0 * sway];
            }
            Self::Jump => {
                pose.translation[1] = 0.95 * envelope;
                let stretch = 0.18 * envelope - 0.16 * stride;
                pose.scale = [1.0 - 0.5 * stretch, 1.0 + stretch, 1.0 - 0.5 * stretch];
            }
            Self::Attack => {
                let lunge = envelope - 0.85 * sway * stride;
                pose.translation[2] = 0.45 * lunge;
                pose.rotation_degrees = [13.0 * lunge, -40.0 * sway * envelope, 6.0 * sway];
            }
            Self::Interact => {
                pose.translation = [0.0, -0.04 * envelope, 0.12 * envelope];
                pose.rotation_degrees[0] = 23.0 * envelope;
            }
            Self::Wave => {
                pose.translation[1] = 0.08 * envelope;
                pose.rotation_degrees = [
                    0.0,
                    10.0 * envelope,
                    (10.0 + 12.0 * (phase * 3.0).sin()) * envelope,
                ];
            }
        }
        pose
    }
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
