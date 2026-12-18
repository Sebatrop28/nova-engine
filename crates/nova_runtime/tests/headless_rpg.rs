use nova_core::{InputState, Scene};
use nova_runtime::rpg::{
    Battle, BattleAction, BattleError, BattleOutcome, Dialogue, DialogueChoice, DialogueEvent,
    DialogueMessage, Enemy, MapTransfer, MapTransferQueue, PartyMember, QuestStatus, RpgState,
    SaveSlot, Variable,
};
use std::path::Path;

#[test]
fn tracks_global_switches_variables_and_quests() {
    let mut state = RpgState::default();
    assert!(!state.switch("gate_open"));
    state.switches.insert("gate_open".into(), true);
    state.switches.insert("torch_lit".into(), false);
    state
        .variables
        .insert("visits".into(), Variable::Integer(-2));
    state.variables.insert("rate".into(), Variable::Float(1.25));
    state
        .variables
        .insert("town".into(), Variable::Text("Nova".into()));
    state.quests.insert("delivery".into(), QuestStatus::Active);
    state
        .quests
        .insert("delivery".into(), QuestStatus::Completed);

    assert!(state.switch("gate_open"));
    assert!(!state.switch("torch_lit"));
    assert_eq!(state.variables["visits"], Variable::Integer(-2));
    assert_eq!(state.variables["rate"], Variable::Float(1.25));
    assert_eq!(state.variables["town"], Variable::Text("Nova".into()));
    assert_eq!(state.quests["delivery"], QuestStatus::Completed);
}

#[test]
fn updates_inventory_and_caps_party_healing() {
    let mut state = RpgState::default();
    state.party.gold = 12;
    state.party.inventory.add("potion", 3);
    assert!(state.party.inventory.remove("potion", 2));
    assert!(!state.party.inventory.remove("potion", 2));
    assert_eq!(state.party.inventory.count("potion"), 1);
    assert!(state.party.inventory.remove("potion", 1));
    assert_eq!(state.party.inventory.items().count(), 0);

    let mut member = PartyMember::new("Ada", 10, 4, 3);
    member.damage(7);
    assert!(member.spend_mp(3));
    assert!(!member.spend_mp(2));
    assert_eq!((member.hp(), member.mp()), (3, 1));
    member.heal(u32::MAX, u32::MAX);
    assert_eq!((member.hp(), member.mp()), (10, 4));
    state.party.members.push(member);
    assert_eq!(state.party.members[0].name, "Ada");
    assert_eq!(state.party.gold, 12);
}

fn line(text: &str) -> DialogueMessage {
    DialogueMessage {
        speaker: "Guard".into(),
        text: text.into(),
        choices: vec![],
    }
}

#[test]
fn dialogue_branches_then_resumes_and_ignores_held_confirm() {
    let mut dialogue = Dialogue::default();
    let mut question = line("Where to?");
    question.choices = [("east", "Follow the river"), ("west", "Follow the road")]
        .into_iter()
        .map(|(id, branch)| DialogueChoice {
            id: id.into(),
            label: id.into(),
            branch: vec![line(branch)],
        })
        .collect();
    dialogue.enqueue([line("Hello"), question, line("Good luck")]);

    let mut input = InputState::default();
    let mut frame = |actions: &[&str]| {
        input.advance(actions.iter().copied());
        dialogue.input(
            input.just_pressed("move_up"),
            input.just_pressed("move_down"),
            input.just_pressed("action"),
        )
    };
    assert_eq!(frame(&["action"]), Some(DialogueEvent::Advanced));
    assert_eq!(frame(&["action"]), None);
    assert_eq!(frame(&["move_up"]), None);
    assert_eq!(
        frame(&["action"]),
        Some(DialogueEvent::Chosen("west".into()))
    );
    assert_eq!(
        (
            dialogue.current().unwrap().speaker.as_str(),
            dialogue.current().unwrap().text.as_str()
        ),
        ("Guard", "Follow the road")
    );
    assert_eq!(
        dialogue.input(false, false, true),
        Some(DialogueEvent::Advanced)
    );
    assert_eq!(dialogue.current().unwrap().text, "Good luck");
    assert_eq!(
        dialogue.input(false, false, true),
        Some(DialogueEvent::Advanced)
    );
    assert_eq!(dialogue.input(false, false, true), None);
}

#[test]
fn loads_queued_ron_destinations_and_places_destination_player() {
    let mut gate = Scene::new("Gate");
    let parent = gate.spawn("Terrain", None).unwrap();
    gate.transform_mut(parent).unwrap().translation = [2.0, 3.0];
    gate.transform_mut(parent).unwrap().scale = [2.0, 4.0];
    let player = gate.spawn("Player", Some(parent)).unwrap();
    let mut cellar = Scene::new("Cellar");
    let other_player = cellar.spawn("Player", None).unwrap();
    let mut requests = MapTransferQueue::default();
    requests.enqueue(MapTransfer {
        scene: "gate.ron".into(),
        player,
        position: [10.0, 15.0],
    });
    requests.enqueue(MapTransfer {
        scene: "cellar.ron".into(),
        player: other_player,
        position: [-5.0, 7.0],
    });
    let read = |path: &Path| match path.to_str().unwrap() {
        "gate.ron" => Ok(gate.to_ron().unwrap()),
        "cellar.ron" => Ok(cellar.to_ron().unwrap()),
        _ => Err("unexpected path".into()),
    };
    let first = requests.pop_next().unwrap();
    let loaded = first.load(read).unwrap();
    assert_eq!(loaded.name, "Gate");
    assert_eq!(
        loaded.entity(player).unwrap().transform.translation,
        [4.0, 3.0]
    );
    let loaded = requests.pop_next().unwrap().load(read).unwrap();
    assert_eq!(loaded.name, "Cellar");
    assert_eq!(
        loaded.entity(other_player).unwrap().transform.translation,
        [-5.0, 7.0]
    );
    assert!(requests.pop_next().is_none());
    assert!(first.load(|_| Ok(cellar.to_ron().unwrap())).is_err());
    gate.transform_mut(parent).unwrap().scale = [0.0, 4.0];
    assert!(first.load(|_| Ok(gate.to_ron().unwrap())).is_err());
}

#[test]
fn battle_resolves_party_actions_and_defended_enemy_turns() {
    let mut state = RpgState::default();
    let party = &mut state.party;
    party.members = vec![
        PartyMember::new("Ada", 12, 2, 3),
        PartyMember::new("Ben", 11, 0, 4),
    ];
    party.inventory.add("potion", 1);
    let mut battle = Battle::new(
        party,
        vec![Enemy {
            name: "Slime".into(),
            hp: 9,
            attack: 5,
        }],
    );
    assert_eq!(battle.actor(), Some(0));
    assert_eq!(
        battle.act(
            party,
            BattleAction::Skill {
                enemy: 0,
                mp_cost: 3,
                damage: 9
            }
        ),
        Err(BattleError::InsufficientMp)
    );
    assert_eq!(battle.enemies()[0].hp, 9);
    assert_eq!(
        battle.act(party, BattleAction::Defend),
        Ok(BattleOutcome::InProgress)
    );
    assert_eq!(battle.actor(), Some(1));
    assert_eq!(
        battle.act(party, BattleAction::Attack { enemy: 0 }),
        Ok(BattleOutcome::InProgress)
    );
    assert_eq!(battle.enemies()[0].hp, 5);
    assert_eq!(party.members[0].hp(), 9);
    assert_eq!(battle.actor(), Some(0));
    assert_eq!(
        battle.act(
            party,
            BattleAction::Item {
                item: "potion".into(),
                member: 0,
                hp: 5,
                mp: 0
            }
        ),
        Ok(BattleOutcome::InProgress)
    );
    assert_eq!(party.inventory.count("potion"), 0);
    assert_eq!(party.members[0].hp(), 12);
    assert_eq!(
        battle.act(party, BattleAction::Attack { enemy: 0 }),
        Ok(BattleOutcome::InProgress)
    );
    assert_eq!(party.members[0].hp(), 7);
    assert_eq!(
        battle.act(
            party,
            BattleAction::Skill {
                enemy: 0,
                mp_cost: 2,
                damage: 1
            }
        ),
        Ok(BattleOutcome::Victory)
    );
    assert_eq!(party.members[0].mp(), 0);
    assert_eq!(battle.actor(), None);
    assert_eq!(
        battle.act(party, BattleAction::Flee),
        Err(BattleError::Finished)
    );
}

#[test]
fn battle_can_end_in_defeat_or_flight() {
    let mut state = RpgState::default();
    let party = &mut state.party;
    party.members.push(PartyMember::new("Ada", 2, 0, 1));
    let enemies = vec![Enemy {
        name: "Slime".into(),
        hp: 5,
        attack: 2,
    }];
    let mut battle = Battle::new(party, enemies.clone());
    assert_eq!(
        battle.act(party, BattleAction::Flee),
        Ok(BattleOutcome::Fled)
    );
    assert_eq!(party.members[0].hp(), 2);

    let mut battle = Battle::new(party, enemies);
    assert_eq!(
        battle.act(party, BattleAction::Attack { enemy: 0 }),
        Ok(BattleOutcome::Defeat)
    );
    assert_eq!(battle.actor(), None);
    assert_eq!(party.members[0].hp(), 0);
}

#[test]
fn save_slot_names_cannot_supply_path_components() {
    let slot = "004".parse::<SaveSlot>().unwrap();
    assert_eq!(slot.relative_path(), Path::new("saves").join("slot_4.ron"));
    for input in [
        "../4",
        "4/..",
        "..\\4",
        "/4",
        "C:\\4",
        "4.ron",
        "",
        "-1",
        "+4",
        "4294967296",
    ] {
        assert!(input.parse::<SaveSlot>().is_err(), "{input}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn saves_and_loads_rpg_progress_in_independent_slots() {
    let root = std::env::temp_dir().join(format!("nova-runtime-rpg-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut populated = RpgState::default();
    populated.switches.insert("gate_open".into(), true);
    populated
        .variables
        .insert("visits".into(), Variable::Integer(i64::MAX));
    populated
        .variables
        .insert("rate".into(), Variable::Float(0.125));
    populated
        .variables
        .insert("town".into(), Variable::Text("Nova".into()));
    populated
        .quests
        .insert("delivery".into(), QuestStatus::Completed);
    populated.party.gold = 42;
    populated.party.inventory.add("potion", 3);
    let mut member = PartyMember::new("Ada", 10, 4, 3);
    member.damage(1);
    member.spend_mp(2);
    populated.party.members.push(member);
    let first = SaveSlot(0);
    let second = SaveSlot(1);
    first.save(&root, &populated).unwrap();
    second.save(&root, &RpgState::default()).unwrap();
    assert!(root.join(first.relative_path()).is_file());
    assert_eq!(first.load(&root).unwrap(), populated);
    assert_eq!(second.load(&root).unwrap(), RpgState::default());
    first.save(&root, &RpgState::default()).unwrap();
    assert_eq!(first.load(&root).unwrap(), RpgState::default());
    #[cfg(unix)]
    {
        let outside = root.join("other.ron");
        std::fs::write(&outside, "not a save").unwrap();
        let third = SaveSlot(2);
        std::os::unix::fs::symlink(&outside, root.join(third.relative_path())).unwrap();
        assert_eq!(
            third.save(&root, &populated).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            third.load(&root).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(std::fs::read_to_string(outside).unwrap(), "not a save");
    }
    std::fs::remove_dir_all(root).unwrap();
}
