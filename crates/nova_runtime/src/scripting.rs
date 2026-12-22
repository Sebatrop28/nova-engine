use crate::animation::{AnimationRuntimeEvent, SpritePlayback};
use crate::audio::AudioPlayback;
use crate::input::ActionFrame;
use crate::Vitality;
use bevy::prelude::*;
use nova_core::{EntityId, HealthState, Scene, Script, Transform2D};
#[cfg(nova_runtime_rpg)]
use nova_scripting::RpgEventCommand;
use nova_scripting::{
    visual::RpgVisualScriptGraph, LogLevel, RpgState, ScriptCommand, ScriptInstance,
};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
#[cfg(not(target_arch = "wasm32"))]
use std::{fs, io::ErrorKind, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptPhase {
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
pub struct ScriptRuntimeError {
    pub entity_id: EntityId,
    pub entity_name: String,
    pub script_path: String,
    pub phase: ScriptPhase,
    pub message: String,
}

struct ScriptBinding {
    scene_entity_id: EntityId,
    entity_name: String,
    entity: Entity,
    script_path: String,
    instance: ScriptInstance,
    unwrapped_rotation: f64,
    last_rotation: Quat,
    failed: bool,
}

pub struct GameScripts {
    script_root: PathBuf,
    bindings: Vec<ScriptBinding>,
    by_entity: HashMap<Entity, usize>,
    errors: Vec<ScriptRuntimeError>,
    #[cfg(nova_runtime_rpg)]
    rpg_state: RpgState,
    #[cfg(nova_runtime_rpg)]
    rpg_commands: Vec<(u64, EntityId, RpgEventCommand)>,
}

impl GameScripts {
    pub fn new(script_root: PathBuf) -> Self {
        Self {
            script_root,
            bindings: Vec::new(),
            by_entity: HashMap::new(),
            errors: Vec::new(),
            #[cfg(nova_runtime_rpg)]
            rpg_state: RpgState::default(),
            #[cfg(nova_runtime_rpg)]
            rpg_commands: Vec::new(),
        }
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn errors(&self) -> &[ScriptRuntimeError] {
        &self.errors
    }

    pub fn attach(&mut self, scene: &Scene, entities: &HashMap<EntityId, Entity>) {
        for entity in scene.entities() {
            let Some(script) = scene.entity_script(entity) else {
                continue;
            };
            let health = entity.health.map(crate::initial_health);
            #[cfg(nova_runtime_rpg)]
            let rpg_state = self.rpg_state.clone();
            #[cfg(not(nova_runtime_rpg))]
            let rpg_state = RpgState::default();
            match load_script(
                &self.script_root,
                &script.path,
                entity.transform,
                health,
                rpg_state,
            ) {
                Ok(instance) => {
                    #[cfg(nova_runtime_rpg)]
                    let instance = {
                        let mut instance = instance;
                        self.rpg_state = instance.rpg_state().clone();
                        self.rpg_commands.extend(
                            instance.drain_rpg_commands().into_iter().map(|command| {
                                (
                                    crate::rpg_runtime::next_rpg_command_seq(),
                                    entity.id(),
                                    command,
                                )
                            }),
                        );
                        instance
                    };
                    self.by_entity
                        .insert(entities[&entity.id()], self.bindings.len());
                    self.bindings.push(ScriptBinding {
                        scene_entity_id: entity.id(),
                        entity_name: entity.name.clone(),
                        entity: entities[&entity.id()],
                        script_path: script.path.clone(),
                        instance,
                        unwrapped_rotation: entity.transform.rotation as f64,
                        last_rotation: Quat::from_rotation_z(entity.transform.rotation),
                        failed: false,
                    });
                }
                Err(err) => {
                    self.record_error(
                        entity.id(),
                        &entity.name,
                        &script.path,
                        ScriptPhase::Load,
                        err,
                    );
                }
            }
        }
    }

    pub fn run_start(
        &mut self,
        transforms: &mut Query<&mut Transform>,
        health: &mut Query<&mut Vitality>,
    ) {
        for binding in &mut self.bindings {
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
        for binding in &mut self.bindings {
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
        if let Some(&index) = self.by_entity.get(&entity) {
            run_hook(
                &mut self.bindings[index],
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
        entity_id: EntityId,
        entity_name: &str,
        script_path: &str,
        phase: ScriptPhase,
        message: String,
    ) {
        let err = ScriptRuntimeError {
            entity_id,
            entity_name: entity_name.to_owned(),
            script_path: script_path.to_owned(),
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
    pub(super) fn drain_rpg_commands(&mut self) -> Vec<(u64, EntityId, RpgEventCommand)> {
        std::mem::take(&mut self.rpg_commands)
    }
}

pub(crate) fn apply_playback_commands(
    mut scripts: NonSendMut<GameScripts>,
    mut sprites: Query<(&mut SpritePlayback, &mut Sprite)>,
    mut audio: Query<&mut AudioPlayback>,
) {
    for binding in &mut scripts.bindings {
        for command in binding.instance.drain_commands() {
            match command {
                ScriptCommand::PlayAnimation { clip } => {
                    let Ok((mut playback, mut sprite)) = sprites.get_mut(binding.entity) else {
                        continue;
                    };
                    if playback.play(&clip) {
                        sprite.rect = playback.frame_rect();
                    }
                }
                ScriptCommand::StopAnimation => {
                    if let Ok((mut playback, _)) = sprites.get_mut(binding.entity) {
                        playback.stop();
                    }
                }
                ScriptCommand::TriggerAnimationEvent { event } => {
                    if let Ok((mut playback, _)) = sprites.get_mut(binding.entity) {
                        playback.push_event(AnimationRuntimeEvent::CustomEvent(event));
                    }
                }
                ScriptCommand::PlayAudio => {
                    if let Ok(mut playback) = audio.get_mut(binding.entity) {
                        playback.play();
                    }
                }
                ScriptCommand::StopAudio => {
                    if let Ok(mut playback) = audio.get_mut(binding.entity) {
                        playback.stop();
                    }
                }
                ScriptCommand::SetAudioVolume { volume } => {
                    if let Ok(mut playback) = audio.get_mut(binding.entity) {
                        playback.volume = volume as f32;
                    }
                }
            }
        }
    }
}

fn run_hook(
    binding: &mut ScriptBinding,
    hook: Hook<'_>,
    transforms: &mut Query<&mut Transform>,
    health: &mut Query<&mut Vitality>,
    errors: &mut Vec<ScriptRuntimeError>,
    #[cfg(nova_runtime_rpg)] rpg: (&mut RpgState, &mut Vec<(u64, EntityId, RpgEventCommand)>),
) {
    if binding.failed {
        return;
    }
    #[cfg(nova_runtime_rpg)]
    {
        *binding.instance.rpg_state_mut() = rpg.0.clone();
    }
    if !matches!(hook, Hook::Start) {
        binding
            .instance
            .set_health(health.get(binding.entity).ok().map(|health| health.0));
        if let Ok(transform) = transforms.get(binding.entity) {
            let rotation = if transform.rotation == binding.last_rotation {
                binding.unwrapped_rotation
            } else {
                transform.rotation.to_euler(EulerRot::ZYX).0 as f64
            };
            binding
                .instance
                .set_transform(from_bevy_transform(transform, rotation));
        }
    }
    let (phase, result) = match hook {
        Hook::Start => (ScriptPhase::Start, binding.instance.on_start()),
        Hook::Update(dt, input) => (
            ScriptPhase::Update,
            binding.instance.on_update_with_input(dt, input.clone()),
        ),
        Hook::Contact {
            other_name,
            is_trigger: true,
        } => (
            ScriptPhase::Trigger,
            binding.instance.on_trigger(other_name),
        ),
        Hook::Contact {
            other_name,
            is_trigger: false,
        } => (
            ScriptPhase::Collision,
            binding.instance.on_collision(other_name),
        ),
    };
    flush_logs(binding);
    #[cfg(nova_runtime_rpg)]
    {
        *rpg.0 = binding.instance.rpg_state().clone();
        rpg.1.extend(
            binding
                .instance
                .drain_rpg_commands()
                .into_iter()
                .map(|command| {
                    (
                        crate::rpg_runtime::next_rpg_command_seq(),
                        binding.scene_entity_id,
                        command,
                    )
                }),
        );
    }
    if let (Some(next_health), Ok(mut target)) =
        (binding.instance.health(), health.get_mut(binding.entity))
    {
        target.0 = next_health;
    }
    let next_transform = binding.instance.transform();
    let transform_result = if let Ok(mut transform) = transforms.get_mut(binding.entity) {
        apply_script_transform(&mut transform, next_transform).map(|()| {
            binding.unwrapped_rotation = next_transform.rotation;
            binding.last_rotation = transform.rotation;
        })
    } else {
        Ok(())
    };
    for message in [
        transform_result.err(),
        result.err().map(|err| err.to_string()),
    ]
    .into_iter()
    .flatten()
    {
        binding.failed = true;
        let err = make_error(binding, phase, message);
        log_error(&err);
        errors.push(err);
    }
}

fn make_error(binding: &ScriptBinding, phase: ScriptPhase, message: String) -> ScriptRuntimeError {
    ScriptRuntimeError {
        entity_id: binding.scene_entity_id,
        entity_name: binding.entity_name.clone(),
        script_path: binding.script_path.clone(),
        phase,
        message,
    }
}

fn log_error(err: &ScriptRuntimeError) {
    error!(
        "Script {:?} failed on entity {} ({}) during {:?}: {}",
        err.script_path, err.entity_id, err.entity_name, err.phase, err.message
    );
}

fn flush_logs(binding: &mut ScriptBinding) {
    for entry in binding.instance.drain_logs() {
        match entry.level {
            LogLevel::Info => info!(
                "[script {} ({})] {}",
                binding.entity_name, binding.script_path, entry.message
            ),
            LogLevel::Warn => warn!(
                "[script {} ({})] {}",
                binding.entity_name, binding.script_path, entry.message
            ),
            LogLevel::Error => error!(
                "[script {} ({})] {}",
                binding.entity_name, binding.script_path, entry.message
            ),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_script(
    root: &Path,
    relative: &str,
    transform: Transform2D,
    health: Option<HealthState>,
    rpg_state: RpgState,
) -> Result<ScriptInstance, String> {
    let path = resolve_script_path(root, relative)?;
    if !Script::is_visual_script_path(relative) {
        return ScriptInstance::from_file_with_host_state(
            path,
            to_script_transform(transform),
            health,
            rpg_state,
        )
        .map_err(|error| error.to_string());
    }
    let source =
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    compile_script(
        &path.to_string_lossy(),
        true,
        &source,
        transform,
        health,
        rpg_state,
    )
}

#[cfg(target_arch = "wasm32")]
fn load_script(
    root: &std::path::Path,
    relative: &str,
    transform: Transform2D,
    health: Option<HealthState>,
    rpg_state: RpgState,
) -> Result<ScriptInstance, String> {
    if !Script::is_valid_path(relative) {
        return Err(format!(
            "script path {relative:?} must be a relative .rhai or .vscript.ron path inside the scene directory"
        ));
    }
    let path = root.join(relative);
    let source = crate::web::script_source(&path)
        .ok_or_else(|| format!("could not find bundled script {}", path.display()))?;
    compile_script(
        &path.to_string_lossy(),
        Script::is_visual_script_path(relative),
        source,
        transform,
        health,
        rpg_state,
    )
}

fn compile_script(
    name: &str,
    visual: bool,
    source: &str,
    transform: Transform2D,
    health: Option<HealthState>,
    rpg_state: RpgState,
) -> Result<ScriptInstance, String> {
    let compiled;
    let source = if visual {
        let graph = RpgVisualScriptGraph::from_ron_draft(source)
            .map_err(|error| format!("{name}: invalid visual script: {error}"))?;
        compiled = graph
            .compile_rhai()
            .map_err(|error| format!("{name}: could not compile visual script: {error}"))?;
        &compiled
    } else {
        source
    };
    ScriptInstance::from_source_with_host_state(
        name,
        source,
        to_script_transform(transform),
        health,
        rpg_state,
    )
    .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn resolve_script_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if !Script::is_valid_path(relative) {
        return Err(format!(
            "script path {relative:?} must be a relative .rhai or .vscript.ron path inside the scene directory"
        ));
    }
    let mut path = root.to_path_buf();
    let mut components = relative.split('/').peekable();
    while let Some(component) = components.next() {
        let is_last = components.peek().is_none();
        path.push(component);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_symlink() => {
                return Err(format!(
                    "script path {relative:?} cannot traverse a symbolic link"
                ));
            }
            Ok(metadata) if is_last && !metadata.is_file() => {
                return Err(format!(
                    "script path {relative:?} must refer to a regular file"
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
) -> Result<(), String> {
    let x = next.position[0] as f32;
    let y = next.position[1] as f32;
    let rotation = next.rotation as f32;
    let sx = next.scale[0] as f32;
    let sy = next.scale[1] as f32;
    if ![x, y, rotation, sx, sy].into_iter().all(f32::is_finite) {
        return Err(format!(
            "script produced non-finite transform (position=({}, {}), rotation={}, scale=({}, {}))",
            next.position[0], next.position[1], next.rotation, next.scale[0], next.scale[1]
        ));
    }
    target.translation.x = x;
    target.translation.y = y;
    target.rotation = Quat::from_rotation_z(rotation);
    target.scale.x = sx;
    target.scale.y = sy;
    Ok(())
}
