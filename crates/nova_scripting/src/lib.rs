use nova_core::{HealthState, MechanicParamValue};
use rhai::{
    module_resolvers::DummyModuleResolver,
    packages::{
        ArithmeticPackage, BasicArrayPackage, BasicIteratorPackage, BasicMathPackage,
        BasicStringPackage, LogicPackage, Package,
    },
    Array, CallFnOptions, Dynamic, Engine, EvalAltResult, Module, NativeCallContext,
    OptimizationLevel, Position, Scope, AST, FLOAT, INT,
};
use std::{
    cell::{Ref, RefCell, RefMut},
    collections::{BTreeMap, HashMap, VecDeque},
    fmt,
    fs::File,
    io::Read,
    path::Path,
    rc::Rc,
    sync::Arc,
};

pub mod mechanics;
mod rpg;
pub mod visual;

pub use mechanics::{
    find_mechanic_template, known_mechanic_api_functions, mechanic_templates,
    mechanic_templates_for_scope, validate_mechanic_def, validate_mechanic_source,
    MechanicTemplate, MechanicValidationIssue, MechanicValidationReport, ValidationSeverity,
};
pub use rpg::{RpgEventCommand, RpgState, RpgStateError, MAX_RPG_EVENT_COMMANDS};

const MAX_SOURCE_BYTES: usize = 64 * 1024;
const MAX_OPERATIONS: u64 = 10_000;
const MAX_LOG_ENTRIES: usize = 256;
const MAX_COMMANDS: usize = 256;
const MAX_STRING_BYTES: usize = 4096;
const MAX_ARRAY_SIZE: usize = 256;
const MAX_VARIABLES: usize = 128;
const MAX_STATE_KEYS: usize = 32;
const MAX_STATE_KEY_BYTES: usize = 64;

/// Read-only action queries for one update tick, supplied by the host.
pub trait InputSnapshot: Send + Sync {
    fn pressed(&self, action: &str) -> bool;
    fn just_pressed(&self, action: &str) -> bool;
    fn axis(&self, negative: &str, positive: &str) -> f64;
}

type FrameInput = Arc<dyn InputSnapshot>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform2d {
    pub position: [f64; 2],
    pub rotation: f64,
    pub scale: [f64; 2],
}

impl Default for Transform2d {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0],
            rotation: 0.0,
            scale: [1.0, 1.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub level: LogLevel,
    pub message: String,
}

/// Playback requests for the entity that owns the script. The runtime applies them.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptCommand {
    PlayAnimation { clip: String },
    StopAnimation,
    TriggerAnimationEvent { event: String },
    PlayAudio,
    StopAudio,
    SetAudioVolume { volume: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptErrorKind {
    Io,
    SourceTooLarge,
    Syntax,
    Runtime,
    OperationLimit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    pub kind: ScriptErrorKind,
    pub script_name: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

impl ScriptError {
    fn new(
        kind: ScriptErrorKind,
        name: &str,
        position: Position,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            script_name: name.into(),
            line: position.line(),
            column: position.position(),
            message: message.into(),
        }
    }

    fn runtime(name: &str, error: &EvalAltResult) -> Self {
        let cause = error.unwrap_inner();
        let kind = match cause {
            EvalAltResult::ErrorTooManyOperations(_) => ScriptErrorKind::OperationLimit,
            _ => ScriptErrorKind::Runtime,
        };
        let position = if cause.position().is_none() {
            error.position()
        } else {
            cause.position()
        };
        Self::new(kind, name, position, error.to_string())
    }

    fn source_too_large(name: &str) -> Self {
        Self::new(
            ScriptErrorKind::SourceTooLarge,
            name,
            Position::NONE,
            format!("script source exceeds {MAX_SOURCE_BYTES} bytes"),
        )
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.script_name)?;
        if let Some(line) = self.line {
            write!(f, ":{line}")?;
            if let Some(column) = self.column {
                write!(f, ":{column}")?;
            }
        }
        write!(f, ": {}", self.message)
    }
}

impl std::error::Error for ScriptError {}

struct HostState {
    transform: Transform2d,
    health: Option<HealthState>,
    logs: Vec<LogEntry>,
    commands: VecDeque<ScriptCommand>,
    numbers: HashMap<String, FLOAT>,
    params: BTreeMap<String, MechanicParamValue>,
    rpg: rpg::RpgHost,
}

impl HostState {
    fn queue_command(&mut self, command: ScriptCommand) {
        if self.commands.len() == MAX_COMMANDS {
            self.commands.pop_front();
        }
        self.commands.push_back(command);
    }

    fn queue_audio_volume(&mut self, volume: FLOAT) -> Result<(), Box<EvalAltResult>> {
        if !(0.0..=1.0).contains(&volume) {
            return Err("audio volume must be finite and in 0.0..=1.0".into());
        }
        self.queue_command(ScriptCommand::SetAudioVolume { volume });
        Ok(())
    }
}

/// An isolated script scope bound to one entity's local transform.
pub struct ScriptInstance {
    name: String,
    engine: Engine,
    ast: AST,
    scope: Scope<'static>,
    host: Rc<RefCell<HostState>>,
    has_start: bool,
    has_update: bool,
    has_collision: bool,
    has_trigger: bool,
    invalid_scope: Option<ScriptError>,
}

impl ScriptInstance {
    /// Reads a host-selected UTF-8 script file and initializes its top-level scope.
    pub fn from_file(path: impl AsRef<Path>, transform: Transform2d) -> Result<Self, ScriptError> {
        Self::from_file_with_health(path, transform, None)
    }

    pub fn from_file_with_health(
        path: impl AsRef<Path>,
        transform: Transform2d,
        health: Option<HealthState>,
    ) -> Result<Self, ScriptError> {
        Self::from_file_with_host_state(path, transform, health, RpgState::default())
    }

    pub fn from_file_with_host_state(
        path: impl AsRef<Path>,
        transform: Transform2d,
        health: Option<HealthState>,
        rpg_state: RpgState,
    ) -> Result<Self, ScriptError> {
        let path = path.as_ref();
        let name = path.to_string_lossy();
        let io_error = |error: std::io::Error| {
            ScriptError::new(
                ScriptErrorKind::Io,
                &name,
                Position::NONE,
                error.to_string(),
            )
        };
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(io_error)?
            .take(MAX_SOURCE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(io_error)?;
        if bytes.len() > MAX_SOURCE_BYTES {
            return Err(ScriptError::source_too_large(&name));
        }
        let source = std::str::from_utf8(&bytes).map_err(|error| {
            ScriptError::new(
                ScriptErrorKind::Io,
                &name,
                Position::NONE,
                error.to_string(),
            )
        })?;
        Self::from_source_with_host_state(name, source, transform, health, rpg_state)
    }

    /// Compiles the script and runs its top-level statements once without calling hooks.
    pub fn from_source(
        name: impl Into<String>,
        source: &str,
        transform: Transform2d,
    ) -> Result<Self, ScriptError> {
        Self::from_source_with_health(name, source, transform, None)
    }

    pub fn from_source_with_health(
        name: impl Into<String>,
        source: &str,
        transform: Transform2d,
        health: Option<HealthState>,
    ) -> Result<Self, ScriptError> {
        Self::initialize(
            name.into(),
            source,
            transform,
            health,
            RpgState::default(),
            BTreeMap::new(),
        )
    }

    /// Compiles a script with RPG state available even to its top-level statements.
    pub fn from_source_with_rpg_state(
        name: impl Into<String>,
        source: &str,
        transform: Transform2d,
        rpg_state: RpgState,
    ) -> Result<Self, ScriptError> {
        Self::initialize(
            name.into(),
            source,
            transform,
            None,
            rpg_state,
            BTreeMap::new(),
        )
    }

    pub fn from_source_with_host_state(
        name: impl Into<String>,
        source: &str,
        transform: Transform2d,
        health: Option<HealthState>,
        rpg_state: RpgState,
    ) -> Result<Self, ScriptError> {
        Self::initialize(
            name.into(),
            source,
            transform,
            health,
            rpg_state,
            BTreeMap::new(),
        )
    }

    /// Compiles a mechanic script with typed parameters injected into both `param*()` host calls
    /// and top-level/global Rhai constants.
    pub fn from_source_with_params(
        name: impl Into<String>,
        source: &str,
        transform: Transform2d,
        health: Option<HealthState>,
        rpg_state: RpgState,
        params: BTreeMap<String, MechanicParamValue>,
    ) -> Result<Self, ScriptError> {
        Self::initialize(name.into(), source, transform, health, rpg_state, params)
    }

    fn initialize(
        name: String,
        source: &str,
        transform: Transform2d,
        health: Option<HealthState>,
        rpg_state: RpgState,
        params: BTreeMap<String, MechanicParamValue>,
    ) -> Result<Self, ScriptError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(ScriptError::source_too_large(&name));
        }
        let host = Rc::new(RefCell::new(HostState {
            transform,
            health,
            logs: Vec::new(),
            commands: VecDeque::new(),
            numbers: HashMap::new(),
            params: params.clone(),
            rpg: rpg::RpgHost::new(rpg_state),
        }));
        let mut engine = sandbox_engine();
        bind_host(&mut engine, &host);
        let mut ast = engine.compile(source).map_err(|error| {
            ScriptError::new(
                ScriptErrorKind::Syntax,
                &name,
                error.position(),
                error.err_type().to_string(),
            )
        })?;
        ast.set_source(name.as_str());
        let mut has_start = false;
        let mut has_update = false;
        let mut has_collision = false;
        let mut has_trigger = false;
        for function in ast.iter_functions() {
            match (function.name, function.params.len()) {
                ("on_start", 0) => has_start = true,
                ("on_update", 1) => has_update = true,
                ("on_collision", 1) => has_collision = true,
                ("on_trigger", 1) => has_trigger = true,
                _ => (),
            }
        }
        let mut scope = Scope::new();
        for (param_name, value) in &params {
            scope.push_constant(param_name.clone(), param_to_dynamic(value));
        }
        engine
            .run_ast_with_scope(&mut scope, &ast)
            .and_then(|()| validate_scope(&engine, &scope))
            .map_err(|error| ScriptError::runtime(&name, &error))?;
        let mut globals = Module::new();
        for (name, constant, value) in scope.iter() {
            if constant {
                globals.set_var(name, value);
            }
        }
        engine.register_static_module("global", globals.into());
        Ok(Self {
            name,
            engine,
            ast,
            scope,
            host,
            has_start,
            has_update,
            has_collision,
            has_trigger,
            invalid_scope: None,
        })
    }

    /// Calls the optional start hook. The host decides when to call it.
    pub fn on_start(&mut self) -> Result<(), ScriptError> {
        if self.has_start {
            self.call_hook(CallFnOptions::new(), "on_start", ())?;
        }
        Ok(())
    }

    /// Calls the optional update hook with elapsed time in seconds.
    pub fn on_update(&mut self, dt: f64) -> Result<(), ScriptError> {
        self.update(CallFnOptions::new(), dt)
    }

    /// Calls the update hook with a snapshot that is visible only during this call.
    pub fn on_update_with_input(
        &mut self,
        dt: f64,
        input: Arc<dyn InputSnapshot>,
    ) -> Result<(), ScriptError> {
        self.update(CallFnOptions::new().with_tag(input), dt)
    }

    fn update(&mut self, options: CallFnOptions<'_>, dt: f64) -> Result<(), ScriptError> {
        if self.has_update {
            self.call_hook(options, "on_update", (dt,))?;
        }
        Ok(())
    }

    pub fn on_collision(&mut self, other_name: &str) -> Result<(), ScriptError> {
        if self.has_collision {
            self.call_hook(
                CallFnOptions::new(),
                "on_collision",
                (other_name.to_owned(),),
            )?;
        }
        Ok(())
    }

    pub fn on_trigger(&mut self, other_name: &str) -> Result<(), ScriptError> {
        if self.has_trigger {
            self.call_hook(CallFnOptions::new(), "on_trigger", (other_name.to_owned(),))?;
        }
        Ok(())
    }

    pub fn health(&self) -> Option<HealthState> {
        self.host.borrow().health
    }

    pub fn set_health(&mut self, health: Option<HealthState>) {
        self.host.borrow_mut().health = health;
    }

    pub fn transform(&self) -> Transform2d {
        self.host.borrow().transform
    }

    pub fn set_transform(&mut self, transform: Transform2d) {
        self.host.borrow_mut().transform = transform;
    }

    /// Takes the buffered entries in order. New entries are dropped when the buffer is full.
    pub fn drain_logs(&mut self) -> Vec<LogEntry> {
        std::mem::take(&mut self.host.borrow_mut().logs)
    }

    /// Takes pending playback requests in call order. A full buffer drops its oldest request.
    pub fn drain_commands(&mut self) -> Vec<ScriptCommand> {
        std::mem::take(&mut self.host.borrow_mut().commands).into()
    }

    pub fn rpg_state(&self) -> Ref<'_, RpgState> {
        Ref::map(self.host.borrow(), |host| &host.rpg.state)
    }

    /// Accesses the RPG state without creating event commands for host writes.
    pub fn rpg_state_mut(&mut self) -> RefMut<'_, RpgState> {
        RefMut::map(self.host.borrow_mut(), |host| &mut host.rpg.state)
    }

    /// Takes pending RPG requests in call order. A full buffer drops its oldest request.
    pub fn drain_rpg_commands(&mut self) -> Vec<RpgEventCommand> {
        std::mem::take(&mut self.host.borrow_mut().rpg.commands).into()
    }

    fn call_hook(
        &mut self,
        options: CallFnOptions<'_>,
        name: &str,
        args: impl rhai::FuncArgs,
    ) -> Result<(), ScriptError> {
        if let Some(error) = &self.invalid_scope {
            return Err(error.clone());
        }
        let result = self
            .engine
            .call_fn_with_options::<Dynamic>(
                options.eval_ast(false),
                &mut self.scope,
                &self.ast,
                name,
                args,
            )
            .and_then(|value| self.engine.ensure_data_size_within_limits(&value))
            .map_err(|error| ScriptError::runtime(&self.name, &error));
        if let Err(error) = validate_scope(&self.engine, &self.scope) {
            let error = ScriptError::runtime(&self.name, &error);
            self.scope.clear();
            self.invalid_scope = Some(error.clone());
            return result.and(Err(error));
        }
        result
    }
}

fn validate_scope(engine: &Engine, scope: &Scope<'_>) -> Result<(), Box<EvalAltResult>> {
    scope
        .iter_raw()
        .try_for_each(|(_, _, value)| engine.ensure_data_size_within_limits(value))
}

fn sandbox_engine() -> Engine {
    let mut engine = Engine::new_raw();
    ArithmeticPackage::new().register_into_engine(&mut engine);
    BasicArrayPackage::new().register_into_engine(&mut engine);
    BasicIteratorPackage::new().register_into_engine(&mut engine);
    BasicMathPackage::new().register_into_engine(&mut engine);
    BasicStringPackage::new().register_into_engine(&mut engine);
    LogicPackage::new().register_into_engine(&mut engine);
    engine
        .set_module_resolver(DummyModuleResolver::new())
        .disable_symbol("import")
        .disable_symbol("export")
        .disable_symbol("eval")
        .disable_symbol("Fn")
        .set_optimization_level(OptimizationLevel::None)
        .set_max_operations(MAX_OPERATIONS)
        .set_max_call_levels(32)
        .set_max_expr_depths(32, 32)
        .set_max_variables(MAX_VARIABLES)
        .set_max_functions(64)
        .set_max_string_size(MAX_STRING_BYTES)
        .set_max_array_size(MAX_ARRAY_SIZE);
    engine
}

fn bind_host(engine: &mut Engine, host: &Rc<RefCell<HostState>>) {
    rpg::bind(engine, host);
    engine.register_fn(
        "is_action_pressed",
        |ctx: NativeCallContext, action: &str| {
            ctx.tag()
                .and_then(Dynamic::read_lock::<FrameInput>)
                .is_some_and(|input| input.pressed(action))
        },
    );
    engine.register_fn(
        "is_action_just_pressed",
        |ctx: NativeCallContext, action: &str| {
            ctx.tag()
                .and_then(Dynamic::read_lock::<FrameInput>)
                .is_some_and(|input| input.just_pressed(action))
        },
    );
    engine.register_fn(
        "get_axis",
        |ctx: NativeCallContext, negative: &str, positive: &str| -> FLOAT {
            ctx.tag()
                .and_then(Dynamic::read_lock::<FrameInput>)
                .map_or(0.0, |input| input.axis(negative, positive))
        },
    );
    let state = Rc::clone(host);
    engine.register_fn("get_state", move |key: &str| -> FLOAT {
        state.borrow().numbers.get(key).copied().unwrap_or(0.0)
    });
    let state = Rc::clone(host);
    engine.register_fn(
        "set_state",
        move |key: &str, value: FLOAT| -> Result<(), Box<EvalAltResult>> {
            if key.is_empty() || key.len() > MAX_STATE_KEY_BYTES || !value.is_finite() {
                return Err("invalid numeric state key or value".into());
            }
            let mut host = state.borrow_mut();
            if let Some(slot) = host.numbers.get_mut(key) {
                *slot = value;
            } else if host.numbers.len() < MAX_STATE_KEYS {
                host.numbers.insert(key.into(), value);
            } else {
                return Err("numeric state key limit exceeded".into());
            }
            Ok(())
        },
    );
    let state = Rc::clone(host);
    engine.register_fn("get_position", move || -> Array {
        state.borrow().transform.position.map(Dynamic::from).into()
    });
    let state = Rc::clone(host);
    engine.register_fn("set_position", move |x: FLOAT, y: FLOAT| {
        state.borrow_mut().transform.position = [x, y];
    });
    let state = Rc::clone(host);
    engine.register_fn("get_rotation", move || state.borrow().transform.rotation);
    let state = Rc::clone(host);
    engine.register_fn("set_rotation", move |radians: FLOAT| {
        state.borrow_mut().transform.rotation = radians;
    });
    let state = Rc::clone(host);
    engine.register_fn("get_scale", move || -> Array {
        state.borrow().transform.scale.map(Dynamic::from).into()
    });
    let state = Rc::clone(host);
    engine.register_fn("set_scale", move |x: FLOAT, y: FLOAT| {
        state.borrow_mut().transform.scale = [x, y];
    });
    let state = Rc::clone(host);
    engine.register_fn("get_health", move || -> FLOAT {
        state
            .borrow()
            .health
            .map_or(0.0, |health| health.current().into())
    });
    let state = Rc::clone(host);
    engine.register_fn("get_max_health", move || -> FLOAT {
        state
            .borrow()
            .health
            .map_or(0.0, |health| health.max().into())
    });
    let state = Rc::clone(host);
    engine.register_fn("apply_damage", move |amount: FLOAT| {
        state
            .borrow_mut()
            .health
            .as_mut()
            .is_some_and(|health| health.apply_damage(amount))
    });
    let state = Rc::clone(host);
    engine.register_fn("apply_damage", move |amount: INT| {
        state
            .borrow_mut()
            .health
            .as_mut()
            .is_some_and(|health| health.apply_damage(amount as f64))
    });
    let state = Rc::clone(host);
    engine.register_fn(
        "play_animation",
        move |clip: &str| -> Result<(), Box<EvalAltResult>> {
            if clip.is_empty() || clip.len() > MAX_STRING_BYTES {
                return Err("invalid animation clip name".into());
            }
            state
                .borrow_mut()
                .queue_command(ScriptCommand::PlayAnimation { clip: clip.into() });
            Ok(())
        },
    );
    let state = Rc::clone(host);
    engine.register_fn(
        "trigger_animation_event",
        move |event: &str| -> Result<(), Box<EvalAltResult>> {
            if event.trim().is_empty() || event.len() > MAX_STRING_BYTES {
                return Err("invalid animation event name".into());
            }
            state
                .borrow_mut()
                .queue_command(ScriptCommand::TriggerAnimationEvent {
                    event: event.into(),
                });
            Ok(())
        },
    );
    for (name, command) in [
        ("stop_animation", ScriptCommand::StopAnimation),
        ("play_audio", ScriptCommand::PlayAudio),
        ("stop_audio", ScriptCommand::StopAudio),
    ] {
        let state = Rc::clone(host);
        engine.register_fn(name, move || {
            state.borrow_mut().queue_command(command.clone())
        });
    }
    let state = Rc::clone(host);
    engine.register_fn("set_audio_volume", move |volume: FLOAT| {
        state.borrow_mut().queue_audio_volume(volume)
    });
    let state = Rc::clone(host);
    engine.register_fn("set_audio_volume", move |volume: INT| {
        state.borrow_mut().queue_audio_volume(volume as FLOAT)
    });
    for (name, level) in [
        ("log_info", LogLevel::Info),
        ("log_warn", LogLevel::Warn),
        ("log_error", LogLevel::Error),
    ] {
        let state = Rc::clone(host);
        engine.register_fn(name, move |message: &str| {
            let mut host = state.borrow_mut();
            if host.logs.len() < MAX_LOG_ENTRIES {
                host.logs.push(LogEntry {
                    level,
                    message: message.into(),
                });
            }
        });
    }
    bind_params(engine, host);
}

fn param_to_dynamic(value: &MechanicParamValue) -> Dynamic {
    match value {
        MechanicParamValue::Float(v) => Dynamic::from_float(*v),
        MechanicParamValue::Int(v) => Dynamic::from_int(*v),
        MechanicParamValue::Bool(v) => Dynamic::from_bool(*v),
        MechanicParamValue::String(v) => Dynamic::from(v.clone()),
    }
}

fn bind_params(engine: &mut Engine, host: &Rc<RefCell<HostState>>) {
    let state = Rc::clone(host);
    engine.register_fn("has_param", move |name: &str| -> bool {
        state.borrow().params.contains_key(name)
    });
    let state = Rc::clone(host);
    engine.register_fn(
        "param",
        move |name: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            state
                .borrow()
                .params
                .get(name)
                .map(param_to_dynamic)
                .ok_or_else(|| format!("unknown mechanic parameter {name:?}").into())
        },
    );
    let state = Rc::clone(host);
    engine.register_fn(
        "param_float",
        move |name: &str| -> Result<FLOAT, Box<EvalAltResult>> {
            match state.borrow().params.get(name) {
                Some(MechanicParamValue::Float(v)) => Ok(*v),
                Some(MechanicParamValue::Int(v)) => Ok(*v as FLOAT),
                Some(other) => Err(format!(
                    "mechanic parameter {name:?} is {}, expected float",
                    other.kind()
                )
                .into()),
                None => Err(format!("unknown mechanic parameter {name:?}").into()),
            }
        },
    );
    let state = Rc::clone(host);
    engine.register_fn(
        "param_int",
        move |name: &str| -> Result<INT, Box<EvalAltResult>> {
            match state.borrow().params.get(name) {
                Some(MechanicParamValue::Int(v)) => Ok(*v),
                Some(other) => Err(format!(
                    "mechanic parameter {name:?} is {}, expected int",
                    other.kind()
                )
                .into()),
                None => Err(format!("unknown mechanic parameter {name:?}").into()),
            }
        },
    );
    let state = Rc::clone(host);
    engine.register_fn(
        "param_bool",
        move |name: &str| -> Result<bool, Box<EvalAltResult>> {
            match state.borrow().params.get(name) {
                Some(MechanicParamValue::Bool(v)) => Ok(*v),
                Some(other) => Err(format!(
                    "mechanic parameter {name:?} is {}, expected bool",
                    other.kind()
                )
                .into()),
                None => Err(format!("unknown mechanic parameter {name:?}").into()),
            }
        },
    );
    let state = Rc::clone(host);
    engine.register_fn(
        "param_string",
        move |name: &str| -> Result<String, Box<EvalAltResult>> {
            match state.borrow().params.get(name) {
                Some(MechanicParamValue::String(v)) => Ok(v.clone()),
                Some(other) => Err(format!(
                    "mechanic parameter {name:?} is {}, expected string",
                    other.kind()
                )
                .into()),
                None => Err(format!("unknown mechanic parameter {name:?}").into()),
            }
        },
    );
}

pub fn evaluate_integer(source: &str) -> Result<INT, Box<EvalAltResult>> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(
            EvalAltResult::ErrorDataTooLarge("Script source".into(), Position::NONE).into(),
        );
    }
    sandbox_engine().eval(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_hooks_share_health_with_the_host_and_use_the_sandbox() {
        let health = HealthState::new(
            nova_core::Health {
                current: 10.0,
                max: 12.0,
                invulnerable_secs: 0.5,
            },
            120.0,
        );
        let mut script = ScriptInstance::from_source_with_health(
            "combat.rhai",
            r#"
            fn on_collision(other) {
                if other == "wall" && get_health() == 10.0 && get_max_health() == 12.0 {
                    apply_damage(3);
                    apply_damage(2.5);
                }
            }
            fn on_trigger(other) {
                if other == "trap" { loop {} }
            }
            "#,
            Transform2d::default(),
            Some(health),
        )
        .unwrap();
        script.on_collision(" wall").unwrap();
        assert_eq!(script.health().unwrap().current(), 10.0);
        script.on_collision("wall").unwrap();
        assert_eq!(script.health().unwrap().current(), 7.0);
        let error = script.on_trigger("trap").unwrap_err();
        assert_eq!(error.kind, ScriptErrorKind::OperationLimit);
        assert!(error.message.contains("operations"), "{error}");

        let mut no_health = ScriptInstance::from_source(
            "no-health.rhai",
            r#"
            fn on_start() {
                if get_health() != 0.0 || get_max_health() != 0.0 || apply_damage(10.0) {
                    log_error("unexpected health");
                }
            }
            "#,
            Transform2d::default(),
        )
        .unwrap();
        no_health.on_start().unwrap();
        no_health.on_trigger("trap").unwrap();
        assert_eq!(no_health.health(), None);
        assert!(no_health.drain_logs().is_empty());
    }

    #[test]
    fn evaluates_integer_expressions() {
        assert_eq!(evaluate_integer("let x = 6; x * 7").unwrap(), 42);
    }

    #[test]
    fn stops_scripts_that_exceed_the_operation_budget() {
        assert!(matches!(
            *evaluate_integer("loop {}").unwrap_err(),
            EvalAltResult::ErrorTooManyOperations(_)
        ));
    }

    #[test]
    fn enforces_call_depth_and_container_limits() {
        for (source, expected) in [
            ("fn recurse() { recurse(); } recurse();", "Stack overflow"),
            (
                "let s = \"xxxx\"; for i in 0..12 { s += s; }",
                "Length of string",
            ),
            (
                "let xs = [1]; for i in 0..10 { xs = xs + xs; }",
                "Size of array",
            ),
        ] {
            let error = ScriptInstance::from_source("limit.rhai", source, Transform2d::default())
                .err()
                .unwrap_or_else(|| panic!("script should reach a limit: {source}"));
            assert_eq!(error.kind, ScriptErrorKind::Runtime, "{source}: {error}");
            assert!(error.message.contains(expected), "{error}");
        }
    }

    #[test]
    fn rejects_oversized_source() {
        let error = ScriptInstance::from_source(
            "large.rhai",
            &" ".repeat(MAX_SOURCE_BYTES + 1),
            Transform2d::default(),
        )
        .err()
        .expect("script should exceed the size limit");
        assert_eq!(error.kind, ScriptErrorKind::SourceTooLarge);
    }

    #[test]
    fn log_buffer_is_bounded_and_reusable_after_draining() {
        let mut script = ScriptInstance::from_source(
            "logging.rhai",
            "fn on_update(dt) { for i in 0..300 { log_info(\"tick\"); } }",
            Transform2d::default(),
        )
        .unwrap();
        for _ in 0..2 {
            script.on_update(0.0).unwrap();
            assert_eq!(script.drain_logs().len(), MAX_LOG_ENTRIES);
        }
    }

    #[test]
    fn playback_commands_are_isolated_and_drained_in_call_order() {
        let source = r#"
            fn on_start() {
                play_animation("walk");
                set_audio_volume(0);
                play_audio();
            }
            fn on_update(dt) {
                stop_animation();
                set_audio_volume(dt);
                set_audio_volume(1);
                stop_audio();
            }
        "#;
        let mut script =
            ScriptInstance::from_source("playback.rhai", source, Transform2d::default()).unwrap();
        let mut other =
            ScriptInstance::from_source("other.rhai", source, Transform2d::default()).unwrap();
        assert!(script.drain_commands().is_empty());
        script.on_start().unwrap();
        script.on_update(0.5).unwrap();
        assert!(other.drain_commands().is_empty());
        assert_eq!(
            script.drain_commands(),
            [
                ScriptCommand::PlayAnimation {
                    clip: "walk".into(),
                },
                ScriptCommand::SetAudioVolume { volume: 0.0 },
                ScriptCommand::PlayAudio,
                ScriptCommand::StopAnimation,
                ScriptCommand::SetAudioVolume { volume: 0.5 },
                ScriptCommand::SetAudioVolume { volume: 1.0 },
                ScriptCommand::StopAudio,
            ]
        );
        assert!(script.drain_commands().is_empty());
    }

    #[test]
    fn rejects_invalid_playback_arguments_without_queuing_commands() {
        let source = r#"
            fn on_collision(clip) { play_animation(clip); }
            fn on_update(dt) { set_audio_volume(dt); }
            fn on_start() { set_audio_volume(2); }
        "#;
        let mut script =
            ScriptInstance::from_source("playback.rhai", source, Transform2d::default()).unwrap();
        let error = script.on_collision("").unwrap_err();
        assert_eq!(error.kind, ScriptErrorKind::Runtime);
        assert!(
            error.message.contains("invalid animation clip name"),
            "{error}"
        );
        let clip = "é".repeat(MAX_STRING_BYTES / 2);
        assert_eq!(
            script.on_collision(&format!("{clip}x")).unwrap_err().kind,
            ScriptErrorKind::Runtime
        );
        assert_eq!(
            script.on_start().unwrap_err().kind,
            ScriptErrorKind::Runtime
        );
        for volume in [-0.1, 1.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let error = script.on_update(volume).unwrap_err();
            assert_eq!(error.kind, ScriptErrorKind::Runtime);
            assert!(error.message.contains("audio volume"), "{error}");
        }
        assert!(script.drain_commands().is_empty());
        script.on_collision(&clip).unwrap();
        assert_eq!(
            script.drain_commands(),
            [ScriptCommand::PlayAnimation { clip }]
        );
    }

    #[test]
    fn command_buffer_is_bounded_and_reusable_after_draining() {
        let source = format!(
            "fn on_start() {{ for i in 0..{MAX_COMMANDS} {{ play_audio(); }} }}
             fn on_update(dt) {{ stop_audio(); }}"
        );
        let mut script =
            ScriptInstance::from_source("playback.rhai", &source, Transform2d::default()).unwrap();
        script.on_start().unwrap();
        script.on_update(0.0).unwrap();
        let mut expected = vec![ScriptCommand::PlayAudio; MAX_COMMANDS - 1];
        expected.push(ScriptCommand::StopAudio);
        assert_eq!(script.drain_commands(), expected);
        script.on_update(0.0).unwrap();
        assert_eq!(script.drain_commands(), [ScriptCommand::StopAudio]);
    }

    #[test]
    fn overflowing_the_command_buffer_retains_latest_requests_in_order() {
        let mut script = ScriptInstance::from_source(
            "playback.rhai",
            "fn on_update(dt) { set_audio_volume(dt); }",
            Transform2d::default(),
        )
        .unwrap();
        let volumes: Vec<_> = (0..320).map(|i| f64::from(i) / 512.0).collect();
        for &volume in &volumes {
            script.on_update(volume).unwrap();
        }
        let expected: Vec<_> = volumes[volumes.len() - MAX_COMMANDS..]
            .iter()
            .map(|&volume| ScriptCommand::SetAudioVolume { volume })
            .collect();
        assert_eq!(script.drain_commands(), expected);
        assert!(script.drain_commands().is_empty());
    }
}
