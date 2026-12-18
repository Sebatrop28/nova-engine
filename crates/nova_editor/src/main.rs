use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use nova_core::Project;

#[derive(Resource)]
struct OpenProject(Project);

fn main() -> AppExit {
    App::new()
        .insert_resource(OpenProject(Project::new("Untitled Project")))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "NOVA Editor".into(),
                resolution: (1200, 760).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Camera2d);
        })
        .add_systems(EguiPrimaryContextPass, editor_ui)
        .run()
}

fn editor_ui(
    mut contexts: EguiContexts,
    project: Res<OpenProject>,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let ctx = contexts.ctx_mut()?;

    egui::TopBottomPanel::top("menu").show(ctx, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Quit").clicked() {
                    exit.write(AppExit::Success);
                    ui.close();
                }
            });
            ui.separator();
            ui.strong("NOVA Editor");
            ui.label(&project.0.name);
        });
    });

    egui::TopBottomPanel::bottom("console")
        .default_height(120.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.heading("Console");
            ui.weak("Placeholder · Log capture is not connected.");
        });

    egui::SidePanel::left("hierarchy")
        .default_width(220.0)
        .show(ctx, |ui| {
            ui.heading("Hierarchy");
            ui.weak("Placeholder · Scene editing is not available.");
        });

    egui::SidePanel::right("inspector")
        .default_width(240.0)
        .show(ctx, |ui| {
            ui.heading("Inspector");
            ui.weak("Placeholder · Component editing is not available.");
        });

    egui::CentralPanel::default().show(ctx, |ui| {
        ui.heading("Scene Viewport");
        ui.weak("Placeholder · No scene rendering yet.");
    });

    Ok(())
}
