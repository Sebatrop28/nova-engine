mod console;
mod layout;

use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use egui::{Button, Key, KeyboardShortcut, Modifiers};
use egui_dock::{DockArea, Style, TabViewer};
use nova_core::Project;
use nova_editor::command::CommandStack;

use console::{Console, LogBuffer};
use layout::{EditorLayout, Panel};

const HISTORY_LIMIT: usize = 128;
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL, Key::Z);
const REDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL, Key::Y);
const REDO_ALT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Z);

#[derive(Resource)]
struct OpenProject(Project);

#[derive(Resource)]
struct CommandHistory(CommandStack<Project>);

fn main() -> AppExit {
    App::new()
        .insert_resource(OpenProject(Project::new("Untitled Project")))
        .insert_resource(CommandHistory(CommandStack::new(HISTORY_LIMIT)))
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "NOVA Editor".into(),
                        resolution: (1200, 760).into(),
                        ..default()
                    }),
                    ..default()
                })
                .set(LogPlugin {
                    custom_layer: console::log_layer,
                    ..default()
                }),
        )
        .insert_resource(EditorLayout::load())
        .add_plugins(EguiPlugin::default())
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Camera2d);
            info!("NOVA Editor started");
        })
        .add_systems(EguiPrimaryContextPass, editor_ui)
        .add_systems(Last, layout::save_on_exit)
        .run()
}

fn editor_ui(
    mut contexts: EguiContexts,
    mut project: ResMut<OpenProject>,
    mut history: ResMut<CommandHistory>,
    mut layout: ResMut<EditorLayout>,
    logs: Res<LogBuffer>,
    mut console: Local<Console>,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    handle_shortcuts(ctx, &mut history.0, &mut project.0);

    egui::TopBottomPanel::top("menu").show(ctx, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Quit").clicked() {
                    exit.write(AppExit::Success);
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| edit_menu(ui, &mut history.0, &mut project.0));
            ui.menu_button("View", |ui| {
                if ui.button("Reset Layout").clicked() {
                    layout.reset();
                    ui.close();
                }
            });
            ui.separator();
            ui.strong("NOVA Editor");
            ui.label(&project.0.name);
        });
    });

    DockArea::new(&mut layout.dock)
        .style(Style::from_egui(&ctx.style()))
        .show_close_buttons(false)
        .show_leaf_close_all_buttons(false)
        .show(
            ctx,
            &mut Panels {
                console: &mut console,
                logs: &logs,
            },
        );

    Ok(())
}

fn handle_shortcuts(
    ctx: &egui::Context,
    history: &mut CommandStack<Project>,
    project: &mut Project,
) {
    let (redo, undo) = ctx.input_mut(|input| {
        let redo_alt = input.consume_shortcut(&REDO_ALT);
        let redo = input.consume_shortcut(&REDO);
        let undo = input.consume_shortcut(&UNDO);
        (redo || redo_alt, undo)
    });
    if redo {
        history.redo(project);
    } else if undo {
        history.undo(project);
    }
}

fn edit_menu(ui: &mut egui::Ui, history: &mut CommandStack<Project>, project: &mut Project) {
    let undo = Button::new("Undo").shortcut_text(ui.ctx().format_shortcut(&UNDO));
    if ui.add_enabled(history.can_undo(), undo).clicked() {
        history.undo(project);
        ui.close();
    }
    let redo = Button::new("Redo").shortcut_text(ui.ctx().format_shortcut(&REDO));
    if ui.add_enabled(history.can_redo(), redo).clicked() {
        history.redo(project);
        ui.close();
    }
}

struct Panels<'a> {
    console: &'a mut Console,
    logs: &'a LogBuffer,
}

impl TabViewer for Panels<'_> {
    type Tab = Panel;

    fn title(&mut self, tab: &mut Panel) -> egui::WidgetText {
        match tab {
            Panel::Hierarchy => "Hierarchy",
            Panel::Inspector => "Inspector",
            Panel::Viewport => "Scene Viewport",
            Panel::Console => "Console",
        }
        .into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Panel) {
        if *tab == Panel::Console {
            self.console.show(ui, self.logs);
        } else {
            ui.weak(match tab {
                Panel::Hierarchy => "Placeholder · Scene editing is not available.",
                Panel::Inspector => "Placeholder · Component editing is not available.",
                Panel::Viewport => "Placeholder · No scene rendering yet.",
                Panel::Console => unreachable!(),
            });
        }
    }

    fn is_closeable(&self, _: &Panel) -> bool {
        false
    }

    fn scroll_bars(&self, tab: &Panel) -> [bool; 2] {
        [*tab != Panel::Console; 2]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_editor::command::Command;

    struct AppendToName(char);

    impl Command<Project> for AppendToName {
        fn execute(&mut self, project: &mut Project) {
            project.name.push(self.0);
        }

        fn undo(&mut self, project: &mut Project) {
            assert_eq!(project.name.pop(), Some(self.0));
        }
    }

    #[test]
    fn keyboard_shortcuts_apply_undo_and_both_redo_bindings() {
        let ctx = egui::Context::default();
        let mut history = CommandStack::new(HISTORY_LIMIT);
        let mut project = Project::new("Test");
        history.execute(AppendToName('!'), &mut project);

        for (shortcut, name) in [
            (UNDO, "Test"),
            (REDO, "Test!"),
            (UNDO, "Test"),
            (REDO_ALT, "Test!"),
        ] {
            let modifiers = shortcut.modifiers.plus(Modifiers::COMMAND);
            let input = egui::RawInput {
                modifiers,
                events: vec![egui::Event::Key {
                    key: shortcut.logical_key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..default()
            };
            let _ = ctx.run(input, |ctx| {
                handle_shortcuts(ctx, &mut history, &mut project)
            });
            assert_eq!(project.name, name);
        }
    }
}
