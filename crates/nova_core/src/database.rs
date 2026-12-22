use nova_assets::AssetId;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs, io,
    path::Path,
};

pub const DATABASE_VERSION: u32 = 1;
pub const DATABASE_FILE_NAME: &str = "database.ron";
pub const SAVE_SLOT_VERSION: u32 = 1;
pub type RpgId = u32;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Stats {
    pub max_hp: u32,
    pub max_mp: u32,
    pub attack: u32,
    pub defense: u32,
    pub magic_attack: u32,
    pub magic_defense: u32,
    pub agility: u32,
    pub luck: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum EquipmentRef {
    Weapon(RpgId),
    Armor(RpgId),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Actor {
    pub id: RpgId,
    pub name: String,
    pub class_id: RpgId,
    pub starting_level: u32,
    pub stats: Stats,
    #[serde(default)]
    pub starting_equipment: Vec<EquipmentRef>,
    #[serde(default)]
    pub starting_skills: Vec<RpgId>,
    #[serde(default)]
    pub portrait: Option<AssetId>,
    #[serde(default)]
    pub sprite: Option<AssetId>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Class {
    pub id: RpgId,
    pub name: String,
    pub stat_growth: Stats,
    /// Skills learned at each level.
    #[serde(default)]
    pub learn_skills: BTreeMap<u32, Vec<RpgId>>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TargetScope {
    User,
    OneAlly,
    AllAllies,
    OneEnemy,
    AllEnemies,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Skill {
    pub id: RpgId,
    pub name: String,
    pub mp_cost: u32,
    pub tp_cost: u32,
    pub target: TargetScope,
    /// An unevaluated expression for the eventual battle system.
    pub formula: String,
    #[serde(default)]
    pub animation: Option<AssetId>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ItemEffect {
    RestoreHp(u32),
    RestoreMp(u32),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Item {
    pub id: RpgId,
    pub name: String,
    pub price: u32,
    pub consumable: bool,
    #[serde(default)]
    pub effect: Option<ItemEffect>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Weapon {
    pub id: RpgId,
    pub name: String,
    pub price: u32,
    pub bonuses: Stats,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Armor {
    pub id: RpgId,
    pub name: String,
    pub price: u32,
    pub bonuses: Stats,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Enemy {
    pub id: RpgId,
    pub name: String,
    pub stats: Stats,
    #[serde(default)]
    pub skills: Vec<RpgId>,
    #[serde(default)]
    pub sprite: Option<AssetId>,
    pub experience: u32,
    pub gold: u32,
    #[serde(default)]
    pub item_drops: BTreeMap<RpgId, u32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TroopMember {
    pub enemy_id: RpgId,
    pub position: [i32; 2],
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EnemyTroop {
    pub id: RpgId,
    pub name: String,
    pub members: Vec<TroopMember>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum QuestObjective {
    DefeatEnemy { enemy_id: RpgId, count: u32 },
    CollectItem { item_id: RpgId, count: u32 },
    SetSwitch { switch_id: RpgId, value: bool },
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct QuestReward {
    pub experience: u32,
    pub gold: u32,
    pub items: BTreeMap<RpgId, u32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Quest {
    pub id: RpgId,
    pub name: String,
    pub description: String,
    pub objectives: Vec<QuestObjective>,
    #[serde(default)]
    pub reward: QuestReward,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SwitchDef {
    pub id: RpgId,
    pub name: String,
    #[serde(default)]
    pub default: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct VariableDef {
    pub id: RpgId,
    pub name: String,
    #[serde(default)]
    pub default: i64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum QuestStatus {
    Active,
    Completed,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DialogueCondition {
    SwitchEquals {
        switch_id: RpgId,
        value: bool,
    },
    VariableAtLeast {
        variable_id: RpgId,
        value: i64,
    },
    QuestIs {
        quest_id: RpgId,
        status: QuestStatus,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DialogueAction {
    SetSwitch {
        switch_id: RpgId,
        value: bool,
    },
    SetVariable {
        variable_id: RpgId,
        value: i64,
    },
    SetQuestStatus {
        quest_id: RpgId,
        status: QuestStatus,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DialogueChoice {
    pub text: String,
    /// Absent when choosing this option ends the conversation.
    #[serde(default)]
    pub target_node_id: Option<RpgId>,
    /// All conditions must be met to offer this choice.
    #[serde(default)]
    pub conditions: Vec<DialogueCondition>,
    #[serde(default)]
    pub actions: Vec<DialogueAction>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DialogueNode {
    pub id: RpgId,
    pub speaker: String,
    #[serde(default)]
    pub portrait: Option<AssetId>,
    pub text: String,
    #[serde(default)]
    pub choices: Vec<DialogueChoice>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DialogueTree {
    pub id: RpgId,
    pub name: String,
    pub start_node_id: RpgId,
    pub nodes: Vec<DialogueNode>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RpgDatabase {
    pub version: u32,
    #[serde(default)]
    pub actors: Vec<Actor>,
    #[serde(default)]
    pub classes: Vec<Class>,
    #[serde(default)]
    pub skills: Vec<Skill>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub weapons: Vec<Weapon>,
    #[serde(default)]
    pub armor: Vec<Armor>,
    #[serde(default)]
    pub enemies: Vec<Enemy>,
    #[serde(default)]
    pub enemy_troops: Vec<EnemyTroop>,
    #[serde(default)]
    pub quests: Vec<Quest>,
    #[serde(default)]
    pub dialogue_trees: Vec<DialogueTree>,
    #[serde(default)]
    pub switches: Vec<SwitchDef>,
    #[serde(default)]
    pub variables: Vec<VariableDef>,
}

impl Default for RpgDatabase {
    fn default() -> Self {
        Self::starter_defaults()
    }
}

impl RpgDatabase {
    pub fn starter_defaults() -> Self {
        Self {
            version: DATABASE_VERSION,
            actors: vec![Actor {
                id: 1,
                name: "Avery".into(),
                class_id: 1,
                starting_level: 1,
                stats: Stats {
                    max_hp: 30,
                    max_mp: 10,
                    attack: 8,
                    defense: 5,
                    magic_attack: 4,
                    magic_defense: 4,
                    agility: 5,
                    luck: 3,
                },
                starting_equipment: vec![EquipmentRef::Weapon(1), EquipmentRef::Armor(1)],
                starting_skills: vec![1],
                portrait: None,
                sprite: None,
            }],
            classes: vec![Class {
                id: 1,
                name: "Vanguard".into(),
                stat_growth: Stats {
                    max_hp: 5,
                    max_mp: 2,
                    attack: 2,
                    defense: 1,
                    ..Stats::default()
                },
                learn_skills: BTreeMap::from([(3, vec![2])]),
            }],
            skills: vec![
                Skill {
                    id: 1,
                    name: "Strike".into(),
                    mp_cost: 0,
                    tp_cost: 0,
                    target: TargetScope::OneEnemy,
                    formula: "attacker.attack - target.defense".into(),
                    animation: None,
                },
                Skill {
                    id: 2,
                    name: "Power Strike".into(),
                    mp_cost: 3,
                    tp_cost: 5,
                    target: TargetScope::OneEnemy,
                    formula: "2 * attacker.attack - target.defense".into(),
                    animation: None,
                },
            ],
            items: vec![Item {
                id: 1,
                name: "Potion".into(),
                price: 20,
                consumable: true,
                effect: Some(ItemEffect::RestoreHp(15)),
            }],
            weapons: vec![Weapon {
                id: 1,
                name: "Training Sword".into(),
                price: 30,
                bonuses: Stats {
                    attack: 3,
                    ..Stats::default()
                },
            }],
            armor: vec![Armor {
                id: 1,
                name: "Padded Vest".into(),
                price: 25,
                bonuses: Stats {
                    defense: 2,
                    ..Stats::default()
                },
            }],
            enemies: vec![Enemy {
                id: 1,
                name: "Slime".into(),
                stats: Stats {
                    max_hp: 9,
                    attack: 3,
                    defense: 1,
                    agility: 2,
                    ..Stats::default()
                },
                skills: vec![1],
                sprite: None,
                experience: 5,
                gold: 2,
                item_drops: BTreeMap::new(),
            }],
            enemy_troops: vec![EnemyTroop {
                id: 1,
                name: "Slime Pair".into(),
                members: vec![
                    TroopMember {
                        enemy_id: 1,
                        position: [80, 40],
                    },
                    TroopMember {
                        enemy_id: 1,
                        position: [120, 60],
                    },
                ],
            }],
            quests: vec![Quest {
                id: 1,
                name: "Clear the Trail".into(),
                description: "Defeat the slimes blocking the road.".into(),
                objectives: vec![QuestObjective::DefeatEnemy {
                    enemy_id: 1,
                    count: 2,
                }],
                reward: QuestReward {
                    experience: 10,
                    gold: 15,
                    items: BTreeMap::from([(1, 1)]),
                },
            }],
            dialogue_trees: vec![DialogueTree {
                id: 1,
                name: "Trail Watch".into(),
                start_node_id: 1,
                nodes: vec![
                    DialogueNode {
                        id: 1,
                        speaker: "Trail Warden".into(),
                        portrait: None,
                        text: "Can you clear the slimes off the trail?".into(),
                        choices: vec![
                            DialogueChoice {
                                text: "I'll help.".into(),
                                target_node_id: Some(2),
                                conditions: vec![DialogueCondition::SwitchEquals {
                                    switch_id: 1,
                                    value: false,
                                }],
                                actions: vec![
                                    DialogueAction::SetQuestStatus {
                                        quest_id: 1,
                                        status: QuestStatus::Active,
                                    },
                                    DialogueAction::SetSwitch {
                                        switch_id: 1,
                                        value: true,
                                    },
                                    DialogueAction::SetVariable {
                                        variable_id: 1,
                                        value: 0,
                                    },
                                ],
                            },
                            DialogueChoice {
                                text: "Goodbye.".into(),
                                target_node_id: None,
                                conditions: Vec::new(),
                                actions: Vec::new(),
                            },
                        ],
                    },
                    DialogueNode {
                        id: 2,
                        speaker: "Trail Warden".into(),
                        portrait: None,
                        text: "Thank you. Watch your step!".into(),
                        choices: Vec::new(),
                    },
                ],
            }],
            switches: vec![SwitchDef {
                id: 1,
                name: "Trail Quest Accepted".into(),
                default: false,
            }],
            variables: vec![VariableDef {
                id: 1,
                name: "Slimes Defeated".into(),
                default: 0,
            }],
        }
    }

    pub fn from_ron(source: &str) -> Result<Self, DatabaseError> {
        let database = match decode(source, DATABASE_VERSION) {
            Ok(database) => database,
            Err(error @ DatabaseError::Decode(_)) => match ron::from_str(source) {
                Ok(legacy::SavedDatabase::V1(database)) => database.into_current(),
                Err(_) => return Err(error),
            },
            Err(error) => return Err(error),
        };
        database.validate()?;
        Ok(database)
    }

    pub fn to_ron(&self) -> Result<String, DatabaseError> {
        self.validate()?;
        encode(self)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, DatabaseError> {
        Self::from_ron(&fs::read_to_string(path).map_err(DatabaseError::Io)?)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), DatabaseError> {
        fs::write(path, self.to_ron()?).map_err(DatabaseError::Io)
    }

    pub fn validate(&self) -> Result<(), DatabaseError> {
        check_version(self.version, DATABASE_VERSION)?;
        index("actor", self.actors.iter().map(|entry| entry.id))?;
        let classes = index("class", self.classes.iter().map(|entry| entry.id))?;
        let skills = index("skill", self.skills.iter().map(|entry| entry.id))?;
        let items = index("item", self.items.iter().map(|entry| entry.id))?;
        let weapons = index("weapon", self.weapons.iter().map(|entry| entry.id))?;
        let armor = index("armor", self.armor.iter().map(|entry| entry.id))?;
        let enemies = index("enemy", self.enemies.iter().map(|entry| entry.id))?;
        index(
            "enemy troop",
            self.enemy_troops.iter().map(|entry| entry.id),
        )?;
        let quests = index("quest", self.quests.iter().map(|entry| entry.id))?;
        index(
            "dialogue tree",
            self.dialogue_trees.iter().map(|entry| entry.id),
        )?;
        let switches = index("switch", self.switches.iter().map(|entry| entry.id))?;
        let variables = index("variable", self.variables.iter().map(|entry| entry.id))?;

        for actor in &self.actors {
            let check = References::new("actor", actor.id);
            check.require("class", actor.class_id, &classes)?;
            for &id in &actor.starting_skills {
                check.require("skill", id, &skills)?;
            }
            for &equipment in &actor.starting_equipment {
                match equipment {
                    EquipmentRef::Weapon(id) => check.require("weapon", id, &weapons)?,
                    EquipmentRef::Armor(id) => check.require("armor", id, &armor)?,
                }
            }
            check.valid(
                actor.starting_level > 0 && actor.stats.max_hp > 0,
                "starting level and max HP must be positive",
            )?;
        }
        for class in &self.classes {
            let check = References::new("class", class.id);
            for (&level, ids) in &class.learn_skills {
                check.valid(level > 0, "skill learning level must be positive")?;
                for &id in ids {
                    check.require("skill", id, &skills)?;
                }
            }
        }
        for enemy in &self.enemies {
            let check = References::new("enemy", enemy.id);
            check.valid(enemy.stats.max_hp > 0, "max HP must be positive")?;
            for &id in &enemy.skills {
                check.require("skill", id, &skills)?;
            }
            for (&id, &count) in &enemy.item_drops {
                check.require("item", id, &items)?;
                check.valid(count > 0, "item drop count must be positive")?;
            }
        }
        for troop in &self.enemy_troops {
            let check = References::new("enemy troop", troop.id);
            check.valid(
                !troop.members.is_empty(),
                "troop must have at least one member",
            )?;
            for member in &troop.members {
                check.require("enemy", member.enemy_id, &enemies)?;
            }
        }
        for quest in &self.quests {
            let check = References::new("quest", quest.id);
            for objective in &quest.objectives {
                match *objective {
                    QuestObjective::DefeatEnemy { enemy_id, count } => {
                        check.require("enemy", enemy_id, &enemies)?;
                        check.valid(count > 0, "objective count must be positive")?;
                    }
                    QuestObjective::CollectItem { item_id, count } => {
                        check.require("item", item_id, &items)?;
                        check.valid(count > 0, "objective count must be positive")?;
                    }
                    QuestObjective::SetSwitch { switch_id, .. } => {
                        check.require("switch", switch_id, &switches)?
                    }
                }
            }
            for (&id, &count) in &quest.reward.items {
                check.require("item", id, &items)?;
                check.valid(count > 0, "reward count must be positive")?;
            }
        }
        for tree in &self.dialogue_trees {
            let check = References::new("dialogue tree", tree.id);
            let nodes = index("dialogue node", tree.nodes.iter().map(|node| node.id))?;
            check.require("dialogue node", tree.start_node_id, &nodes)?;
            for node in &tree.nodes {
                for choice in &node.choices {
                    if let Some(id) = choice.target_node_id {
                        check.require("dialogue node", id, &nodes)?;
                    }
                    for condition in &choice.conditions {
                        match *condition {
                            DialogueCondition::SwitchEquals { switch_id, .. } => {
                                check.require("switch", switch_id, &switches)?
                            }
                            DialogueCondition::VariableAtLeast { variable_id, .. } => {
                                check.require("variable", variable_id, &variables)?
                            }
                            DialogueCondition::QuestIs { quest_id, .. } => {
                                check.require("quest", quest_id, &quests)?
                            }
                        }
                    }
                    for action in &choice.actions {
                        match *action {
                            DialogueAction::SetSwitch { switch_id, .. } => {
                                check.require("switch", switch_id, &switches)?
                            }
                            DialogueAction::SetVariable { variable_id, .. } => {
                                check.require("variable", variable_id, &variables)?
                            }
                            DialogueAction::SetQuestStatus { quest_id, .. } => {
                                check.require("quest", quest_id, &quests)?
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

mod legacy {
    use super::*;

    #[derive(Deserialize)]
    pub(super) enum SavedDatabase {
        V1(Database),
    }

    #[derive(Deserialize)]
    pub(super) struct Database {
        actors: Vec<LegacyActor>,
        classes: Vec<LegacyClass>,
        skills: Vec<LegacySkill>,
        items: Vec<LegacyItem>,
        enemies: Vec<LegacyEnemy>,
        quests: Vec<LegacyQuest>,
        switches: Vec<InitialValue<bool>>,
        variables: Vec<InitialValue<i64>>,
        dialogues: Vec<LegacyDialogue>,
    }

    #[derive(Deserialize)]
    struct LegacyActor {
        id: RpgId,
        name: String,
        class_id: RpgId,
        level: u32,
        max_hp: u32,
        max_mp: u32,
        attack: u32,
        defense: u32,
        speed: u32,
    }

    #[derive(Deserialize)]
    struct LegacyClass {
        id: RpgId,
        name: String,
        hp_growth: u32,
        mp_growth: u32,
        attack_growth: u32,
        defense_growth: u32,
        speed_growth: u32,
    }

    #[derive(Deserialize)]
    struct LegacySkill {
        id: RpgId,
        name: String,
        mp_cost: u32,
        power: i32,
        target_scope: String,
    }

    #[derive(Deserialize)]
    struct LegacyItem {
        id: RpgId,
        name: String,
        category: String,
        price: u32,
        consumable: bool,
        effect_value: i32,
    }

    #[derive(Deserialize)]
    struct LegacyEnemy {
        id: RpgId,
        name: String,
        max_hp: u32,
        attack: u32,
        defense: u32,
        exp_reward: u32,
        gold_reward: u32,
    }

    #[derive(Deserialize)]
    struct LegacyQuest {
        id: RpgId,
        title: String,
        reward_gold: u32,
        reward_exp: u32,
        required_switch: Option<RpgId>,
        description: String,
    }

    #[derive(Deserialize)]
    struct InitialValue<T> {
        id: RpgId,
        name: String,
        initial_value: T,
    }

    #[derive(Deserialize)]
    struct LegacyDialogue {
        id: RpgId,
        speaker: String,
        lines: Vec<String>,
        choices: Vec<LegacyChoice>,
    }

    #[derive(Deserialize)]
    struct LegacyChoice {
        text: String,
        next_dialogue_id: Option<RpgId>,
    }

    impl Database {
        pub(super) fn into_current(self) -> RpgDatabase {
            let mut classes: Vec<_> = self
                .classes
                .into_iter()
                .map(|entry| Class {
                    id: entry.id,
                    name: entry.name,
                    stat_growth: Stats {
                        max_hp: entry.hp_growth,
                        max_mp: entry.mp_growth,
                        attack: entry.attack_growth,
                        defense: entry.defense_growth,
                        agility: entry.speed_growth,
                        ..Stats::default()
                    },
                    learn_skills: BTreeMap::new(),
                })
                .collect();
            let mut class_ids: BTreeSet<_> = classes.iter().map(|class| class.id).collect();
            let actors = self
                .actors
                .into_iter()
                .map(|entry| {
                    if class_ids.insert(entry.class_id) {
                        classes.push(Class {
                            id: entry.class_id,
                            name: format!("Class {}", entry.class_id),
                            stat_growth: Stats::default(),
                            learn_skills: BTreeMap::new(),
                        });
                    }
                    Actor {
                        id: entry.id,
                        name: entry.name,
                        class_id: entry.class_id,
                        starting_level: entry.level.max(1),
                        stats: Stats {
                            max_hp: entry.max_hp.max(1),
                            max_mp: entry.max_mp,
                            attack: entry.attack,
                            defense: entry.defense,
                            agility: entry.speed,
                            ..Stats::default()
                        },
                        starting_equipment: Vec::new(),
                        starting_skills: Vec::new(),
                        portrait: None,
                        sprite: None,
                    }
                })
                .collect();
            let switch_ids: BTreeSet<_> = self.switches.iter().map(|entry| entry.id).collect();
            RpgDatabase {
                version: DATABASE_VERSION,
                actors,
                classes,
                skills: self
                    .skills
                    .into_iter()
                    .map(|entry| Skill {
                        id: entry.id,
                        name: entry.name,
                        mp_cost: entry.mp_cost,
                        tp_cost: 0,
                        target: match entry.target_scope.to_ascii_lowercase().as_str() {
                            "user" | "self" => TargetScope::User,
                            "oneally" | "singleally" => TargetScope::OneAlly,
                            "allallies" => TargetScope::AllAllies,
                            "allenemies" => TargetScope::AllEnemies,
                            _ => TargetScope::OneEnemy,
                        },
                        formula: entry.power.to_string(),
                        animation: None,
                    })
                    .collect(),
                items: self
                    .items
                    .into_iter()
                    .map(|entry| Item {
                        id: entry.id,
                        name: entry.name,
                        price: entry.price,
                        consumable: entry.consumable,
                        effect: if entry.category.eq_ignore_ascii_case("Recovery") {
                            u32::try_from(entry.effect_value)
                                .ok()
                                .map(ItemEffect::RestoreHp)
                        } else {
                            None
                        },
                    })
                    .collect(),
                weapons: Vec::new(),
                armor: Vec::new(),
                enemies: self
                    .enemies
                    .into_iter()
                    .map(|entry| Enemy {
                        id: entry.id,
                        name: entry.name,
                        stats: Stats {
                            max_hp: entry.max_hp.max(1),
                            attack: entry.attack,
                            defense: entry.defense,
                            ..Stats::default()
                        },
                        experience: entry.exp_reward,
                        gold: entry.gold_reward,
                        skills: Vec::new(),
                        sprite: None,
                        item_drops: BTreeMap::new(),
                    })
                    .collect(),
                enemy_troops: Vec::new(),
                quests: self
                    .quests
                    .into_iter()
                    .map(|entry| Quest {
                        id: entry.id,
                        name: entry.title,
                        description: entry.description,
                        objectives: entry
                            .required_switch
                            .filter(|id| switch_ids.contains(id))
                            .map(|switch_id| QuestObjective::SetSwitch {
                                switch_id,
                                value: true,
                            })
                            .into_iter()
                            .collect(),
                        reward: QuestReward {
                            gold: entry.reward_gold,
                            experience: entry.reward_exp,
                            ..QuestReward::default()
                        },
                    })
                    .collect(),
                dialogue_trees: self
                    .dialogues
                    .into_iter()
                    .map(|entry| DialogueTree {
                        id: entry.id,
                        name: entry.speaker.clone(),
                        start_node_id: 1,
                        nodes: vec![DialogueNode {
                            id: 1,
                            speaker: entry.speaker,
                            portrait: None,
                            text: entry.lines.join("\n"),
                            choices: entry
                                .choices
                                .into_iter()
                                .map(|choice| DialogueChoice {
                                    text: choice.text,
                                    target_node_id: (choice.next_dialogue_id == Some(entry.id))
                                        .then_some(1),
                                    conditions: Vec::new(),
                                    actions: Vec::new(),
                                })
                                .collect(),
                        }],
                    })
                    .collect(),
                switches: self
                    .switches
                    .into_iter()
                    .map(|entry| SwitchDef {
                        id: entry.id,
                        name: entry.name,
                        default: entry.initial_value,
                    })
                    .collect(),
                variables: self
                    .variables
                    .into_iter()
                    .map(|entry| VariableDef {
                        id: entry.id,
                        name: entry.name,
                        default: entry.initial_value,
                    })
                    .collect(),
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SavedActor {
    pub level: u32,
    pub experience: u32,
    pub hp: u32,
    pub mp: u32,
    pub tp: u32,
    #[serde(default)]
    pub skills: Vec<RpgId>,
    #[serde(default)]
    pub equipment: Vec<EquipmentRef>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SaveLocation {
    pub scene: String,
    pub tile: [u32; 2],
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SaveSlotData {
    pub version: u32,
    #[serde(default)]
    pub location: Option<SaveLocation>,
    #[serde(default)]
    pub party: Vec<RpgId>,
    #[serde(default)]
    pub actors: BTreeMap<RpgId, SavedActor>,
    #[serde(default)]
    pub gold: u32,
    #[serde(default)]
    pub items: BTreeMap<RpgId, u32>,
    #[serde(default)]
    pub equipment: BTreeMap<EquipmentRef, u32>,
    #[serde(default)]
    pub switches: BTreeMap<RpgId, bool>,
    #[serde(default)]
    pub variables: BTreeMap<RpgId, i64>,
    #[serde(default)]
    pub quests: BTreeMap<RpgId, QuestStatus>,
}

impl Default for SaveSlotData {
    fn default() -> Self {
        Self {
            version: SAVE_SLOT_VERSION,
            location: None,
            party: Vec::new(),
            actors: BTreeMap::new(),
            gold: 0,
            items: BTreeMap::new(),
            equipment: BTreeMap::new(),
            switches: BTreeMap::new(),
            variables: BTreeMap::new(),
            quests: BTreeMap::new(),
        }
    }
}

impl SaveSlotData {
    pub fn from_ron(source: &str) -> Result<Self, DatabaseError> {
        let slot: Self = decode(source, SAVE_SLOT_VERSION)?;
        slot.validate()?;
        Ok(slot)
    }

    pub fn to_ron(&self) -> Result<String, DatabaseError> {
        self.validate()?;
        encode(self)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, DatabaseError> {
        Self::from_ron(&fs::read_to_string(path).map_err(DatabaseError::Io)?)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), DatabaseError> {
        fs::write(path, self.to_ron()?).map_err(DatabaseError::Io)
    }

    /// Validates the save's internal state without requiring a database or scene.
    pub fn validate(&self) -> Result<(), DatabaseError> {
        check_version(self.version, SAVE_SLOT_VERSION)?;
        index("party actor", self.party.iter().copied())?;
        for &id in &self.party {
            if !self.actors.contains_key(&id) {
                return Err(DatabaseError::MissingReference {
                    owner: "party actor",
                    owner_id: id,
                    target: "saved actor",
                    target_id: id,
                });
            }
        }
        for (&id, actor) in &self.actors {
            References::new("saved actor", id).valid(actor.level > 0, "level must be positive")?;
        }
        Ok(())
    }
}

fn index(
    kind: &'static str,
    ids: impl IntoIterator<Item = RpgId>,
) -> Result<BTreeSet<RpgId>, DatabaseError> {
    let mut unique = BTreeSet::new();
    for id in ids {
        if !unique.insert(id) {
            return Err(DatabaseError::DuplicateId { kind, id });
        }
    }
    Ok(unique)
}

struct References {
    owner: &'static str,
    owner_id: RpgId,
}

impl References {
    fn new(owner: &'static str, owner_id: RpgId) -> Self {
        Self { owner, owner_id }
    }

    fn valid(&self, valid: bool, reason: &'static str) -> Result<(), DatabaseError> {
        if valid {
            Ok(())
        } else {
            Err(DatabaseError::InvalidEntry {
                kind: self.owner,
                id: self.owner_id,
                reason,
            })
        }
    }

    fn require(
        &self,
        target: &'static str,
        target_id: RpgId,
        ids: &BTreeSet<RpgId>,
    ) -> Result<(), DatabaseError> {
        if ids.contains(&target_id) {
            Ok(())
        } else {
            Err(DatabaseError::MissingReference {
                owner: self.owner,
                owner_id: self.owner_id,
                target,
                target_id,
            })
        }
    }
}

fn check_version(version: u32, supported: u32) -> Result<(), DatabaseError> {
    if version == supported {
        Ok(())
    } else {
        Err(DatabaseError::UnsupportedVersion { version, supported })
    }
}

fn decode<T: DeserializeOwned>(source: &str, supported: u32) -> Result<T, DatabaseError> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }
    let header: Header = ron::from_str(source).map_err(DatabaseError::Decode)?;
    check_version(header.version, supported)?;
    ron::from_str(source).map_err(DatabaseError::Decode)
}

fn encode(value: &impl Serialize) -> Result<String, DatabaseError> {
    ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())
        .map_err(DatabaseError::Encode)
}

#[derive(Debug)]
pub enum DatabaseError {
    Io(io::Error),
    Decode(ron::error::SpannedError),
    Encode(ron::Error),
    UnsupportedVersion {
        version: u32,
        supported: u32,
    },
    DuplicateId {
        kind: &'static str,
        id: RpgId,
    },
    InvalidEntry {
        kind: &'static str,
        id: RpgId,
        reason: &'static str,
    },
    MissingReference {
        owner: &'static str,
        owner_id: RpgId,
        target: &'static str,
        target_id: RpgId,
    },
}

impl fmt::Display for DatabaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "RPG data I/O: {error}"),
            Self::Decode(error) => write!(f, "invalid RPG data RON: {error}"),
            Self::Encode(error) => write!(f, "could not encode RPG data RON: {error}"),
            Self::UnsupportedVersion { version, supported } => write!(
                f,
                "unsupported RPG data version {version} (supported: {supported})"
            ),
            Self::DuplicateId { kind, id } => write!(f, "duplicate {kind} ID {id}"),
            Self::InvalidEntry { kind, id, reason } => write!(f, "invalid {kind} {id}: {reason}"),
            Self::MissingReference {
                owner,
                owner_id,
                target,
                target_id,
            } => write!(
                f,
                "{owner} {owner_id} references missing {target} {target_id}"
            ),
        }
    }
}

impl std::error::Error for DatabaseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Decode(error) => Some(error),
            Self::Encode(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_database_round_trips_with_cross_linked_entries() {
        let db = RpgDatabase::default();
        assert_eq!(db, RpgDatabase::starter_defaults());
        assert_eq!(db.actors[0].class_id, db.classes[0].id);
        assert_eq!(
            db.actors[0].starting_equipment,
            [
                EquipmentRef::Weapon(db.weapons[0].id),
                EquipmentRef::Armor(db.armor[0].id)
            ]
        );
        assert_eq!(db.enemy_troops[0].members[0].enemy_id, db.enemies[0].id);
        assert_eq!(db.quests[0].reward.items[&db.items[0].id], 1);
        assert_eq!(db.dialogue_trees[0].nodes[0].choices.len(), 2);
        db.validate().unwrap();
        assert_eq!(RpgDatabase::from_ron(&db.to_ron().unwrap()).unwrap(), db);
    }

    #[test]
    fn minimal_database_is_empty_not_starter_content() {
        let db = RpgDatabase::from_ron("(version: 1)").unwrap();
        assert!(db.actors.is_empty());
        assert!(db.dialogue_trees.is_empty());
        assert!(db.switches.is_empty());
        assert_eq!(RpgDatabase::from_ron(&db.to_ron().unwrap()).unwrap(), db);
    }

    #[test]
    fn migrates_v1_editor_database_and_saves_current_schema() {
        let source = r#"V1((
            actors: [
                (id: 10, name: "Mira", class_id: 7, level: 3, max_hp: 40, max_mp: 12,
                 attack: 9, defense: 6, speed: 5, sprite_path: "sprites/mira.png", notes: "Scout"),
                (id: 11, name: "No Class", class_id: 0, level: 1, max_hp: 0, max_mp: 0,
                 attack: 0, defense: 0, speed: 0, sprite_path: "", notes: ""),
            ],
            classes: [(id: 7, name: "Scout", hp_growth: 8, mp_growth: 3, attack_growth: 2,
                       defense_growth: 1, speed_growth: 4, description: "Fast")],
            skills: [(id: 8, name: "Strike", mp_cost: 4, power: 21, element: "Physical",
                      target_scope: "SingleEnemy", description: "Quick hit")],
            items: [
                (id: 3, name: "Potion", category: "Recovery", price: 20, consumable: true,
                 effect_value: 15, description: "Restores 15 HP"),
                (id: 4, name: "Badge", category: "Key", price: 0, consumable: false,
                 effect_value: 1, description: ""),
            ],
            enemies: [(id: 4, name: "Bat", max_hp: 17, attack: 8, defense: 3, exp_reward: 11,
                       gold_reward: 2, sprite_path: "sprites/bat.png")],
            quests: [
                (id: 9, title: "Trail", giver: "Guard", objective: "Find the trail",
                 reward_gold: 51, reward_exp: 18, required_switch: Some(2),
                 description: "Follow the eastern path."),
                (id: 10, title: "Other trail", giver: "", objective: "", reward_gold: 0,
                 reward_exp: 0, required_switch: Some(99), description: ""),
            ],
            switches: [(id: 2, name: "Trail Open", initial_value: true)],
            variables: [(id: 6, name: "Offset", initial_value: -12)],
            dialogues: [
                (id: 20, speaker: "Guard", lines: ["Halt.", "Who goes there?"], choices: [
                    (text: "Repeat", next_dialogue_id: Some(20)),
                    (text: "Continue", next_dialogue_id: Some(21)),
                    (text: "Leave", next_dialogue_id: None),
                ]),
                (id: 21, speaker: "Mira", lines: ["It's me."], choices: []),
            ],
        ))"#;
        let db = RpgDatabase::from_ron(source).unwrap();

        let actor = &db.actors[0];
        assert_eq!(
            (
                actor.id,
                actor.name.as_str(),
                actor.class_id,
                actor.starting_level
            ),
            (10, "Mira", 7, 3)
        );
        assert_eq!(
            actor.stats,
            Stats {
                max_hp: 40,
                max_mp: 12,
                attack: 9,
                defense: 6,
                agility: 5,
                ..Stats::default()
            }
        );
        assert!(actor.sprite.is_none());
        assert_eq!(db.actors[1].stats.max_hp, 1);
        assert_eq!(db.actors[1].class_id, db.classes[1].id);
        assert_eq!(
            db.classes[0].stat_growth,
            Stats {
                max_hp: 8,
                max_mp: 3,
                attack: 2,
                defense: 1,
                agility: 4,
                ..Stats::default()
            }
        );
        let skill = &db.skills[0];
        assert_eq!(
            (
                skill.id,
                skill.name.as_str(),
                skill.mp_cost,
                skill.target,
                skill.formula.as_str()
            ),
            (8, "Strike", 4, TargetScope::OneEnemy, "21")
        );
        let item = &db.items[0];
        assert_eq!(
            (
                item.id,
                item.name.as_str(),
                item.price,
                item.consumable,
                item.effect
            ),
            (3, "Potion", 20, true, Some(ItemEffect::RestoreHp(15)))
        );
        assert!(db.items[1].effect.is_none());
        let enemy = &db.enemies[0];
        assert_eq!(
            (
                enemy.id,
                enemy.name.as_str(),
                enemy.stats.max_hp,
                enemy.stats.attack,
                enemy.stats.defense,
                enemy.experience,
                enemy.gold
            ),
            (4, "Bat", 17, 8, 3, 11, 2)
        );
        let quest = &db.quests[0];
        assert_eq!(
            (
                quest.id,
                quest.name.as_str(),
                quest.description.as_str(),
                quest.reward.gold,
                quest.reward.experience
            ),
            (9, "Trail", "Follow the eastern path.", 51, 18)
        );
        assert_eq!(
            quest.objectives,
            vec![QuestObjective::SetSwitch {
                switch_id: 2,
                value: true
            }]
        );
        assert!(db.quests[1].objectives.is_empty());
        assert_eq!(
            db.switches,
            vec![SwitchDef {
                id: 2,
                name: "Trail Open".into(),
                default: true
            }]
        );
        assert_eq!(
            db.variables,
            vec![VariableDef {
                id: 6,
                name: "Offset".into(),
                default: -12
            }]
        );
        let tree = &db.dialogue_trees[0];
        let node = &tree.nodes[0];
        assert_eq!(
            (
                tree.id,
                tree.start_node_id,
                node.speaker.as_str(),
                node.text.as_str()
            ),
            (20, node.id, "Guard", "Halt.\nWho goes there?")
        );
        assert_eq!(
            node.choices
                .iter()
                .map(|choice| (choice.text.as_str(), choice.target_node_id))
                .collect::<Vec<_>>(),
            vec![
                ("Repeat", Some(node.id)),
                ("Continue", None),
                ("Leave", None)
            ]
        );
        assert_eq!(db.dialogue_trees[1].id, 21);
        assert_eq!(db.dialogue_trees[1].nodes[0].text, "It's me.");
        assert!(db.enemy_troops.is_empty());

        let saved = db.to_ron().unwrap();
        let mut lines = saved.lines();
        assert_eq!(lines.next(), Some("("));
        assert!(lines
            .next()
            .is_some_and(|line| line.starts_with("    version: ")));
        assert_eq!(RpgDatabase::from_ron(&saved).unwrap(), db);
    }

    #[test]
    fn rejects_unknown_versions_duplicate_ids_and_malformed_ron() {
        assert!(matches!(
            RpgDatabase::from_ron("(version: 9, future_field: [])"),
            Err(DatabaseError::UnsupportedVersion {
                version: 9,
                supported: DATABASE_VERSION
            })
        ));
        assert!(matches!(
            RpgDatabase::from_ron("(version: 1, skills: false)"),
            Err(DatabaseError::Decode(_))
        ));
        let mut db = RpgDatabase::default();
        db.actors.push(db.actors[0].clone());
        assert!(matches!(
            db.to_ron(),
            Err(DatabaseError::DuplicateId {
                kind: "actor",
                id: 1
            })
        ));
        assert!(matches!(
            RpgDatabase::from_ron(&encode(&db).unwrap()),
            Err(DatabaseError::DuplicateId {
                kind: "actor",
                id: 1
            })
        ));
    }

    #[test]
    fn reports_missing_cross_references() {
        let starter = RpgDatabase::default();
        type Case = (fn(&mut RpgDatabase), &'static str, &'static str);
        let cases: [Case; 9] = [
            (|db| db.actors[0].class_id = 99, "actor", "class"),
            (|db| db.actors[0].starting_skills.push(99), "actor", "skill"),
            (
                |db| {
                    db.actors[0]
                        .starting_equipment
                        .push(EquipmentRef::Weapon(99))
                },
                "actor",
                "weapon",
            ),
            (
                |db| {
                    db.actors[0]
                        .starting_equipment
                        .push(EquipmentRef::Armor(99))
                },
                "actor",
                "armor",
            ),
            (
                |db| db.enemy_troops[0].members[0].enemy_id = 99,
                "enemy troop",
                "enemy",
            ),
            (
                |db| {
                    db.quests[0].reward.items.insert(99, 1);
                },
                "quest",
                "item",
            ),
            (
                |db| db.dialogue_trees[0].nodes[0].choices[0].target_node_id = Some(99),
                "dialogue tree",
                "dialogue node",
            ),
            (
                |db| {
                    db.dialogue_trees[0].nodes[0].choices[0].conditions.push(
                        DialogueCondition::SwitchEquals {
                            switch_id: 99,
                            value: true,
                        },
                    )
                },
                "dialogue tree",
                "switch",
            ),
            (
                |db| {
                    db.dialogue_trees[0].nodes[0].choices[0].actions.push(
                        DialogueAction::SetVariable {
                            variable_id: 99,
                            value: 3,
                        },
                    )
                },
                "dialogue tree",
                "variable",
            ),
        ];
        for (mutate, owner, target) in cases {
            let mut db = starter.clone();
            mutate(&mut db);
            assert!(
                matches!(db.validate(), Err(DatabaseError::MissingReference { owner: actual_owner, target: actual_target, target_id: 99, .. }) if actual_owner == owner && actual_target == target)
            );
        }
        let mut db = starter;
        db.actors[0].starting_level = 0;
        assert!(matches!(
            db.validate(),
            Err(DatabaseError::InvalidEntry {
                kind: "actor",
                id: 1,
                ..
            })
        ));
    }

    #[test]
    fn save_slot_round_trips_and_checks_internal_references() {
        assert_eq!(
            SaveSlotData::from_ron("(version: 1)").unwrap(),
            SaveSlotData::default()
        );
        let mut slot = SaveSlotData {
            location: Some(SaveLocation {
                scene: "scenes/trail.ron".into(),
                tile: [2, 3],
            }),
            party: vec![1],
            actors: BTreeMap::from([(
                1,
                SavedActor {
                    level: 2,
                    experience: 12,
                    hp: 23,
                    mp: 7,
                    tp: 2,
                    skills: vec![1],
                    equipment: vec![EquipmentRef::Weapon(1)],
                },
            )]),
            gold: 10,
            items: BTreeMap::from([(1, 2)]),
            equipment: BTreeMap::from([(EquipmentRef::Armor(1), 1)]),
            switches: BTreeMap::from([(1, true)]),
            variables: BTreeMap::from([(1, -3)]),
            quests: BTreeMap::from([(1, QuestStatus::Active)]),
            ..SaveSlotData::default()
        };
        assert_eq!(
            SaveSlotData::from_ron(&slot.to_ron().unwrap()).unwrap(),
            slot
        );
        slot.party.push(42);
        assert!(matches!(
            SaveSlotData::from_ron(&encode(&slot).unwrap()),
            Err(DatabaseError::MissingReference {
                target: "saved actor",
                target_id: 42,
                ..
            })
        ));
    }

    #[test]
    fn database_and_save_slot_load_and_save_files() {
        let root = std::env::temp_dir().join(AssetId::generate().as_str());
        fs::create_dir(&root).unwrap();
        let database_path = root.join(DATABASE_FILE_NAME);
        let slot_path = root.join("slot1.ron");
        assert!(matches!(
            RpgDatabase::load(&database_path),
            Err(DatabaseError::Io(_))
        ));
        assert!(matches!(
            SaveSlotData::load(&slot_path),
            Err(DatabaseError::Io(_))
        ));
        let db = RpgDatabase::default();
        let slot = SaveSlotData::default();
        db.save(&database_path).unwrap();
        slot.save(&slot_path).unwrap();
        assert_eq!(RpgDatabase::load(database_path).unwrap(), db);
        assert_eq!(SaveSlotData::load(slot_path).unwrap(), slot);
        fs::remove_dir_all(root).unwrap();
    }
}
