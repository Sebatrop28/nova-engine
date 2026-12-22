//! Reusable programmable mechanic starter templates and live Rhai syntax/API validation.

use crate::{sandbox_engine, RpgState, ScriptInstance, Transform2d, MAX_SOURCE_BYTES};
use nova_core::{
    MechanicDef, MechanicParamDef, MechanicParamKind, MechanicParamValue, MechanicScope,
    MechanicScriptSource,
};
use std::collections::{BTreeMap, HashSet};

const COMMON_API_FUNCTIONS: &[&str] = &[
    "is_action_pressed",
    "is_action_just_pressed",
    "get_axis",
    "get_state",
    "set_state",
    "log_info",
    "log_warn",
    "log_error",
    "has_param",
    "param",
    "param_float",
    "param_int",
    "param_bool",
    "param_string",
    "set_switch",
    "get_switch",
    "set_var",
    "get_var",
    "show_dialogue",
    "show_choices",
    "start_battle",
    "give_item",
    "remove_item",
    "heal_party",
    "transfer_map",
    "save_game",
    "load_game",
];

const ENTITY_ONLY_API_FUNCTIONS: &[&str] = &[
    "get_position",
    "set_position",
    "get_rotation",
    "set_rotation",
    "get_scale",
    "set_scale",
    "get_health",
    "get_max_health",
    "apply_damage",
    "play_animation",
    "stop_animation",
    "play_audio",
    "stop_audio",
    "set_audio_volume",
];

const ENTITY_API_FUNCTIONS: &[&str] = &[
    "is_action_pressed",
    "is_action_just_pressed",
    "get_axis",
    "get_state",
    "set_state",
    "get_position",
    "set_position",
    "get_rotation",
    "set_rotation",
    "get_scale",
    "set_scale",
    "get_health",
    "get_max_health",
    "apply_damage",
    "play_animation",
    "stop_animation",
    "play_audio",
    "stop_audio",
    "set_audio_volume",
    "log_info",
    "log_warn",
    "log_error",
    "has_param",
    "param",
    "param_float",
    "param_int",
    "param_bool",
    "param_string",
    "set_switch",
    "get_switch",
    "set_var",
    "get_var",
    "show_dialogue",
    "show_choices",
    "start_battle",
    "give_item",
    "remove_item",
    "heal_party",
    "transfer_map",
    "save_game",
    "load_game",
];

/// Returns the NOVA Rhai host API functions available for a given mechanic scope.
pub fn known_mechanic_api_functions(scope: MechanicScope) -> &'static [&'static str] {
    match scope {
        MechanicScope::Character | MechanicScope::Npc => ENTITY_API_FUNCTIONS,
        MechanicScope::World => COMMON_API_FUNCTIONS,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValidationSeverity {
    Error,
    Warning,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MechanicValidationIssue {
    pub severity: ValidationSeverity,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MechanicValidationReport {
    pub valid: bool,
    pub hooks: Vec<String>,
    pub issues: Vec<MechanicValidationIssue>,
}

impl MechanicValidationReport {
    pub fn errors(&self) -> impl Iterator<Item = &MechanicValidationIssue> {
        self.issues
            .iter()
            .filter(|issue| issue.severity == ValidationSeverity::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &MechanicValidationIssue> {
        self.issues
            .iter()
            .filter(|issue| issue.severity == ValidationSeverity::Warning)
    }
}

/// Validates a mechanic's Rhai source for syntax, lifecycle hook signatures, parameter usage,
/// scope-appropriate API usage, and top-level sandboxed initialization.
pub fn validate_mechanic_source(
    source: &str,
    scope: MechanicScope,
    params: &[MechanicParamDef],
) -> MechanicValidationReport {
    let mut issues = Vec::new();
    let mut hooks = Vec::new();

    if source.len() > MAX_SOURCE_BYTES {
        issues.push(MechanicValidationIssue {
            severity: ValidationSeverity::Error,
            line: None,
            column: None,
            message: format!("script source exceeds {MAX_SOURCE_BYTES} bytes"),
        });
        return MechanicValidationReport {
            valid: false,
            hooks,
            issues,
        };
    }

    let mut default_params = BTreeMap::new();
    for param in params {
        if let Err(error) = param.validate() {
            issues.push(MechanicValidationIssue {
                severity: ValidationSeverity::Error,
                line: None,
                column: None,
                message: error.to_string(),
            });
        } else {
            default_params.insert(param.name.clone(), param.default.clone());
        }
    }

    let engine = sandbox_engine();
    let ast = match engine.compile(source) {
        Ok(ast) => ast,
        Err(error) => {
            issues.push(MechanicValidationIssue {
                severity: ValidationSeverity::Error,
                line: error.position().line(),
                column: error.position().position(),
                message: error.err_type().to_string(),
            });
            return MechanicValidationReport {
                valid: false,
                hooks,
                issues,
            };
        }
    };

    for function in ast.iter_functions() {
        let arity = function.params.len();
        match (function.name, arity) {
            ("on_start", 0) => hooks.push("on_start".into()),
            ("on_update", 1) => hooks.push("on_update".into()),
            ("on_collision", 1) => hooks.push("on_collision".into()),
            ("on_trigger", 1) => hooks.push("on_trigger".into()),
            ("on_start", _) => issues.push(MechanicValidationIssue {
                severity: ValidationSeverity::Warning,
                line: None,
                column: None,
                message: format!("on_start expects 0 parameters, found {arity}"),
            }),
            ("on_update", _) | ("on_collision", _) | ("on_trigger", _) => {
                issues.push(MechanicValidationIssue {
                    severity: ValidationSeverity::Warning,
                    line: None,
                    column: None,
                    message: format!("{} expects 1 parameter, found {arity}", function.name),
                });
            }
            _ => {}
        }
    }

    if hooks.is_empty() {
        issues.push(MechanicValidationIssue {
            severity: ValidationSeverity::Warning,
            line: None,
            column: None,
            message:
                "mechanic defines no lifecycle hooks (on_start, on_update, on_collision, on_trigger)"
                    .into(),
        });
    }

    let entity_only: HashSet<&str> = ENTITY_ONLY_API_FUNCTIONS.iter().copied().collect();
    for call in scan_rhai_calls(source) {
        let name = call.name.as_str();
        if scope.is_world_scope() && entity_only.contains(name) {
            issues.push(MechanicValidationIssue {
                severity: ValidationSeverity::Warning,
                line: Some(call.line),
                column: Some(call.column),
                message: format!(
                    "{name}() targets an entity transform/health/playback component and has no entity target in World scope"
                ),
            });
        }
        let expected_kind = match name {
            "param" => Some(None),
            "param_float" => Some(Some(MechanicParamKind::Float)),
            "param_int" => Some(Some(MechanicParamKind::Int)),
            "param_bool" => Some(Some(MechanicParamKind::Bool)),
            "param_string" => Some(Some(MechanicParamKind::String)),
            _ => None,
        };
        if let Some(expected_kind) = expected_kind {
            if let Some(param_name) = call.first_string_arg.as_deref() {
                match default_params.get(param_name) {
                    None => issues.push(MechanicValidationIssue {
                        severity: ValidationSeverity::Error,
                        line: Some(call.line),
                        column: Some(call.column),
                        message: format!("undeclared mechanic parameter {param_name:?}"),
                    }),
                    Some(value) => {
                        if let Some(expected) = expected_kind {
                            let compatible = value.kind() == expected
                                || (expected == MechanicParamKind::Float
                                    && value.kind() == MechanicParamKind::Int);
                            if !compatible {
                                issues.push(MechanicValidationIssue {
                                    severity: ValidationSeverity::Error,
                                    line: Some(call.line),
                                    column: Some(call.column),
                                    message: format!(
                                        "{name}({param_name:?}) expects {expected}, but parameter is declared as {}",
                                        value.kind()
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    if !issues
        .iter()
        .any(|issue| issue.severity == ValidationSeverity::Error)
    {
        if let Err(error) = ScriptInstance::from_source_with_params(
            "<mechanic-validation>",
            source,
            Transform2d::default(),
            None,
            RpgState::default(),
            default_params,
        ) {
            issues.push(MechanicValidationIssue {
                severity: ValidationSeverity::Error,
                line: error.line,
                column: error.column,
                message: error.message,
            });
        }
    }

    let valid = !issues
        .iter()
        .any(|issue| issue.severity == ValidationSeverity::Error);
    MechanicValidationReport {
        valid,
        hooks,
        issues,
    }
}

struct ScannedCall {
    name: String,
    line: usize,
    column: usize,
    first_string_arg: Option<String>,
}

fn scan_rhai_calls(source: &str) -> Vec<ScannedCall> {
    let bytes = source.as_bytes();
    let mut calls = Vec::new();
    let mut i = 0;
    let mut line = 1usize;
    let mut column = 1usize;
    let mut prev_was_fn_keyword = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            column = 1;
            i += 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            column += 1;
            i += 1;
            continue;
        }
        // Line comment
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
                column += 1;
            }
            continue;
        }
        // Block comment
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            column += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    line += 1;
                    column = 1;
                } else {
                    column += 1;
                }
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
                column += 2;
            }
            continue;
        }
        // String literal
        if matches!(b, b'"' | b'`' | b'\'') {
            let quote = b;
            i += 1;
            column += 1;
            while i < bytes.len() && bytes[i] != quote {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    column += 2;
                } else if bytes[i] == b'\n' {
                    line += 1;
                    column = 1;
                    i += 1;
                } else {
                    i += 1;
                    column += 1;
                }
            }
            if i < bytes.len() {
                i += 1;
                column += 1;
            }
            prev_was_fn_keyword = false;
            continue;
        }
        // Identifier
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            let start_col = column;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                column += 1;
            }
            let ident = &source[start..i];
            if ident == "fn" {
                prev_was_fn_keyword = true;
                continue;
            }
            let is_definition = prev_was_fn_keyword;
            prev_was_fn_keyword = false;

            if !is_definition {
                let mut look = i;
                while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if look < bytes.len() && bytes[look] == b'(' {
                    let first_string_arg = parse_first_string_arg(source, look + 1);
                    calls.push(ScannedCall {
                        name: ident.to_owned(),
                        line,
                        column: start_col,
                        first_string_arg,
                    });
                }
            }
            continue;
        }
        prev_was_fn_keyword = false;
        i += 1;
        column += 1;
    }
    calls
}

fn parse_first_string_arg(source: &str, mut index: usize) -> Option<String> {
    let bytes = source.as_bytes();
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if index >= bytes.len() || bytes[index] != b'"' {
        return None;
    }
    index += 1;
    let mut value = String::new();
    while index < bytes.len() && bytes[index] != b'"' {
        if bytes[index] == b'\\' && index + 1 < bytes.len() {
            index += 1;
            match bytes[index] {
                b'n' => value.push('\n'),
                b'r' => value.push('\r'),
                b't' => value.push('\t'),
                b'"' => value.push('"'),
                b'\\' => value.push('\\'),
                other => value.push(char::from(other)),
            }
            index += 1;
        } else {
            let ch = source[index..].chars().next()?;
            value.push(ch);
            index += ch.len_utf8();
        }
    }
    (index < bytes.len() && bytes[index] == b'"').then_some(value)
}

/// Validates a `MechanicDef`. For file-backed mechanics, validates metadata and returns a report
/// noting that file source must be loaded from disk before syntax checking.
pub fn validate_mechanic_def(def: &MechanicDef) -> MechanicValidationReport {
    if let Err(error) = def.validate() {
        return MechanicValidationReport {
            valid: false,
            hooks: Vec::new(),
            issues: vec![MechanicValidationIssue {
                severity: ValidationSeverity::Error,
                line: None,
                column: None,
                message: error.to_string(),
            }],
        };
    }
    match &def.script {
        MechanicScriptSource::Inline(source) => {
            validate_mechanic_source(source, def.scope, &def.params)
        }
        MechanicScriptSource::File(_) => MechanicValidationReport {
            valid: true,
            hooks: Vec::new(),
            issues: Vec::new(),
        },
    }
}

/// Reusable starter template for creating new programmable mechanics.
#[derive(Clone, Debug, PartialEq)]
pub struct MechanicTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub scope: MechanicScope,
    pub description: &'static str,
    pub params: Vec<MechanicParamDef>,
    pub script_source: &'static str,
}

impl MechanicTemplate {
    pub fn to_mechanic_def(&self) -> MechanicDef {
        MechanicDef {
            id: self.id.into(),
            name: self.name.into(),
            scope: self.scope,
            description: self.description.into(),
            params: self.params.clone(),
            script: MechanicScriptSource::Inline(self.script_source.into()),
        }
    }
}

/// Returns built-in starter templates covering Character, Npc, and World mechanics.
pub fn mechanic_templates() -> Vec<MechanicTemplate> {
    vec![
        MechanicTemplate {
            id: "player_dash",
            name: "Player Dash Ability",
            scope: MechanicScope::Character,
            description: "Burst of horizontal speed triggered by an input action with cooldown.",
            params: vec![
                MechanicParamDef {
                    name: "speed".into(),
                    label: "Dash Speed".into(),
                    default: MechanicParamValue::Float(240.0),
                    description: "Movement speed in pixels/sec during dash.".into(),
                },
                MechanicParamDef {
                    name: "duration".into(),
                    label: "Dash Duration".into(),
                    default: MechanicParamValue::Float(0.2),
                    description: "Seconds the dash stays active.".into(),
                },
                MechanicParamDef {
                    name: "cooldown".into(),
                    label: "Cooldown".into(),
                    default: MechanicParamValue::Float(0.8),
                    description: "Seconds before the dash can trigger again.".into(),
                },
                MechanicParamDef {
                    name: "action".into(),
                    label: "Input Action".into(),
                    default: MechanicParamValue::String("confirm".into()),
                    description: "InputMap action name that activates the dash.".into(),
                },
            ],
            script_source: r#"fn on_start() {
    set_state("dash_timer", 0.0);
    set_state("cooldown_timer", 0.0);
}

fn on_update(dt) {
    let cd = get_state("cooldown_timer");
    if cd > 0.0 {
        cd -= dt;
        if cd < 0.0 { cd = 0.0; }
        set_state("cooldown_timer", cd);
    }

    let timer = get_state("dash_timer");
    if timer <= 0.0 && cd <= 0.0 && is_action_just_pressed(param_string("action")) {
        timer = param_float("duration");
        set_state("cooldown_timer", param_float("cooldown"));
    }

    if timer > 0.0 {
        let dir = get_axis("move_left", "move_right");
        if dir == 0.0 { dir = 1.0; }
        let pos = get_position();
        set_position(pos[0] + dir * param_float("speed") * dt, pos[1]);
        timer -= dt;
        if timer < 0.0 { timer = 0.0; }
        set_state("dash_timer", timer);
    }
}
"#,
        },
        MechanicTemplate {
            id: "npc_patrol",
            name: "NPC Patrol",
            scope: MechanicScope::Npc,
            description:
                "Moves an NPC back and forth across a configurable range with optional pauses.",
            params: vec![
                MechanicParamDef {
                    name: "speed".into(),
                    label: "Patrol Speed".into(),
                    default: MechanicParamValue::Float(60.0),
                    description: "Speed in pixels/sec along the patrol axis.".into(),
                },
                MechanicParamDef {
                    name: "range".into(),
                    label: "Patrol Range".into(),
                    default: MechanicParamValue::Float(96.0),
                    description: "Distance from spawn before reversing direction.".into(),
                },
                MechanicParamDef {
                    name: "pause_secs".into(),
                    label: "Turn Pause".into(),
                    default: MechanicParamValue::Float(0.25),
                    description: "Seconds to pause at each patrol endpoint.".into(),
                },
                MechanicParamDef {
                    name: "horizontal".into(),
                    label: "Horizontal Axis".into(),
                    default: MechanicParamValue::Bool(true),
                    description: "True to patrol along X, false to patrol along Y.".into(),
                },
            ],
            script_source: r#"fn on_start() {
    let pos = get_position();
    set_state("origin_x", pos[0]);
    set_state("origin_y", pos[1]);
    set_state("dir", 1.0);
    set_state("pause", 0.0);
}

fn on_update(dt) {
    let pause = get_state("pause");
    if pause > 0.0 {
        set_state("pause", pause - dt);
        return;
    }

    let pos = get_position();
    let dir = get_state("dir");
    if dir == 0.0 { dir = 1.0; }
    let step = dir * param_float("speed") * dt;
    let range = param_float("range");

    if param_bool("horizontal") {
        let next_x = pos[0] + step;
        let offset = next_x - get_state("origin_x");
        if offset >= range {
            next_x = get_state("origin_x") + range;
            set_state("dir", -1.0);
            set_state("pause", param_float("pause_secs"));
        } else if offset <= -range {
            next_x = get_state("origin_x") - range;
            set_state("dir", 1.0);
            set_state("pause", param_float("pause_secs"));
        }
        set_position(next_x, pos[1]);
    } else {
        let next_y = pos[1] + step;
        let offset = next_y - get_state("origin_y");
        if offset >= range {
            next_y = get_state("origin_y") + range;
            set_state("dir", -1.0);
            set_state("pause", param_float("pause_secs"));
        } else if offset <= -range {
            next_y = get_state("origin_y") - range;
            set_state("dir", 1.0);
            set_state("pause", param_float("pause_secs"));
        }
        set_position(pos[0], next_y);
    }
}
"#,
        },
        MechanicTemplate {
            id: "npc_chase",
            name: "NPC Chase Target",
            scope: MechanicScope::Npc,
            description: "Moves an NPC toward target coordinates stored in global variables.",
            params: vec![
                MechanicParamDef {
                    name: "speed".into(),
                    label: "Chase Speed".into(),
                    default: MechanicParamValue::Float(90.0),
                    description: "Movement speed in pixels/sec while chasing.".into(),
                },
                MechanicParamDef {
                    name: "stop_distance".into(),
                    label: "Stop Distance".into(),
                    default: MechanicParamValue::Float(16.0),
                    description: "Distance at which the NPC stops advancing.".into(),
                },
                MechanicParamDef {
                    name: "target_x_var".into(),
                    label: "Target X Variable".into(),
                    default: MechanicParamValue::String("player_x".into()),
                    description: "Global variable name holding target X.".into(),
                },
                MechanicParamDef {
                    name: "target_y_var".into(),
                    label: "Target Y Variable".into(),
                    default: MechanicParamValue::String("player_y".into()),
                    description: "Global variable name holding target Y.".into(),
                },
            ],
            script_source: r#"fn on_update(dt) {
    let pos = get_position();
    let tx = get_var(param_string("target_x_var"));
    let ty = get_var(param_string("target_y_var"));
    let dx = tx - pos[0];
    let dy = ty - pos[1];
    let dist = sqrt(dx * dx + dy * dy);
    if dist > param_float("stop_distance") && dist > 0.001 {
        let step = param_float("speed") * dt;
        if step > dist { step = dist; }
        set_position(pos[0] + (dx / dist) * step, pos[1] + (dy / dist) * step);
    }
}
"#,
        },
        MechanicTemplate {
            id: "npc_guard_behavior",
            name: "NPC Guard Behavior",
            scope: MechanicScope::Npc,
            description:
                "Reacts to collisions or triggers by raising an alert switch and dialogue.",
            params: vec![
                MechanicParamDef {
                    name: "alert_switch".into(),
                    label: "Alert Switch".into(),
                    default: MechanicParamValue::String("guard_alerted".into()),
                    description: "Global switch enabled when the guard detects a visitor.".into(),
                },
                MechanicParamDef {
                    name: "speaker".into(),
                    label: "Speaker Name".into(),
                    default: MechanicParamValue::String("Guard".into()),
                    description: "Dialogue speaker label.".into(),
                },
                MechanicParamDef {
                    name: "message".into(),
                    label: "Alert Message".into(),
                    default: MechanicParamValue::String("Halt! Who goes there?".into()),
                    description: "Dialogue shown when triggered.".into(),
                },
            ],
            script_source: r#"fn on_trigger(other) {
    let flag = param_string("alert_switch");
    if !get_switch(flag) {
        set_switch(flag, true);
        show_dialogue(param_string("speaker"), param_string("message"));
    }
}
"#,
        },
        MechanicTemplate {
            id: "world_global_rule",
            name: "World Global Rule",
            scope: MechanicScope::World,
            description:
                "Periodic world rule that advances a global counter and flips a switch at a limit.",
            params: vec![
                MechanicParamDef {
                    name: "interval_secs".into(),
                    label: "Tick Interval".into(),
                    default: MechanicParamValue::Float(1.0),
                    description: "Seconds between each rule tick.".into(),
                },
                MechanicParamDef {
                    name: "counter_var".into(),
                    label: "Counter Variable".into(),
                    default: MechanicParamValue::String("world_ticks".into()),
                    description: "Global variable incremented each tick.".into(),
                },
                MechanicParamDef {
                    name: "max_ticks".into(),
                    label: "Max Ticks".into(),
                    default: MechanicParamValue::Int(10),
                    description: "Threshold that activates the completion switch.".into(),
                },
                MechanicParamDef {
                    name: "done_switch".into(),
                    label: "Completion Switch".into(),
                    default: MechanicParamValue::String("world_rule_done".into()),
                    description: "Global switch turned on when max_ticks is reached.".into(),
                },
            ],
            script_source: r#"fn on_start() {
    set_state("elapsed", 0.0);
    set_var(param_string("counter_var"), 0.0);
}

fn on_update(dt) {
    let elapsed = get_state("elapsed") + dt;
    let interval = param_float("interval_secs");
    if interval > 0.0 && elapsed >= interval {
        set_state("elapsed", elapsed - interval);
        let var_name = param_string("counter_var");
        let next = get_var(var_name) + 1.0;
        set_var(var_name, next);
        if next >= param_int("max_ticks") {
            set_switch(param_string("done_switch"), true);
        }
    } else {
        set_state("elapsed", elapsed);
    }
}
"#,
        },
        MechanicTemplate {
            id: "world_weather",
            name: "World Weather Cycle",
            scope: MechanicScope::World,
            description:
                "Cycles global weather state variables and rain switch on a configurable timer.",
            params: vec![
                MechanicParamDef {
                    name: "cycle_secs".into(),
                    label: "Cycle Duration".into(),
                    default: MechanicParamValue::Float(30.0),
                    description: "Seconds before switching weather phase.".into(),
                },
                MechanicParamDef {
                    name: "rain_switch".into(),
                    label: "Rain Switch".into(),
                    default: MechanicParamValue::String("weather_rain".into()),
                    description: "Global switch toggled when rain is active.".into(),
                },
                MechanicParamDef {
                    name: "phase_var".into(),
                    label: "Phase Variable".into(),
                    default: MechanicParamValue::String("weather_phase".into()),
                    description: "Global variable storing the active weather phase (0..2).".into(),
                },
            ],
            script_source: r#"fn on_start() {
    set_state("timer", 0.0);
    set_var(param_string("phase_var"), 0.0);
    set_switch(param_string("rain_switch"), false);
}

fn on_update(dt) {
    let timer = get_state("timer") + dt;
    let cycle = param_float("cycle_secs");
    if cycle > 0.0 && timer >= cycle {
        set_state("timer", timer - cycle);
        let phase_var = param_string("phase_var");
        let next_phase = (get_var(phase_var) + 1.0) % 3.0;
        set_var(phase_var, next_phase);
        set_switch(param_string("rain_switch"), next_phase == 1.0);
    } else {
        set_state("timer", timer);
    }
}
"#,
        },
        MechanicTemplate {
            id: "world_event",
            name: "World Timed Event",
            scope: MechanicScope::World,
            description: "Fires a one-shot global event switch and log once a delay elapses.",
            params: vec![
                MechanicParamDef {
                    name: "delay_secs".into(),
                    label: "Delay (s)".into(),
                    default: MechanicParamValue::Float(5.0),
                    description: "Seconds before the event triggers.".into(),
                },
                MechanicParamDef {
                    name: "event_switch".into(),
                    label: "Event Switch".into(),
                    default: MechanicParamValue::String("world_event_fired".into()),
                    description: "Global switch set to true when the event fires.".into(),
                },
                MechanicParamDef {
                    name: "announcement".into(),
                    label: "Announcement".into(),
                    default: MechanicParamValue::String("A world event has begun!".into()),
                    description: "Log message recorded when the event triggers.".into(),
                },
            ],
            script_source: r#"fn on_start() {
    set_state("elapsed", 0.0);
}

fn on_update(dt) {
    let flag = param_string("event_switch");
    if get_switch(flag) {
        return;
    }
    let elapsed = get_state("elapsed") + dt;
    set_state("elapsed", elapsed);
    if elapsed >= param_float("delay_secs") {
        set_switch(flag, true);
        log_info(param_string("announcement"));
    }
}
"#,
        },
    ]
}

pub fn mechanic_templates_for_scope(scope: MechanicScope) -> Vec<MechanicTemplate> {
    mechanic_templates()
        .into_iter()
        .filter(|template| template.scope == scope)
        .collect()
}

pub fn find_mechanic_template(id: &str) -> Option<MechanicTemplate> {
    mechanic_templates()
        .into_iter()
        .find(|template| template.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_starter_templates_validate_and_execute_cleanly() {
        let templates = mechanic_templates();
        assert!(!mechanic_templates_for_scope(MechanicScope::Character).is_empty());
        assert!(!mechanic_templates_for_scope(MechanicScope::Npc).is_empty());
        assert!(!mechanic_templates_for_scope(MechanicScope::World).is_empty());

        for template in templates {
            let def = template.to_mechanic_def();
            let report = validate_mechanic_def(&def);
            assert!(
                report.valid,
                "template {:?} failed validation: {:?}",
                template.id, report.issues
            );
            assert!(
                report.warnings().next().is_none(),
                "template {:?} produced warnings: {:?}",
                template.id,
                report.issues
            );
            assert!(!report.hooks.is_empty());

            let params: BTreeMap<_, _> = def
                .params
                .iter()
                .map(|p| (p.name.clone(), p.default.clone()))
                .collect();
            let mut instance = ScriptInstance::from_source_with_params(
                &def.id,
                template.script_source,
                Transform2d::default(),
                None,
                RpgState::default(),
                params,
            )
            .unwrap();
            instance.on_start().unwrap();
            instance.on_update(0.5).unwrap();
        }
    }

    #[test]
    fn validator_reports_syntax_param_type_and_world_scope_issues() {
        let syntax = validate_mechanic_source("fn on_update(dt { }", MechanicScope::Character, &[]);
        assert!(!syntax.valid);
        assert!(syntax.errors().any(|issue| issue.line.is_some()));

        let undeclared = validate_mechanic_source(
            r#"fn on_update(dt) { let s = param_float("missing"); }"#,
            MechanicScope::Character,
            &[],
        );
        assert!(!undeclared.valid);
        assert!(undeclared
            .errors()
            .any(|issue| issue.message.contains("undeclared")));

        let wrong_type = validate_mechanic_source(
            r#"fn on_update(dt) { let s = param_bool("speed"); }"#,
            MechanicScope::Character,
            &[MechanicParamDef::new(
                "speed",
                MechanicParamValue::Float(10.0),
            )],
        );
        assert!(!wrong_type.valid);
        assert!(wrong_type
            .errors()
            .any(|issue| issue.message.contains("expects bool")));

        let world_entity_api = validate_mechanic_source(
            r#"fn on_update(dt) { set_position(1.0, 2.0); }"#,
            MechanicScope::World,
            &[],
        );
        assert!(world_entity_api.valid);
        assert!(world_entity_api
            .warnings()
            .any(|issue| issue.message.contains("World scope")));
    }

    #[test]
    fn injected_parameters_are_accessible_via_param_api_and_global_constants() {
        let mut params = BTreeMap::new();
        params.insert("speed".into(), MechanicParamValue::Float(120.0));
        params.insert("count".into(), MechanicParamValue::Int(3));
        params.insert("active".into(), MechanicParamValue::Bool(true));
        params.insert("tag".into(), MechanicParamValue::String("hero".into()));

        let mut instance = ScriptInstance::from_source_with_params(
            "params.rhai",
            r#"
            fn on_update(dt) {
                if has_param("speed") && param_bool("active") && param_string("tag") == "hero" {
                    let x = global::speed * dt * param_int("count");
                    set_position(x, param_float("speed"));
                }
            }
            "#,
            Transform2d::default(),
            None,
            RpgState::default(),
            params,
        )
        .unwrap();
        instance.on_update(0.5).unwrap();
        assert_eq!(instance.transform().position, [180.0, 120.0]);
    }
}
