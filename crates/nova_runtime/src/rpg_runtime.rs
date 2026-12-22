use super::{
    mechanics::GameMechanics, scripting::GameScripts, spawn_scene, start_scripts, AudioAssets,
    GamePhysics, GameScene, SpriteTextures,
};
use bevy::prelude::*;
use nova_core::{EntityId, RpgDatabase, Scene};
use nova_runtime::rpg::PartyMember;
#[cfg(not(target_arch = "wasm32"))]
use nova_runtime::rpg::SaveSlot;
use nova_runtime::rpg::{
    Battle, BattleAction, BattleOutcome, Dialogue, DialogueChoice, DialogueEvent, DialogueMessage,
    Enemy, MapTransfer, MapTransferQueue, RpgState, Variable,
};
use nova_scripting::{InputSnapshot, RpgEventCommand};
use std::path::PathBuf;

#[derive(Component)]
pub(super) struct SceneOwned;

struct LoadedMap {
    scene: Scene,
    script_root: PathBuf,
    textures: SpriteTextures,
    audio: AudioAssets,
}

type LoadMap = dyn Fn(&MapTransfer) -> Result<LoadedMap, String> + Send + Sync;

#[derive(Resource)]
pub(super) struct MapLoader(Box<LoadMap>);

#[derive(Resource)]
pub(super) struct GameDatabase(RpgDatabase);

#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource)]
pub(super) struct SaveRoot(pub PathBuf);

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn load_database(root: &std::path::Path) -> Result<(GameDatabase, RpgState), String> {
    let path = root.join(nova_core::DATABASE_FILE_NAME);
    let database = match RpgDatabase::load(&path) {
        Ok(database) => database,
        Err(nova_core::DatabaseError::Io(error))
            if error.kind() == std::io::ErrorKind::NotFound =>
        {
            RpgDatabase::from_ron("(version: 1)").expect("valid empty database")
        }
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    Ok(database_state(database))
}

pub(super) fn database_state(database: RpgDatabase) -> (GameDatabase, RpgState) {
    let mut state = RpgState::default();
    for switch in &database.switches {
        state.switches.insert(switch.name.clone(), switch.default);
    }
    for variable in &database.variables {
        state
            .variables
            .insert(variable.name.clone(), Variable::Integer(variable.default));
    }
    state
        .party
        .members
        .extend(database.actors.iter().map(|actor| {
            PartyMember::new(
                &actor.name,
                actor.stats.max_hp,
                actor.stats.max_mp,
                actor.stats.attack,
            )
        }));
    (GameDatabase(database), state)
}

pub(super) fn script_state(state: &RpgState) -> nova_scripting::RpgState {
    let mut result = nova_scripting::RpgState::default();
    for (name, &value) in &state.switches {
        let _ = result.set_switch(name, value);
    }
    for (name, value) in &state.variables {
        let value = match value {
            Variable::Integer(value) => *value as f64,
            Variable::Float(value) => *value,
            Variable::Text(_) => continue,
        };
        let _ = result.set_var(name, value);
    }
    result
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<RpgState>()
        .init_resource::<Dialogue>()
        .init_resource::<MapTransferQueue>()
        .add_message::<DialogueEvent>()
        .add_systems(Startup, apply_event_commands.after(start_scripts))
        .add_systems(FixedUpdate, apply_event_commands.after(super::step_physics))
        .add_systems(Update, apply_event_commands.after(super::update_scripts))
        .add_systems(Update, show_rpg_overlay.after(apply_event_commands))
        .add_systems(
            Update,
            (advance_battle, advance_dialogue, apply_map_transfer)
                .chain()
                .after(super::input::sample_keyboard)
                .before(super::update_scripts),
        );
}

#[derive(Component)]
struct RpgOverlay;

fn show_rpg_overlay(
    mut commands: Commands,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    camera: Query<(&GlobalTransform, &Projection), With<Camera2d>>,
    dialogue: Res<Dialogue>,
    battle: Option<Res<Battle>>,
    state: Res<RpgState>,
    mut overlay: Query<(Entity, &mut Text2d, &mut Transform), With<RpgOverlay>>,
) {
    let (Ok(window), Ok((camera, Projection::Orthographic(projection)))) =
        (window.single(), camera.single())
    else {
        return;
    };
    let mut text = String::new();
    if let Some(message) = dialogue.current() {
        if !message.speaker.is_empty() {
            text.push_str(&message.speaker);
            text.push('\n');
        }
        text.push_str(&message.text);
        for (index, choice) in message.choices.iter().enumerate() {
            text.push_str(if dialogue.selected_choice() == Some(index) {
                "\n> "
            } else {
                "\n  "
            });
            text.push_str(&choice.label);
        }
    } else if let Some(battle) = battle {
        use std::fmt::Write;
        match battle.outcome() {
            BattleOutcome::InProgress => {
                if let Some(member) = battle
                    .actor()
                    .and_then(|index| state.party.members.get(index))
                {
                    let _ = writeln!(
                        text,
                        "{} — HP {}/{}",
                        member.name,
                        member.hp(),
                        member.max_hp()
                    );
                }
                for enemy in battle.enemies().iter().filter(|enemy| enemy.hp > 0) {
                    let _ = writeln!(text, "{} — HP {}", enemy.name, enemy.hp);
                }
                text.push_str("Action: attack  ·  Down: defend  ·  Up: flee");
            }
            BattleOutcome::Victory => text.push_str("Victory"),
            BattleOutcome::Defeat => text.push_str("Defeat"),
            BattleOutcome::Fled => text.push_str("Fled"),
        }
    }
    if text.is_empty() {
        if let Ok((entity, _, _)) = overlay.single() {
            commands.entity(entity).despawn();
        }
        return;
    }
    let scale = projection.scale;
    let position = camera.translation().truncate()
        + Vec2::new(20.0 - window.width() * 0.5, 20.0 - window.height() * 0.5) * scale;
    let transform =
        Transform::from_translation(position.extend(100.0)).with_scale(Vec3::splat(scale));
    if let Ok((_, mut label, mut current_transform)) = overlay.single_mut() {
        if label.0 != text {
            label.0 = text;
        }
        *current_transform = transform;
    } else {
        commands.spawn((
            RpgOverlay,
            Text2d::new(text),
            TextFont::from_font_size(22.0),
            bevy::sprite::Anchor::BOTTOM_LEFT,
            transform,
        ));
    }
}

use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_RPG_COMMAND_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) fn next_rpg_command_seq() -> u64 {
    NEXT_RPG_COMMAND_SEQ.fetch_add(1, Ordering::Relaxed)
}

fn apply_event_commands(world: &mut World) {
    let mut commands: Vec<(u64, Option<EntityId>, String, RpgEventCommand)> = world
        .non_send_resource_mut::<GameScripts>()
        .drain_rpg_commands()
        .into_iter()
        .map(|(seq, sender, command)| (seq, Some(sender), format!("entity {sender}"), command))
        .collect();
    commands.extend(
        world
            .non_send_resource_mut::<GameMechanics>()
            .drain_rpg_commands(),
    );
    commands.sort_by_key(|(seq, _, _, _)| *seq);
    for (_, sender, label, command) in commands {
        if let Err(error) = apply_event(world, sender, command) {
            warn!("RPG event on {label}: {error}");
        }
    }
    let state = script_state(world.resource::<RpgState>());
    world
        .non_send_resource_mut::<GameScripts>()
        .sync_rpg_state(state.clone());
    world
        .non_send_resource_mut::<GameMechanics>()
        .sync_rpg_state(state);
}

fn apply_event(
    world: &mut World,
    sender: Option<EntityId>,
    command: RpgEventCommand,
) -> Result<(), String> {
    match command {
        RpgEventCommand::ShowDialogue { speaker, text } => {
            world.resource_mut::<Dialogue>().enqueue([DialogueMessage {
                speaker,
                text,
                choices: Vec::new(),
            }]);
        }
        RpgEventCommand::ShowChoices { prompt, choices } => {
            let choices = choices
                .into_iter()
                .enumerate()
                .map(|(index, label)| DialogueChoice {
                    id: index.to_string(),
                    label,
                    branch: Vec::new(),
                })
                .collect();
            world.resource_mut::<Dialogue>().enqueue([DialogueMessage {
                speaker: String::new(),
                text: prompt,
                choices,
            }]);
        }
        RpgEventCommand::SetSwitch { name, value } => {
            world
                .resource_mut::<RpgState>()
                .switches
                .insert(name, value);
        }
        RpgEventCommand::SetVar { name, value } => {
            world
                .resource_mut::<RpgState>()
                .variables
                .insert(name, Variable::Float(value));
        }
        RpgEventCommand::GiveItem { item_id, qty } => {
            world
                .resource_mut::<RpgState>()
                .party
                .inventory
                .add(item_id, qty);
        }
        RpgEventCommand::RemoveItem { item_id, qty } => {
            if !world
                .resource_mut::<RpgState>()
                .party
                .inventory
                .remove(&item_id, qty)
            {
                return Err(format!("not enough of item {item_id:?}"));
            }
        }
        RpgEventCommand::HealParty { amount } => {
            for member in &mut world.resource_mut::<RpgState>().party.members {
                member.heal(amount as u32, 0);
            }
        }
        RpgEventCommand::TransferMap { scene_path, x, y } => {
            if !world.contains_resource::<MapLoader>() {
                return Err("map transfer is unavailable on this platform".into());
            }
            let entities = world.resource::<GameScene>().0.entities();
            let player = entities
                .iter()
                .find(|entity| entity.name == "Player")
                .map(|entity| entity.id())
                .or(sender)
                .or_else(|| entities.first().map(|entity| entity.id()))
                .ok_or_else(|| {
                    "map transfer requires at least one entity in the scene".to_owned()
                })?;
            let position = [x as f32, y as f32];
            if position.iter().any(|value| !value.is_finite()) {
                return Err("map transfer coordinates are out of range".into());
            }
            world
                .resource_mut::<MapTransferQueue>()
                .enqueue(MapTransfer {
                    scene: scene_path.into(),
                    player,
                    position,
                });
        }
        RpgEventCommand::StartBattle { troop_id } => {
            if world
                .get_resource::<Battle>()
                .is_some_and(|battle| battle.outcome() == BattleOutcome::InProgress)
            {
                return Err("a battle is already running".into());
            }
            let database = &world
                .get_resource::<GameDatabase>()
                .ok_or("no RPG database loaded")?
                .0;
            let troop = troop_id
                .parse::<u32>()
                .ok()
                .and_then(|id| database.enemy_troops.iter().find(|troop| troop.id == id))
                .ok_or_else(|| format!("unknown enemy troop {troop_id:?}"))?;
            let enemies = troop
                .members
                .iter()
                .map(|member| {
                    let enemy = database
                        .enemies
                        .iter()
                        .find(|enemy| enemy.id == member.enemy_id)
                        .expect("validated enemy troop");
                    Enemy {
                        name: enemy.name.clone(),
                        hp: enemy.stats.max_hp,
                        attack: enemy.stats.attack,
                    }
                })
                .collect();
            world.insert_resource(Battle::new(&world.resource::<RpgState>().party, enemies));
        }
        #[cfg(not(target_arch = "wasm32"))]
        RpgEventCommand::SaveGame { slot } => {
            let root = world
                .get_resource::<SaveRoot>()
                .ok_or("save directory unavailable")?;
            SaveSlot(slot)
                .save(&root.0, world.resource::<RpgState>())
                .map_err(|error| error.to_string())?;
        }
        #[cfg(not(target_arch = "wasm32"))]
        RpgEventCommand::LoadGame { slot } => {
            let root = world
                .get_resource::<SaveRoot>()
                .ok_or("save directory unavailable")?;
            let state = SaveSlot(slot)
                .load(&root.0)
                .map_err(|error| error.to_string())?;
            world.insert_resource(state);
            world.remove_resource::<Battle>();
        }
        #[cfg(target_arch = "wasm32")]
        RpgEventCommand::SaveGame { .. } | RpgEventCommand::LoadGame { .. } => {
            return Err("filesystem saves are unavailable in the browser".into());
        }
    }
    Ok(())
}

fn advance_battle(
    input: Res<super::input::GameInput>,
    dialogue: Res<Dialogue>,
    battle: Option<ResMut<Battle>>,
    mut state: ResMut<RpgState>,
) {
    let Some(mut battle) = battle else {
        return;
    };
    if dialogue.current().is_some() || battle.outcome() != BattleOutcome::InProgress {
        return;
    }
    let action = if input.0.just_pressed("action") {
        let Some(enemy) = battle.enemies().iter().position(|enemy| enemy.hp > 0) else {
            return;
        };
        BattleAction::Attack { enemy }
    } else if input.0.just_pressed("move_down") {
        BattleAction::Defend
    } else if input.0.just_pressed("move_up") {
        BattleAction::Flee
    } else {
        return;
    };
    if let Err(error) = battle.act(&mut state.party, action) {
        warn!("RPG battle action rejected: {error:?}");
    }
}
fn advance_dialogue(
    input: Res<super::input::GameInput>,
    mut dialogue: ResMut<Dialogue>,
    mut events: MessageWriter<DialogueEvent>,
) {
    if let Some(event) = dialogue.input(
        input.0.just_pressed("move_up"),
        input.0.just_pressed("move_down"),
        input.0.just_pressed("action"),
    ) {
        events.write(event);
    }
}

fn apply_map_transfer(world: &mut World) {
    if !world.contains_resource::<MapLoader>() {
        return;
    }
    let Some(request) = world.resource_mut::<MapTransferQueue>().pop_next() else {
        return;
    };
    let loaded = match (world.resource::<MapLoader>().0)(&request) {
        Ok(loaded) => loaded,
        Err(error) => {
            warn!(
                "Map transfer to {} failed: {error}",
                request.scene.display()
            );
            return;
        }
    };
    let mut roots = world.query_filtered::<Entity, (With<SceneOwned>, Without<ChildOf>)>();
    let roots: Vec<_> = roots.iter(world).collect();
    for root in roots {
        world.despawn(root);
    }
    world.insert_resource(GameScene(loaded.scene));
    world.insert_resource(GamePhysics::default());
    world.insert_resource(loaded.textures);
    world.insert_resource(loaded.audio);
    world.insert_non_send_resource(GameMechanics::new(loaded.script_root.clone()));
    world.insert_non_send_resource(GameScripts::new(loaded.script_root));
    world
        .run_system_cached(spawn_scene)
        .expect("runtime scene spawn systems have all required resources");
    world
        .run_system_cached(start_scripts)
        .expect("runtime scene script startup systems have all required resources");
    apply_event_commands(world);
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn native_map_loader(
    scene_root: PathBuf,
    asset_root: PathBuf,
    game_root: PathBuf,
) -> MapLoader {
    use std::{fs, path::Component};

    MapLoader(Box::new(move |request| {
        if !request
            .scene
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
            || request
                .scene
                .extension()
                .is_none_or(|extension| extension != "ron")
        {
            return Err("destination must be a relative .ron scene path".into());
        }
        let root = fs::canonicalize(&scene_root).map_err(|error| error.to_string())?;
        let path =
            fs::canonicalize(root.join(&request.scene)).map_err(|error| error.to_string())?;
        let directory = path.parent().ok_or("destination has no parent directory")?;
        let asset_prefix = directory
            .strip_prefix(root)
            .map_err(|_| "destination is outside the scene root")?;
        let scene = Scene::load(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let player = scene
            .entities()
            .iter()
            .find(|entity| entity.name == "Player")
            .map_or(request.player, |entity| entity.id());
        let mut scene = MapTransfer {
            player,
            ..request.clone()
        }
        .place_player(scene)?;
        super::load_project_tilemap(&mut scene, &game_root)?;
        super::validate_sprite_paths(&scene, |path| {
            nova_assets::resolve_legacy_texture_path(directory, path).is_ok()
        })?;
        let mut registry = None;
        let textures = SpriteTextures::resolve_with(
            &scene,
            |id, kind| super::imported_path(&mut registry, &asset_root, id, kind),
            |path| bevy::asset::AssetPath::from_path_buf(asset_prefix.join(path)),
        )?;
        let audio = AudioAssets::resolve(&scene, &asset_root)?;
        Ok(LoadedMap {
            scene,
            script_root: directory.to_path_buf(),
            textures,
            audio,
        })
    }))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn scripts_share_progression_and_apply_rpg_events_in_order() {
        use nova_core::Script;
        let root = std::env::temp_dir().join(format!("nova-script-events-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut db = RpgDatabase::starter_defaults();
        db.switches[0].name = "initial".into();
        db.switches[0].default = true;
        db.save(root.join(nova_core::DATABASE_FILE_NAME)).unwrap();
        let (database, mut state) = load_database(&root).unwrap();
        let member = &mut state.party.members[0];
        let max_hp = member.max_hp();
        member.damage(9);
        std::fs::write(
            root.join("first.rhai"),
            r#"
            const initial = get_switch("initial");
            fn on_start() {
                set_switch("gate", global::initial);
                set_var("score", 3);
                give_item("1", 4);
                remove_item("1", 1);
                heal_party(4);
                show_dialogue("Guide", "Hello");
                show_choices("Continue?", ["Yes", "No"]);
                start_battle("1");
                save_game(2);
                set_var("score", 10);
                load_game(2);
                start_battle("1");
            }
        "#,
        )
        .unwrap();
        std::fs::write(
            root.join("second.rhai"),
            r#"
            fn on_update(dt) {
                if get_switch("gate") && get_var("score") == 3.0 { set_switch("seen", true); }
            }
        "#,
        )
        .unwrap();
        let mut scene = Scene::new("Event test");
        for path in ["first.rhai", "second.rhai"] {
            let entity = scene.spawn(path, None).unwrap();
            *scene.script_mut(entity).unwrap() = Some(Script { path: path.into() });
        }
        let mut app = crate::headless_app_with_script_root(scene, root.clone());
        app.insert_resource(database)
            .insert_resource(state)
            .insert_resource(SaveRoot(root.clone()));
        app.update();
        let world = app.world_mut();
        assert!(world.non_send_resource::<GameScripts>().errors().is_empty());
        let state = world.resource::<RpgState>();
        assert!(state.switch("seen"));
        assert_eq!(state.party.inventory.count("1"), 3);
        assert_eq!(state.party.members[0].hp(), max_hp - 5);
        assert_eq!(state.variables["score"], Variable::Float(3.0));
        assert_eq!(
            world.resource::<Battle>().outcome(),
            BattleOutcome::InProgress
        );
        assert_eq!(
            world.resource::<Battle>().enemies()[0].name,
            db.enemies[0].name
        );
        let mut dialogue = world.resource_mut::<Dialogue>();
        assert_eq!(dialogue.current().unwrap().speaker, "Guide");
        assert_eq!(
            dialogue.input(false, false, true),
            Some(DialogueEvent::Advanced)
        );
        assert_eq!(dialogue.current().unwrap().text, "Continue?");
        assert_eq!(
            dialogue.input(false, true, true),
            Some(DialogueEvent::Chosen("1".into()))
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn swaps_the_active_scene_and_keeps_progress_on_a_headless_tick() {
        let scene_root =
            std::env::temp_dir().join(format!("nova-runtime-maps-{}", std::process::id()));
        std::fs::create_dir(&scene_root).unwrap();
        let mut origin = Scene::new("Origin");
        let root = origin.spawn("Old Root", None).unwrap();
        origin.spawn("Old Child", Some(root)).unwrap();
        let mut destination = Scene::new("Destination");
        let player = destination.spawn("Player", None).unwrap();
        destination
            .save(scene_root.join("destination.ron"))
            .unwrap();
        let mut app = crate::headless_app(origin);
        let tilemap = nova_core::Tilemap::new([16, 16], 2, 2);
        std::fs::write(scene_root.join("tilemap.ron"), tilemap.to_ron().unwrap()).unwrap();
        app.insert_resource(native_map_loader(
            scene_root.clone(),
            scene_root.clone(),
            scene_root.clone(),
        ));
        app.world_mut()
            .resource_mut::<RpgState>()
            .switches
            .insert("gate".into(), true);
        app.update();

        let mut queue = app.world_mut().resource_mut::<MapTransferQueue>();
        for path in ["missing.ron", "destination.ron"] {
            queue.enqueue(MapTransfer {
                scene: path.into(),
                player,
                position: [4.0, -3.0],
            });
        }
        app.update();
        assert_eq!(app.world().resource::<GameScene>().0.name, "Origin");
        app.update();
        assert_eq!(app.world().resource::<GameScene>().0.name, "Destination");
        assert_eq!(
            app.world().resource::<GameScene>().0.tilemap.as_ref(),
            Some(&tilemap)
        );
        assert!(app.world().resource::<RpgState>().switch("gate"));

        let world = app.world_mut();
        let mut entities = world.query_filtered::<(&Name, &Transform), With<SceneOwned>>();
        let (name, transform) = entities.single(world).unwrap();
        assert_eq!(name.as_str(), "Player");
        assert_eq!(transform.translation, Vec3::new(4.0, -3.0, 0.0));
        let mut cameras = world.query_filtered::<Entity, With<Camera2d>>();
        assert_eq!(cameras.iter(world).count(), 1);
        std::fs::remove_dir_all(scene_root).unwrap();
    }
}
