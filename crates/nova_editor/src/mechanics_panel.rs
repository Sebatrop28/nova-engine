use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError},
};

use egui::{Button, ComboBox, DragValue, TextEdit, Ui};
use nova_core::{
    mechanics::{
        resolve_mechanic_def, MechanicAttachment, MechanicDef, MechanicParamDef, MechanicParamKind,
        MechanicParamValue, MechanicScope, MechanicScriptSource,
    },
    Scene,
};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};
use nova_scripting::mechanics::{
    mechanic_templates_for_scope, validate_mechanic_def, validate_mechanic_source,
    MechanicValidationReport, ValidationSeverity,
};

use crate::{document::Document, path_picker::spawn_open_file};

#[derive(Default)]
pub(crate) struct MechanicsPanel {
    storage: Storage,
    draft: Option<MechanicDef>,
    editing: Option<String>,
    baseline: Option<MechanicDef>,
    validation: Option<(MechanicDef, Option<String>, MechanicValidationReport)>,
    picker: Option<Receiver<Option<PathBuf>>>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Storage {
    #[default]
    Scene,
    Project,
}

impl Storage {
    fn definitions(self, doc: &Document) -> &[MechanicDef] {
        match self {
            Self::Scene => &doc.scene().mechanics,
            Self::Project => doc.project_mechanics(),
        }
    }

    fn edit(
        self,
        doc: &mut Document,
        change: impl FnOnce(&mut Vec<MechanicDef>),
        attachments: impl FnOnce(&mut Scene),
    ) -> Result<(), UiMessage> {
        match self {
            Self::Scene => doc
                .edit_world(|scene| {
                    change(&mut scene.mechanics);
                    attachments(scene);
                })
                .map_err(|error| message!(MechanicEditFailed, error)),
            Self::Project => doc.edit_project_mechanics(|scene, defs| {
                change(defs);
                attachments(scene);
            }),
        }
    }
}

const SCOPES: [(MechanicScope, TextKey); 3] = [
    (MechanicScope::Character, TextKey::MechanicCharacter),
    (MechanicScope::Npc, TextKey::MechanicNpc),
    (MechanicScope::World, TextKey::MechanicWorld),
];

fn template_key(id: &str) -> TextKey {
    match id {
        "player_dash" => TextKey::TemplateDash,
        "npc_patrol" => TextKey::TemplatePatrol,
        "npc_chase" => TextKey::TemplateChase,
        "npc_guard_behavior" => TextKey::TemplateGuard,
        "world_global_rule" => TextKey::TemplateRule,
        "world_weather" => TextKey::TemplateWeather,
        "world_event" => TextKey::TemplateEvent,
        _ => TextKey::MechanicNew,
    }
}

impl MechanicsPanel {
    fn sync_draft(&mut self, doc: &Document) {
        if let Some(id) = &self.editing {
            let current = self
                .storage
                .definitions(doc)
                .iter()
                .find(|def| &def.id == id);
            if current != self.baseline.as_ref() {
                self.baseline = current.cloned();
                self.draft.clone_from(&self.baseline);
                self.picker = None;
                if current.is_none() {
                    self.editing = None;
                }
            }
        }
    }

    pub(crate) fn has_unapplied_draft(&self, doc: &Document) -> bool {
        self.draft.as_ref().is_some_and(|draft| {
            let current = self.editing.as_ref().and_then(|id| {
                self.storage
                    .definitions(doc)
                    .iter()
                    .find(|def| &def.id == id)
            });
            (self.editing.is_none() || current == self.baseline.as_ref()) && current != Some(draft)
        })
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        locale: Locale,
        pending_inspector: bool,
    ) -> Result<(), UiMessage> {
        let t = |key| tr(locale, key);
        ui.heading(t(TextKey::Mechanics));
        ui.weak(t(TextKey::MechanicsHelp));
        self.sync_draft(doc);
        let project_available = doc.can_edit_project_mechanics();
        if self.storage == Storage::Project && !project_available {
            self.storage = Storage::Scene;
            self.draft = None;
            self.editing = None;
        }
        let old_storage = self.storage;
        let can_switch = !self.has_unapplied_draft(doc);
        ui.add_enabled_ui(self.picker.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(t(TextKey::MechanicStorage));
                ui.add_enabled_ui(can_switch, |ui| {
                    ui.selectable_value(
                        &mut self.storage,
                        Storage::Scene,
                        t(TextKey::MechanicScene),
                    )
                    .on_disabled_hover_text(t(TextKey::MechanicApplyBeforeSwitch));
                });
                ui.add_enabled_ui(project_available && can_switch, |ui| {
                    ui.selectable_value(&mut self.storage, Storage::Project, t(TextKey::Project))
                        .on_disabled_hover_text(t(if project_available {
                            TextKey::MechanicApplyBeforeSwitch
                        } else {
                            TextKey::MechanicProjectUnavailable
                        }));
                });
            });
        });
        if old_storage != self.storage {
            self.draft = None;
            self.editing = None;
        }
        if self.storage == Storage::Project {
            ui.weak(t(TextKey::MechanicProjectHelp));
        }

        ui.add_enabled_ui(self.picker.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("mechanic_defs")
                    .selected_text(
                        self.draft
                            .as_ref()
                            .map_or(t(TextKey::MechanicSelect), |def| def.name.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for def in self.storage.definitions(doc) {
                            if ui
                                .selectable_label(
                                    self.editing.as_deref() == Some(&def.id),
                                    format!("{} ({})", def.name, def.id),
                                )
                                .clicked()
                            {
                                self.draft = Some(def.clone());
                                self.editing = Some(def.id.clone());
                                self.baseline = Some(def.clone());
                            }
                        }
                    });
                if ui.button(t(TextKey::MechanicNew)).clicked() {
                    self.editing = None;
                    self.draft = Some(MechanicDef {
                        id: unique_id("mechanic", &doc.scene().mechanics, doc.project_mechanics()),
                        name: t(TextKey::MechanicNew).into(),
                        scope: MechanicScope::Character,
                        description: String::new(),
                        params: Vec::new(),
                        script: MechanicScriptSource::Inline("fn on_update(dt) {\n}\n".into()),
                    });
                }
                ui.menu_button(t(TextKey::MechanicTemplates), |ui| {
                    for (scope, label) in SCOPES {
                        ui.label(t(label));
                        for template in mechanic_templates_for_scope(scope) {
                            let key = template_key(template.id);
                            if ui.button(t(key)).clicked() {
                                let mut def = template.to_mechanic_def();
                                def.id = unique_id(
                                    template.id,
                                    &doc.scene().mechanics,
                                    doc.project_mechanics(),
                                );
                                def.name = t(key).into();
                                def.description.clear();
                                self.editing = None;
                                self.draft = Some(def);
                                ui.close();
                            }
                        }
                    }
                });
            });
        });

        if let Some(def) = &mut self.draft {
            if let Some(picker) = &self.picker {
                match picker.try_recv() {
                    Ok(path) => {
                        self.picker = None;
                        if let Some(path) = path {
                            def.script =
                                MechanicScriptSource::Inline(fs::read_to_string(&path).map_err(
                                    |error| message!(CouldNotOpenPath, path.display(), error),
                                )?);
                        }
                    }
                    Err(TryRecvError::Disconnected) => self.picker = None,
                    Err(TryRecvError::Empty) => (),
                }
            }

            ui.horizontal_wrapped(|ui| {
                ui.label(t(TextKey::MechanicId));
                ui.add_enabled(self.editing.is_none(), TextEdit::singleline(&mut def.id));
            });
            field(ui, t(TextKey::Name), &mut def.name);
            field(ui, t(TextKey::Description), &mut def.description);
            let scope_label = SCOPES
                .iter()
                .find(|(scope, _)| *scope == def.scope)
                .unwrap()
                .1;
            ComboBox::from_id_salt("mechanic_scope")
                .selected_text(t(scope_label))
                .show_ui(ui, |ui| {
                    for (scope, label) in SCOPES {
                        ui.selectable_value(&mut def.scope, scope, t(label));
                    }
                });

            ui.collapsing(t(TextKey::MechanicParameters), |ui| {
                parameters(ui, &mut def.params, locale)
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.strong(t(TextKey::MechanicRhai));
                if ui
                    .add_enabled(
                        self.picker.is_none(),
                        Button::new(t(TextKey::MechanicImport)),
                    )
                    .clicked()
                {
                    self.picker = spawn_open_file(
                        ui.ctx(),
                        t(TextKey::MechanicImport),
                        &["rhai"],
                        &doc.scene_dir(),
                    );
                }
            });
            let mut file_source = None;
            let mut missing_file = false;
            match &mut def.script {
                MechanicScriptSource::Inline(source) => {
                    ui.add(
                        TextEdit::multiline(source)
                            .code_editor()
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                }
                MechanicScriptSource::File(path) => {
                    field(ui, t(TextKey::ScriptPath), path);
                    file_source = read_file_preview(
                        (self.storage == Storage::Scene)
                            .then(|| doc.scene_dir())
                            .as_deref(),
                        doc.project_root().as_deref(),
                        path,
                    )
                    .ok();
                    missing_file = file_source.is_none();
                    if let Some(mut source) = file_source.as_deref() {
                        ui.add(
                            TextEdit::multiline(&mut source)
                                .code_editor()
                                .desired_rows(8)
                                .desired_width(f32::INFINITY),
                        );
                    }
                    if ui
                        .add_enabled(
                            file_source.is_some(),
                            Button::new(t(TextKey::MechanicInline)),
                        )
                        .clicked()
                    {
                        def.script =
                            MechanicScriptSource::Inline(file_source.take().unwrap_or_default());
                    }
                }
            }

            if self
                .validation
                .as_ref()
                .is_none_or(|(saved, file, _)| saved != def || file != &file_source)
            {
                self.validation = Some(validation(def, file_source));
            }
            let report = &self.validation.as_ref().unwrap().2;
            let duplicate = self.editing.is_none()
                && doc
                    .scene()
                    .mechanics
                    .iter()
                    .chain(doc.project_mechanics())
                    .any(|known| known.id == def.id);
            let valid = report.valid && !duplicate && !missing_file;
            let changed = self.editing.as_ref().and_then(|id| {
                self.storage
                    .definitions(doc)
                    .iter()
                    .find(|known| &known.id == id)
            }) != Some(def);
            ui.group(|ui| {
                ui.strong(t(TextKey::MechanicValidation));
                if valid {
                    ui.label(t(TextKey::MechanicValid));
                    if !report.hooks.is_empty() {
                        ui.monospace(report.hooks.join(", "));
                    }
                }
                let error_color = ui.visuals().error_fg_color;
                if duplicate {
                    ui.colored_label(error_color, t(TextKey::MechanicDuplicateId));
                }
                if missing_file {
                    ui.colored_label(error_color, t(TextKey::MechanicMissingFile));
                }
                for issue in &report.issues {
                    let (label, color) = match issue.severity {
                        ValidationSeverity::Error => (TextKey::MechanicError, error_color),
                        ValidationSeverity::Warning => {
                            (TextKey::MechanicWarning, ui.visuals().warn_fg_color)
                        }
                    };
                    let position = issue.line.map_or_else(String::new, |line| {
                        format!(" {line}:{}", issue.column.unwrap_or(1))
                    });
                    ui.colored_label(color, format!("{}{position} — {}", t(label), issue.message));
                }
            });

            let mut apply = false;
            let mut duplicate = false;
            let mut delete = false;
            let mut cancel = false;
            ui.horizontal_wrapped(|ui| {
                let ready = !pending_inspector && self.picker.is_none();
                apply = ui
                    .add_enabled(ready && valid && changed, Button::new(t(TextKey::Apply)))
                    .clicked();
                duplicate = ui
                    .add_enabled(self.picker.is_none(), Button::new(t(TextKey::Duplicate)))
                    .clicked();
                delete = ui
                    .add_enabled(
                        ready && self.editing.is_some(),
                        Button::new(t(TextKey::Delete)),
                    )
                    .on_hover_text(t(if self.storage == Storage::Project {
                        TextKey::MechanicProjectDeleteHelp
                    } else {
                        TextKey::MechanicDeleteHelp
                    }))
                    .clicked();
                cancel = ui
                    .add_enabled(self.picker.is_none(), Button::new(t(TextKey::Cancel)))
                    .clicked();
            });
            if apply {
                let id = self.editing.as_deref();
                store_definition(self.storage, doc, id, def.clone())?;
                self.editing = Some(def.id.clone());
                self.baseline = Some(def.clone());
            } else if delete {
                if let Some(id) = self.editing.take() {
                    delete_definition(self.storage, doc, &id)?;
                }
                self.draft = None;
            } else if duplicate {
                def.id = unique_id(&def.id, &doc.scene().mechanics, doc.project_mechanics());
                self.editing = None;
            } else if cancel {
                self.draft = None;
                self.editing = None;
            }
        }

        ui.separator();
        ui.heading(t(TextKey::MechanicAssignments));
        if pending_inspector {
            ui.weak(t(TextKey::MechanicInspectorPending));
        }
        let mut world = doc.scene().world_mechanics.clone();
        ui.collapsing(t(TextKey::MechanicWorld), |ui| {
            attachments(
                ui,
                &mut world,
                &doc.scene().mechanics,
                doc.project_mechanics(),
                true,
                locale,
            );
        });
        if world != doc.scene().world_mechanics {
            doc.edit_world(|scene| scene.world_mechanics = world)
                .map_err(|error| message!(MechanicEditFailed, error))?;
        }
        if let Some(entity) = doc.selected() {
            let mut entity = entity.clone();
            let old = entity.mechanics.clone();
            ui.add_enabled_ui(!pending_inspector, |ui| {
                ui.collapsing(format!("{}: {}", t(TextKey::Entity), entity.name), |ui| {
                    attachments(
                        ui,
                        &mut entity.mechanics,
                        &doc.scene().mechanics,
                        doc.project_mechanics(),
                        false,
                        locale,
                    );
                });
            });
            if entity.mechanics != old {
                doc.edit(entity)
                    .map_err(|error| message!(MechanicEditFailed, error))?;
            }
        } else {
            ui.weak(t(TextKey::InspectEmpty));
        }
        Ok(())
    }
}

fn read_file_preview(
    scene_root: Option<&Path>,
    project_root: Option<&Path>,
    relative: &str,
) -> io::Result<String> {
    fn read_under(root: &Path, relative: &str) -> io::Result<String> {
        let mut path = root.to_path_buf();
        for component in relative.split('/') {
            path.push(component);
            if fs::symlink_metadata(&path)?.is_symlink() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        let path = path.canonicalize()?;
        if !path.starts_with(root.canonicalize()?) || !path.is_file() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        fs::read_to_string(path)
    }

    if !MechanicScriptSource::is_valid_file_path(relative) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if let Some(root) = scene_root {
        match read_under(root, relative) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            result => return result,
        }
    }
    read_under(project_root.ok_or(io::ErrorKind::NotFound)?, relative)
}

fn validation(
    def: &MechanicDef,
    source: Option<String>,
) -> (MechanicDef, Option<String>, MechanicValidationReport) {
    let mut report = validate_mechanic_def(def);
    if report.valid {
        if let Some(source) = &source {
            report = validate_mechanic_source(source, def.scope, &def.params);
        }
    }
    (def.clone(), source, report)
}

fn unique_id(base: &str, scene: &[MechanicDef], project: &[MechanicDef]) -> String {
    let base = if nova_core::mechanics::is_valid_mechanic_id(base) {
        base
    } else {
        "mechanic"
    };
    let used = |id: &str| scene.iter().chain(project).any(|def| def.id == id);
    if !used(base) {
        return base.into();
    }
    (2..)
        .map(|i| format!("{base}_{i}"))
        .find(|id| !used(id))
        .unwrap()
}

fn maintain_attachments(
    scene: &mut Scene,
    mut edit: impl FnMut(&mut Vec<MechanicAttachment>, bool),
) {
    edit(&mut scene.world_mechanics, true);
    let ids: Vec<_> = scene.entities().iter().map(|entity| entity.id()).collect();
    for id in ids {
        edit(scene.mechanics_mut(id).unwrap(), false);
    }
    for template in scene.characters_3d.values_mut() {
        edit(&mut template.mechanics, false);
    }
    if let Some(level) = &mut scene.level_3d {
        for character in level.character.iter_mut().chain(&mut level.npcs) {
            edit(&mut character.mechanics, false);
        }
    }
}

fn delete_definition(storage: Storage, doc: &mut Document, id: &str) -> Result<(), UiMessage> {
    let maintain =
        storage == Storage::Scene || !doc.scene().mechanics.iter().any(|def| def.id == id);
    storage.edit(
        doc,
        |defs| defs.retain(|def| def.id != id),
        |scene| {
            if maintain {
                maintain_attachments(scene, |list, _| {
                    list.retain(|attachment| attachment.mechanic_id != id)
                });
            }
        },
    )
}

fn store_definition(
    storage: Storage,
    doc: &mut Document,
    id: Option<&str>,
    def: MechanicDef,
) -> Result<(), UiMessage> {
    let index = id.and_then(|id| storage.definitions(doc).iter().position(|def| def.id == id));
    let maintain = index.is_some()
        && (storage == Storage::Scene
            || !doc.scene().mechanics.iter().any(|local| local.id == def.id));
    storage.edit(
        doc,
        |defs| {
            if let Some(index) = index {
                defs[index] = def.clone();
            } else {
                defs.push(def.clone());
            }
        },
        |scene| {
            if maintain {
                maintain_attachments(scene, |list, world| {
                    list.retain_mut(|attachment| {
                        if attachment.mechanic_id != def.id {
                            return true;
                        }
                        if def.scope.is_world_scope() != world {
                            return false;
                        }
                        attachment.params.retain(|name, value| {
                            def.params.iter().any(|param| {
                                param.name == *name && param.default.kind() == value.kind()
                            })
                        });
                        true
                    });
                });
            }
        },
    )
}

fn field(ui: &mut Ui, label: &str, text: &mut String) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        ui.text_edit_singleline(text);
    });
}

fn value_widget(ui: &mut Ui, value: &mut MechanicParamValue) {
    match value {
        MechanicParamValue::Float(value) => {
            ui.add(DragValue::new(value).speed(0.05));
        }
        MechanicParamValue::Int(value) => {
            ui.add(DragValue::new(value));
        }
        MechanicParamValue::Bool(value) => {
            ui.checkbox(value, "");
        }
        MechanicParamValue::String(value) => {
            ui.text_edit_singleline(value);
        }
    }
}

fn parameters(ui: &mut Ui, params: &mut Vec<MechanicParamDef>, locale: Locale) {
    let t = |key| tr(locale, key);
    let mut remove = None;
    for (index, param) in params.iter_mut().enumerate() {
        ui.push_id(index, |ui| {
            ui.group(|ui| {
                field(ui, t(TextKey::Name), &mut param.name);
                field(ui, t(TextKey::Description), &mut param.description);
                ui.horizontal_wrapped(|ui| {
                    let mut kind = param.default.kind();
                    let kinds = [
                        (MechanicParamKind::Float, TextKey::MechanicFloat),
                        (MechanicParamKind::Int, TextKey::MechanicInt),
                        (MechanicParamKind::Bool, TextKey::MechanicBool),
                        (MechanicParamKind::String, TextKey::MechanicString),
                    ];
                    let label = kinds.iter().find(|(value, _)| *value == kind).unwrap().1;
                    ComboBox::from_id_salt("parameter_type")
                        .selected_text(t(label))
                        .show_ui(ui, |ui| {
                            for (value, key) in kinds {
                                ui.selectable_value(&mut kind, value, t(key));
                            }
                        });
                    if kind != param.default.kind() {
                        param.default = match kind {
                            MechanicParamKind::Float => MechanicParamValue::Float(0.0),
                            MechanicParamKind::Int => MechanicParamValue::Int(0),
                            MechanicParamKind::Bool => MechanicParamValue::Bool(false),
                            MechanicParamKind::String => MechanicParamValue::String(String::new()),
                        };
                    }
                    ui.label(t(TextKey::MechanicDefault));
                    value_widget(ui, &mut param.default);
                    if ui.small_button(t(TextKey::Remove)).clicked() {
                        remove = Some(index);
                    }
                });
            });
        });
    }
    if let Some(index) = remove {
        params.remove(index);
    }
    if ui.button(t(TextKey::MechanicAddParameter)).clicked() {
        let name = (1..)
            .map(|i| format!("param_{i}"))
            .find(|name| !params.iter().any(|param| param.name == *name))
            .unwrap();
        params.push(MechanicParamDef::new(name, MechanicParamValue::Float(0.0)));
    }
}

pub(crate) fn attachments(
    ui: &mut Ui,
    list: &mut Vec<MechanicAttachment>,
    scene: &[MechanicDef],
    project: &[MechanicDef],
    world: bool,
    locale: Locale,
) {
    let t = |key| tr(locale, key);
    let mut remove = None;
    for (index, attachment) in list.iter_mut().enumerate() {
        let def = resolve_mechanic_def(&attachment.mechanic_id, scene, project);
        ui.push_id(index, |ui| {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(def.map_or(attachment.mechanic_id.as_str(), |def| def.name.as_str()));
                    ui.checkbox(&mut attachment.enabled, t(TextKey::MechanicEnabled));
                    if ui.small_button(t(TextKey::MechanicDetach)).clicked() {
                        remove = Some(index);
                    }
                });
                if let Some(def) = def {
                    for param in &def.params {
                        ui.horizontal_wrapped(|ui| {
                            let label = if param.label.is_empty() {
                                &param.name
                            } else {
                                &param.label
                            };
                            ui.label(label).on_hover_text(&param.description);
                            let mut overridden = attachment.params.contains_key(&param.name);
                            if ui
                                .checkbox(&mut overridden, t(TextKey::MechanicOverride))
                                .changed()
                            {
                                if overridden {
                                    attachment
                                        .params
                                        .insert(param.name.clone(), param.default.clone());
                                } else {
                                    attachment.params.remove(&param.name);
                                }
                            }
                            if let Some(value) = attachment.params.get_mut(&param.name) {
                                value_widget(ui, value);
                            } else {
                                let mut default = param.default.clone();
                                ui.add_enabled_ui(false, |ui| value_widget(ui, &mut default));
                            }
                        });
                    }
                } else {
                    ui.weak(t(TextKey::MechanicUnknown));
                }
            });
        });
    }
    if let Some(index) = remove {
        list.remove(index);
    }
    let mut added = None;
    ui.menu_button(t(TextKey::MechanicAttach), |ui| {
        let mut available = false;
        for def in scene.iter().chain(
            project
                .iter()
                .filter(|def| !scene.iter().any(|local| local.id == def.id)),
        ) {
            if def.scope.is_world_scope() == world
                && !list
                    .iter()
                    .any(|attachment| attachment.mechanic_id == def.id)
            {
                available = true;
                let scope = SCOPES
                    .iter()
                    .find(|(scope, _)| *scope == def.scope)
                    .unwrap()
                    .1;
                if ui.button(format!("{} · {}", def.name, t(scope))).clicked() {
                    added = Some(MechanicAttachment::new(&def.id));
                    ui.close();
                }
            }
        }
        if !available {
            ui.weak(t(TextKey::MechanicNoneAvailable));
        }
    });
    if let Some(attachment) = added {
        list.push(attachment);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_scripting::mechanics::find_mechanic_template;

    #[test]
    fn undo_refreshes_the_draft_for_a_mechanic_with_the_same_id() {
        let mut scene = Scene::new("test");
        let original = find_mechanic_template("player_dash")
            .unwrap()
            .to_mechanic_def();
        scene.mechanics.push(original.clone());
        let mut doc = Document::new(scene, None);
        let mut edited = original.clone();
        edited.description = "Changed".into();
        store_definition(Storage::Scene, &mut doc, Some(&edited.id), edited.clone()).unwrap();
        let mut panel = MechanicsPanel {
            editing: Some(edited.id.clone()),
            baseline: Some(edited.clone()),
            draft: Some(edited),
            ..Default::default()
        };
        doc.navigate(false);
        assert!(!panel.has_unapplied_draft(&doc));
        panel.sync_draft(&doc);
        assert_eq!(panel.draft.as_ref(), Some(&original));
    }

    #[test]
    fn new_mechanic_draft_is_unapplied() {
        let doc = Document::new(Scene::new("test"), None);
        let panel = MechanicsPanel {
            draft: Some(
                find_mechanic_template("player_dash")
                    .unwrap()
                    .to_mechanic_def(),
            ),
            ..Default::default()
        };
        assert!(!MechanicsPanel::default().has_unapplied_draft(&doc));
        assert!(panel.has_unapplied_draft(&doc));
    }

    #[test]
    fn shared_file_previews_use_project_scripts_even_if_the_scene_has_a_copy() {
        let root = tempfile::tempdir().unwrap();
        let scene = root.path().join("scenes");
        fs::create_dir(&scene).unwrap();
        fs::write(scene.join("script.rhai"), "scene").unwrap();
        fs::write(root.path().join("script.rhai"), "project").unwrap();
        assert_eq!(
            read_file_preview(None, Some(root.path()), "script.rhai").unwrap(),
            "project"
        );
        assert_eq!(
            read_file_preview(Some(&scene), Some(root.path()), "script.rhai").unwrap(),
            "scene"
        );
        assert!(read_file_preview(None, Some(&scene), "missing.rhai").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn file_preview_refuses_symlinks_before_project_fallback() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let scene = root.path().join("scenes");
        fs::create_dir(&scene).unwrap();
        let project = root.path().join("project");
        fs::create_dir(&project).unwrap();
        let external = root.path().join("external.rhai");
        fs::write(&external, "external").unwrap();
        fs::write(project.join("script.rhai"), "project").unwrap();
        assert_eq!(
            read_file_preview(Some(&scene), Some(&project), "script.rhai").unwrap(),
            "project"
        );
        symlink(&external, scene.join("script.rhai")).unwrap();
        assert_eq!(
            read_file_preview(Some(&scene), Some(&project), "script.rhai")
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        symlink(root.path(), project.join("outside")).unwrap();
        assert!(read_file_preview(Some(&scene), Some(&project), "outside/external.rhai").is_err());
    }

    #[test]
    fn mechanic_edit_and_delete_preserve_compatible_overrides_and_are_undoable() {
        let mut scene = Scene::new("mechanics");
        let entity = scene.spawn("hero", None).unwrap();
        let mut def = find_mechanic_template("player_dash")
            .unwrap()
            .to_mechanic_def();
        let param = def.params[0].clone();
        scene.mechanics.push(def.clone());
        let mut attachment = MechanicAttachment::new(&def.id);
        attachment.params.insert(param.name.clone(), param.default);
        scene.mechanics_mut(entity).unwrap().push(attachment);
        let mut doc = Document::new(scene, None);
        def.name = "Dash".into();
        store_definition(Storage::Scene, &mut doc, Some("player_dash"), def.clone()).unwrap();
        assert_eq!(
            doc.scene().entity(entity).unwrap().mechanics[0]
                .params
                .len(),
            1
        );
        def.params[0].default = MechanicParamValue::String(String::new());
        store_definition(Storage::Scene, &mut doc, Some("player_dash"), def).unwrap();
        assert!(doc.scene().entity(entity).unwrap().mechanics[0]
            .params
            .is_empty());
        delete_definition(Storage::Scene, &mut doc, "player_dash").unwrap();
        assert!(doc.scene().entity(entity).unwrap().mechanics.is_empty());
        doc.navigate(false);
        assert_eq!(doc.scene().entity(entity).unwrap().mechanics.len(), 1);
        doc.navigate(false);
        assert_eq!(
            doc.scene().entity(entity).unwrap().mechanics[0]
                .params
                .len(),
            1
        );
    }

    #[test]
    fn mechanic_edit_and_delete_maintain_3d_character_and_template_attachments() {
        use nova_core::{Character3d, CharacterRole3d, CharacterTemplate3d, Level3d};

        let mut scene = Scene::new("3D mechanics");
        let mut def = find_mechanic_template("player_dash")
            .unwrap()
            .to_mechanic_def();
        let changed = def.params[0].name.clone();
        let kept = def.params[1].name.clone();
        let mut attachment = MechanicAttachment::new(&def.id);
        for param in &def.params[..2] {
            attachment
                .params
                .insert(param.name.clone(), param.default.clone());
        }
        scene.mechanics.push(def.clone());
        let mut player = Character3d::mannequin("player", CharacterRole3d::Player);
        player.mechanics.push(attachment);
        let mut npc = player.clone();
        npc.role = CharacterRole3d::Npc;
        npc.mechanics.push(MechanicAttachment::new("unrelated"));
        scene.characters_3d.insert(
            "player".into(),
            CharacterTemplate3d::from_character(&player),
        );
        let level = scene.level_3d.insert(Level3d::default());
        level.character = Some(player);
        level.npcs = vec![
            npc,
            Character3d::mannequin("no mechanic", CharacterRole3d::Npc),
        ];
        let mut doc = Document::new(scene, None);

        def.params[0].default = MechanicParamValue::String(String::new());
        store_definition(Storage::Scene, &mut doc, Some("player_dash"), def).unwrap();
        let level = doc.scene().level_3d.as_ref().unwrap();
        for attachments in [
            &doc.scene().characters_3d["player"].mechanics,
            &level.character.as_ref().unwrap().mechanics,
            &level.npcs[0].mechanics,
        ] {
            assert!(!attachments[0].params.contains_key(&changed));
            assert!(attachments[0].params.contains_key(&kept));
        }
        assert!(level.npcs[1].mechanics.is_empty());
        delete_definition(Storage::Scene, &mut doc, "player_dash").unwrap();
        let level = doc.scene().level_3d.as_ref().unwrap();
        assert!(doc.scene().characters_3d["player"].mechanics.is_empty());
        assert!(level.character.as_ref().unwrap().mechanics.is_empty());
        assert_eq!(
            level.npcs[0].mechanics,
            [MechanicAttachment::new("unrelated")]
        );
    }

    #[test]
    fn project_definitions_are_shared_persisted_and_undoable() {
        use crate::project::ProjectManifest;

        let root = tempfile::tempdir().unwrap();
        let manifest_path = root.path().join("project.ron");
        ProjectManifest {
            version: 1,
            name: "Shared".into(),
            entry_scene: "first.ron".into(),
            asset_root: None,
            input_map: None,
            mechanics: Vec::new(),
            display: None,
        }
        .save(&manifest_path)
        .unwrap();
        let mut scene = Scene::new("test");
        let hero = scene.spawn("hero", None).unwrap();
        let def = find_mechanic_template("player_dash")
            .unwrap()
            .to_mechanic_def();
        let mut standalone = Document::new(scene.clone(), None);
        assert!(!standalone.can_edit_project_mechanics());
        assert!(store_definition(Storage::Project, &mut standalone, None, def.clone()).is_err());
        let mut doc = Document::new(scene, Some(root.path().join("first.ron")));
        assert!(doc.can_edit_project_mechanics());
        store_definition(Storage::Project, &mut doc, None, def.clone()).unwrap();
        assert!(doc.dirty());
        assert!(!doc.scene_dirty());
        assert!(ProjectManifest::read(&manifest_path)
            .unwrap()
            .mechanics
            .is_empty());
        doc.edit_world(|scene| {
            scene
                .mechanics_mut(hero)
                .unwrap()
                .push(MechanicAttachment::new(&def.id))
        })
        .unwrap();
        let mut copy = def.clone();
        copy.id = unique_id(&def.id, &doc.scene().mechanics, doc.project_mechanics());
        store_definition(Storage::Project, &mut doc, None, copy.clone()).unwrap();
        let mut renamed = def.clone();
        renamed.name = "Shared dash".into();
        store_definition(Storage::Project, &mut doc, Some(&def.id), renamed.clone()).unwrap();
        delete_definition(Storage::Project, &mut doc, &def.id).unwrap();
        assert_eq!(doc.project_mechanics(), std::slice::from_ref(&copy));
        assert!(doc.scene().entity(hero).unwrap().mechanics.is_empty());
        doc.navigate(false);
        assert_eq!(doc.project_mechanics(), &[renamed.clone(), copy.clone()]);
        assert_eq!(doc.scene().entity(hero).unwrap().mechanics.len(), 1);
        let preview = doc.play_manifest().unwrap().unwrap();
        let project =
            nova_core::Project::from_ron(&std::fs::read_to_string(preview.path()).unwrap())
                .unwrap();
        assert_eq!(project.mechanics, &[renamed.clone(), copy.clone()]);
        assert!(ProjectManifest::read(&manifest_path)
            .unwrap()
            .mechanics
            .is_empty());
        doc.save_project_mechanics().unwrap();
        assert!(!doc.project_mechanics_dirty());
        let saved = ProjectManifest::read(&manifest_path).unwrap();
        assert_eq!(saved.entry_scene, "first.ron");
        let second = Document::new(Scene::new("second"), Some(root.path().join("second.ron")));
        assert_eq!(second.project_mechanics(), &[renamed, copy]);
        assert!(second.scene().mechanics.is_empty());
        doc.navigate(true);
        assert!(doc.project_mechanics_dirty());
    }
}
