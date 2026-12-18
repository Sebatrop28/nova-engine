use bevy::prelude::*;
use nova_core::Project;

#[derive(Resource)]
struct GameProject(Project);

fn main() -> AppExit {
    let project = Project::new("NOVA Runtime");
    let headless = std::env::args_os().any(|arg| arg == "--headless");

    if headless {
        headless_app(project).update();
        AppExit::Success
    } else {
        let title = project.name.clone();
        runtime_app(project)
            .add_plugins(DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window { title, ..default() }),
                ..default()
            }))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn(Camera2d);
            })
            .run()
    }
}

fn runtime_app(project: Project) -> App {
    let mut app = App::new();
    app.insert_resource(GameProject(project));
    app.add_systems(Startup, |project: Res<GameProject>| {
        info!("Starting project: {}", project.0.name);
    });
    app
}

fn headless_app(project: Project) -> App {
    let mut app = runtime_app(project);
    app.add_plugins(MinimalPlugins);
    app
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_runtime_updates_without_a_window_plugin() {
        let mut app = headless_app(Project::new("Headless test"));
        app.update();
        assert!(!app.is_plugin_added::<WindowPlugin>());
        assert_eq!(
            app.world().resource::<GameProject>().0.name,
            "Headless test"
        );
    }
}
