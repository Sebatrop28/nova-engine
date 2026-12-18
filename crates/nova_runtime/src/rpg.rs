//! Headless RPG progression and gameplay state machines.

mod battle;
mod dialogue;
mod transfer;

pub use battle::{Battle, BattleAction, BattleError, BattleOutcome, Enemy};
pub use dialogue::{Dialogue, DialogueChoice, DialogueEvent, DialogueMessage};
pub use transfer::{MapTransfer, MapTransferQueue};

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, str::FromStr};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Variable {
    Integer(i64),
    Float(f64),
    Text(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum QuestStatus {
    Active,
    Completed,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Resource, Serialize, Deserialize)]
#[serde(default)]
pub struct RpgState {
    pub switches: BTreeMap<String, bool>,
    pub variables: BTreeMap<String, Variable>,
    pub party: Party,
    pub quests: BTreeMap<String, QuestStatus>,
}

impl RpgState {
    pub fn switch(&self, name: &str) -> bool {
        self.switches.get(name).copied().unwrap_or_default()
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }

    pub fn from_ron(source: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(source)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Party {
    pub members: Vec<PartyMember>,
    pub gold: u64,
    pub inventory: Inventory,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PartyMember {
    pub name: String,
    pub attack: u32,
    hp: u32,
    max_hp: u32,
    mp: u32,
    max_mp: u32,
}

impl PartyMember {
    pub fn new(name: impl Into<String>, max_hp: u32, max_mp: u32, attack: u32) -> Self {
        Self {
            name: name.into(),
            attack,
            hp: max_hp,
            max_hp,
            mp: max_mp,
            max_mp,
        }
    }

    pub fn hp(&self) -> u32 {
        self.hp
    }

    pub fn max_hp(&self) -> u32 {
        self.max_hp
    }

    pub fn mp(&self) -> u32 {
        self.mp
    }

    pub fn max_mp(&self) -> u32 {
        self.max_mp
    }

    pub fn damage(&mut self, amount: u32) {
        self.hp = self.hp.saturating_sub(amount);
    }

    pub fn heal(&mut self, hp: u32, mp: u32) {
        self.hp = self.hp.saturating_add(hp).min(self.max_hp);
        self.mp = self.mp.saturating_add(mp).min(self.max_mp);
    }

    pub fn spend_mp(&mut self, amount: u32) -> bool {
        let Some(remaining) = self.mp.checked_sub(amount) else {
            return false;
        };
        self.mp = remaining;
        true
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Inventory(BTreeMap<String, u32>);

impl Inventory {
    pub fn count(&self, item: &str) -> u32 {
        self.0.get(item).copied().unwrap_or_default()
    }

    pub fn items(&self) -> impl Iterator<Item = (&str, u32)> {
        self.0.iter().map(|(name, &count)| (name.as_str(), count))
    }

    pub fn add(&mut self, item: impl Into<String>, count: u32) {
        if count != 0 {
            let stored = self.0.entry(item.into()).or_default();
            *stored = stored.saturating_add(count);
        }
    }

    pub fn remove(&mut self, item: &str, count: u32) -> bool {
        match self.count(item).checked_sub(count) {
            None => false,
            Some(0) => {
                self.0.remove(item);
                true
            }
            Some(remaining) => {
                *self.0.get_mut(item).expect("positive stock has an entry") = remaining;
                true
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SaveSlot(pub u32);

impl FromStr for SaveSlot {
    type Err = &'static str;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        if input.is_empty() || !input.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("save slot must be an unsigned decimal number");
        }
        input
            .parse()
            .map(Self)
            .map_err(|_| "save slot is out of range")
    }
}

impl SaveSlot {
    pub fn relative_path(self) -> PathBuf {
        PathBuf::from("saves").join(format!("slot_{}.ron", self.0))
    }

    /// Atomically replaces a slot under a trusted game root, rejecting symlinks in its path.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(self, game_root: &std::path::Path, state: &RpgState) -> std::io::Result<()> {
        let source = state.to_ron().map_err(std::io::Error::other)?;
        let path = self.checked_path(game_root, true)?;
        replace_save(&path, |file| {
            std::io::Write::write_all(file, source.as_bytes())
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load(self, game_root: &std::path::Path) -> std::io::Result<RpgState> {
        let source = std::fs::read_to_string(self.checked_path(game_root, false)?)?;
        RpgState::from_ron(&source)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn checked_path(self, game_root: &std::path::Path, write: bool) -> std::io::Result<PathBuf> {
        use std::{fs, io};

        let dir = game_root.join("saves");
        if write {
            match fs::create_dir(&dir) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        if !fs::symlink_metadata(&dir)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid saves directory",
            ));
        }
        let path = game_root.join(self.relative_path());
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => Ok(path),
            Err(error) if write && error.kind() == io::ErrorKind::NotFound => Ok(path),
            Err(error) => Err(error),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid save file",
            )),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn replace_save(
    path: &std::path::Path,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::{
        fs, io,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let (temporary, mut file) = loop {
        let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temporary = path.with_extension(format!("{}.{}.tmp", std::process::id(), sequence));
        match fs::File::create_new(&temporary) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    };
    let result = write(&mut file).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::{fs, io, io::Write};

    #[test]
    fn failed_write_preserves_existing_slot_and_removes_temporary_file() {
        let root = std::env::temp_dir().join(format!("nova-save-failure-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let slot = SaveSlot(0);
        let state = RpgState::default();
        slot.save(&root, &state).unwrap();
        let path = root.join(slot.relative_path());
        let error = replace_save(&path, |file| {
            file.write_all(b"partial RON")?;
            Err(io::Error::other("simulated write failure"))
        })
        .unwrap_err();

        assert_eq!(error.to_string(), "simulated write failure");
        assert_eq!(slot.load(&root).unwrap(), state);
        assert_eq!(fs::read_dir(root.join("saves")).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
