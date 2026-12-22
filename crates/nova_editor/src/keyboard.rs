use bevy::{
    input::keyboard::{Key, KeyboardFocusLost, KeyboardInput},
    prelude::*,
};
use bevy_egui::{
    helpers::{bevy_to_egui_key, bevy_to_egui_physical_key},
    input::{EguiContextMessageReader, EguiInputEvent},
    EguiClipboard, EguiContext, EguiContextSettings, EguiGlobalSettings, EguiInputSet,
};

pub(crate) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<EguiGlobalSettings>()
        .input_system_settings
        .run_write_keyboard_input_messages_system = false;
    app.add_systems(
        PreUpdate,
        write_keyboard_messages.in_set(EguiInputSet::ReadBevyMessages),
    );
}

#[derive(Default)]
struct KeyboardState {
    pressed: ButtonInput<KeyCode>,
    alt_graph: bool,
}

impl KeyboardState {
    fn update(&mut self, event: &KeyboardInput) {
        if event.state.is_pressed() {
            self.pressed.press(event.key_code);
        } else {
            self.pressed.release(event.key_code);
        }
        if event.logical_key == Key::AltGraph {
            self.alt_graph = event.state.is_pressed();
        }
    }

    fn modifiers(&self) -> egui::Modifiers {
        let ctrl = self
            .pressed
            .any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
        let alt = self
            .pressed
            .any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
        let mac_cmd = cfg!(target_os = "macos")
            && self
                .pressed
                .any_pressed([KeyCode::SuperLeft, KeyCode::SuperRight]);
        egui::Modifiers {
            alt: alt || self.alt_graph,
            ctrl,
            shift: self
                .pressed
                .any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
            mac_cmd,
            command: mac_cmd || (ctrl && !cfg!(target_os = "macos")),
        }
    }

    fn is_alt_gr(&self, modifiers: egui::Modifiers) -> bool {
        self.alt_graph || (!cfg!(target_os = "macos") && modifiers.ctrl && modifiers.alt)
    }
}

fn write_keyboard_messages(
    mut state: Local<KeyboardState>,
    mut focus_lost: MessageReader<KeyboardFocusLost>,
    mut clipboard: ResMut<EguiClipboard>,
    mut keyboard: EguiContextMessageReader<KeyboardInput>,
    mut egui_events: MessageWriter<EguiInputEvent>,
    contexts: Query<&EguiContextSettings, With<EguiContext>>,
) {
    if focus_lost.read().last().is_some() {
        *state = KeyboardState::default();
    }
    // bevy_egui 0.38 uses the final modifier state for the entire input batch.
    for (event, context) in keyboard.read_with_non_window_focused(|event| event.window) {
        state.update(event);
        if !contexts.get(context).is_ok_and(|settings| {
            settings
                .input_system_settings
                .run_write_keyboard_input_messages_system
        }) {
            continue;
        }
        let mut emit = |event| {
            egui_events.write(EguiInputEvent { context, event });
        };
        let modifiers = state.modifiers();
        let alt_gr = state.is_alt_gr(modifiers);
        let pressed = event.state.is_pressed();
        if pressed && ((!modifiers.ctrl && !modifiers.mac_cmd) || alt_gr) {
            match &event.logical_key {
                Key::Character(text) if !text.chars().any(char::is_control) => {
                    emit(egui::Event::Text(text.to_string()));
                }
                Key::Space => emit(egui::Event::Text(" ".into())),
                _ => {}
            }
        }
        let physical_key = bevy_to_egui_physical_key(&event.key_code);
        let Some(key) = bevy_to_egui_key(&event.logical_key).or(physical_key) else {
            continue;
        };
        emit(egui::Event::Key {
            key,
            physical_key,
            pressed,
            repeat: event.repeat,
            modifiers,
        });
        if pressed && modifiers.command && !alt_gr {
            match key {
                egui::Key::C => emit(egui::Event::Copy),
                egui::Key::X => emit(egui::Event::Cut),
                egui::Key::V => {
                    if let Some(text) = clipboard.get_text() {
                        emit(egui::Event::Paste(text));
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::ButtonState;
    use bevy_egui::input::WindowToEguiContextMap;

    #[test]
    fn batched_shortcuts_preserve_text_only_outside_the_shortcut() {
        let mut app = App::new();
        app.init_resource::<EguiGlobalSettings>()
            .init_resource::<EguiClipboard>()
            .init_resource::<WindowToEguiContextMap>()
            .add_message::<KeyboardInput>()
            .add_message::<KeyboardFocusLost>()
            .add_message::<EguiInputEvent>()
            .add_plugins(install);
        let window = app.world_mut().spawn_empty().id();
        let context = app.world_mut().spawn(EguiContext::default()).id();
        app.world_mut()
            .resource_mut::<WindowToEguiContextMap>()
            .window_to_contexts
            .entry(window)
            .or_default()
            .insert(context);
        let (command, command_code) = if cfg!(target_os = "macos") {
            (Key::Super, KeyCode::SuperLeft)
        } else {
            (Key::Control, KeyCode::ControlLeft)
        };
        for (logical_key, key_code, state) in [
            (command.clone(), command_code, ButtonState::Pressed),
            (
                Key::Character("a".into()),
                KeyCode::KeyA,
                ButtonState::Pressed,
            ),
            (
                Key::Character("c".into()),
                KeyCode::KeyC,
                ButtonState::Pressed,
            ),
            (
                Key::Character("v".into()),
                KeyCode::KeyV,
                ButtonState::Pressed,
            ),
            (command, command_code, ButtonState::Released),
            (
                Key::Character("t".into()),
                KeyCode::KeyT,
                ButtonState::Pressed,
            ),
            (Key::AltGraph, KeyCode::AltRight, ButtonState::Pressed),
            (
                Key::Character("@".into()),
                KeyCode::KeyQ,
                ButtonState::Pressed,
            ),
        ] {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key,
                state,
                text: None,
                repeat: false,
                window,
            });
        }
        app.update();
        let events: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<EguiInputEvent>>()
            .drain()
            .map(|message| message.event)
            .collect();
        assert!(events.iter().any(|event| matches!(
            event,
            egui::Event::Key { key: egui::Key::A, modifiers, .. } if modifiers.command
        )));
        assert!(events.contains(&egui::Event::Copy));
        let text: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, ["t", "@"]);
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn ctrl_with_either_alt_key_is_alt_gr() {
        let window = Entity::PLACEHOLDER;
        for alt in [KeyCode::AltLeft, KeyCode::AltRight] {
            let mut state = KeyboardState::default();
            for (key_code, logical_key) in [(KeyCode::ControlLeft, Key::Control), (alt, Key::Alt)] {
                state.update(&KeyboardInput {
                    key_code,
                    logical_key,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window,
                });
            }
            assert!(state.is_alt_gr(state.modifiers()));
        }
    }
}
