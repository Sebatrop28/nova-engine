use crate::{
    validate_attachment_against_def, validate_mechanic_defs, CharacterTemplate,
    CharacterTemplate3d, Damage, Environment, Health, Level3d, MechanicAttachment, MechanicDef,
    MechanicError, Stage, Tilemap, TilemapError,
};
use nova_assets::AssetId;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt, fs, io,
    path::Path,
};

pub const SCENE_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct EntityId(u64);

impl EntityId {
    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Transform2D {
    pub translation: [f32; 2],
    pub rotation: f32,
    pub scale: [f32; 2],
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            translation: [0.0, 0.0],
            rotation: 0.0,
            scale: [1.0, 1.0],
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Sprite {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<AssetId>,
    pub asset_path: Option<String>,
    pub color: [f32; 4],
    pub size: [f32; 2],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SpriteAnimation {
    pub frames: SpriteFrames,
    pub clips: BTreeMap<String, SpriteClip>,
    pub initial_clip: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<AnimationTrigger>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct AnimationTrigger {
    pub condition: AnimationTriggerCondition,
    pub clip: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_to_clip: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub priority: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum AnimationTriggerCondition {
    OnStart,
    OnTimer {
        interval_secs: f32,
        #[serde(default = "default_true")]
        repeating: bool,
    },
    OnTriggerEnter {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        other_name: Option<String>,
    },
    OnCollisionEnter {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        other_name: Option<String>,
    },
    OnIdle,
    OnMove,
    OnInteract,
    OnAttack,
    OnInputAction {
        action: String,
        #[serde(default)]
        just_pressed: bool,
    },
    OnCustomEvent {
        name: String,
    },
}

fn default_true() -> bool {
    true
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum SpriteFrames {
    Grid {
        frame_size: [u32; 2],
        columns: u32,
        rows: u32,
    },
    Rects(Vec<SpriteFrameRect>),
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct SpriteFrameRect {
    pub origin: [u32; 2],
    pub size: [u32; 2],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SpriteClip {
    pub frames: Vec<u32>,
    pub fps: u32,
    pub looping: bool,
}

impl SpriteFrames {
    /// Returns the source rectangle in pixels, measured from the image's top left.
    pub fn rect(&self, index: u32) -> Option<SpriteFrameRect> {
        match self {
            Self::Grid {
                frame_size: [width, height],
                columns,
                rows,
            } => {
                let row = index.checked_div(*columns)?;
                (row < *rows).then_some(SpriteFrameRect {
                    origin: [
                        (index % columns).checked_mul(*width)?,
                        row.checked_mul(*height)?,
                    ],
                    size: [*width, *height],
                })
            }
            Self::Rects(rects) => rects.get(index as usize).copied(),
        }
        .filter(|rect| {
            rect.origin
                .into_iter()
                .zip(rect.size)
                .all(|(start, size)| size > 0 && start.checked_add(size).is_some())
        })
    }
}

impl SpriteAnimation {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.clips.contains_key(&self.initial_clip) {
            return Err("initial clip must name a defined clip");
        }
        for (name, clip) in &self.clips {
            if name.is_empty() || clip.fps == 0 || clip.frames.is_empty() {
                return Err("clips require a name, positive FPS, and at least one frame");
            }
            if clip
                .frames
                .iter()
                .any(|&index| self.frames.rect(index).is_none())
            {
                return Err("clip references an invalid frame rectangle");
            }
        }
        for trigger in &self.triggers {
            if !self.clips.contains_key(&trigger.clip) {
                return Err("animation trigger clip must name a defined clip");
            }
            if let Some(return_clip) = &trigger.return_to_clip {
                if !self.clips.contains_key(return_clip) {
                    return Err("animation trigger return_to_clip must name a defined clip");
                }
            }
            match &trigger.condition {
                AnimationTriggerCondition::OnTimer { interval_secs, .. } => {
                    if !interval_secs.is_finite() || *interval_secs <= 0.0 {
                        return Err("timer animation trigger requires a positive finite interval");
                    }
                }
                AnimationTriggerCondition::OnTriggerEnter {
                    other_name: Some(name),
                }
                | AnimationTriggerCondition::OnCollisionEnter {
                    other_name: Some(name),
                } => {
                    if name.trim().is_empty() {
                        return Err("trigger/collision filter name must not be blank");
                    }
                }
                AnimationTriggerCondition::OnInputAction { action, .. } => {
                    if action.trim().is_empty() {
                        return Err("input action animation trigger requires a non-empty action");
                    }
                }
                AnimationTriggerCondition::OnCustomEvent { name } => {
                    if name.trim().is_empty() {
                        return Err("custom event animation trigger requires a non-empty name");
                    }
                }
                AnimationTriggerCondition::OnStart
                | AnimationTriggerCondition::OnTriggerEnter { other_name: None }
                | AnimationTriggerCondition::OnCollisionEnter { other_name: None }
                | AnimationTriggerCondition::OnIdle
                | AnimationTriggerCondition::OnMove
                | AnimationTriggerCondition::OnInteract
                | AnimationTriggerCondition::OnAttack => {}
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Camera2D {
    pub zoom: f32,
    pub follow_target: Option<String>,
    pub clamp_to_tilemap: bool,
    pub smoothing: f32,
    pub deadzone: [f32; 2],
}

impl Default for Camera2D {
    fn default() -> Self {
        let camera = crate::TilemapCamera::default();
        Self {
            zoom: 1.0,
            follow_target: None,
            clamp_to_tilemap: false,
            smoothing: camera.smoothing,
            deadzone: camera.deadzone,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub enum RigidBody {
    Static,
    Dynamic {
        #[serde(default)]
        velocity: [f32; 2],
    },
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub enum Collider {
    Box { size: [f32; 2] },
    Circle { radius: f32 },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Script {
    pub path: String,
}

impl Script {
    pub fn is_valid_path(path: &str) -> bool {
        if !is_safe_relative_script_path(path) {
            return false;
        }
        let file_name = path.rsplit('/').next().unwrap_or("");
        has_script_suffix(file_name, ".rhai") || has_script_suffix(file_name, ".vscript.ron")
    }

    pub fn is_visual_script_path(path: &str) -> bool {
        is_safe_relative_script_path(path)
            && has_script_suffix(path.rsplit('/').next().unwrap_or(""), ".vscript.ron")
    }
}

fn is_safe_relative_script_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':', '\0'])
        && !path
            .split('/')
            .any(|component| matches!(component, "" | "." | ".."))
}

fn has_script_suffix(file_name: &str, suffix: &str) -> bool {
    file_name.len() > suffix.len()
        && file_name.is_char_boundary(file_name.len() - suffix.len())
        && file_name[file_name.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct AudioSource {
    pub asset_id: AssetId,
    #[serde(default = "default_audio_volume")]
    pub volume: f32,
    #[serde(default)]
    pub looping: bool,
    #[serde(default = "default_audio_autoplay")]
    pub autoplay: bool,
}

fn default_audio_volume() -> f32 {
    1.0
}

fn default_audio_autoplay() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SceneEntity {
    id: EntityId,
    pub name: String,
    parent: Option<EntityId>,
    pub transform: Transform2D,
    pub sprite: Option<Sprite>,
    pub camera: Option<Camera2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigid_body: Option<RigidBody>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider: Option<Collider>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_trigger: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<Health>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<Damage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Script>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_animation: Option<SpriteAnimation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_source: Option<AudioSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    character: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanics: Vec<MechanicAttachment>,
}

impl SceneEntity {
    pub fn id(&self) -> EntityId {
        self.id
    }

    pub fn parent(&self) -> Option<EntityId> {
        self.parent
    }

    pub fn character(&self) -> Option<&str> {
        self.character.as_deref()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(try_from = "SceneFile")]
pub struct Scene {
    version: u32,
    pub name: String,
    next_entity_id: u64,
    entities: Vec<SceneEntity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilemap: Option<Tilemap>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub characters: BTreeMap<String, CharacterTemplate>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub characters_3d: BTreeMap<String, CharacterTemplate3d>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<Environment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanics: Vec<MechanicDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub world_mechanics: Vec<MechanicAttachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level_3d: Option<Level3d>,
}

impl Scene {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            version: SCENE_VERSION,
            name: name.into(),
            next_entity_id: 1,
            entities: Vec::new(),
            tilemap: None,
            characters: BTreeMap::new(),
            characters_3d: BTreeMap::new(),
            stage: None,
            environment: None,
            mechanics: Vec::new(),
            world_mechanics: Vec::new(),
            level_3d: None,
        }
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn entities(&self) -> &[SceneEntity] {
        &self.entities
    }

    pub fn entity(&self, id: EntityId) -> Option<&SceneEntity> {
        self.entities.iter().find(|entity| entity.id == id)
    }

    pub fn character_template(&self, entity: &SceneEntity) -> Option<&CharacterTemplate> {
        self.characters.get(entity.character()?)
    }

    pub fn entity_sprite<'a>(&'a self, entity: &'a SceneEntity) -> Option<&'a Sprite> {
        entity.sprite.as_ref().or_else(|| {
            self.character_template(entity)
                .and_then(|template| template.sprite.as_ref())
        })
    }

    pub fn entity_animation<'a>(&'a self, entity: &'a SceneEntity) -> Option<&'a SpriteAnimation> {
        entity.sprite_animation.as_ref().or_else(|| {
            // An overridden sprite may use a different atlas from the template.
            if entity.sprite.is_some() {
                return None;
            }
            self.character_template(entity)
                .and_then(|template| template.sprite_animation.as_ref())
        })
    }

    pub fn entity_script<'a>(&'a self, entity: &'a SceneEntity) -> Option<&'a Script> {
        entity.script.as_ref().or_else(|| {
            self.character_template(entity)
                .and_then(|template| template.script.as_ref())
        })
    }

    pub fn children(&self, parent: Option<EntityId>) -> impl Iterator<Item = &SceneEntity> {
        self.entities
            .iter()
            .filter(move |entity| entity.parent == parent)
    }

    fn entity_mut(&mut self, id: EntityId) -> Option<&mut SceneEntity> {
        self.entities.iter_mut().find(|entity| entity.id == id)
    }

    pub fn name_mut(&mut self, id: EntityId) -> Option<&mut String> {
        Some(&mut self.entity_mut(id)?.name)
    }

    pub fn transform_mut(&mut self, id: EntityId) -> Option<&mut Transform2D> {
        Some(&mut self.entity_mut(id)?.transform)
    }

    pub fn sprite_mut(&mut self, id: EntityId) -> Option<&mut Option<Sprite>> {
        Some(&mut self.entity_mut(id)?.sprite)
    }

    pub fn sprite_animation_mut(&mut self, id: EntityId) -> Option<&mut Option<SpriteAnimation>> {
        Some(&mut self.entity_mut(id)?.sprite_animation)
    }

    pub fn camera_mut(&mut self, id: EntityId) -> Option<&mut Option<Camera2D>> {
        Some(&mut self.entity_mut(id)?.camera)
    }

    pub fn rigid_body_mut(&mut self, id: EntityId) -> Option<&mut Option<RigidBody>> {
        Some(&mut self.entity_mut(id)?.rigid_body)
    }

    pub fn collider_mut(&mut self, id: EntityId) -> Option<&mut Option<Collider>> {
        Some(&mut self.entity_mut(id)?.collider)
    }

    pub fn is_trigger_mut(&mut self, id: EntityId) -> Option<&mut bool> {
        Some(&mut self.entity_mut(id)?.is_trigger)
    }

    pub fn health_mut(&mut self, id: EntityId) -> Option<&mut Option<Health>> {
        Some(&mut self.entity_mut(id)?.health)
    }

    pub fn damage_mut(&mut self, id: EntityId) -> Option<&mut Option<Damage>> {
        Some(&mut self.entity_mut(id)?.damage)
    }

    pub fn script_mut(&mut self, id: EntityId) -> Option<&mut Option<Script>> {
        Some(&mut self.entity_mut(id)?.script)
    }

    pub fn audio_source_mut(&mut self, id: EntityId) -> Option<&mut Option<AudioSource>> {
        Some(&mut self.entity_mut(id)?.audio_source)
    }

    pub fn mechanics_mut(&mut self, id: EntityId) -> Option<&mut Vec<MechanicAttachment>> {
        Some(&mut self.entity_mut(id)?.mechanics)
    }

    pub fn spawn(
        &mut self,
        name: impl Into<String>,
        parent: Option<EntityId>,
    ) -> Result<EntityId, SceneError> {
        if let Some(parent) = parent {
            self.entity(parent)
                .ok_or(SceneError::UnknownEntity(parent))?;
        }
        let id = EntityId(self.next_entity_id);
        self.next_entity_id = self
            .next_entity_id
            .checked_add(1)
            .ok_or(SceneError::IdExhausted)?;
        self.entities.push(SceneEntity {
            id,
            name: name.into(),
            parent,
            transform: Transform2D::default(),
            sprite: None,
            camera: None,
            rigid_body: None,
            collider: None,
            is_trigger: false,
            health: None,
            damage: None,
            script: None,
            sprite_animation: None,
            audio_source: None,
            character: None,
            mechanics: Vec::new(),
        });
        Ok(id)
    }

    pub fn spawn_character(
        &mut self,
        template: &str,
        spawn_point: Option<&str>,
    ) -> Result<EntityId, SceneError> {
        let definition = self
            .characters
            .get(template)
            .ok_or_else(|| SceneError::UnknownCharacter(template.into()))?;
        validate_character(template, definition)?;
        let translation = match spawn_point {
            Some(point) => {
                let stage = self
                    .stage
                    .as_ref()
                    .ok_or_else(|| SceneError::UnknownSpawnPoint(point.into()))?;
                stage.validate().map_err(SceneError::InvalidStage)?;
                *stage
                    .spawn_points
                    .get(point)
                    .ok_or_else(|| SceneError::UnknownSpawnPoint(point.into()))?
            }
            None => [0.0, 0.0],
        };
        let id = self.spawn(definition.name.clone(), None)?;
        let entity = self.entities.last_mut().expect("just spawned an entity");
        entity.character = Some(template.into());
        entity.transform.translation = translation;
        Ok(id)
    }

    pub fn reparent(&mut self, id: EntityId, parent: Option<EntityId>) -> Result<(), SceneError> {
        self.entity(id).ok_or(SceneError::UnknownEntity(id))?;
        let mut ancestor = parent;
        while let Some(current) = ancestor {
            if current == id {
                return Err(SceneError::Cycle(id));
            }
            ancestor = self
                .entity(current)
                .ok_or(SceneError::UnknownEntity(current))?
                .parent;
        }
        self.entity_mut(id).expect("entity was checked").parent = parent;
        Ok(())
    }

    pub fn remove_subtree(&mut self, root: EntityId) -> Result<(), SceneError> {
        self.entity(root).ok_or(SceneError::UnknownEntity(root))?;
        let mut children = HashMap::<_, Vec<_>>::new();
        for entity in &self.entities {
            if let Some(parent) = entity.parent {
                children.entry(parent).or_default().push(entity.id);
            }
        }
        let mut pending = vec![root];
        let mut removed = HashSet::new();
        while let Some(id) = pending.pop() {
            removed.insert(id);
            if let Some(children) = children.get(&id) {
                pending.extend(children);
            }
        }
        self.entities.retain(|entity| !removed.contains(&entity.id));
        Ok(())
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, SceneError> {
        let source = fs::read_to_string(path).map_err(SceneError::Io)?;
        Self::from_ron(&source)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), SceneError> {
        fs::write(path, self.to_ron()?).map_err(SceneError::Io)
    }

    pub fn from_ron(source: &str) -> Result<Self, SceneError> {
        #[derive(Deserialize)]
        #[serde(rename = "Scene")]
        struct VersionHeader {
            version: u32,
        }
        let header: VersionHeader = ron::from_str(source).map_err(SceneError::Decode)?;
        match header.version {
            1 | SCENE_VERSION => {
                let file: SceneFile = ron::from_str(source).map_err(SceneError::Decode)?;
                file.try_into()
            }
            version => Err(SceneError::UnsupportedVersion(version)),
        }
    }

    pub fn to_ron(&self) -> Result<String, SceneError> {
        if let Some(tilemap) = &self.tilemap {
            tilemap.validate().map_err(SceneError::InvalidTilemap)?;
        }
        self.validate_world()?;
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default().struct_names(false))
            .map_err(SceneError::Encode)
    }

    pub(crate) fn validate_world(&self) -> Result<(), SceneError> {
        validate_world(
            &self.characters,
            &self.entities,
            self.stage.as_ref(),
            self.environment.as_ref(),
            &self.mechanics,
            &self.world_mechanics,
        )?;
        for (key, template) in &self.characters_3d {
            if key.trim().is_empty() {
                return Err(SceneError::InvalidLevel3d(
                    "3D template key must not be blank".into(),
                ));
            }
            template
                .validate()
                .map_err(|e| SceneError::InvalidLevel3d(format!("3D template {key:?}: {e}")))?;
        }
        if let Some(level) = &self.level_3d {
            level.validate().map_err(SceneError::InvalidLevel3d)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename = "Scene", deny_unknown_fields)]
struct SceneFile {
    version: u32,
    name: String,
    next_entity_id: u64,
    entities: Vec<SceneEntity>,
    #[serde(default)]
    tilemap: Option<Tilemap>,
    #[serde(default)]
    characters: BTreeMap<String, CharacterTemplate>,
    #[serde(default)]
    characters_3d: BTreeMap<String, CharacterTemplate3d>,
    #[serde(default)]
    stage: Option<Stage>,
    #[serde(default)]
    environment: Option<Environment>,
    #[serde(default)]
    mechanics: Vec<MechanicDef>,
    #[serde(default)]
    world_mechanics: Vec<MechanicAttachment>,
    #[serde(default)]
    level_3d: Option<Level3d>,
}

impl TryFrom<SceneFile> for Scene {
    type Error = SceneError;

    fn try_from(file: SceneFile) -> Result<Self, Self::Error> {
        if !matches!(file.version, 1 | SCENE_VERSION) {
            return Err(SceneError::UnsupportedVersion(file.version));
        }
        let mut parents = HashMap::new();
        if file.next_entity_id == 0 {
            return Err(SceneError::InvalidNextId(file.next_entity_id));
        }
        for entity in &file.entities {
            if entity.id.0 == 0 || entity.id.0 >= file.next_entity_id {
                return Err(SceneError::InvalidId(entity.id));
            }
            if parents.insert(entity.id, entity.parent).is_some() {
                return Err(SceneError::DuplicateId(entity.id));
            }
            if let Some(camera) = &entity.camera {
                let zoom = camera.zoom;
                if !zoom.is_finite() || zoom <= 0.0 || !zoom.recip().is_finite() {
                    return Err(SceneError::InvalidCameraZoom(entity.id, zoom));
                }
            }
            if let Some(RigidBody::Dynamic { velocity }) = entity.rigid_body {
                if !velocity.into_iter().all(f32::is_finite) {
                    return Err(SceneError::InvalidBodyVelocity(entity.id));
                }
            }
            if let Some(collider) = entity.collider {
                let positive = |size: f32| size.is_finite() && size > 0.0;
                let valid = match collider {
                    Collider::Box { size } => size.into_iter().all(positive),
                    Collider::Circle { radius } => positive(radius),
                };
                if !valid {
                    return Err(SceneError::InvalidColliderSize(entity.id));
                }
            }
            let nonnegative = |value: f32| value.is_finite() && value >= 0.0;
            if let Some(health) = entity.health {
                if !health.max.is_finite()
                    || health.max <= 0.0
                    || !(0.0..=health.max).contains(&health.current)
                    || !nonnegative(health.invulnerable_secs)
                {
                    return Err(SceneError::InvalidHealth(entity.id));
                }
            }
            if let Some(damage) = entity.damage {
                if !nonnegative(damage.amount) || !nonnegative(damage.knockback) {
                    return Err(SceneError::InvalidDamage(entity.id));
                }
            }
            if let Some(script) = &entity.script {
                if !Script::is_valid_path(&script.path) {
                    return Err(SceneError::InvalidScriptPath(
                        entity.id,
                        script.path.clone(),
                    ));
                }
            }
            if let Some(animation) = &entity.sprite_animation {
                animation
                    .validate()
                    .map_err(|reason| SceneError::InvalidSpriteAnimation(entity.id, reason))?;
            }
            if let Some(audio) = &entity.audio_source {
                if !(0.0..=1.0).contains(&audio.volume) {
                    return Err(SceneError::InvalidAudioVolume(entity.id, audio.volume));
                }
            }
        }
        let mut visited = HashSet::new();
        for entity in &file.entities {
            let mut path = HashSet::new();
            let mut current = Some(entity.id);
            while let Some(id) = current {
                if visited.contains(&id) {
                    break;
                }
                if !path.insert(id) {
                    return Err(SceneError::Cycle(id));
                }
                current = *parents.get(&id).ok_or(SceneError::UnknownEntity(id))?;
            }
            visited.extend(path);
        }
        if let Some(tilemap) = &file.tilemap {
            tilemap.validate().map_err(SceneError::InvalidTilemap)?;
        }
        let scene = Self {
            version: SCENE_VERSION,
            name: file.name,
            next_entity_id: file.next_entity_id,
            entities: file.entities,
            tilemap: file.tilemap,
            characters: file.characters,
            characters_3d: file.characters_3d,
            stage: file.stage,
            environment: file.environment,
            mechanics: file.mechanics,
            world_mechanics: file.world_mechanics,
            level_3d: file.level_3d,
        };
        scene.validate_world()?;
        Ok(scene)
    }
}

fn validate_character(key: &str, template: &CharacterTemplate) -> Result<(), SceneError> {
    if key.trim().is_empty() {
        return Err(SceneError::InvalidCharacter(
            key.into(),
            "template key must not be blank",
        ));
    }
    template
        .validate()
        .map_err(|reason| SceneError::InvalidCharacter(key.into(), reason))
}

fn validate_world(
    characters: &BTreeMap<String, CharacterTemplate>,
    entities: &[SceneEntity],
    stage: Option<&Stage>,
    environment: Option<&Environment>,
    mechanics: &[MechanicDef],
    world_mechanics: &[MechanicAttachment],
) -> Result<(), SceneError> {
    for (key, template) in characters {
        validate_character(key, template)?;
    }
    for character in entities.iter().filter_map(SceneEntity::character) {
        if !characters.contains_key(character) {
            return Err(SceneError::UnknownCharacter(character.into()));
        }
    }
    if let Some(stage) = stage {
        stage.validate().map_err(SceneError::InvalidStage)?;
    }
    if let Some(environment) = environment {
        environment
            .validate()
            .map_err(SceneError::InvalidEnvironment)?;
    }
    validate_mechanic_defs(mechanics).map_err(SceneError::InvalidMechanic)?;
    for attachment in world_mechanics {
        attachment
            .validate_standalone()
            .map_err(SceneError::InvalidMechanic)?;
        if let Some(def) = mechanics
            .iter()
            .find(|def| def.id == attachment.mechanic_id)
        {
            validate_attachment_against_def(attachment, def, true)
                .map_err(SceneError::InvalidMechanic)?;
        }
    }
    for entity in entities {
        for attachment in &entity.mechanics {
            attachment
                .validate_standalone()
                .map_err(SceneError::InvalidMechanic)?;
            if let Some(def) = mechanics
                .iter()
                .find(|def| def.id == attachment.mechanic_id)
            {
                validate_attachment_against_def(attachment, def, false)
                    .map_err(SceneError::InvalidMechanic)?;
            }
        }
    }
    Ok(())
}

#[derive(Debug)]
pub enum SceneError {
    Io(io::Error),
    Decode(ron::error::SpannedError),
    Encode(ron::Error),
    UnsupportedVersion(u32),
    InvalidNextId(u64),
    InvalidId(EntityId),
    DuplicateId(EntityId),
    InvalidCameraZoom(EntityId, f32),
    InvalidBodyVelocity(EntityId),
    InvalidColliderSize(EntityId),
    InvalidHealth(EntityId),
    InvalidDamage(EntityId),
    InvalidScriptPath(EntityId, String),
    InvalidSpriteAnimation(EntityId, &'static str),
    InvalidAudioVolume(EntityId, f32),
    InvalidTilemap(TilemapError),
    InvalidCharacter(String, &'static str),
    UnknownCharacter(String),
    InvalidStage(&'static str),
    UnknownSpawnPoint(String),
    InvalidEnvironment(&'static str),
    InvalidMechanic(MechanicError),
    InvalidLevel3d(String),
    UnknownEntity(EntityId),
    Cycle(EntityId),
    IdExhausted,
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "scene I/O: {error}"),
            Self::Decode(error) => write!(f, "invalid scene RON: {error}"),
            Self::Encode(error) => write!(f, "could not encode scene RON: {error}"),
            Self::UnsupportedVersion(version) => write!(
                f,
                "unsupported scene version {version} (supported: 1 and {SCENE_VERSION})"
            ),
            Self::InvalidNextId(id) => write!(f, "invalid next entity ID {id}"),
            Self::InvalidId(id) => write!(f, "invalid entity ID {id}"),
            Self::DuplicateId(id) => write!(f, "duplicate entity ID {id}"),
            Self::InvalidCameraZoom(id, zoom) => write!(
                f,
                "invalid camera zoom {zoom} for entity {id}: expected a positive, finite value with a finite reciprocal"
            ),
            Self::InvalidBodyVelocity(id) => {
                write!(f, "invalid rigid body velocity for entity {id}: expected finite components")
            }
            Self::InvalidColliderSize(id) => {
                write!(f, "invalid collider size for entity {id}: expected positive, finite dimensions")
            }
            Self::InvalidHealth(id) => write!(
                f,
                "invalid health for entity {id}: expected a positive finite max, current in 0..=max, and finite nonnegative invulnerable_secs"
            ),
            Self::InvalidDamage(id) => write!(
                f,
                "invalid damage for entity {id}: expected finite nonnegative amount and knockback"
            ),
            Self::InvalidScriptPath(id, path) => write!(
                f,
                "invalid script path {path:?} for entity {id}: expected a relative .rhai or .vscript.ron path inside the scene directory"
            ),
            Self::InvalidSpriteAnimation(id, reason) => {
                write!(f, "invalid sprite animation for entity {id}: {reason}")
            }
            Self::InvalidAudioVolume(id, volume) => write!(
                f,
                "invalid audio volume {volume} for entity {id}: expected a finite value in 0.0..=1.0"
            ),
            Self::UnknownEntity(id) => write!(f, "unknown entity ID {id}"),
            Self::InvalidTilemap(error) => write!(f, "invalid scene tilemap: {error}"),
            Self::InvalidCharacter(key, reason) => {
                write!(f, "invalid character template {key:?}: {reason}")
            }
            Self::UnknownCharacter(key) => write!(f, "unknown character template {key:?}"),
            Self::InvalidStage(reason) => write!(f, "invalid stage: {reason}"),
            Self::UnknownSpawnPoint(point) => write!(f, "unknown stage spawn point {point:?}"),
            Self::InvalidEnvironment(reason) => write!(f, "invalid environment: {reason}"),
            Self::InvalidMechanic(error) => write!(f, "invalid scene mechanic: {error}"),
            Self::InvalidLevel3d(reason) => write!(f, "invalid 3D level: {reason}"),
            Self::Cycle(id) => write!(f, "hierarchy cycle at entity {id}"),
            Self::IdExhausted => write!(f, "scene has exhausted its entity IDs"),
        }
    }
}

impl std::error::Error for SceneError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Decode(error) => Some(error),
            Self::Encode(error) => Some(error),
            Self::InvalidTilemap(error) => Some(error),
            Self::InvalidMechanic(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tilemaps_are_optional_in_v1_and_v2_scenes() {
        for version in [1, 2] {
            let prefix =
                format!(r#"(version: {version}, name: "Level", next_entity_id: 1, entities: []"#);
            let mut scene = Scene::from_ron(&format!("{prefix})")).unwrap();
            assert!(scene.tilemap.is_none());
            assert!(!scene.to_ron().unwrap().contains("tilemap"));

            let map = Tilemap::new([16, 16], 4, 3);
            let source = format!("{prefix}, tilemap: Some({}))", map.to_ron().unwrap());
            scene.tilemap = Some(map);
            assert_eq!(Scene::from_ron(&source).unwrap(), scene);
            assert_eq!(Scene::from_ron(&scene.to_ron().unwrap()).unwrap(), scene);

            let invalid =
                format!("{prefix}, tilemap: Some((tile_size: (16, 16), width: 0, height: 3)))");
            assert!(matches!(
                Scene::from_ron(&invalid),
                Err(SceneError::InvalidTilemap(TilemapError::InvalidDimensions))
            ));
            assert!(ron::from_str::<Scene>(&invalid).is_err());
        }
    }

    const SAMPLE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/scenes/sample.ron"
    );

    #[test]
    fn scene_round_trips_through_file() {
        let mut scene = Scene::new("Test level");
        let root = scene.spawn("Rig", None).unwrap();
        let child = scene.spawn("Sprite", Some(root)).unwrap();
        *scene.transform_mut(root).unwrap() = Transform2D {
            translation: [17.0, -6.5],
            rotation: 0.7,
            scale: [2.0, 3.0],
        };
        *scene.sprite_mut(child).unwrap() = Some(Sprite {
            asset_id: Some(AssetId::new("ship-texture").unwrap()),
            asset_path: Some("ship.png".into()),
            color: [0.4, 0.2, 1.0, 0.9],
            size: [40.0, 60.0],
        });
        *scene.camera_mut(root).unwrap() = Some(Camera2D {
            zoom: 2.0,
            ..Camera2D::default()
        });
        let deleted = scene.spawn("Deleted", None).unwrap();
        scene.remove_subtree(deleted).unwrap();

        let path = std::env::temp_dir().join(format!("nova-scene-{}.ron", std::process::id()));
        scene.save(&path).unwrap();
        let result = Scene::load(&path);
        fs::remove_file(&path).unwrap();
        let mut loaded = result.unwrap();
        assert_eq!(loaded, scene);
        assert!(loaded.spawn("New", None).unwrap().get() > deleted.get());
    }

    #[test]
    fn hierarchy_reparents_and_removes_only_the_selected_subtree() {
        let mut scene = Scene::new("Hierarchy");
        let root = scene.spawn("Root", None).unwrap();
        let child = scene.spawn("Child", Some(root)).unwrap();
        let grandchild = scene.spawn("Grandchild", Some(child)).unwrap();
        let sibling = scene.spawn("Sibling", Some(root)).unwrap();
        assert!(
            matches!(scene.reparent(root, Some(grandchild)), Err(SceneError::Cycle(id)) if id == root)
        );
        assert!(
            matches!(scene.reparent(child, Some(child)), Err(SceneError::Cycle(id)) if id == child)
        );
        assert_eq!(scene.entity(root).unwrap().parent(), None);
        scene.reparent(sibling, None).unwrap();
        assert_eq!(
            scene
                .children(Some(root))
                .map(SceneEntity::id)
                .collect::<Vec<_>>(),
            [child]
        );
        scene.remove_subtree(child).unwrap();
        assert_eq!(
            scene
                .children(None)
                .map(SceneEntity::id)
                .collect::<Vec<_>>(),
            [root, sibling]
        );
        assert!(scene.entity(grandchild).is_none());
        assert!(
            matches!(scene.spawn("Orphan", Some(child)), Err(SceneError::UnknownEntity(id)) if id == child)
        );
    }

    #[test]
    fn unsupported_version_is_rejected_before_decoding_its_schema() {
        let source = "(new_shape: [4, 7], version: 900)";
        assert!(matches!(
            Scene::from_ron(source),
            Err(SceneError::UnsupportedVersion(900))
        ));
    }

    #[test]
    fn legacy_camera_zoom_keeps_static_defaults_without_a_map() {
        let legacy: Camera2D = ron::from_str("(zoom: 2.0)").unwrap();
        assert_eq!(
            legacy,
            Camera2D {
                zoom: 2.0,
                ..Camera2D::default()
            }
        );
    }

    #[test]
    fn rejects_camera_zoom_that_cannot_produce_a_valid_projection() {
        let mut scene = Scene::new("Zoom");
        let id = scene.spawn("Camera", None).unwrap();
        for zoom in [0.0, -1.0, f32::INFINITY, f32::NAN, f32::from_bits(1)] {
            *scene.camera_mut(id).unwrap() = Some(Camera2D {
                zoom,
                ..Camera2D::default()
            });
            assert!(matches!(
                Scene::from_ron(&scene.to_ron().unwrap()),
                Err(SceneError::InvalidCameraZoom(entity, _)) if entity == id
            ));
        }
    }

    #[test]
    fn rejects_invalid_persisted_hierarchy_and_ids() {
        let valid = fs::read_to_string(SAMPLE).unwrap();
        let cycle = valid.replacen("parent: Some(2)", "parent: Some(3)", 1);
        let missing = valid.replacen("parent: Some(2)", "parent: Some(200)", 1);
        let duplicate = valid.replacen("id: 3,", "id: 2,", 1);
        let invalid_id = valid.replacen("next_entity_id: 17", "next_entity_id: 16", 1);
        assert!(matches!(Scene::from_ron(&cycle), Err(SceneError::Cycle(_))));
        assert!(matches!(
            Scene::from_ron(&missing),
            Err(SceneError::UnknownEntity(_))
        ));
        assert!(matches!(
            Scene::from_ron(&duplicate),
            Err(SceneError::DuplicateId(_))
        ));
        assert!(matches!(
            Scene::from_ron(&invalid_id),
            Err(SceneError::InvalidId(_))
        ));
    }

    #[test]
    fn loads_checked_in_sample() {
        let scene = Scene::load(SAMPLE).unwrap();
        assert_eq!(scene.version(), SCENE_VERSION);
        assert_eq!(scene.name, "Orbital Relay");
        assert!(scene
            .entities()
            .iter()
            .any(|entity| entity.camera.is_some()));
        assert!(scene
            .entities()
            .iter()
            .any(|entity| entity.sprite.is_some() && entity.parent().is_some()));
    }

    #[test]
    fn scenes_without_animation_load_in_both_versions() {
        for source in [
            include_str!("../../../assets/scenes/sample.ron"),
            include_str!("../../../assets/scenes/textured.ron"),
            include_str!("../../../assets/scenes/physics.ron"),
        ] {
            let scene = Scene::from_ron(source).unwrap();
            assert_eq!(scene.version(), SCENE_VERSION);
            assert!(scene
                .entities()
                .iter()
                .all(|entity| entity.sprite_animation.is_none()));
            assert!(!scene.to_ron().unwrap().contains("sprite_animation"));
        }
    }

    #[test]
    fn sprite_animation_round_trips_with_grid_and_explicit_frames() {
        let source = include_str!("../../../assets/scenes/animated.ron");
        let mut scene = Scene::from_ron(source).unwrap();
        let entity = &scene.entities()[0];
        let id = entity.id();
        let grid = entity.sprite_animation.as_ref().unwrap();
        assert_eq!(grid.frames.rect(3).unwrap().origin, [64, 64]);
        assert!(grid.frames.rect(4).is_none());
        assert_eq!(Scene::from_ron(&scene.to_ron().unwrap()).unwrap(), scene);

        let animation = scene.sprite_animation_mut(id).unwrap().as_mut().unwrap();
        animation.frames = SpriteFrames::Rects(
            (0..4)
                .map(|index| SpriteFrameRect {
                    origin: [index * 32, index * 16],
                    size: [32, 16],
                })
                .collect(),
        );
        assert_eq!(Scene::from_ron(&scene.to_ron().unwrap()).unwrap(), scene);
    }

    #[test]
    fn rejects_invalid_sprite_animation_in_scene_ron() {
        let source = include_str!("../../../assets/scenes/animated.ron");
        for (original, invalid) in [
            ("initial_clip: \"pulse\"", "initial_clip: \"absent\""),
            ("fps: 8", "fps: 0"),
            ("frames: [0, 1, 2, 3]", "frames: []"),
            ("frames: [0, 1, 2, 3]", "frames: [4]"),
            ("frame_size: (64, 64)", "frame_size: (0, 64)"),
        ] {
            assert!(matches!(
                Scene::from_ron(&source.replacen(original, invalid, 1)),
                Err(SceneError::InvalidSpriteAnimation(_, _))
            ));
        }
    }

    #[test]
    fn migrates_v1_project_sprite_without_losing_its_legacy_path() {
        let source = r#"(
            name: "Game",
            scenes: [(
                version: 1, name: "Level", next_entity_id: 2, entities: [(
                    id: 1, name: "Ship", parent: None,
                    transform: (translation: (2.0, 3.0), rotation: 0.0, scale: (1.0, 1.0)),
                    sprite: Some((asset_path: Some("ship.png"), color: (1.0, 1.0, 1.0, 1.0), size: (32.0, 32.0))),
                    camera: None,
                )],
            )],
        )"#;
        let project = crate::Project::from_ron(source).unwrap();
        let scene = &project.scenes[0];
        assert_eq!(scene.version(), SCENE_VERSION);
        let sprite = scene.entities()[0].sprite.as_ref().unwrap();
        assert_eq!(sprite.asset_path.as_deref(), Some("ship.png"));
        assert_eq!(sprite.asset_id, None);
        let migrated = scene.to_ron().unwrap();
        assert!(migrated.contains("version: 2"));
        assert_eq!(Scene::from_ron(&migrated).unwrap(), *scene);
    }

    #[test]
    fn loads_named_ron_and_keeps_unnamed_output() {
        let scene = Scene::load(SAMPLE).unwrap();
        let named = ron::ser::to_string_pretty(
            &scene,
            ron::ser::PrettyConfig::default().struct_names(true),
        )
        .unwrap();
        assert!(named.starts_with("Scene("));
        assert_eq!(Scene::from_ron(&named).unwrap(), scene);
        let unnamed = scene.to_ron().unwrap();
        assert!(unnamed.starts_with('('));
        assert_eq!(Scene::from_ron(&unnamed).unwrap(), scene);
    }

    #[test]
    fn v2_scene_round_trips_physics_components() {
        let mut scene = Scene::new("Physics");
        let floor = scene.spawn("Floor", None).unwrap();
        *scene.rigid_body_mut(floor).unwrap() = Some(RigidBody::Static);
        *scene.collider_mut(floor).unwrap() = Some(Collider::Box { size: [20.0, 2.0] });
        let ball = scene.spawn("Ball", None).unwrap();
        *scene.rigid_body_mut(ball).unwrap() = Some(RigidBody::Dynamic {
            velocity: [3.0, -2.0],
        });
        *scene.collider_mut(ball).unwrap() = Some(Collider::Circle { radius: 4.0 });
        *scene.sprite_mut(ball).unwrap() = Some(Sprite {
            asset_id: Some(AssetId::new("ball-texture").unwrap()),
            asset_path: None,
            color: [1.0; 4],
            size: [8.0; 2],
        });

        let source = scene.to_ron().unwrap();
        assert!(source.contains("version: 2"));
        let decoded = Scene::from_ron(&source).unwrap();
        assert_eq!(decoded, scene);
    }

    #[test]
    fn migrates_v1_scene_and_project_with_physics_to_v2() {
        let source = r#"(
            version: 1, name: "Physics", next_entity_id: 2, entities: [(
                id: 1, name: "Ball", parent: None,
                transform: (translation: (2.0, 3.0), rotation: 0.0, scale: (1.0, 1.0)),
                sprite: Some((asset_path: Some("ball.png"), color: (1.0, 1.0, 1.0, 1.0), size: (8.0, 8.0))),
                camera: None,
                rigid_body: Some(Dynamic(velocity: (3.0, -2.0))),
                collider: Some(Circle(radius: 4.0)),
            )],
        )"#;
        let scene = Scene::from_ron(source).unwrap();
        let project =
            crate::Project::from_ron(&format!(r#"(name: "Game", scenes: [{source}])"#)).unwrap();
        assert_eq!(project.scenes.as_slice(), std::slice::from_ref(&scene));
        assert_eq!(scene.version(), 2);
        let ball = &scene.entities()[0];
        assert_eq!(
            ball.rigid_body,
            Some(RigidBody::Dynamic {
                velocity: [3.0, -2.0],
            })
        );
        assert_eq!(ball.collider, Some(Collider::Circle { radius: 4.0 }));
        let sprite = ball.sprite.as_ref().unwrap();
        assert_eq!(sprite.asset_path.as_deref(), Some("ball.png"));
        assert_eq!(sprite.asset_id, None);
        let saved = scene.to_ron().unwrap();
        assert!(saved.contains("version: 2"));
        assert_eq!(Scene::from_ron(&saved).unwrap(), scene);
    }

    #[test]
    fn existing_v1_scene_loads_without_physics_components() {
        let scene = Scene::load(SAMPLE).unwrap();
        assert!(scene
            .entities()
            .iter()
            .all(|entity| entity.rigid_body.is_none() && entity.collider.is_none()));
    }

    #[test]
    fn combat_fields_round_trip_and_are_optional_in_v1_and_v2() {
        let mut scene = Scene::new("Combat");
        let id = scene.spawn("Hazard", None).unwrap();
        *scene.collider_mut(id).unwrap() = Some(Collider::Circle { radius: 4.0 });
        let old_scene = scene.to_ron().unwrap();
        for version in [1, 2] {
            let decoded =
                Scene::from_ron(&old_scene.replace("version: 2", &format!("version: {version}")))
                    .unwrap();
            assert_eq!(decoded, scene);
        }

        *scene.is_trigger_mut(id).unwrap() = true;
        *scene.health_mut(id).unwrap() = Some(Health {
            current: 8.0,
            max: 10.0,
            invulnerable_secs: 0.5,
        });
        *scene.damage_mut(id).unwrap() = Some(Damage {
            amount: 3.0,
            knockback: 5.0,
        });
        assert_eq!(Scene::from_ron(&scene.to_ron().unwrap()).unwrap(), scene);

        scene.health_mut(id).unwrap().as_mut().unwrap().current = 11.0;
        assert!(matches!(
            Scene::from_ron(&scene.to_ron().unwrap()),
            Err(SceneError::InvalidHealth(entity)) if entity == id
        ));
        *scene.health_mut(id).unwrap() = None;
        scene.damage_mut(id).unwrap().as_mut().unwrap().knockback = -1.0;
        assert!(matches!(
            Scene::from_ron(&scene.to_ron().unwrap()),
            Err(SceneError::InvalidDamage(entity)) if entity == id
        ));
    }

    #[test]
    fn rejects_invalid_physics_components() {
        let mut scene = Scene::new("Invalid physics");
        let id = scene.spawn("Body", None).unwrap();
        *scene.collider_mut(id).unwrap() = Some(Collider::Circle { radius: 0.0 });
        assert!(matches!(
            Scene::from_ron(&scene.to_ron().unwrap()),
            Err(SceneError::InvalidColliderSize(entity)) if entity == id
        ));
        *scene.collider_mut(id).unwrap() = None;
        *scene.rigid_body_mut(id).unwrap() = Some(RigidBody::Dynamic {
            velocity: [f32::INFINITY, 0.0],
        });
        assert!(matches!(
            Scene::from_ron(&scene.to_ron().unwrap()),
            Err(SceneError::InvalidBodyVelocity(entity)) if entity == id
        ));
    }

    #[test]
    fn v2_scene_round_trips_script_component() {
        for path in [
            "scripts/orbit.rhai",
            "scripts/orbit.vscript.ron",
            "scripts/ORBIT.VSCRIPT.RON",
        ] {
            let mut scene = Scene::new("Scripted");
            let ship = scene.spawn("Ship", None).unwrap();
            *scene.script_mut(ship).unwrap() = Some(Script { path: path.into() });

            let source = scene.to_ron().unwrap();
            assert!(source.contains("version: 2"));
            assert!(source.contains(path));
            let decoded = Scene::from_ron(&source).unwrap();
            assert_eq!(decoded, scene);
            assert_eq!(
                Script::is_visual_script_path(path),
                path.to_ascii_lowercase().ends_with(".vscript.ron")
            );
        }
    }

    #[test]
    fn existing_v1_and_v2_scenes_load_without_script_component() {
        let v1 = Scene::load(SAMPLE).unwrap();
        assert!(v1.entities().iter().all(|entity| entity.script.is_none()));

        let v2_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/scenes/physics.ron"
        );
        let v2 = Scene::load(v2_path).unwrap();
        assert!(v2.entities().iter().all(|entity| entity.script.is_none()));
    }

    #[test]
    fn rejects_invalid_script_paths() {
        let mut scene = Scene::new("Invalid script");
        let id = scene.spawn("Ship", None).unwrap();
        for invalid in [
            "",
            ".rhai",
            ".vscript.ron",
            "vscript.ron",
            "ship.ron",
            "ship.meta.ron",
            "ship.txt",
            "../ship.rhai",
            "../ship.vscript.ron",
            "scripts/../ship.rhai",
            "scripts/../ship.vscript.ron",
            "/ship.rhai",
            "/ship.vscript.ron",
            "scripts\\ship.rhai",
            "scripts\\ship.vscript.ron",
            "C:ship.rhai",
            "C:ship.vscript.ron",
            "scripts//ship.rhai",
            "scripts//ship.vscript.ron",
            "./ship.rhai",
            "./ship.vscript.ron",
        ] {
            *scene.script_mut(id).unwrap() = Some(Script {
                path: invalid.into(),
            });
            assert!(
                matches!(
                    Scene::from_ron(&scene.to_ron().unwrap()),
                    Err(SceneError::InvalidScriptPath(entity, ref path)) if entity == id && path == invalid
                ),
                "expected invalid script path error for {invalid:?}"
            );
        }
    }

    #[test]
    fn audio_source_defaults_and_round_trips() {
        let mut scene = Scene::from_ron(
            r#"(
                version: 2,
                name: "Audio",
                next_entity_id: 2,
                entities: [(
                    id: 1,
                    name: "Chime",
                    transform: (translation: (0.0, 0.0), rotation: 0.0, scale: (1.0, 1.0)),
                    audio_source: Some((asset_id: "chime")),
                )],
            )"#,
        )
        .unwrap();
        let entity = &scene.entities()[0];
        let mut audio = entity.audio_source.clone().unwrap();
        assert_eq!(audio.asset_id.as_str(), "chime");
        assert_eq!(audio.volume, 1.0);
        assert!(!audio.looping);
        assert!(audio.autoplay);

        audio.volume = 0.4;
        audio.looping = true;
        audio.autoplay = false;
        *scene.audio_source_mut(entity.id()).unwrap() = Some(audio);
        assert_eq!(Scene::from_ron(&scene.to_ron().unwrap()).unwrap(), scene);
    }

    #[test]
    fn existing_scenes_load_and_serialize_without_audio_source() {
        for path in [
            SAMPLE,
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets/scenes/physics.ron"
            ),
        ] {
            let scene = Scene::load(path).unwrap();
            assert!(scene
                .entities()
                .iter()
                .all(|entity| entity.audio_source.is_none()));
            assert!(!scene.to_ron().unwrap().contains("audio_source"));
        }
    }

    #[test]
    fn validates_audio_volume_in_scene_ron() {
        let mut scene = Scene::new("Audio");
        let id = scene.spawn("Chime", None).unwrap();
        let mut audio = AudioSource {
            asset_id: AssetId::new("chime").unwrap(),
            volume: 1.0,
            looping: false,
            autoplay: true,
        };
        for volume in [
            0.0,
            0.5,
            1.0,
            -0.1,
            1.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            audio.volume = volume;
            *scene.audio_source_mut(id).unwrap() = Some(audio.clone());
            let loaded = Scene::from_ron(&scene.to_ron().unwrap());
            if (0.0..=1.0).contains(&volume) {
                assert_eq!(loaded.unwrap(), scene);
            } else {
                assert!(matches!(
                    loaded,
                    Err(SceneError::InvalidAudioVolume(entity, invalid))
                        if entity == id && invalid.to_bits() == volume.to_bits()
                ));
            }
        }
    }

    #[test]
    fn sprite_animation_triggers_are_backwards_compatible_and_validated() {
        let legacy = Scene::from_ron(
            r#"(
                version: 2,
                name: "Anim",
                next_entity_id: 2,
                entities: [(
                    id: 1,
                    name: "Hero",
                    transform: (translation: (0.0, 0.0), rotation: 0.0, scale: (1.0, 1.0)),
                    sprite: Some((asset_path: Some("hero.png"), color: (1.0, 1.0, 1.0, 1.0), size: (16.0, 16.0))),
                    sprite_animation: Some((
                        frames: Grid(frame_size: (16, 16), columns: 2, rows: 1),
                        clips: {"idle": (frames: [0, 1], fps: 6, looping: true)},
                        initial_clip: "idle",
                    )),
                )],
            )"#,
        )
        .unwrap();
        let anim = legacy.entities()[0].sprite_animation.as_ref().unwrap();
        assert!(anim.triggers.is_empty());
        assert!(!legacy.to_ron().unwrap().contains("triggers"));

        let mut scene = legacy;
        let id = scene.entities()[0].id();
        let anim = scene.sprite_animation_mut(id).unwrap().as_mut().unwrap();
        anim.clips.insert(
            "attack".into(),
            SpriteClip {
                frames: vec![1, 0],
                fps: 10,
                looping: false,
            },
        );
        anim.triggers = vec![
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnStart,
                clip: "idle".into(),
                return_to_clip: None,
                priority: 0,
            },
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnTimer {
                    interval_secs: 2.5,
                    repeating: true,
                },
                clip: "attack".into(),
                return_to_clip: Some("idle".into()),
                priority: 5,
            },
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnInputAction {
                    action: "jump".into(),
                    just_pressed: true,
                },
                clip: "attack".into(),
                return_to_clip: Some("idle".into()),
                priority: 10,
            },
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnCustomEvent {
                    name: "celebrate".into(),
                },
                clip: "attack".into(),
                return_to_clip: Some("idle".into()),
                priority: 8,
            },
        ];
        let valid_anim = anim.clone();
        let encoded = scene.to_ron().unwrap();
        assert!(encoded.contains("triggers"));
        assert_eq!(Scene::from_ron(&encoded).unwrap(), scene);

        // Invalid trigger clip is rejected
        let mut bad = valid_anim.clone();
        bad.triggers[0].clip = "missing".into();
        assert!(bad.validate().is_err());

        // Invalid timer interval is rejected
        let mut bad_timer = valid_anim.clone();
        bad_timer.triggers[1].condition = AnimationTriggerCondition::OnTimer {
            interval_secs: 0.0,
            repeating: false,
        };
        assert!(bad_timer.validate().is_err());

        // Blank custom event is rejected
        let mut bad_event = valid_anim;
        bad_event.triggers[3].condition =
            AnimationTriggerCondition::OnCustomEvent { name: "   ".into() };
        assert!(bad_event.validate().is_err());
    }
}
