use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use egui::Ui;
use nova_editor::i18n::{tr, Locale, TextKey};
use serde::{Deserialize, Serialize};

pub(crate) const DATABASE_FILENAME: &str = "database.ron";

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) enum DatabaseSection {
    #[default]
    Actors,
    Classes,
    Skills,
    Items,
    Enemies,
    Quests,
    SwitchesAndVariables,
    Dialogues,
}

impl DatabaseSection {
    pub(crate) const ALL: [Self; 8] = [
        Self::Actors,
        Self::Classes,
        Self::Skills,
        Self::Items,
        Self::Enemies,
        Self::Quests,
        Self::SwitchesAndVariables,
        Self::Dialogues,
    ];

    pub(crate) fn label_key(self) -> TextKey {
        match self {
            Self::Actors => TextKey::DbActors,
            Self::Classes => TextKey::DbClasses,
            Self::Skills => TextKey::DbSkills,
            Self::Items => TextKey::DbItems,
            Self::Enemies => TextKey::DbEnemies,
            Self::Quests => TextKey::DbQuests,
            Self::SwitchesAndVariables => TextKey::DbSwitchesVars,
            Self::Dialogues => TextKey::DbDialogues,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct ActorEntry {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) class_id: u32,
    pub(crate) level: u32,
    pub(crate) max_hp: u32,
    pub(crate) max_mp: u32,
    pub(crate) attack: u32,
    pub(crate) defense: u32,
    pub(crate) speed: u32,
    pub(crate) sprite_path: String,
    pub(crate) notes: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct ClassEntry {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) hp_growth: u32,
    pub(crate) mp_growth: u32,
    pub(crate) attack_growth: u32,
    pub(crate) defense_growth: u32,
    pub(crate) speed_growth: u32,
    pub(crate) description: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct SkillEntry {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) mp_cost: u32,
    pub(crate) power: i32,
    pub(crate) element: String,
    pub(crate) target_scope: String,
    pub(crate) description: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct ItemEntry {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) category: String,
    pub(crate) price: u32,
    pub(crate) consumable: bool,
    pub(crate) effect_value: i32,
    pub(crate) description: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct EnemyEntry {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) max_hp: u32,
    pub(crate) attack: u32,
    pub(crate) defense: u32,
    pub(crate) exp_reward: u32,
    pub(crate) gold_reward: u32,
    pub(crate) sprite_path: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct QuestEntry {
    pub(crate) id: u32,
    pub(crate) title: String,
    pub(crate) giver: String,
    pub(crate) objective: String,
    pub(crate) reward_gold: u32,
    pub(crate) reward_exp: u32,
    pub(crate) required_switch: Option<u32>,
    pub(crate) description: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct SwitchEntry {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) initial_value: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct VariableEntry {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) initial_value: i64,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct DialogueChoice {
    pub(crate) text: String,
    pub(crate) next_dialogue_id: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct DialogueEntry {
    pub(crate) id: u32,
    pub(crate) speaker: String,
    pub(crate) lines: Vec<String>,
    pub(crate) choices: Vec<DialogueChoice>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct RpgDatabase {
    pub(crate) actors: Vec<ActorEntry>,
    pub(crate) classes: Vec<ClassEntry>,
    pub(crate) skills: Vec<SkillEntry>,
    pub(crate) items: Vec<ItemEntry>,
    pub(crate) enemies: Vec<EnemyEntry>,
    pub(crate) quests: Vec<QuestEntry>,
    pub(crate) switches: Vec<SwitchEntry>,
    pub(crate) variables: Vec<VariableEntry>,
    pub(crate) dialogues: Vec<DialogueEntry>,
}

#[derive(Deserialize, Serialize)]
enum SavedDatabase {
    V1(RpgDatabase),
}

fn next_id(ids: impl Iterator<Item = u32>) -> u32 {
    ids.max().unwrap_or(0).saturating_add(1)
}

impl RpgDatabase {
    pub(crate) fn starter() -> Self {
        Self {
            actors: vec![ActorEntry {
                id: 1,
                name: "Hero".into(),
                class_id: 1,
                level: 1,
                max_hp: 100,
                max_mp: 30,
                attack: 14,
                defense: 10,
                speed: 12,
                sprite_path: "sprites/hero.png".into(),
                notes: String::new(),
            }],
            classes: vec![ClassEntry {
                id: 1,
                name: "Warrior".into(),
                hp_growth: 18,
                mp_growth: 4,
                attack_growth: 4,
                defense_growth: 3,
                speed_growth: 2,
                description: "Balanced melee fighter.".into(),
            }],
            skills: vec![SkillEntry {
                id: 1,
                name: "Power Slash".into(),
                mp_cost: 6,
                power: 28,
                element: "Physical".into(),
                target_scope: "SingleEnemy".into(),
                description: "A heavy strike against one enemy.".into(),
            }],
            items: vec![ItemEntry {
                id: 1,
                name: "Potion".into(),
                category: "Recovery".into(),
                price: 50,
                consumable: true,
                effect_value: 50,
                description: "Restores 50 HP.".into(),
            }],
            enemies: vec![EnemyEntry {
                id: 1,
                name: "Slime".into(),
                max_hp: 35,
                attack: 8,
                defense: 4,
                exp_reward: 12,
                gold_reward: 10,
                sprite_path: "sprites/slime.png".into(),
            }],
            quests: vec![QuestEntry {
                id: 1,
                title: "Clear the Meadow".into(),
                giver: "Village Elder".into(),
                objective: "Defeat 3 Slimes".into(),
                reward_gold: 100,
                reward_exp: 50,
                required_switch: None,
                description: "Help the village by clearing slimes near the gate.".into(),
            }],
            switches: vec![SwitchEntry {
                id: 1,
                name: "IntroCompleted".into(),
                initial_value: false,
            }],
            variables: vec![VariableEntry {
                id: 1,
                name: "Gold".into(),
                initial_value: 100,
            }],
            dialogues: vec![DialogueEntry {
                id: 1,
                speaker: "Village Elder".into(),
                lines: vec![
                    "Welcome to NOVA, adventurer!".into(),
                    "Will you help us clear the meadow?".into(),
                ],
                choices: vec![
                    DialogueChoice {
                        text: "Yes, I will help.".into(),
                        next_dialogue_id: None,
                    },
                    DialogueChoice {
                        text: "Maybe later.".into(),
                        next_dialogue_id: None,
                    },
                ],
            }],
        }
    }

    pub(crate) fn add_actor(&mut self) -> usize {
        let id = next_id(self.actors.iter().map(|entry| entry.id));
        self.actors.push(ActorEntry {
            id,
            name: format!("Actor {id}"),
            class_id: self.classes.first().map_or(1, |c| c.id),
            level: 1,
            max_hp: 100,
            max_mp: 20,
            attack: 10,
            defense: 8,
            speed: 10,
            sprite_path: String::new(),
            notes: String::new(),
        });
        self.actors.len() - 1
    }

    pub(crate) fn add_class(&mut self) -> usize {
        let id = next_id(self.classes.iter().map(|entry| entry.id));
        self.classes.push(ClassEntry {
            id,
            name: format!("Class {id}"),
            hp_growth: 12,
            mp_growth: 6,
            attack_growth: 3,
            defense_growth: 3,
            speed_growth: 3,
            description: String::new(),
        });
        if self.classes.len() == 1 {
            for actor in &mut self.actors {
                if actor.class_id == 0 {
                    actor.class_id = id;
                }
            }
        }
        self.classes.len() - 1
    }

    pub(crate) fn add_skill(&mut self) -> usize {
        let id = next_id(self.skills.iter().map(|entry| entry.id));
        self.skills.push(SkillEntry {
            id,
            name: format!("Skill {id}"),
            mp_cost: 5,
            power: 20,
            element: "Physical".into(),
            target_scope: "SingleEnemy".into(),
            description: String::new(),
        });
        self.skills.len() - 1
    }

    pub(crate) fn add_item(&mut self) -> usize {
        let id = next_id(self.items.iter().map(|entry| entry.id));
        self.items.push(ItemEntry {
            id,
            name: format!("Item {id}"),
            category: "Consumable".into(),
            price: 25,
            consumable: true,
            effect_value: 25,
            description: String::new(),
        });
        self.items.len() - 1
    }

    pub(crate) fn add_enemy(&mut self) -> usize {
        let id = next_id(self.enemies.iter().map(|entry| entry.id));
        self.enemies.push(EnemyEntry {
            id,
            name: format!("Enemy {id}"),
            max_hp: 40,
            attack: 10,
            defense: 5,
            exp_reward: 15,
            gold_reward: 12,
            sprite_path: String::new(),
        });
        self.enemies.len() - 1
    }

    pub(crate) fn add_quest(&mut self) -> usize {
        let id = next_id(self.quests.iter().map(|entry| entry.id));
        self.quests.push(QuestEntry {
            id,
            title: format!("Quest {id}"),
            giver: String::new(),
            objective: String::new(),
            reward_gold: 50,
            reward_exp: 25,
            required_switch: None,
            description: String::new(),
        });
        self.quests.len() - 1
    }

    pub(crate) fn add_switch(&mut self) -> usize {
        let id = next_id(self.switches.iter().map(|entry| entry.id));
        self.switches.push(SwitchEntry {
            id,
            name: format!("Switch {id}"),
            initial_value: false,
        });
        self.switches.len() - 1
    }

    pub(crate) fn add_variable(&mut self) -> usize {
        let id = next_id(self.variables.iter().map(|entry| entry.id));
        self.variables.push(VariableEntry {
            id,
            name: format!("Variable {id}"),
            initial_value: 0,
        });
        self.variables.len() - 1
    }

    pub(crate) fn add_dialogue(&mut self) -> usize {
        let id = next_id(self.dialogues.iter().map(|entry| entry.id));
        self.dialogues.push(DialogueEntry {
            id,
            speaker: format!("NPC {id}"),
            lines: vec![String::new()],
            choices: Vec::new(),
        });
        self.dialogues.len() - 1
    }

    pub(crate) fn remove_class(&mut self, idx: usize) {
        if idx >= self.classes.len() {
            return;
        }
        let removed_id = self.classes.remove(idx).id;
        let fallback_id = self.classes.first().map_or(0, |entry| entry.id);
        for actor in &mut self.actors {
            if actor.class_id == removed_id {
                actor.class_id = fallback_id;
            }
        }
    }

    pub(crate) fn remove_switch(&mut self, idx: usize) {
        if idx >= self.switches.len() {
            return;
        }
        let removed_id = self.switches.remove(idx).id;
        for quest in &mut self.quests {
            if quest.required_switch == Some(removed_id) {
                quest.required_switch = None;
            }
        }
    }

    pub(crate) fn remove_dialogue(&mut self, idx: usize) {
        if idx >= self.dialogues.len() {
            return;
        }
        let removed_id = self.dialogues.remove(idx).id;
        for dialogue in &mut self.dialogues {
            for choice in &mut dialogue.choices {
                if choice.next_dialogue_id == Some(removed_id) {
                    choice.next_dialogue_id = None;
                }
            }
        }
    }

    pub(crate) fn save(&self, path: &Path) -> io::Result<()> {
        let pretty = ron::ser::PrettyConfig::new()
            .depth_limit(6)
            .separate_tuple_members(true);
        let text = ron::ser::to_string_pretty(&SavedDatabase::V1(self.clone()), pretty)
            .map_err(io::Error::other)?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(text.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    pub(crate) fn load(path: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let SavedDatabase::V1(db) = ron::from_str(&text).map_err(io::Error::other)?;
        Ok(db)
    }
}

pub(crate) struct DatabaseEditor {
    pub(crate) db: RpgDatabase,
    saved: RpgDatabase,
    section: DatabaseSection,
    selected: Option<usize>,
    filter: String,
    loaded_root: Option<PathBuf>,
    load_error: Option<String>,
}

impl Default for DatabaseEditor {
    fn default() -> Self {
        let db = RpgDatabase::starter();
        Self {
            saved: db.clone(),
            db,
            section: DatabaseSection::Actors,
            selected: Some(0),
            filter: String::new(),
            loaded_root: None,
            load_error: None,
        }
    }
}

impl DatabaseEditor {
    pub(crate) fn dirty(&self) -> bool {
        self.db != self.saved
    }

    pub(crate) fn sync_project_root(&mut self, root: &Path) {
        if self.loaded_root.as_deref() == Some(root) {
            return;
        }
        self.loaded_root = Some(root.to_path_buf());
        let path = root.join(DATABASE_FILENAME);
        if path.exists() {
            match RpgDatabase::load(&path) {
                Ok(loaded) => {
                    self.load_error = None;
                    self.saved = loaded.clone();
                    self.db = loaded;
                    self.clamp_selection();
                }
                Err(error) => {
                    let starter = RpgDatabase::starter();
                    self.saved = starter.clone();
                    self.db = starter;
                    self.clamp_selection();
                    self.load_error = Some(format!("Could not load {}: {error}", path.display()));
                }
            }
            return;
        }
        self.load_error = None;
        let starter = RpgDatabase::starter();
        self.saved = starter.clone();
        self.db = starter;
        self.clamp_selection();
    }

    pub(crate) fn save_in_root(&mut self, root: &Path) -> Result<PathBuf, String> {
        if let Some(err) = &self.load_error {
            return Err(err.clone());
        }
        let path = root.join(DATABASE_FILENAME);
        self.db
            .save(&path)
            .map_err(|error| format!("Could not save {}: {error}", path.display()))?;
        self.saved = self.db.clone();
        self.loaded_root = Some(root.to_path_buf());
        Ok(path)
    }

    fn reload_from_root(&mut self, root: &Path) -> Result<(), String> {
        let path = root.join(DATABASE_FILENAME);
        if !path.exists() {
            if self.load_error.is_some() {
                let starter = RpgDatabase::starter();
                self.saved = starter.clone();
                self.db = starter;
                self.clamp_selection();
                self.load_error = None;
            }
            return Ok(());
        }
        let loaded = RpgDatabase::load(&path)
            .map_err(|error| format!("Could not load {}: {error}", path.display()))?;
        self.load_error = None;
        self.saved = loaded.clone();
        self.db = loaded;
        self.clamp_selection();
        Ok(())
    }

    fn section_len(&self) -> usize {
        match self.section {
            DatabaseSection::Actors => self.db.actors.len(),
            DatabaseSection::Classes => self.db.classes.len(),
            DatabaseSection::Skills => self.db.skills.len(),
            DatabaseSection::Items => self.db.items.len(),
            DatabaseSection::Enemies => self.db.enemies.len(),
            DatabaseSection::Quests => self.db.quests.len(),
            DatabaseSection::SwitchesAndVariables => self.db.switches.len(),
            DatabaseSection::Dialogues => self.db.dialogues.len(),
        }
    }

    fn clamp_selection(&mut self) {
        let len = self.section_len();
        self.selected = if len == 0 {
            None
        } else {
            Some(self.selected.unwrap_or(0).min(len - 1))
        };
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        project_root: &Path,
        locale: Locale,
    ) -> Result<(), String> {
        self.sync_project_root(project_root);
        let t = |key| tr(locale, key);
        let mut error = None;

        // Top action & section tab bar
        ui.horizontal_wrapped(|ui| {
            for section in DatabaseSection::ALL {
                if ui
                    .selectable_label(self.section == section, t(section.label_key()))
                    .clicked()
                {
                    self.section = section;
                    self.selected = None;
                    self.clamp_selection();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let save_label = if self.dirty() {
                format!("{} *", t(TextKey::DbSave))
            } else {
                t(TextKey::DbSave).to_owned()
            };
            if ui.button(save_label).clicked() {
                if let Err(err) = self.save_in_root(project_root) {
                    error = Some(err);
                }
            }
            if ui.button(t(TextKey::DbReload)).clicked() {
                if let Err(err) = self.reload_from_root(project_root) {
                    error = Some(err);
                }
            }
            ui.separator();
            if self.dirty() {
                ui.colored_label(ui.visuals().warn_fg_color, t(TextKey::DbUnsavedNotice));
            } else {
                ui.weak(format!(
                    "{} ({})",
                    t(TextKey::DbSavedNotice),
                    DATABASE_FILENAME
                ));
            }
        });
        ui.separator();

        if let Some(load_error) = &self.load_error {
            ui.colored_label(ui.visuals().error_fg_color, load_error);
            ui.separator();
        }

        if self.section == DatabaseSection::SwitchesAndVariables {
            self.show_switches_and_variables(ui, locale);
        } else {
            self.show_list_and_detail(ui, locale);
        }

        if let Some(err) = error {
            return Err(err);
        }
        Ok(())
    }

    fn show_list_and_detail(&mut self, ui: &mut Ui, locale: Locale) {
        let t = |key| tr(locale, key);
        self.clamp_selection();

        egui::SidePanel::left(ui.id().with("db_list_sidebar"))
            .resizable(true)
            .default_width(220.0)
            .min_width(170.0)
            .max_width(320.0)
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(t(TextKey::DbAdd)).clicked() {
                        let idx = self.add_entry_in_current_section();
                        self.selected = Some(idx);
                    }
                    let has_sel = self.selected.is_some();
                    if ui
                        .add_enabled(has_sel, egui::Button::new(t(TextKey::DbDuplicate)))
                        .clicked()
                    {
                        if let Some(idx) = self.selected {
                            let new_idx = self.duplicate_entry_in_current_section(idx);
                            self.selected = Some(new_idx);
                        }
                    }
                    if ui
                        .add_enabled(has_sel, egui::Button::new(t(TextKey::Delete)))
                        .clicked()
                    {
                        if let Some(idx) = self.selected {
                            self.delete_entry_in_current_section(idx);
                            self.clamp_selection();
                        }
                    }
                });
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text(t(TextKey::DbSearch))
                        .desired_width(f32::INFINITY),
                );
                ui.separator();

                let filter_lower = self.filter.trim().to_lowercase();
                let items = self.current_section_summaries();
                if items.is_empty() {
                    ui.weak(t(TextKey::DbEmpty));
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (idx, (id, label)) in items.iter().enumerate() {
                            if !filter_lower.is_empty()
                                && !label.to_lowercase().contains(&filter_lower)
                                && !id.to_string().contains(&filter_lower)
                            {
                                continue;
                            }
                            let display = format!("#{id:03} {label}");
                            if ui
                                .selectable_label(self.selected == Some(idx), display)
                                .clicked()
                            {
                                self.selected = Some(idx);
                            }
                        }
                    });
                }
            });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            let Some(idx) = self.selected else {
                ui.weak(t(TextKey::DbSelectEntry));
                return;
            };
            egui::ScrollArea::vertical().show(ui, |ui| match self.section {
                DatabaseSection::Actors => {
                    if let Some(entry) = self.db.actors.get_mut(idx) {
                        show_actor_editor(ui, entry, locale);
                    }
                }
                DatabaseSection::Classes => {
                    if let Some(entry) = self.db.classes.get_mut(idx) {
                        show_class_editor(ui, entry, locale);
                    }
                }
                DatabaseSection::Skills => {
                    if let Some(entry) = self.db.skills.get_mut(idx) {
                        show_skill_editor(ui, entry, locale);
                    }
                }
                DatabaseSection::Items => {
                    if let Some(entry) = self.db.items.get_mut(idx) {
                        show_item_editor(ui, entry, locale);
                    }
                }
                DatabaseSection::Enemies => {
                    if let Some(entry) = self.db.enemies.get_mut(idx) {
                        show_enemy_editor(ui, entry, locale);
                    }
                }
                DatabaseSection::Quests => {
                    if let Some(entry) = self.db.quests.get_mut(idx) {
                        show_quest_editor(ui, entry, locale);
                    }
                }
                DatabaseSection::Dialogues => {
                    if let Some(entry) = self.db.dialogues.get_mut(idx) {
                        show_dialogue_editor(ui, entry, locale);
                    }
                }
                DatabaseSection::SwitchesAndVariables => unreachable!(),
            });
        });
    }

    fn show_switches_and_variables(&mut self, ui: &mut Ui, locale: Locale) {
        let t = |key| tr(locale, key);
        ui.columns(2, |columns| {
            columns[0].horizontal(|ui| {
                ui.strong(t(TextKey::DbSwitches));
                if ui.button(t(TextKey::DbAdd)).clicked() {
                    self.db.add_switch();
                }
            });
            columns[0].separator();
            let mut remove_switch = None;
            egui::ScrollArea::vertical()
                .id_salt("db_switches_scroll")
                .show(&mut columns[0], |ui| {
                    if self.db.switches.is_empty() {
                        ui.weak(t(TextKey::DbEmpty));
                    }
                    for (idx, sw) in self.db.switches.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("#{:03}", sw.id));
                            ui.add(egui::TextEdit::singleline(&mut sw.name).desired_width(140.0));
                            ui.checkbox(&mut sw.initial_value, t(TextKey::DbInitialValue));
                            if ui.small_button(t(TextKey::Delete)).clicked() {
                                remove_switch = Some(idx);
                            }
                        });
                    }
                });
            if let Some(idx) = remove_switch {
                self.db.remove_switch(idx);
            }

            columns[1].horizontal(|ui| {
                ui.strong(t(TextKey::DbVariables));
                if ui.button(t(TextKey::DbAdd)).clicked() {
                    self.db.add_variable();
                }
            });
            columns[1].separator();
            let mut remove_var = None;
            egui::ScrollArea::vertical()
                .id_salt("db_variables_scroll")
                .show(&mut columns[1], |ui| {
                    if self.db.variables.is_empty() {
                        ui.weak(t(TextKey::DbEmpty));
                    }
                    for (idx, var) in self.db.variables.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("#{:03}", var.id));
                            ui.add(egui::TextEdit::singleline(&mut var.name).desired_width(140.0));
                            ui.add(egui::DragValue::new(&mut var.initial_value));
                            if ui.small_button(t(TextKey::Delete)).clicked() {
                                remove_var = Some(idx);
                            }
                        });
                    }
                });
            if let Some(idx) = remove_var {
                self.db.variables.remove(idx);
            }
        });
    }

    fn current_section_summaries(&self) -> Vec<(u32, String)> {
        match self.section {
            DatabaseSection::Actors => self
                .db
                .actors
                .iter()
                .map(|e| (e.id, e.name.clone()))
                .collect(),
            DatabaseSection::Classes => self
                .db
                .classes
                .iter()
                .map(|e| (e.id, e.name.clone()))
                .collect(),
            DatabaseSection::Skills => self
                .db
                .skills
                .iter()
                .map(|e| (e.id, e.name.clone()))
                .collect(),
            DatabaseSection::Items => self
                .db
                .items
                .iter()
                .map(|e| (e.id, e.name.clone()))
                .collect(),
            DatabaseSection::Enemies => self
                .db
                .enemies
                .iter()
                .map(|e| (e.id, e.name.clone()))
                .collect(),
            DatabaseSection::Quests => self
                .db
                .quests
                .iter()
                .map(|e| (e.id, e.title.clone()))
                .collect(),
            DatabaseSection::Dialogues => self
                .db
                .dialogues
                .iter()
                .map(|e| (e.id, e.speaker.clone()))
                .collect(),
            DatabaseSection::SwitchesAndVariables => Vec::new(),
        }
    }

    fn add_entry_in_current_section(&mut self) -> usize {
        match self.section {
            DatabaseSection::Actors => self.db.add_actor(),
            DatabaseSection::Classes => self.db.add_class(),
            DatabaseSection::Skills => self.db.add_skill(),
            DatabaseSection::Items => self.db.add_item(),
            DatabaseSection::Enemies => self.db.add_enemy(),
            DatabaseSection::Quests => self.db.add_quest(),
            DatabaseSection::Dialogues => self.db.add_dialogue(),
            DatabaseSection::SwitchesAndVariables => self.db.add_switch(),
        }
    }

    fn duplicate_entry_in_current_section(&mut self, idx: usize) -> usize {
        match self.section {
            DatabaseSection::Actors => {
                let mut copy = self.db.actors[idx].clone();
                copy.id = next_id(self.db.actors.iter().map(|e| e.id));
                self.db.actors.push(copy);
                self.db.actors.len() - 1
            }
            DatabaseSection::Classes => {
                let mut copy = self.db.classes[idx].clone();
                copy.id = next_id(self.db.classes.iter().map(|e| e.id));
                self.db.classes.push(copy);
                self.db.classes.len() - 1
            }
            DatabaseSection::Skills => {
                let mut copy = self.db.skills[idx].clone();
                copy.id = next_id(self.db.skills.iter().map(|e| e.id));
                self.db.skills.push(copy);
                self.db.skills.len() - 1
            }
            DatabaseSection::Items => {
                let mut copy = self.db.items[idx].clone();
                copy.id = next_id(self.db.items.iter().map(|e| e.id));
                self.db.items.push(copy);
                self.db.items.len() - 1
            }
            DatabaseSection::Enemies => {
                let mut copy = self.db.enemies[idx].clone();
                copy.id = next_id(self.db.enemies.iter().map(|e| e.id));
                self.db.enemies.push(copy);
                self.db.enemies.len() - 1
            }
            DatabaseSection::Quests => {
                let mut copy = self.db.quests[idx].clone();
                copy.id = next_id(self.db.quests.iter().map(|e| e.id));
                self.db.quests.push(copy);
                self.db.quests.len() - 1
            }
            DatabaseSection::Dialogues => {
                let mut copy = self.db.dialogues[idx].clone();
                copy.id = next_id(self.db.dialogues.iter().map(|e| e.id));
                self.db.dialogues.push(copy);
                self.db.dialogues.len() - 1
            }
            DatabaseSection::SwitchesAndVariables => idx,
        }
    }

    fn delete_entry_in_current_section(&mut self, idx: usize) {
        match self.section {
            DatabaseSection::Actors => {
                if idx < self.db.actors.len() {
                    self.db.actors.remove(idx);
                }
            }
            DatabaseSection::Classes => {
                self.db.remove_class(idx);
            }
            DatabaseSection::Skills => {
                if idx < self.db.skills.len() {
                    self.db.skills.remove(idx);
                }
            }
            DatabaseSection::Items => {
                if idx < self.db.items.len() {
                    self.db.items.remove(idx);
                }
            }
            DatabaseSection::Enemies => {
                if idx < self.db.enemies.len() {
                    self.db.enemies.remove(idx);
                }
            }
            DatabaseSection::Quests => {
                if idx < self.db.quests.len() {
                    self.db.quests.remove(idx);
                }
            }
            DatabaseSection::Dialogues => {
                self.db.remove_dialogue(idx);
            }
            DatabaseSection::SwitchesAndVariables => {}
        }
    }
}

fn show_actor_editor(ui: &mut Ui, entry: &mut ActorEntry, locale: Locale) {
    let t = |key| tr(locale, key);
    egui::Grid::new("db_actor_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t(TextKey::DbId));
            ui.label(format!("#{}", entry.id));
            ui.end_row();
            ui.label(t(TextKey::Name));
            ui.text_edit_singleline(&mut entry.name);
            ui.end_row();
            ui.label(t(TextKey::DbClassId));
            ui.add(egui::DragValue::new(&mut entry.class_id).range(0..=u32::MAX));
            ui.end_row();
            ui.label(t(TextKey::DbLevel));
            ui.add(egui::DragValue::new(&mut entry.level).range(1..=999));
            ui.end_row();
            ui.label(t(TextKey::DbMaxHp));
            ui.add(egui::DragValue::new(&mut entry.max_hp));
            ui.end_row();
            ui.label(t(TextKey::DbMaxMp));
            ui.add(egui::DragValue::new(&mut entry.max_mp));
            ui.end_row();
            ui.label(t(TextKey::DbAttack));
            ui.add(egui::DragValue::new(&mut entry.attack));
            ui.end_row();
            ui.label(t(TextKey::DbDefense));
            ui.add(egui::DragValue::new(&mut entry.defense));
            ui.end_row();
            ui.label(t(TextKey::DbSpeed));
            ui.add(egui::DragValue::new(&mut entry.speed));
            ui.end_row();
            ui.label(t(TextKey::DbSpritePath));
            ui.text_edit_singleline(&mut entry.sprite_path);
            ui.end_row();
            ui.label(t(TextKey::DbNotes));
            ui.text_edit_multiline(&mut entry.notes);
            ui.end_row();
        });
}

fn show_class_editor(ui: &mut Ui, entry: &mut ClassEntry, locale: Locale) {
    let t = |key| tr(locale, key);
    egui::Grid::new("db_class_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t(TextKey::DbId));
            ui.label(format!("#{}", entry.id));
            ui.end_row();
            ui.label(t(TextKey::Name));
            ui.text_edit_singleline(&mut entry.name);
            ui.end_row();
            ui.label(t(TextKey::DbHpGrowth));
            ui.add(egui::DragValue::new(&mut entry.hp_growth));
            ui.end_row();
            ui.label(t(TextKey::DbMpGrowth));
            ui.add(egui::DragValue::new(&mut entry.mp_growth));
            ui.end_row();
            ui.label(t(TextKey::DbAtkGrowth));
            ui.add(egui::DragValue::new(&mut entry.attack_growth));
            ui.end_row();
            ui.label(t(TextKey::DbDefGrowth));
            ui.add(egui::DragValue::new(&mut entry.defense_growth));
            ui.end_row();
            ui.label(t(TextKey::DbSpdGrowth));
            ui.add(egui::DragValue::new(&mut entry.speed_growth));
            ui.end_row();
            ui.label(t(TextKey::DbDescription));
            ui.text_edit_multiline(&mut entry.description);
            ui.end_row();
        });
}

fn show_skill_editor(ui: &mut Ui, entry: &mut SkillEntry, locale: Locale) {
    let t = |key| tr(locale, key);
    egui::Grid::new("db_skill_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t(TextKey::DbId));
            ui.label(format!("#{}", entry.id));
            ui.end_row();
            ui.label(t(TextKey::Name));
            ui.text_edit_singleline(&mut entry.name);
            ui.end_row();
            ui.label(t(TextKey::DbMpCost));
            ui.add(egui::DragValue::new(&mut entry.mp_cost));
            ui.end_row();
            ui.label(t(TextKey::DbPower));
            ui.add(egui::DragValue::new(&mut entry.power));
            ui.end_row();
            ui.label(t(TextKey::DbElement));
            ui.text_edit_singleline(&mut entry.element);
            ui.end_row();
            ui.label(t(TextKey::DbTargetScope));
            ui.text_edit_singleline(&mut entry.target_scope);
            ui.end_row();
            ui.label(t(TextKey::DbDescription));
            ui.text_edit_multiline(&mut entry.description);
            ui.end_row();
        });
}

fn show_item_editor(ui: &mut Ui, entry: &mut ItemEntry, locale: Locale) {
    let t = |key| tr(locale, key);
    egui::Grid::new("db_item_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t(TextKey::DbId));
            ui.label(format!("#{}", entry.id));
            ui.end_row();
            ui.label(t(TextKey::Name));
            ui.text_edit_singleline(&mut entry.name);
            ui.end_row();
            ui.label(t(TextKey::DbCategory));
            ui.text_edit_singleline(&mut entry.category);
            ui.end_row();
            ui.label(t(TextKey::DbPrice));
            ui.add(egui::DragValue::new(&mut entry.price));
            ui.end_row();
            ui.label(t(TextKey::DbConsumable));
            ui.checkbox(&mut entry.consumable, "");
            ui.end_row();
            ui.label(t(TextKey::DbEffectValue));
            ui.add(egui::DragValue::new(&mut entry.effect_value));
            ui.end_row();
            ui.label(t(TextKey::DbDescription));
            ui.text_edit_multiline(&mut entry.description);
            ui.end_row();
        });
}

fn show_enemy_editor(ui: &mut Ui, entry: &mut EnemyEntry, locale: Locale) {
    let t = |key| tr(locale, key);
    egui::Grid::new("db_enemy_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t(TextKey::DbId));
            ui.label(format!("#{}", entry.id));
            ui.end_row();
            ui.label(t(TextKey::Name));
            ui.text_edit_singleline(&mut entry.name);
            ui.end_row();
            ui.label(t(TextKey::DbMaxHp));
            ui.add(egui::DragValue::new(&mut entry.max_hp));
            ui.end_row();
            ui.label(t(TextKey::DbAttack));
            ui.add(egui::DragValue::new(&mut entry.attack));
            ui.end_row();
            ui.label(t(TextKey::DbDefense));
            ui.add(egui::DragValue::new(&mut entry.defense));
            ui.end_row();
            ui.label(t(TextKey::DbExpReward));
            ui.add(egui::DragValue::new(&mut entry.exp_reward));
            ui.end_row();
            ui.label(t(TextKey::DbGoldReward));
            ui.add(egui::DragValue::new(&mut entry.gold_reward));
            ui.end_row();
            ui.label(t(TextKey::DbSpritePath));
            ui.text_edit_singleline(&mut entry.sprite_path);
            ui.end_row();
        });
}

fn show_quest_editor(ui: &mut Ui, entry: &mut QuestEntry, locale: Locale) {
    let t = |key| tr(locale, key);
    egui::Grid::new("db_quest_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t(TextKey::DbId));
            ui.label(format!("#{}", entry.id));
            ui.end_row();
            ui.label(t(TextKey::DbTitle));
            ui.text_edit_singleline(&mut entry.title);
            ui.end_row();
            ui.label(t(TextKey::DbGiver));
            ui.text_edit_singleline(&mut entry.giver);
            ui.end_row();
            ui.label(t(TextKey::DbObjective));
            ui.text_edit_singleline(&mut entry.objective);
            ui.end_row();
            ui.label(t(TextKey::DbGoldReward));
            ui.add(egui::DragValue::new(&mut entry.reward_gold));
            ui.end_row();
            ui.label(t(TextKey::DbExpReward));
            ui.add(egui::DragValue::new(&mut entry.reward_exp));
            ui.end_row();
            ui.label(t(TextKey::DbRequiredSwitch));
            ui.horizontal(|ui| {
                let mut has_switch = entry.required_switch.is_some();
                if ui.checkbox(&mut has_switch, "").changed() {
                    entry.required_switch = has_switch.then_some(1);
                }
                if let Some(switch_id) = &mut entry.required_switch {
                    ui.add(egui::DragValue::new(switch_id).range(1..=u32::MAX));
                }
            });
            ui.end_row();
            ui.label(t(TextKey::DbDescription));
            ui.text_edit_multiline(&mut entry.description);
            ui.end_row();
        });
}

fn show_dialogue_editor(ui: &mut Ui, entry: &mut DialogueEntry, locale: Locale) {
    let t = |key| tr(locale, key);
    egui::Grid::new("db_dialogue_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t(TextKey::DbId));
            ui.label(format!("#{}", entry.id));
            ui.end_row();
            ui.label(t(TextKey::DbSpeaker));
            ui.text_edit_singleline(&mut entry.speaker);
            ui.end_row();
        });
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(t(TextKey::DbLines));
        if ui.button(t(TextKey::DbAddLine)).clicked() {
            entry.lines.push(String::new());
        }
    });
    let mut remove_line = None;
    for (idx, line) in entry.lines.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(format!("{}.", idx + 1));
            ui.text_edit_singleline(line);
            if ui.small_button(t(TextKey::Delete)).clicked() {
                remove_line = Some(idx);
            }
        });
    }
    if let Some(idx) = remove_line {
        entry.lines.remove(idx);
    }

    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(t(TextKey::DbChoices));
        if ui.button(t(TextKey::DbAddChoice)).clicked() {
            entry.choices.push(DialogueChoice {
                text: String::new(),
                next_dialogue_id: None,
            });
        }
    });
    let mut remove_choice = None;
    for (idx, choice) in entry.choices.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(t(TextKey::DbChoiceText));
            ui.text_edit_singleline(&mut choice.text);
            let mut has_next = choice.next_dialogue_id.is_some();
            if ui
                .checkbox(&mut has_next, t(TextKey::DbNextDialogue))
                .changed()
            {
                choice.next_dialogue_id = has_next.then_some(1);
            }
            if let Some(next_id) = &mut choice.next_dialogue_id {
                ui.add(egui::DragValue::new(next_id).range(1..=u32::MAX));
            }
            if ui.small_button(t(TextKey::Delete)).clicked() {
                remove_choice = Some(idx);
            }
        });
    }
    if let Some(idx) = remove_choice {
        entry.choices.remove(idx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crud_across_all_eight_rpg_database_sections() {
        let mut editor = DatabaseEditor {
            db: RpgDatabase::default(),
            ..Default::default()
        };

        for section in DatabaseSection::ALL {
            editor.section = section;
            if section == DatabaseSection::SwitchesAndVariables {
                let sw = editor.db.add_switch();
                editor.db.switches[sw].name = "DoorOpen".into();
                editor.db.switches[sw].initial_value = true;
                let var = editor.db.add_variable();
                editor.db.variables[var].name = "Score".into();
                editor.db.variables[var].initial_value = 42;
                assert_eq!(editor.db.switches.len(), 1);
                assert_eq!(editor.db.variables.len(), 1);
            } else {
                let first = editor.add_entry_in_current_section();
                assert_eq!(first, 0);
                let second = editor.duplicate_entry_in_current_section(first);
                assert_eq!(second, 1);
                assert_eq!(editor.section_len(), 2);
                editor.delete_entry_in_current_section(first);
                assert_eq!(editor.section_len(), 1);
            }
        }
    }

    #[test]
    fn database_ron_round_trip_in_project_directory() {
        let dir = tempfile::tempdir().unwrap();
        let mut editor = DatabaseEditor::default();
        let idx = editor.db.add_actor();
        editor.db.actors[idx].name = "Mage".into();
        editor.db.actors[idx].max_mp = 90;
        assert!(editor.dirty());

        let saved_path = editor.save_in_root(dir.path()).unwrap();
        assert_eq!(saved_path, dir.path().join(DATABASE_FILENAME));
        assert!(!editor.dirty());

        let loaded = RpgDatabase::load(&saved_path).unwrap();
        assert_eq!(loaded, editor.db);
    }

    #[test]
    fn sync_project_root_loads_existing_database_ron() {
        let dir = tempfile::tempdir().unwrap();
        let mut custom = RpgDatabase::starter();
        custom.enemies[0].name = "Goblin King".into();
        custom.save(&dir.path().join(DATABASE_FILENAME)).unwrap();

        let mut editor = DatabaseEditor::default();
        editor.sync_project_root(dir.path());
        assert_eq!(editor.db.enemies[0].name, "Goblin King");
        assert!(!editor.dirty());
    }

    #[test]
    fn deleting_referenced_entries_clears_or_rebinds_links() {
        let mut db = RpgDatabase::starter();
        let second_class_idx = db.add_class();
        let second_class_id = db.classes[second_class_idx].id;
        db.actors[0].class_id = second_class_id;

        let second_dialogue_idx = db.add_dialogue();
        let second_dialogue_id = db.dialogues[second_dialogue_idx].id;
        db.dialogues[0].choices.push(DialogueChoice {
            text: "Follow up".to_owned(),
            next_dialogue_id: Some(second_dialogue_id),
        });

        let switch_id = db.switches[0].id;
        db.quests[0].required_switch = Some(switch_id);

        db.remove_class(second_class_idx);
        assert_eq!(db.actors[0].class_id, db.classes[0].id);

        // Deleting the final class clears actor class_id to 0, and adding a replacement class rebinds it
        db.remove_class(0);
        assert_eq!(db.actors[0].class_id, 0);
        let replacement_idx = db.add_class();
        assert_eq!(db.actors[0].class_id, db.classes[replacement_idx].id);

        db.remove_switch(0);
        assert_eq!(db.quests[0].required_switch, None);

        db.remove_dialogue(second_dialogue_idx);
        assert_eq!(db.dialogues[0].choices[0].next_dialogue_id, None);
    }

    #[test]
    fn corrupt_database_ron_is_not_overwritten_by_starter_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATABASE_FILENAME);
        fs::write(&path, "not valid ron {{{").unwrap();

        let mut editor = DatabaseEditor::default();
        editor.sync_project_root(dir.path());
        assert!(editor.load_error.is_some());
        assert!(editor.save_in_root(dir.path()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "not valid ron {{{");

        // Moving the corrupt file aside and reloading starts clean without leaking prior project records
        editor.db.actors[0].name = "StaleProjectHero".into();
        fs::remove_file(&path).unwrap();
        editor.reload_from_root(dir.path()).unwrap();
        assert!(editor.load_error.is_none());
        assert_ne!(editor.db.actors[0].name, "StaleProjectHero");
        assert!(editor.save_in_root(dir.path()).is_ok());
    }
}
