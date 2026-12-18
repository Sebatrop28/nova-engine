use super::{
    HostState, MAX_ARRAY_SIZE, MAX_COMMANDS, MAX_STATE_KEYS, MAX_STATE_KEY_BYTES, MAX_STRING_BYTES,
};
use rhai::{Array, Engine, EvalAltResult, ImmutableString, FLOAT, INT};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    fmt,
    rc::Rc,
};

pub const MAX_RPG_EVENT_COMMANDS: usize = MAX_COMMANDS;

/// Requests for the host to handle. Scripts do not open scenes or save files themselves.
#[derive(Debug, Clone, PartialEq)]
pub enum RpgEventCommand {
    ShowDialogue {
        speaker: String,
        text: String,
    },
    ShowChoices {
        prompt: String,
        choices: Vec<String>,
    },
    SetSwitch {
        name: String,
        value: bool,
    },
    SetVar {
        name: String,
        value: f64,
    },
    GiveItem {
        item_id: String,
        qty: u32,
    },
    RemoveItem {
        item_id: String,
        qty: u32,
    },
    HealParty {
        amount: f64,
    },
    TransferMap {
        scene_path: String,
        x: f64,
        y: f64,
    },
    StartBattle {
        troop_id: String,
    },
    SaveGame {
        slot: u32,
    },
    LoadGame {
        slot: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpgStateError {
    InvalidName,
    NonFiniteVariable,
    KeyLimit,
}

impl fmt::Display for RpgStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidName => "invalid RPG state name",
            Self::NonFiniteVariable => "RPG variable must be finite",
            Self::KeyLimit => "RPG state key limit exceeded",
        })
    }
}

impl std::error::Error for RpgStateError {}

/// Per-script RPG state. Missing switches are false and missing variables are zero.
#[derive(Debug, Clone, Default)]
pub struct RpgState {
    switches: HashMap<String, bool>,
    vars: HashMap<String, f64>,
}

impl RpgState {
    pub fn get_switch(&self, name: &str) -> bool {
        self.switches.get(name).copied().unwrap_or(false)
    }

    pub fn get_var(&self, name: &str) -> f64 {
        self.vars.get(name).copied().unwrap_or(0.0)
    }

    pub fn set_switch(&mut self, name: &str, value: bool) -> Result<(), RpgStateError> {
        set(&mut self.switches, name, value)
    }

    pub fn set_var(&mut self, name: &str, value: f64) -> Result<(), RpgStateError> {
        if !value.is_finite() {
            return Err(RpgStateError::NonFiniteVariable);
        }
        set(&mut self.vars, name, value)
    }
}

fn set<T>(store: &mut HashMap<String, T>, name: &str, value: T) -> Result<(), RpgStateError> {
    if !valid_name(name) {
        return Err(RpgStateError::InvalidName);
    }
    if let Some(slot) = store.get_mut(name) {
        *slot = value;
    } else if store.len() < MAX_STATE_KEYS {
        store.insert(name.into(), value);
    } else {
        return Err(RpgStateError::KeyLimit);
    }
    Ok(())
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_STATE_KEY_BYTES
}

pub(super) fn valid_text(text: &str) -> bool {
    text.len() <= MAX_STRING_BYTES
}

pub(super) fn required_text(text: &str) -> bool {
    !text.is_empty() && valid_text(text)
}

pub(super) fn valid_choices<'a>(len: usize, choices: impl IntoIterator<Item = &'a str>) -> bool {
    (1..=MAX_ARRAY_SIZE).contains(&len) && {
        let mut bytes_left = MAX_STRING_BYTES;
        choices.into_iter().all(|choice| {
            if choice.is_empty() || choice.len() > bytes_left {
                return false;
            }
            bytes_left -= choice.len();
            true
        })
    }
}

pub(super) struct RpgHost {
    pub(super) state: RpgState,
    pub(super) commands: VecDeque<RpgEventCommand>,
}

impl RpgHost {
    pub(super) fn new(state: RpgState) -> Self {
        Self {
            state,
            commands: VecDeque::new(),
        }
    }

    fn queue(&mut self, command: RpgEventCommand) {
        if self.commands.len() == MAX_RPG_EVENT_COMMANDS {
            self.commands.pop_front();
        }
        self.commands.push_back(command);
    }
}

type RhaiResult<T> = Result<T, Box<EvalAltResult>>;

fn switch(host: &Rc<RefCell<HostState>>, name: &str, value: bool) -> RhaiResult<()> {
    let mut host = host.borrow_mut();
    let rpg = &mut host.rpg;
    rpg.state
        .set_switch(name, value)
        .map_err(|err| err.to_string())?;
    rpg.queue(RpgEventCommand::SetSwitch {
        name: name.into(),
        value,
    });
    Ok(())
}

fn variable(host: &Rc<RefCell<HostState>>, name: &str, value: FLOAT) -> RhaiResult<()> {
    let mut host = host.borrow_mut();
    let rpg = &mut host.rpg;
    rpg.state
        .set_var(name, value)
        .map_err(|err| err.to_string())?;
    rpg.queue(RpgEventCommand::SetVar {
        name: name.into(),
        value,
    });
    Ok(())
}

fn whole(value: FLOAT) -> Option<u32> {
    ((0.0..=FLOAT::from(u32::MAX)).contains(&value) && value.fract() == 0.0).then_some(value as u32)
}

fn inventory(item_id: &str, qty: FLOAT, give: bool) -> RhaiResult<RpgEventCommand> {
    let qty = whole(qty)
        .filter(|&qty| qty > 0)
        .ok_or("invalid item quantity")?;
    if !required_text(item_id) {
        return Err("invalid item ID".into());
    }
    let item_id = item_id.into();
    Ok(if give {
        RpgEventCommand::GiveItem { item_id, qty }
    } else {
        RpgEventCommand::RemoveItem { item_id, qty }
    })
}

fn heal(amount: FLOAT) -> RhaiResult<RpgEventCommand> {
    if !amount.is_finite() || amount <= 0.0 {
        return Err("healing amount must be positive and finite".into());
    }
    Ok(RpgEventCommand::HealParty { amount })
}

fn transfer(scene_path: &str, x: FLOAT, y: FLOAT) -> RhaiResult<RpgEventCommand> {
    if !required_text(scene_path) || !x.is_finite() || !y.is_finite() {
        return Err("invalid map transfer destination".into());
    }
    Ok(RpgEventCommand::TransferMap {
        scene_path: scene_path.into(),
        x,
        y,
    })
}

fn slot_command(slot: FLOAT, save: bool) -> RhaiResult<RpgEventCommand> {
    let slot = whole(slot).ok_or("invalid save slot")?;
    Ok(if save {
        RpgEventCommand::SaveGame { slot }
    } else {
        RpgEventCommand::LoadGame { slot }
    })
}

pub(super) fn bind(engine: &mut Engine, host: &Rc<RefCell<HostState>>) {
    let state = Rc::clone(host);
    engine.register_fn("set_switch", move |name: &str, value: bool| {
        switch(&state, name, value)
    });
    let state = Rc::clone(host);
    engine.register_fn("get_switch", move |name: &str| {
        state.borrow().rpg.state.get_switch(name)
    });
    let state = Rc::clone(host);
    engine.register_fn("set_var", move |name: &str, value: FLOAT| {
        variable(&state, name, value)
    });
    let state = Rc::clone(host);
    engine.register_fn("set_var", move |name: &str, value: INT| {
        variable(&state, name, value as FLOAT)
    });
    let state = Rc::clone(host);
    engine.register_fn("get_var", move |name: &str| {
        state.borrow().rpg.state.get_var(name)
    });

    macro_rules! command {
        ($name:expr, ($($arg:ident: $ty:ty),+), $build:expr) => {
            let state = Rc::clone(host);
            engine.register_fn($name, move |$($arg: $ty),+| -> RhaiResult<()> {
                let command = $build?;
                state.borrow_mut().rpg.queue(command);
                Ok(())
            });
        };
    }
    command!("show_dialogue", (speaker: &str, text: &str), dialogue(speaker, text));
    command!("show_choices", (prompt: &str, choices: Array), choice_prompt(prompt, choices));
    command!("start_battle", (troop: &str), battle(troop));
    for (name, give) in [("give_item", true), ("remove_item", false)] {
        command!(name, (id: &str, qty: INT), inventory(id, qty as FLOAT, give));
        command!(name, (id: &str, qty: FLOAT), inventory(id, qty, give));
    }
    command!("heal_party", (amount: INT), heal(amount as FLOAT));
    command!("heal_party", (amount: FLOAT), heal(amount));
    command!("transfer_map", (path: &str, x: FLOAT, y: FLOAT), transfer(path, x, y));
    command!("transfer_map", (path: &str, x: INT, y: FLOAT), transfer(path, x as FLOAT, y));
    command!("transfer_map", (path: &str, x: FLOAT, y: INT), transfer(path, x, y as FLOAT));
    command!("transfer_map", (path: &str, x: INT, y: INT), transfer(path, x as FLOAT, y as FLOAT));
    for (name, save) in [("save_game", true), ("load_game", false)] {
        command!(name, (slot: INT), slot_command(slot as FLOAT, save));
        command!(name, (slot: FLOAT), slot_command(slot, save));
    }
}

fn dialogue(speaker: &str, text: &str) -> RhaiResult<RpgEventCommand> {
    if !valid_text(speaker) || !required_text(text) {
        return Err("invalid dialogue".into());
    }
    Ok(RpgEventCommand::ShowDialogue {
        speaker: speaker.into(),
        text: text.into(),
    })
}

fn choice_prompt(prompt: &str, choices: Array) -> RhaiResult<RpgEventCommand> {
    let labels = choices
        .into_iter()
        .map(|choice| {
            choice
                .try_cast::<ImmutableString>()
                .ok_or("choice must be a string")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !valid_text(prompt) || !valid_choices(labels.len(), labels.iter().map(|s| s.as_str())) {
        return Err("invalid choices".into());
    }
    Ok(RpgEventCommand::ShowChoices {
        prompt: prompt.into(),
        choices: labels.into_iter().map(String::from).collect(),
    })
}

fn battle(troop_id: &str) -> RhaiResult<RpgEventCommand> {
    if !required_text(troop_id) {
        return Err("invalid troop ID".into());
    }
    Ok(RpgEventCommand::StartBattle {
        troop_id: troop_id.into(),
    })
}
