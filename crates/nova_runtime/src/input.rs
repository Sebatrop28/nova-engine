use bevy::prelude::*;
use nova_core::{InputKey, InputMap, InputState};
use nova_scripting::InputSnapshot;
use std::sync::Arc;

#[derive(Default, Resource)]
pub struct GameInputMap(pub InputMap);

#[derive(Default, Resource)]
pub struct GameInput(pub Arc<ActionFrame>);

#[derive(Clone, Default)]
pub struct ActionFrame(InputState);

impl InputSnapshot for ActionFrame {
    fn pressed(&self, action: &str) -> bool {
        self.0.pressed(action)
    }

    fn just_pressed(&self, action: &str) -> bool {
        self.0.just_pressed(action)
    }

    fn axis(&self, negative: &str, positive: &str) -> f64 {
        self.0.axis(negative, positive)
    }
}

pub fn sample_keyboard(
    keyboard: Res<ButtonInput<KeyCode>>,
    map: Res<GameInputMap>,
    mut input: ResMut<GameInput>,
) {
    Arc::make_mut(&mut input.0)
        .0
        .advance(map.0.pressed_actions(|key| keyboard.pressed(key_code(key))));
}

pub(crate) fn key_code(key: InputKey) -> KeyCode {
    macro_rules! map_keys {
        ($($key:ident),+ $(,)?) => {
            match key {
                $(InputKey::$key => KeyCode::$key,)+
            }
        };
    }
    map_keys!(
        ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Space, Enter, KeyA, KeyB, KeyC, KeyD, KeyE,
        KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT,
        KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    )
}
