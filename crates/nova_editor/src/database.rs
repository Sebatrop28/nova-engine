use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use egui::Ui;
use nova_core::{
    Actor, Class, DialogueAction, DialogueChoice, DialogueCondition, DialogueNode, DialogueTree,
    Enemy, Item, ItemEffect, Quest, QuestObjective, QuestReward, RpgDatabase, Skill, Stats,
    SwitchDef, TargetScope, VariableDef,
};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};

pub(crate) use nova_core::DATABASE_FILE_NAME as DATABASE_FILENAME;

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

fn next_id(ids: impl Iterator<Item = u32>) -> u32 {
    ids.max().unwrap_or(0).saturating_add(1)
}

pub(crate) trait DatabaseEdits {
    fn add_actor(&mut self, locale: Locale) -> usize;
    fn add_class(&mut self, locale: Locale) -> usize;
    fn add_skill(&mut self, locale: Locale) -> usize;
    fn add_item(&mut self, locale: Locale) -> usize;
    fn add_enemy(&mut self, locale: Locale) -> usize;
    fn add_quest(&mut self, locale: Locale) -> usize;
    fn add_switch(&mut self, locale: Locale) -> usize;
    fn add_variable(&mut self, locale: Locale) -> usize;
    fn add_dialogue(&mut self, locale: Locale) -> usize;
}

impl DatabaseEdits for RpgDatabase {
    fn add_actor(&mut self, locale: Locale) -> usize {
        let id = next_id(self.actors.iter().map(|entry| entry.id));
        self.actors.push(Actor {
            id,
            name: message!(DefaultActorName, id).render(locale),
            class_id: self.classes.first().map_or(0, |c| c.id),
            starting_level: 1,
            stats: Stats {
                max_hp: 100,
                max_mp: 20,
                attack: 10,
                defense: 8,
                agility: 10,
                ..Stats::default()
            },
            starting_equipment: Vec::new(),
            starting_skills: Vec::new(),
            portrait: None,
            sprite: None,
        });
        self.actors.len() - 1
    }

    fn add_class(&mut self, locale: Locale) -> usize {
        let id = next_id(self.classes.iter().map(|entry| entry.id));
        self.classes.push(Class {
            id,
            name: message!(DefaultClassName, id).render(locale),
            stat_growth: Stats {
                max_hp: 12,
                max_mp: 6,
                attack: 3,
                defense: 3,
                agility: 3,
                ..Stats::default()
            },
            learn_skills: Default::default(),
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

    fn add_skill(&mut self, locale: Locale) -> usize {
        let id = next_id(self.skills.iter().map(|entry| entry.id));
        self.skills.push(Skill {
            id,
            name: message!(DefaultSkillName, id).render(locale),
            mp_cost: 5,
            tp_cost: 0,
            target: TargetScope::OneEnemy,
            formula: "20".into(),
            animation: None,
        });
        self.skills.len() - 1
    }

    fn add_item(&mut self, locale: Locale) -> usize {
        let id = next_id(self.items.iter().map(|entry| entry.id));
        self.items.push(Item {
            id,
            name: message!(DefaultItemName, id).render(locale),
            price: 25,
            consumable: true,
            effect: Some(ItemEffect::RestoreHp(25)),
        });
        self.items.len() - 1
    }

    fn add_enemy(&mut self, locale: Locale) -> usize {
        let id = next_id(self.enemies.iter().map(|entry| entry.id));
        self.enemies.push(Enemy {
            id,
            name: message!(DefaultEnemyName, id).render(locale),
            stats: Stats {
                max_hp: 40,
                attack: 10,
                defense: 5,
                ..Stats::default()
            },
            experience: 15,
            gold: 12,
            sprite: None,
            skills: Vec::new(),
            item_drops: Default::default(),
        });
        self.enemies.len() - 1
    }

    fn add_quest(&mut self, locale: Locale) -> usize {
        let id = next_id(self.quests.iter().map(|entry| entry.id));
        self.quests.push(Quest {
            id,
            name: message!(DefaultQuestName, id).render(locale),
            description: String::new(),
            objectives: Vec::new(),
            reward: QuestReward {
                gold: 50,
                experience: 25,
                ..QuestReward::default()
            },
        });
        self.quests.len() - 1
    }

    fn add_switch(&mut self, locale: Locale) -> usize {
        let id = next_id(self.switches.iter().map(|entry| entry.id));
        self.switches.push(SwitchDef {
            id,
            name: message!(DefaultSwitchName, id).render(locale),
            default: false,
        });
        self.switches.len() - 1
    }

    fn add_variable(&mut self, locale: Locale) -> usize {
        let id = next_id(self.variables.iter().map(|entry| entry.id));
        self.variables.push(VariableDef {
            id,
            name: message!(DefaultVariableName, id).render(locale),
            default: 0,
        });
        self.variables.len() - 1
    }

    fn add_dialogue(&mut self, locale: Locale) -> usize {
        let id = next_id(self.dialogue_trees.iter().map(|entry| entry.id));
        self.dialogue_trees.push(DialogueTree {
            id,
            name: message!(DefaultDialogueName, id).render(locale),
            start_node_id: 1,
            nodes: vec![new_dialogue_node(1)],
        });
        self.dialogue_trees.len() - 1
    }
}

fn save_database(db: &RpgDatabase, path: &Path) -> io::Result<()> {
    let text = db.to_ron().map_err(io::Error::other)?;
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

pub(crate) struct DatabaseEditor {
    pub(crate) db: RpgDatabase,
    saved: RpgDatabase,
    section: DatabaseSection,
    selected: Option<usize>,
    filter: String,
    loaded_root: Option<PathBuf>,
    load_error: Option<UiMessage>,
}

impl Default for DatabaseEditor {
    fn default() -> Self {
        let db = RpgDatabase::starter_defaults();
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
                    let starter = RpgDatabase::starter_defaults();
                    self.saved = starter.clone();
                    self.db = starter;
                    self.clamp_selection();
                    self.load_error = Some(message!(CouldNotLoadPath, path.display(), error));
                }
            }
            return;
        }
        self.load_error = None;
        let starter = RpgDatabase::starter_defaults();
        self.saved = starter.clone();
        self.db = starter;
        self.clamp_selection();
    }

    pub(crate) fn save_in_root(&mut self, root: &Path) -> Result<PathBuf, UiMessage> {
        if let Some(err) = &self.load_error {
            return Err(err.clone());
        }
        let path = root.join(DATABASE_FILENAME);
        save_database(&self.db, &path)
            .map_err(|error| message!(CouldNotSavePath, path.display(), error))?;
        self.saved = self.db.clone();
        self.loaded_root = Some(root.to_path_buf());
        Ok(path)
    }

    fn reload_from_root(&mut self, root: &Path) -> Result<(), UiMessage> {
        let path = root.join(DATABASE_FILENAME);
        if !path.exists() {
            if self.load_error.is_some() {
                let starter = RpgDatabase::starter_defaults();
                self.saved = starter.clone();
                self.db = starter;
                self.clamp_selection();
                self.load_error = None;
            }
            return Ok(());
        }
        let loaded = RpgDatabase::load(&path)
            .map_err(|error| message!(CouldNotLoadPath, path.display(), error))?;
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
            DatabaseSection::Dialogues => self.db.dialogue_trees.len(),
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
    ) -> Result<(), UiMessage> {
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
            ui.colored_label(ui.visuals().error_fg_color, load_error.render(locale));
            ui.separator();
        }

        if self.section == DatabaseSection::SwitchesAndVariables {
            self.show_switches_and_variables(ui, locale)
                .map_err(UiMessage::from)?;
        } else {
            self.show_list_and_detail(ui, locale)
                .map_err(UiMessage::from)?;
        }

        if let Some(err) = error {
            return Err(err);
        }
        Ok(())
    }

    fn show_list_and_detail(&mut self, ui: &mut Ui, locale: Locale) -> Result<(), String> {
        let t = |key| tr(locale, key);
        self.clamp_selection();
        let mut result = Ok(());

        egui::SidePanel::left(ui.id().with("db_list_sidebar"))
            .resizable(true)
            .default_width(220.0)
            .min_width(170.0)
            .max_width(320.0)
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(t(TextKey::DbAdd)).clicked() {
                        let idx = self.add_entry_in_current_section(locale);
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
                            result = self.delete_entry_in_current_section(idx, locale);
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
                        ui.push_id(entry.id, |ui| {
                            show_quest_editor(ui, entry, &self.db.switches, locale);
                        });
                    }
                }
                DatabaseSection::Dialogues => {
                    if let Some(entry) = self.db.dialogue_trees.get_mut(idx) {
                        if let Err(error) = show_dialogue_editor(ui, entry, locale) {
                            result = Err(error);
                        }
                    }
                }
                DatabaseSection::SwitchesAndVariables => unreachable!(),
            });
        });
        result
    }

    fn show_switches_and_variables(&mut self, ui: &mut Ui, locale: Locale) -> Result<(), String> {
        let t = |key| tr(locale, key);
        let mut result = Ok(());
        ui.columns(2, |columns| {
            columns[0].horizontal(|ui| {
                ui.strong(t(TextKey::DbSwitches));
                if ui.button(t(TextKey::DbAdd)).clicked() {
                    self.db.add_switch(locale);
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
                            ui.checkbox(&mut sw.default, t(TextKey::DbInitialValue));
                            if ui.small_button(t(TextKey::Delete)).clicked() {
                                remove_switch = Some(idx);
                            }
                        });
                    }
                });
            if let Some(idx) = remove_switch {
                let id = self.db.switches[idx].id;
                result = check_delete(&self.db, RecordRef::Switch(id), locale);
                if result.is_ok() {
                    self.db.switches.remove(idx);
                }
            }

            columns[1].horizontal(|ui| {
                ui.strong(t(TextKey::DbVariables));
                if ui.button(t(TextKey::DbAdd)).clicked() {
                    self.db.add_variable(locale);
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
                            ui.add(egui::DragValue::new(&mut var.default));
                            if ui.small_button(t(TextKey::Delete)).clicked() {
                                remove_var = Some(idx);
                            }
                        });
                    }
                });
            if let Some(idx) = remove_var {
                let id = self.db.variables[idx].id;
                match check_delete(&self.db, RecordRef::Variable(id), locale) {
                    Ok(()) => {
                        self.db.variables.remove(idx);
                    }
                    Err(error) => result = Err(error),
                }
            }
        });
        result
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
                .map(|e| (e.id, e.name.clone()))
                .collect(),
            DatabaseSection::Dialogues => self
                .db
                .dialogue_trees
                .iter()
                .map(|e| (e.id, e.name.clone()))
                .collect(),
            DatabaseSection::SwitchesAndVariables => Vec::new(),
        }
    }

    fn add_entry_in_current_section(&mut self, locale: Locale) -> usize {
        match self.section {
            DatabaseSection::Actors => self.db.add_actor(locale),
            DatabaseSection::Classes => self.db.add_class(locale),
            DatabaseSection::Skills => self.db.add_skill(locale),
            DatabaseSection::Items => self.db.add_item(locale),
            DatabaseSection::Enemies => self.db.add_enemy(locale),
            DatabaseSection::Quests => self.db.add_quest(locale),
            DatabaseSection::Dialogues => self.db.add_dialogue(locale),
            DatabaseSection::SwitchesAndVariables => self.db.add_switch(locale),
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
                let mut copy = self.db.dialogue_trees[idx].clone();
                copy.id = next_id(self.db.dialogue_trees.iter().map(|e| e.id));
                self.db.dialogue_trees.push(copy);
                self.db.dialogue_trees.len() - 1
            }
            DatabaseSection::SwitchesAndVariables => idx,
        }
    }

    fn delete_entry_in_current_section(
        &mut self,
        idx: usize,
        locale: Locale,
    ) -> Result<(), String> {
        use RecordRef::*;
        let target = match self.section {
            DatabaseSection::Classes => self.db.classes.get(idx).map(|entry| Class(entry.id)),
            DatabaseSection::Skills => self.db.skills.get(idx).map(|entry| Skill(entry.id)),
            DatabaseSection::Items => self.db.items.get(idx).map(|entry| Item(entry.id)),
            DatabaseSection::Enemies => self.db.enemies.get(idx).map(|entry| Enemy(entry.id)),
            DatabaseSection::Quests => self.db.quests.get(idx).map(|entry| Quest(entry.id)),
            _ => None,
        };
        if let Some(target) = target {
            check_delete(&self.db, target, locale)?;
        }
        match self.section {
            DatabaseSection::Actors => {
                if idx < self.db.actors.len() {
                    self.db.actors.remove(idx);
                }
            }
            DatabaseSection::Classes => {
                if idx < self.db.classes.len() {
                    self.db.classes.remove(idx);
                }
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
                self.db.dialogue_trees.remove(idx);
            }
            DatabaseSection::SwitchesAndVariables => {}
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum RecordRef {
    Class(u32),
    Skill(u32),
    Item(u32),
    Enemy(u32),
    Quest(u32),
    Switch(u32),
    Variable(u32),
}

fn check_delete(db: &RpgDatabase, target: RecordRef, locale: Locale) -> Result<(), String> {
    use RecordRef::*;
    let mut owners = Vec::new();
    let mut owner = |key, id, name| owners.push(format!("{} #{id}: {name}", tr(locale, key)));
    for actor in &db.actors {
        if match target {
            Class(id) => actor.class_id == id,
            Skill(id) => actor.starting_skills.contains(&id),
            _ => false,
        } {
            owner(TextKey::DbActors, actor.id, actor.name.as_str());
        }
    }
    if let Skill(id) = target {
        for class in &db.classes {
            if class.learn_skills.values().any(|ids| ids.contains(&id)) {
                owner(TextKey::DbClasses, class.id, class.name.as_str());
            }
        }
    }
    for enemy in &db.enemies {
        if match target {
            Skill(id) => enemy.skills.contains(&id),
            Item(id) => enemy.item_drops.contains_key(&id),
            _ => false,
        } {
            owner(TextKey::DbEnemies, enemy.id, enemy.name.as_str());
        }
    }
    if let Enemy(id) = target {
        for troop in &db.enemy_troops {
            if troop.members.iter().any(|member| member.enemy_id == id) {
                owner(TextKey::DbEnemyTroops, troop.id, troop.name.as_str());
            }
        }
    }
    for quest in &db.quests {
        if matches!(target, Item(id) if quest.reward.items.contains_key(&id))
            || quest
                .objectives
                .iter()
                .any(|objective| match (target, objective) {
                    (Enemy(id), QuestObjective::DefeatEnemy { enemy_id, .. }) => id == *enemy_id,
                    (Item(id), QuestObjective::CollectItem { item_id, .. }) => id == *item_id,
                    (Switch(id), QuestObjective::SetSwitch { switch_id, .. }) => id == *switch_id,
                    _ => false,
                })
        {
            owner(TextKey::DbQuests, quest.id, quest.name.as_str());
        }
    }
    for tree in &db.dialogue_trees {
        if tree
            .nodes
            .iter()
            .flat_map(|node| &node.choices)
            .any(|choice| {
                choice
                    .conditions
                    .iter()
                    .any(|condition| match (target, condition) {
                        (Switch(id), DialogueCondition::SwitchEquals { switch_id, .. }) => {
                            id == *switch_id
                        }
                        (Variable(id), DialogueCondition::VariableAtLeast { variable_id, .. }) => {
                            id == *variable_id
                        }
                        (Quest(id), DialogueCondition::QuestIs { quest_id, .. }) => id == *quest_id,
                        _ => false,
                    })
                    || choice.actions.iter().any(|action| match (target, action) {
                        (Switch(id), DialogueAction::SetSwitch { switch_id, .. }) => {
                            id == *switch_id
                        }
                        (Variable(id), DialogueAction::SetVariable { variable_id, .. }) => {
                            id == *variable_id
                        }
                        (Quest(id), DialogueAction::SetQuestStatus { quest_id, .. }) => {
                            id == *quest_id
                        }
                        _ => false,
                    })
            })
        {
            owner(TextKey::DbDialogues, tree.id, tree.name.as_str());
        }
    }
    delete_result(locale, owners)
}

fn delete_result(locale: Locale, owners: Vec<String>) -> Result<(), String> {
    if owners.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} {}",
            tr(locale, TextKey::DbDeleteReferenced),
            owners.join("; ")
        ))
    }
}

fn edit_stat(ui: &mut Ui, locale: Locale, key: TextKey, value: &mut u32) {
    ui.label(tr(locale, key));
    ui.add(egui::DragValue::new(value));
    ui.end_row();
}

fn edit_name(ui: &mut Ui, locale: Locale, id: u32, name: &mut String) {
    ui.label(tr(locale, TextKey::DbId));
    ui.label(format!("#{id}"));
    ui.end_row();
    ui.label(tr(locale, TextKey::Name));
    ui.text_edit_singleline(name);
    ui.end_row();
}

fn edit_stats(ui: &mut Ui, stats: &mut Stats, locale: Locale) {
    for (key, value) in [
        (TextKey::DbMaxHp, &mut stats.max_hp),
        (TextKey::DbMaxMp, &mut stats.max_mp),
        (TextKey::DbAttack, &mut stats.attack),
        (TextKey::DbDefense, &mut stats.defense),
        (TextKey::DbSpeed, &mut stats.agility),
    ] {
        edit_stat(ui, locale, key, value);
    }
}

fn show_actor_editor(ui: &mut Ui, entry: &mut Actor, locale: Locale) {
    egui::Grid::new("db_actor_grid")
        .num_columns(2)
        .show(ui, |ui| {
            edit_name(ui, locale, entry.id, &mut entry.name);
            edit_stat(ui, locale, TextKey::DbClassId, &mut entry.class_id);
            edit_stat(ui, locale, TextKey::DbLevel, &mut entry.starting_level);
            edit_stats(ui, &mut entry.stats, locale);
        });
}

fn show_class_editor(ui: &mut Ui, entry: &mut Class, locale: Locale) {
    egui::Grid::new("db_class_grid")
        .num_columns(2)
        .show(ui, |ui| {
            edit_name(ui, locale, entry.id, &mut entry.name);
            edit_stats(ui, &mut entry.stat_growth, locale);
        });
}

fn skill_target_key(target: TargetScope) -> TextKey {
    match target {
        TargetScope::User => TextKey::TargetUser,
        TargetScope::OneAlly => TextKey::TargetOneAlly,
        TargetScope::AllAllies => TextKey::TargetAllAllies,
        TargetScope::OneEnemy => TextKey::TargetOneEnemy,
        TargetScope::AllEnemies => TextKey::TargetAllEnemies,
    }
}

fn show_skill_editor(ui: &mut Ui, entry: &mut Skill, locale: Locale) {
    let targets = [
        TargetScope::User,
        TargetScope::OneAlly,
        TargetScope::AllAllies,
        TargetScope::OneEnemy,
        TargetScope::AllEnemies,
    ];
    egui::Grid::new("db_skill_grid")
        .num_columns(2)
        .show(ui, |ui| {
            edit_name(ui, locale, entry.id, &mut entry.name);
            edit_stat(ui, locale, TextKey::DbMpCost, &mut entry.mp_cost);
            ui.label(tr(locale, TextKey::DbPower));
            ui.text_edit_singleline(&mut entry.formula);
            ui.end_row();
            ui.label(tr(locale, TextKey::DbTargetScope));
            egui::ComboBox::from_id_salt("target")
                .selected_text(tr(locale, skill_target_key(entry.target)))
                .show_ui(ui, |ui| {
                    for target in targets {
                        ui.selectable_value(
                            &mut entry.target,
                            target,
                            tr(locale, skill_target_key(target)),
                        );
                    }
                });
            ui.end_row();
        });
}

fn show_item_editor(ui: &mut Ui, entry: &mut Item, locale: Locale) {
    egui::Grid::new("db_item_grid")
        .num_columns(2)
        .show(ui, |ui| {
            edit_name(ui, locale, entry.id, &mut entry.name);
            edit_stat(ui, locale, TextKey::DbPrice, &mut entry.price);
            ui.label(tr(locale, TextKey::DbConsumable));
            ui.checkbox(&mut entry.consumable, "");
            ui.end_row();
            ui.label(tr(locale, TextKey::DbEffectValue));
            ui.horizontal(|ui| {
                let previous_kind = match entry.effect {
                    None => 0,
                    Some(ItemEffect::RestoreHp(_)) => 1,
                    Some(ItemEffect::RestoreMp(_)) => 2,
                };
                let mut kind = previous_kind;
                for (id, label) in [(0, "—"), (1, "HP"), (2, "MP")] {
                    ui.selectable_value(&mut kind, id, label);
                }
                if previous_kind != kind {
                    entry.effect = match kind {
                        1 => Some(ItemEffect::RestoreHp(1)),
                        2 => Some(ItemEffect::RestoreMp(1)),
                        _ => None,
                    };
                }
                if let Some(ItemEffect::RestoreHp(value) | ItemEffect::RestoreMp(value)) =
                    &mut entry.effect
                {
                    ui.add(egui::DragValue::new(value));
                }
            });
            ui.end_row();
        });
}

fn show_enemy_editor(ui: &mut Ui, entry: &mut Enemy, locale: Locale) {
    egui::Grid::new("db_enemy_grid")
        .num_columns(2)
        .show(ui, |ui| {
            edit_name(ui, locale, entry.id, &mut entry.name);
            edit_stats(ui, &mut entry.stats, locale);
            edit_stat(ui, locale, TextKey::DbExpReward, &mut entry.experience);
            edit_stat(ui, locale, TextKey::DbGoldReward, &mut entry.gold);
        });
}

fn show_quest_editor(ui: &mut Ui, entry: &mut Quest, switches: &[SwitchDef], locale: Locale) {
    egui::Grid::new("db_quest_grid")
        .num_columns(2)
        .show(ui, |ui| {
            edit_name(ui, locale, entry.id, &mut entry.name);
            ui.label(tr(locale, TextKey::DbDescription));
            ui.text_edit_multiline(&mut entry.description);
            ui.end_row();
            edit_stat(
                ui,
                locale,
                TextKey::DbExpReward,
                &mut entry.reward.experience,
            );
            edit_stat(ui, locale, TextKey::DbGoldReward, &mut entry.reward.gold);
        });
    let mut removed = None;
    for (index, objective) in entry.objectives.iter().enumerate() {
        let QuestObjective::SetSwitch { switch_id, value } = objective else {
            continue;
        };
        ui.push_id(index, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr(locale, TextKey::DbRequiredSwitch));
                let name = switches
                    .iter()
                    .find(|switch| switch.id == *switch_id)
                    .map_or("", |switch| switch.name.as_str());
                ui.label(format!("#{switch_id}: {name}"));
                ui.label(tr(
                    locale,
                    if *value {
                        TextKey::PortTrue
                    } else {
                        TextKey::PortFalse
                    },
                ));
                if ui.small_button(tr(locale, TextKey::Delete)).clicked() {
                    removed = Some(index);
                }
            });
        });
    }
    if let Some(index) = removed {
        entry.objectives.remove(index);
    }
}

fn new_dialogue_node(id: u32) -> DialogueNode {
    DialogueNode {
        id,
        speaker: String::new(),
        text: String::new(),
        portrait: None,
        choices: Vec::new(),
    }
}

fn show_dialogue_editor(
    ui: &mut Ui,
    entry: &mut DialogueTree,
    locale: Locale,
) -> Result<(), String> {
    let t = |key| tr(locale, key);
    egui::Grid::new("db_dialogue_grid")
        .num_columns(2)
        .show(ui, |ui| {
            edit_name(ui, locale, entry.id, &mut entry.name);
            edit_stat(ui, locale, TextKey::NodeOnStart, &mut entry.start_node_id);
        });
    if ui.button(t(TextKey::DbAddLine)).clicked() {
        entry.nodes.push(new_dialogue_node(next_id(
            entry.nodes.iter().map(|node| node.id),
        )));
    }
    let mut removed = None;
    for node in &mut entry.nodes {
        ui.push_id(node.id, |ui| {
            ui.horizontal(|ui| {
                ui.strong(format!("#{}", node.id));
                ui.label(t(TextKey::DbSpeaker));
                ui.text_edit_singleline(&mut node.speaker);
                if node.id != entry.start_node_id && ui.button(t(TextKey::Delete)).clicked() {
                    removed = Some(node.id);
                }
            });
            ui.text_edit_multiline(&mut node.text);
            if ui.button(t(TextKey::DbAddChoice)).clicked() {
                node.choices.push(DialogueChoice {
                    text: String::new(),
                    target_node_id: None,
                    conditions: Vec::new(),
                    actions: Vec::new(),
                });
            }
            let mut remove_choice = None;
            for (index, choice) in node.choices.iter_mut().enumerate() {
                ui.push_id(index, |ui| {
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut choice.text);
                        let mut linked = choice.target_node_id.is_some();
                        if ui
                            .checkbox(&mut linked, t(TextKey::DbNextDialogue))
                            .changed()
                        {
                            choice.target_node_id = linked.then_some(entry.start_node_id);
                        }
                        if let Some(id) = &mut choice.target_node_id {
                            ui.add(egui::DragValue::new(id).range(1..=u32::MAX));
                        }
                        if ui.small_button(t(TextKey::Delete)).clicked() {
                            remove_choice = Some(index);
                        }
                    });
                });
            }
            if let Some(index) = remove_choice {
                node.choices.remove(index);
            }
        });
    }
    if let Some(id) = removed {
        delete_result(
            locale,
            entry
                .nodes
                .iter()
                .filter(|node| {
                    node.id != id
                        && node
                            .choices
                            .iter()
                            .any(|choice| choice.target_node_id == Some(id))
                })
                .map(|node| {
                    format!(
                        "{} #{}: {}",
                        t(TextKey::DbDialogueNodes),
                        node.id,
                        node.speaker
                    )
                })
                .collect(),
        )?;
        entry.nodes.retain(|node| node.id != id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crud_across_all_eight_rpg_database_sections() {
        let mut editor = DatabaseEditor {
            db: RpgDatabase::from_ron("(version: 1)").unwrap(),
            ..Default::default()
        };

        for section in DatabaseSection::ALL {
            editor.section = section;
            if section == DatabaseSection::SwitchesAndVariables {
                let sw = editor.db.add_switch(Locale::En);
                editor.db.switches[sw].name = "DoorOpen".into();
                editor.db.switches[sw].default = true;
                let var = editor.db.add_variable(Locale::En);
                editor.db.variables[var].name = "Score".into();
                editor.db.variables[var].default = 42;
                assert_eq!(editor.db.switches.len(), 1);
                assert_eq!(editor.db.variables.len(), 1);
            } else {
                let first = editor.add_entry_in_current_section(Locale::En);
                assert_eq!(first, 0);
                let second = editor.duplicate_entry_in_current_section(first);
                assert_eq!(second, 1);
                assert_eq!(editor.section_len(), 2);
                if section == DatabaseSection::Classes {
                    editor.db.actors[0].class_id = editor.db.classes[second].id;
                }
                editor
                    .delete_entry_in_current_section(first, Locale::En)
                    .unwrap();
                assert_eq!(editor.section_len(), 1);
            }
        }
    }

    #[test]
    fn database_ron_round_trip_in_project_directory() {
        let dir = tempfile::tempdir().unwrap();
        let mut editor = DatabaseEditor::default();
        let idx = editor.db.add_actor(Locale::En);
        editor.db.actors[idx].name = "Mage".into();
        editor.db.actors[idx].stats.max_mp = 90;
        assert!(editor.dirty());

        let saved_path = editor.save_in_root(dir.path()).unwrap();
        assert_eq!(saved_path, dir.path().join(DATABASE_FILENAME));
        assert!(!editor.dirty());

        let loaded = RpgDatabase::load(&saved_path).unwrap();
        assert_eq!(loaded, editor.db);
    }

    #[test]
    fn new_records_and_skill_targets_use_the_editor_locale() {
        for (locale, name, target) in [
            (Locale::Es, "Habilidad 1", "Un enemigo"),
            (Locale::Zh, "技能 1", "单个敌方"),
            (Locale::Ja, "スキル 1", "敵単体"),
        ] {
            let mut db = RpgDatabase::from_ron("(version: 1)").unwrap();
            let index = db.add_skill(locale);
            let skill = &mut db.skills[index];
            assert_eq!(skill.name, name);
            let output = egui::Context::default().run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show_skill_editor(ui, skill, locale));
            });
            assert!(output.shapes.iter().any(|clipped| matches!(
                &clipped.shape, egui::Shape::Text(text) if text.galley.text() == target
            )));
            assert_eq!(skill.target, TargetScope::OneEnemy);
        }
    }

    #[test]
    fn sync_project_root_loads_existing_database_ron() {
        let dir = tempfile::tempdir().unwrap();
        let mut custom = RpgDatabase::starter_defaults();
        custom.enemies[0].name = "Goblin King".into();
        custom.save(dir.path().join(DATABASE_FILENAME)).unwrap();

        let mut editor = DatabaseEditor::default();
        editor.sync_project_root(dir.path());
        assert_eq!(editor.db.enemies[0].name, "Goblin King");
        assert!(!editor.dirty());
    }

    #[test]
    fn deleting_referenced_entries_preserves_records_and_names_owners() {
        let mut editor = DatabaseEditor::default();
        let before = editor.db.clone();
        for locale in Locale::ALL {
            editor.section = DatabaseSection::Enemies;
            let error = editor
                .delete_entry_in_current_section(0, locale)
                .unwrap_err();
            assert!(error.starts_with(tr(locale, TextKey::DbDeleteReferenced)));
            assert!(error.contains(&before.enemy_troops[0].name));
            assert!(error.contains(&before.quests[0].name));
            editor.section = DatabaseSection::Classes;
            let error = editor
                .delete_entry_in_current_section(0, locale)
                .unwrap_err();
            assert!(error.contains(&before.actors[0].name));
            assert_eq!(editor.db, before);
        }
        for (section, owner) in [
            (DatabaseSection::Skills, before.enemies[0].name.as_str()),
            (DatabaseSection::Items, before.quests[0].name.as_str()),
            (
                DatabaseSection::Quests,
                before.dialogue_trees[0].name.as_str(),
            ),
        ] {
            editor.section = section;
            let error = editor
                .delete_entry_in_current_section(0, Locale::En)
                .unwrap_err();
            assert!(error.contains(owner));
        }
        for target in [
            RecordRef::Switch(before.switches[0].id),
            RecordRef::Variable(before.variables[0].id),
        ] {
            let error = check_delete(&editor.db, target, Locale::En).unwrap_err();
            assert!(error.contains(&before.dialogue_trees[0].name));
        }
        assert_eq!(editor.db, before);
        editor.db.validate().unwrap();
    }

    #[test]
    fn removing_a_quest_switch_objective_allows_deleting_its_switch() {
        for locale in [Locale::Fr, Locale::Zh, Locale::Ja] {
            assert_quest_switch_objective_can_be_removed(locale);
        }
    }

    fn assert_quest_switch_objective_can_be_removed(locale: Locale) {
        let mut db = RpgDatabase::starter_defaults();
        let switch_index = db.add_switch(Locale::En);
        let switch_id = db.switches[switch_index].id;
        let target = RecordRef::Switch(switch_id);
        let unrelated = db.quests[0].objectives.clone();
        db.quests[0].objectives.push(QuestObjective::SetSwitch {
            switch_id,
            value: true,
        });
        assert!(check_delete(&db, target, locale)
            .unwrap_err()
            .contains(&db.quests[0].name));

        let ctx = egui::Context::default();
        let mut frame = |events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(500.0, 300.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        show_quest_editor(ui, &mut db.quests[0], &db.switches, locale);
                    });
                },
            )
        };
        let pos = frame(Vec::new())
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == tr(locale, TextKey::Delete) => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("quest switch objective has a localized delete control");
        let click = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = frame(vec![egui::Event::PointerMoved(pos), click(true)]);
        let _ = frame(vec![click(false)]);

        assert_eq!(db.quests[0].objectives, unrelated);
        check_delete(&db, target, locale).unwrap();
        db.switches.remove(switch_index);
        db.validate().unwrap();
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
