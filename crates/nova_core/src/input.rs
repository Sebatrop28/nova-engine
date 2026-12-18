use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum InputKey {
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    Space,
    Enter,
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
}

/// Named actions mapped to physical keys. Any bound key activates the action.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InputMap {
    pub bindings: BTreeMap<String, Vec<InputKey>>,
}

impl InputMap {
    pub fn from_ron(source: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(source)
    }

    pub fn pressed_actions(
        &self,
        mut key_pressed: impl FnMut(InputKey) -> bool,
    ) -> impl Iterator<Item = &str> {
        self.bindings.iter().filter_map(move |(action, keys)| {
            keys.iter()
                .copied()
                .any(&mut key_pressed)
                .then_some(action.as_str())
        })
    }
}

impl Default for InputMap {
    fn default() -> Self {
        use InputKey::*;

        Self {
            bindings: [
                ("move_left", vec![ArrowLeft, KeyA]),
                ("move_right", vec![ArrowRight, KeyD]),
                ("move_up", vec![ArrowUp, KeyW]),
                ("move_down", vec![ArrowDown, KeyS]),
                ("jump", vec![Space]),
                ("action", vec![KeyE, Enter]),
            ]
            .into_iter()
            .map(|(name, keys)| (name.into(), keys))
            .collect(),
        }
    }
}

/// The held actions and their rising edges in the current frame.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct InputState {
    pressed: BTreeSet<String>,
    just_pressed: BTreeSet<String>,
}

impl InputState {
    /// Replaces the held actions for a frame and derives edges from the previous frame.
    pub fn advance(&mut self, actions: impl IntoIterator<Item = impl Into<String>>) {
        let pressed: BTreeSet<String> = actions.into_iter().map(Into::into).collect();
        self.just_pressed = pressed.difference(&self.pressed).cloned().collect();
        self.pressed = pressed;
    }

    pub fn pressed(&self, action: &str) -> bool {
        self.pressed.contains(action)
    }

    pub fn just_pressed(&self, action: &str) -> bool {
        self.just_pressed.contains(action)
    }

    pub fn axis(&self, negative: &str, positive: &str) -> f64 {
        f64::from(u8::from(self.pressed(positive))) - f64::from(u8::from(self.pressed(negative)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternate_keys_keep_the_action_held_without_a_second_edge() {
        let map = InputMap::default();
        let mut state = InputState::default();
        for (keys, pressed, edge) in [
            (vec![], false, false),
            (vec![InputKey::KeyA], true, true),
            (vec![InputKey::KeyA, InputKey::ArrowLeft], true, false),
            (vec![InputKey::ArrowLeft], true, false),
            (vec![], false, false),
            (vec![InputKey::ArrowLeft], true, true),
        ] {
            state.advance(map.pressed_actions(|key| keys.contains(&key)));
            assert_eq!(state.pressed("move_left"), pressed);
            assert_eq!(state.just_pressed("move_left"), edge);
        }
    }

    #[test]
    fn axis_cancels_opposites_and_missing_actions_are_neutral() {
        let mut state = InputState::default();
        assert_eq!(state.axis("left", "right"), 0.0);
        state.advance(["right"]);
        assert_eq!(state.axis("left", "right"), 1.0);
        state.advance(["left", "right"]);
        assert_eq!(state.axis("left", "right"), 0.0);
        state.advance(["left"]);
        assert_eq!(state.axis("left", "right"), -1.0);
        assert!(!state.pressed("missing"));
        assert!(!state.just_pressed("missing"));
    }

    #[test]
    fn standalone_map_replaces_defaults_and_rejects_unknown_keys() {
        let map = InputMap::from_ron(r#"(bindings: {"sprint": [KeyF, Space]})"#).unwrap();
        assert_eq!(map.bindings.len(), 1);
        assert_eq!(
            map.pressed_actions(|key| key == InputKey::Space)
                .collect::<Vec<_>>(),
            ["sprint"]
        );
        assert!(InputMap::from_ron(r#"(bindings: {"sprint": [NotAKey]})"#).is_err());
    }
}
