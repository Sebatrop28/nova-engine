use crate::input::ActionFrame;
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use nova_core::Script;
use nova_core::{EntityId, Scene, Transform2D};
use nova_scripting::{LogLevel, ScriptInstance};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
#[cfg(not(target_arch = "wasm32"))]
use std::{fs, io::ErrorKind, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptPhase {
    Load,
    Start,
    Update,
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
    errors: Vec<ScriptRuntimeError>,
}

impl GameScripts {
    pub fn new(script_root: PathBuf) -> Self {
        Self {
            script_root,
            bindings: Vec::new(),
            errors: Vec::new(),
        }
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn errors(&self) -> &[ScriptRuntimeError] {
        &self.errors
    }

    pub fn attach(&mut self, scene: &Scene, entities: &HashMap<EntityId, Entity>) {
        for entity in scene.entities() {
            let Some(script) = &entity.script else {
                continue;
            };
            match load_script(&self.script_root, &script.path, entity.transform) {
                Ok(instance) => {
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

    pub fn run_start(&mut self, transforms: &mut Query<&mut Transform>) {
        let mut new_errors = Vec::new();
        for binding in &mut self.bindings {
            if binding.failed {
                continue;
            }
            let result = binding.instance.on_start();
            flush_logs(binding);
            let next_transform = binding.instance.transform();
            if let Ok(mut transform) = transforms.get_mut(binding.entity) {
                if let Err(message) = apply_script_transform(&mut transform, next_transform) {
                    binding.failed = true;
                    new_errors.push(make_error(binding, ScriptPhase::Start, message));
                } else {
                    binding.unwrapped_rotation = next_transform.rotation;
                    binding.last_rotation = transform.rotation;
                }
            }
            if let Err(err) = result {
                binding.failed = true;
                new_errors.push(make_error(binding, ScriptPhase::Start, err.to_string()));
            }
        }
        for err in new_errors {
            log_error(&err);
            self.errors.push(err);
        }
    }

    pub fn run_update(
        &mut self,
        dt: f64,
        input: &Arc<ActionFrame>,
        transforms: &mut Query<&mut Transform>,
    ) {
        let mut new_errors = Vec::new();
        for binding in &mut self.bindings {
            if binding.failed {
                continue;
            }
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
            let result = binding.instance.on_update_with_input(dt, input.clone());
            flush_logs(binding);
            let next_transform = binding.instance.transform();
            if let Ok(mut transform) = transforms.get_mut(binding.entity) {
                if let Err(message) = apply_script_transform(&mut transform, next_transform) {
                    binding.failed = true;
                    new_errors.push(make_error(binding, ScriptPhase::Update, message));
                } else {
                    binding.unwrapped_rotation = next_transform.rotation;
                    binding.last_rotation = transform.rotation;
                }
            }
            if let Err(err) = result {
                binding.failed = true;
                new_errors.push(make_error(binding, ScriptPhase::Update, err.to_string()));
            }
        }
        for err in new_errors {
            log_error(&err);
            self.errors.push(err);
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
) -> Result<ScriptInstance, String> {
    let path = resolve_script_path(root, relative)?;
    ScriptInstance::from_file(path, to_script_transform(transform))
        .map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
fn load_script(
    root: &std::path::Path,
    relative: &str,
    transform: Transform2D,
) -> Result<ScriptInstance, String> {
    let path = root.join(relative);
    let source = crate::web::script_source(&path)
        .ok_or_else(|| format!("could not find bundled script {}", path.display()))?;
    ScriptInstance::from_source(
        path.to_string_lossy(),
        source,
        to_script_transform(transform),
    )
    .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn resolve_script_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if !Script::is_valid_path(relative) {
        return Err(format!(
            "script path {relative:?} must be a relative .rhai path inside the scene directory"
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
