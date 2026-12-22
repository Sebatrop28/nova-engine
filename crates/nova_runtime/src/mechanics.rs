use crate::animation::{AnimationRuntimeEvent, SpritePlayback};
use crate::audio::AudioPlayback;
use crate::input::ActionFrame;
use crate::Vitality;
use bevy::prelude::*;
use nova_core::{
    validate_attachment_against_def, Character3d, EntityId, HealthState, MechanicAttachment,
    MechanicDef, MechanicParamValue, MechanicScriptSource, Scene, Transform2D,
};
#[cfg(nova_runtime_rpg)]
use nova_scripting::RpgEventCommand;
use nova_scripting::{LogLevel, RpgState, ScriptCommand, ScriptInstance};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::Arc,
};
#[cfg(not(target_arch = "wasm32"))]
use std::{fs, io::ErrorKind, path::Path};

#[cfg(nova_runtime_rpg)]
type MechanicRpgCommand = (u64, Option<EntityId>, String, RpgEventCommand);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MechanicPhase {
    Load,
    Start,
    Update,
    Collision,
    Trigger,
}

enum Hook<'a> {
    Start,
    Update(f64, &'a Arc<ActionFrame>),
    Contact {
        other_name: &'a str,
        is_trigger: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MechanicRuntimeError {
    pub entity_id: Option<EntityId>,
    pub entity_name: String,
    pub mechanic_id: String,
    pub phase: MechanicPhase,
    pub message: String,
}

struct MechanicBinding {
    scene_entity_id: Option<EntityId>,
    entity_name: String,
    entity: Option<Entity>,
    mechanic_id: String,
    instance: ScriptInstance,
    unwrapped_rotation: f64,
    last_rotation: Quat,
    init_transform_changed: bool,
    init_health_changed: bool,
    failed: bool,
}

impl MechanicBinding {
    fn is_3d(&self) -> bool {
        self.entity.is_some() && self.scene_entity_id.is_none()
    }

    fn rotation(&self, transform: &Transform) -> f64 {
        if transform.rotation == self.last_rotation {
            self.unwrapped_rotation
        } else if self.is_3d() {
            character_roll(transform.rotation) as f64
        } else {
            transform.rotation.to_euler(EulerRot::ZYX).0 as f64
        }
    }
}

fn character_roll(rotation: Quat) -> f32 {
    rotation.to_euler(EulerRot::YXZ).2
}

#[derive(Clone, Default, Resource)]
pub struct ProjectMechanics {
    pub project_root: Option<PathBuf>,
    pub definitions: Vec<MechanicDef>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ProjectMechanics {
    pub fn new(project_root: Option<PathBuf>, definitions: Vec<MechanicDef>) -> Self {
        Self {
            project_root,
            definitions,
        }
    }
}

pub struct GameMechanics {
    script_root: PathBuf,
    world_bindings: Vec<MechanicBinding>,
    entity_bindings: Vec<MechanicBinding>,
    by_entity: HashMap<Entity, Vec<usize>>,
    errors: Vec<MechanicRuntimeError>,
    #[cfg(nova_runtime_rpg)]
    rpg_state: RpgState,
    #[cfg(nova_runtime_rpg)]
    rpg_commands: Vec<MechanicRpgCommand>,
}

impl GameMechanics {
    pub fn new(script_root: PathBuf) -> Self {
        Self {
            script_root,
            world_bindings: Vec::new(),
            entity_bindings: Vec::new(),
            by_entity: HashMap::new(),
            errors: Vec::new(),
            #[cfg(nova_runtime_rpg)]
            rpg_state: RpgState::default(),
            #[cfg(nova_runtime_rpg)]
            rpg_commands: Vec::new(),
        }
    }

    pub fn attach(
        &mut self,
        scene: &Scene,
        entities: &HashMap<EntityId, Entity>,
        characters_3d: &[(&Character3d, Entity)],
        project: &ProjectMechanics,
    ) {
        for attachment in &scene.world_mechanics {
            if !attachment.enabled {
                continue;
            }
            self.attach_one(
                scene,
                project,
                attachment,
                true,
                None,
                "World",
                None,
                Transform2D::default(),
                None,
            );
        }

        for entity in scene.entities() {
            let Some(&bevy_entity) = entities.get(&entity.id()) else {
                continue;
            };
            let health = entity.health.map(crate::initial_health);
            for attachment in &entity.mechanics {
                if !attachment.enabled {
                    continue;
                }
                self.attach_one(
                    scene,
                    project,
                    attachment,
                    false,
                    Some(entity.id()),
                    &entity.name,
                    Some(bevy_entity),
                    entity.transform,
                    health,
                );
            }
        }

        for &(character, entity) in characters_3d {
            let transform = nova_runtime::model3d::model_transform(&character.transform);
            let transform = Transform2D {
                translation: transform.translation.truncate().to_array(),
                rotation: character_roll(transform.rotation),
                scale: transform.scale.truncate().to_array(),
            };
            let name = if character.name.is_empty() {
                "3D character"
            } else {
                &character.name
            };
            for attachment in character
                .mechanics
                .iter()
                .filter(|attachment| attachment.enabled)
            {
                self.attach_one(
                    scene,
                    project,
                    attachment,
                    false,
                    None,
                    name,
                    Some(entity),
                    transform,
                    None,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn attach_one(
        &mut self,
        scene: &Scene,
        project: &ProjectMechanics,
        attachment: &MechanicAttachment,
        expect_world: bool,
        scene_entity_id: Option<EntityId>,
        entity_name: &str,
        entity: Option<Entity>,
        transform: Transform2D,
        health: Option<HealthState>,
    ) {
        let (def, is_scene_local) = if let Some(def) = scene
            .mechanics
            .iter()
            .find(|def| def.id == attachment.mechanic_id)
        {
            (def, true)
        } else if let Some(def) = project
            .definitions
            .iter()
            .find(|def| def.id == attachment.mechanic_id)
        {
            (def, false)
        } else {
            self.record_error(
                scene_entity_id,
                entity_name,
                &attachment.mechanic_id,
                MechanicPhase::Load,
                format!("unknown mechanic ID {:?}", attachment.mechanic_id),
            );
            return;
        };

        let params = match validate_attachment_against_def(attachment, def, expect_world) {
            Ok(params) => params,
            Err(error) => {
                self.record_error(
                    scene_entity_id,
                    entity_name,
                    &def.id,
                    MechanicPhase::Load,
                    error.to_string(),
                );
                return;
            }
        };

        #[cfg(nova_runtime_rpg)]
        let rpg_state = self.rpg_state.clone();
        #[cfg(not(nova_runtime_rpg))]
        let rpg_state = RpgState::default();

        match load_mechanic_instance(
            is_scene_local.then_some(self.script_root.as_path()),
            project.project_root.as_deref(),
            def,
            transform,
            health,
            rpg_state,
            params,
        ) {
            Ok(instance) => {
                #[cfg(nova_runtime_rpg)]
                let instance = {
                    let mut instance = instance;
                    self.rpg_state = instance.rpg_state().clone();
                    let label = binding_label(scene_entity_id, entity_name, &def.id);
                    self.rpg_commands
                        .extend(instance.drain_rpg_commands().into_iter().map(|command| {
                            (
                                crate::rpg_runtime::next_rpg_command_seq(),
                                scene_entity_id,
                                label.clone(),
                                command,
                            )
                        }));
                    instance
                };
                let initial_transform = to_script_transform(transform);
                let init_transform_changed = instance.transform() != initial_transform;
                let init_health_changed = instance.health() != health;
                let binding = MechanicBinding {
                    scene_entity_id,
                    entity_name: entity_name.to_owned(),
                    entity,
                    mechanic_id: def.id.clone(),
                    instance,
                    unwrapped_rotation: transform.rotation as f64,
                    last_rotation: Quat::from_rotation_z(transform.rotation),
                    init_transform_changed,
                    init_health_changed,
                    failed: false,
                };
                if expect_world {
                    self.world_bindings.push(binding);
                } else if let Some(bevy_entity) = entity {
                    let index = self.entity_bindings.len();
                    self.by_entity.entry(bevy_entity).or_default().push(index);
                    self.entity_bindings.push(binding);
                }
            }
            Err(error) => {
                self.record_error(
                    scene_entity_id,
                    entity_name,
                    &def.id,
                    MechanicPhase::Load,
                    error,
                );
            }
        }
    }

    pub fn run_start(
        &mut self,
        transforms: &mut Query<&mut Transform>,
        health: &mut Query<&mut Vitality>,
    ) {
        for binding in self
            .world_bindings
            .iter_mut()
            .chain(self.entity_bindings.iter_mut())
        {
            run_hook(
                binding,
                Hook::Start,
                transforms,
                health,
                &mut self.errors,
                #[cfg(nova_runtime_rpg)]
                (&mut self.rpg_state, &mut self.rpg_commands),
            );
        }
    }

    pub fn run_update(
        &mut self,
        dt: f64,
        input: &Arc<ActionFrame>,
        transforms: &mut Query<&mut Transform>,
        health: &mut Query<&mut Vitality>,
    ) {
        for binding in self
            .world_bindings
            .iter_mut()
            .chain(self.entity_bindings.iter_mut())
        {
            run_hook(
                binding,
                Hook::Update(dt, input),
                transforms,
                health,
                &mut self.errors,
                #[cfg(nova_runtime_rpg)]
                (&mut self.rpg_state, &mut self.rpg_commands),
            );
        }
    }

    pub fn run_contact(
        &mut self,
        entity: Entity,
        other_name: &str,
        is_trigger: bool,
        transforms: &mut Query<&mut Transform>,
        health: &mut Query<&mut Vitality>,
    ) {
        let Some(indices) = self.by_entity.get(&entity) else {
            return;
        };
        for &index in indices {
            run_hook(
                &mut self.entity_bindings[index],
                Hook::Contact {
                    other_name,
                    is_trigger,
                },
                transforms,
                health,
                &mut self.errors,
                #[cfg(nova_runtime_rpg)]
                (&mut self.rpg_state, &mut self.rpg_commands),
            );
        }
    }

    fn record_error(
        &mut self,
        entity_id: Option<EntityId>,
        entity_name: &str,
        mechanic_id: &str,
        phase: MechanicPhase,
        message: String,
    ) {
        let err = MechanicRuntimeError {
            entity_id,
            entity_name: entity_name.to_owned(),
            mechanic_id: mechanic_id.to_owned(),
            phase,
            message,
        };
        log_error(&err);
        self.errors.push(err);
    }

    #[cfg(nova_runtime_rpg)]
    pub(super) fn rpg_state(&self) -> &RpgState {
        &self.rpg_state
    }

    #[cfg(nova_runtime_rpg)]
    pub(super) fn sync_rpg_state(&mut self, state: RpgState) {
        self.rpg_state = state;
    }

    #[cfg(nova_runtime_rpg)]
    pub(super) fn drain_rpg_commands(&mut self) -> Vec<MechanicRpgCommand> {
        std::mem::take(&mut self.rpg_commands)
    }
}

pub(crate) fn apply_playback_commands(
    mut mechanics: NonSendMut<GameMechanics>,
    mut sprites: Query<(&mut SpritePlayback, &mut Sprite)>,
    mut audio: Query<&mut AudioPlayback>,
) {
    for binding in &mut mechanics.entity_bindings {
        let Some(entity) = binding.entity else {
            continue;
        };
        for command in binding.instance.drain_commands() {
            match command {
                ScriptCommand::PlayAnimation { clip } => {
                    let Ok((mut playback, mut sprite)) = sprites.get_mut(entity) else {
                        continue;
                    };
                    if playback.play(&clip) {
                        sprite.rect = playback.frame_rect();
                    }
                }
                ScriptCommand::StopAnimation => {
                    if let Ok((mut playback, _)) = sprites.get_mut(entity) {
                        playback.stop();
                    }
                }
                ScriptCommand::TriggerAnimationEvent { event } => {
                    if let Ok((mut playback, _)) = sprites.get_mut(entity) {
                        playback.push_event(AnimationRuntimeEvent::CustomEvent(event));
                    }
                }
                ScriptCommand::PlayAudio => {
                    if let Ok(mut playback) = audio.get_mut(entity) {
                        playback.play();
                    }
                }
                ScriptCommand::StopAudio => {
                    if let Ok(mut playback) = audio.get_mut(entity) {
                        playback.stop();
                    }
                }
                ScriptCommand::SetAudioVolume { volume } => {
                    if let Ok(mut playback) = audio.get_mut(entity) {
                        playback.volume = volume as f32;
                    }
                }
            }
        }
    }
    for binding in &mut mechanics.world_bindings {
        let _ = binding.instance.drain_commands();
    }
}

fn run_hook(
    binding: &mut MechanicBinding,
    hook: Hook<'_>,
    transforms: &mut Query<&mut Transform>,
    health: &mut Query<&mut Vitality>,
    errors: &mut Vec<MechanicRuntimeError>,
    #[cfg(nova_runtime_rpg)] rpg: (&mut RpgState, &mut Vec<MechanicRpgCommand>),
) {
    if binding.failed {
        return;
    }
    #[cfg(nova_runtime_rpg)]
    {
        *binding.instance.rpg_state_mut() = rpg.0.clone();
    }
    if let Some(entity) = binding.entity {
        let is_start = matches!(hook, Hook::Start);
        if !is_start || !binding.init_health_changed {
            binding
                .instance
                .set_health(health.get(entity).ok().map(|health| health.0));
        }
        if !is_start || !binding.init_transform_changed {
            if let Ok(transform) = transforms.get(entity) {
                binding
                    .instance
                    .set_transform(from_bevy_transform(transform, binding.rotation(transform)));
            }
        }
    }
    let (phase, result) = match hook {
        Hook::Start => (MechanicPhase::Start, binding.instance.on_start()),
        Hook::Update(dt, input) => (
            MechanicPhase::Update,
            binding.instance.on_update_with_input(dt, input.clone()),
        ),
        Hook::Contact {
            other_name,
            is_trigger: true,
        } => (
            MechanicPhase::Trigger,
            binding.instance.on_trigger(other_name),
        ),
        Hook::Contact {
            other_name,
            is_trigger: false,
        } => (
            MechanicPhase::Collision,
            binding.instance.on_collision(other_name),
        ),
    };
    flush_logs(binding);
    #[cfg(nova_runtime_rpg)]
    {
        *rpg.0 = binding.instance.rpg_state().clone();
        let label = binding_label(
            binding.scene_entity_id,
            &binding.entity_name,
            &binding.mechanic_id,
        );
        rpg.1.extend(
            binding
                .instance
                .drain_rpg_commands()
                .into_iter()
                .map(|command| {
                    (
                        crate::rpg_runtime::next_rpg_command_seq(),
                        binding.scene_entity_id,
                        label.clone(),
                        command,
                    )
                }),
        );
    }
    let mut transform_result = Ok(());
    if let Some(entity) = binding.entity {
        if let (Some(next_health), Ok(mut target)) =
            (binding.instance.health(), health.get_mut(entity))
        {
            target.0 = next_health;
        }
        let next_transform = binding.instance.transform();
        if let Ok(mut transform) = transforms.get_mut(entity) {
            let current_3d_rotation = binding.is_3d().then(|| binding.rotation(&transform));
            transform_result =
                apply_script_transform(&mut transform, next_transform, current_3d_rotation).map(
                    |()| {
                        binding.unwrapped_rotation = next_transform.rotation;
                        binding.last_rotation = transform.rotation;
                    },
                );
        }
    }
    for message in [
        transform_result.err(),
        result.err().map(|err| err.to_string()),
    ]
    .into_iter()
    .flatten()
    {
        binding.failed = true;
        let err = MechanicRuntimeError {
            entity_id: binding.scene_entity_id,
            entity_name: binding.entity_name.clone(),
            mechanic_id: binding.mechanic_id.clone(),
            phase,
            message,
        };
        log_error(&err);
        errors.push(err);
    }
}

#[cfg(nova_runtime_rpg)]
fn binding_label(entity_id: Option<EntityId>, entity_name: &str, mechanic_id: &str) -> String {
    match entity_id {
        Some(id) => format!("entity {id} ({entity_name}) mechanic {mechanic_id:?}"),
        None => format!("world mechanic {mechanic_id:?}"),
    }
}

fn log_error(err: &MechanicRuntimeError) {
    match err.entity_id {
        Some(id) => error!(
            "Mechanic {:?} failed on entity {} ({}) during {:?}: {}",
            err.mechanic_id, id, err.entity_name, err.phase, err.message
        ),
        None => error!(
            "World mechanic {:?} failed during {:?}: {}",
            err.mechanic_id, err.phase, err.message
        ),
    }
}

fn flush_logs(binding: &mut MechanicBinding) {
    for entry in binding.instance.drain_logs() {
        match entry.level {
            LogLevel::Info => info!(
                "[mechanic {} ({})] {}",
                binding.entity_name, binding.mechanic_id, entry.message
            ),
            LogLevel::Warn => warn!(
                "[mechanic {} ({})] {}",
                binding.entity_name, binding.mechanic_id, entry.message
            ),
            LogLevel::Error => error!(
                "[mechanic {} ({})] {}",
                binding.entity_name, binding.mechanic_id, entry.message
            ),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_mechanic_instance(
    scene_script_root: Option<&Path>,
    project_root: Option<&Path>,
    def: &MechanicDef,
    transform: Transform2D,
    health: Option<HealthState>,
    rpg_state: RpgState,
    params: BTreeMap<String, MechanicParamValue>,
) -> Result<ScriptInstance, String> {
    let (name, source) = match &def.script {
        MechanicScriptSource::Inline(source) => (format!("mechanic:{}", def.id), source.clone()),
        MechanicScriptSource::File(relative) => {
            let path = resolve_mechanic_file(scene_script_root, project_root, relative)?;
            let source = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            (path.to_string_lossy().into_owned(), source)
        }
    };
    ScriptInstance::from_source_with_params(
        name,
        &source,
        to_script_transform(transform),
        health,
        rpg_state,
        params,
    )
    .map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
fn load_mechanic_instance(
    scene_script_root: Option<&std::path::Path>,
    _project_root: Option<&std::path::Path>,
    def: &MechanicDef,
    transform: Transform2D,
    health: Option<HealthState>,
    rpg_state: RpgState,
    params: BTreeMap<String, MechanicParamValue>,
) -> Result<ScriptInstance, String> {
    let (name, source) = match &def.script {
        MechanicScriptSource::Inline(source) => (format!("mechanic:{}", def.id), source.as_str()),
        MechanicScriptSource::File(relative) => {
            if !MechanicScriptSource::is_valid_file_path(relative) {
                return Err(format!(
                    "mechanic script path {relative:?} must be a safe relative .rhai path"
                ));
            }
            let (display_path, source) = if let Some(scene_root) = scene_script_root {
                let scene_path = scene_root.join(relative);
                let found = crate::web::script_source(&scene_path)
                    .or_else(|| crate::web::script_source(std::path::Path::new(relative)));
                (scene_path, found)
            } else {
                let project_path = std::path::PathBuf::from(relative);
                let found = crate::web::script_source(&project_path);
                (project_path, found)
            };
            let source = source.ok_or_else(|| {
                format!(
                    "could not find bundled mechanic script {}",
                    display_path.display()
                )
            })?;
            (display_path.to_string_lossy().into_owned(), source)
        }
    };
    ScriptInstance::from_source_with_params(
        name,
        source,
        to_script_transform(transform),
        health,
        rpg_state,
        params,
    )
    .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_mechanic_file(
    scene_script_root: Option<&Path>,
    project_root: Option<&Path>,
    relative: &str,
) -> Result<PathBuf, String> {
    if !MechanicScriptSource::is_valid_file_path(relative) {
        return Err(format!(
            "mechanic script path {relative:?} must be a safe relative .rhai path"
        ));
    }
    if let Some(scene_root) = scene_script_root {
        let scene_candidate = safe_join_regular_file(scene_root, relative)?;
        if scene_candidate.is_file() {
            return Ok(scene_candidate);
        }
    }
    if let Some(root) = project_root {
        let project_candidate = safe_join_regular_file(root, relative)?;
        if project_candidate.is_file() {
            return Ok(project_candidate);
        }
        return Ok(project_candidate);
    }
    if let Some(scene_root) = scene_script_root {
        return safe_join_regular_file(scene_root, relative);
    }
    Err(format!(
        "could not resolve project mechanic script {relative:?} without a project root"
    ))
}

#[cfg(not(target_arch = "wasm32"))]
fn safe_join_regular_file(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut path = root.to_path_buf();
    let mut components = relative.split('/').peekable();
    while let Some(component) = components.next() {
        let is_last = components.peek().is_none();
        path.push(component);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_symlink() => {
                return Err(format!(
                    "mechanic script path {relative:?} cannot traverse a symbolic link"
                ));
            }
            Ok(metadata) if is_last && !metadata.is_file() => {
                return Err(format!(
                    "mechanic script path {relative:?} must refer to a regular file"
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {
                path.extend(components);
                return Ok(path);
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    Ok(path)
}

fn to_script_transform(transform: Transform2D) -> nova_scripting::Transform2d {
    nova_scripting::Transform2d {
        position: [
            transform.translation[0] as f64,
            transform.translation[1] as f64,
        ],
        rotation: transform.rotation as f64,
        scale: [transform.scale[0] as f64, transform.scale[1] as f64],
    }
}

fn from_bevy_transform(transform: &Transform, rotation: f64) -> nova_scripting::Transform2d {
    nova_scripting::Transform2d {
        position: [
            transform.translation.x as f64,
            transform.translation.y as f64,
        ],
        rotation,
        scale: [transform.scale.x as f64, transform.scale.y as f64],
    }
}

fn apply_script_transform(
    target: &mut Transform,
    next: nova_scripting::Transform2d,
    current_3d_rotation: Option<f64>,
) -> Result<(), String> {
    let x = next.position[0] as f32;
    let y = next.position[1] as f32;
    let rotation = next.rotation as f32;
    let sx = next.scale[0] as f32;
    let sy = next.scale[1] as f32;
    if ![x, y, rotation, sx, sy].into_iter().all(f32::is_finite) {
        return Err(format!(
            "mechanic produced non-finite transform (position=({}, {}), rotation={}, scale=({}, {}))",
            next.position[0], next.position[1], next.rotation, next.scale[0], next.scale[1]
        ));
    }
    target.translation.x = x;
    target.translation.y = y;
    if let Some(current) = current_3d_rotation {
        let delta = rotation - current as f32;
        if delta != 0.0 {
            target.rotation *= Quat::from_rotation_z(delta);
        }
    } else {
        target.rotation = Quat::from_rotation_z(rotation);
    }
    target.scale.x = sx;
    target.scale.y = sy;
    Ok(())
}
