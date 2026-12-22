use std::collections::HashMap;

use egui::Ui;
use nova_core::{EntityId, SceneEntity};
use nova_editor::i18n::{tr, Locale, TextKey};

use crate::document::Document;

#[derive(Default)]
pub(crate) struct Hierarchy {
    rename: Option<(EntityId, String)>,
}

impl Hierarchy {
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        locale: Locale,
    ) -> Result<(), String> {
        let t = |key| tr(locale, key);
        let mut action = Ok(());
        ui.horizontal(|ui| {
            if ui.button(t(TextKey::AddRoot)).clicked() {
                action = doc.create(None, locale);
            }
            if ui
                .add_enabled(
                    doc.selection.is_some(),
                    egui::Button::new(t(TextKey::AddChild)),
                )
                .clicked()
            {
                action = doc.create(doc.selection, locale);
            }
        });

        let mut children = HashMap::<_, Vec<&SceneEntity>>::new();
        for entity in doc.scene().entities() {
            children.entry(entity.parent()).or_default().push(entity);
        }
        let mut pending: Vec<_> = children
            .get(&None)
            .into_iter()
            .flatten()
            .rev()
            .map(|entity| (*entity, 0))
            .collect();
        let mut selection = doc.selection;
        while let Some((entity, depth)) = pending.pop() {
            let id = entity.id();
            let descendants = children.get(&Some(id));
            let state_id = ui.make_persistent_id(("tree", id));
            let open = ui
                .horizontal(|ui| {
                    ui.add_space(12.0 * depth as f32);
                    let mut open = ui
                        .data_mut(|data| data.get_temp::<bool>(state_id))
                        .unwrap_or(true);
                    if descendants.is_some() {
                        if ui.small_button(if open { "−" } else { "+" }).clicked() {
                            open = !open;
                            ui.data_mut(|data| data.insert_temp(state_id, open));
                        }
                    } else {
                        ui.add_space(18.0);
                    }
                    if ui
                        .selectable_label(selection == Some(id), &entity.name)
                        .clicked()
                    {
                        selection = Some(id);
                    }
                    open
                })
                .inner;
            if open {
                pending.extend(
                    descendants
                        .into_iter()
                        .flatten()
                        .rev()
                        .map(|child| (*child, depth + 1)),
                );
            }
        }
        if doc.scene().entities().is_empty() {
            ui.weak(t(TextKey::NoEntities));
        }
        doc.selection = selection;

        if let Some(entity) = doc.selected() {
            let id = entity.id();
            let current_parent = entity.parent();
            ui.separator();
            let mut parent = current_parent;
            egui::ComboBox::from_id_salt("parent")
                .selected_text(
                    current_parent
                        .and_then(|id| doc.scene().entity(id))
                        .map_or(t(TextKey::Root), |entity| &entity.name),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut parent, None, t(TextKey::Root));
                    for candidate in doc
                        .scene()
                        .entities()
                        .iter()
                        .filter(|candidate| candidate.id() != id)
                    {
                        ui.selectable_value(
                            &mut parent,
                            Some(candidate.id()),
                            format!("{} · {}", candidate.name, candidate.id()),
                        );
                    }
                });
            if parent != current_parent {
                action = doc.reparent(id, parent);
            }

            ui.horizontal(|ui| {
                if ui.button(t(TextKey::Rename)).clicked() {
                    self.rename = doc.selected().map(|entity| (id, entity.name.clone()));
                }
                if ui
                    .button(t(TextKey::Delete))
                    .on_hover_text(t(TextKey::DeleteEntityHelp))
                    .clicked()
                {
                    action = doc.delete(id);
                }
            });
        }
        if let Some((id, mut name)) = self
            .rename
            .take()
            .filter(|(id, _)| doc.selection == Some(*id))
        {
            ui.horizontal(|ui| {
                let response = ui.text_edit_singleline(&mut name);
                if ui.button(t(TextKey::Apply)).clicked()
                    || (response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                {
                    action = doc.rename(id, name);
                } else if !ui.button(t(TextKey::Cancel)).clicked() {
                    self.rename = Some((id, name));
                }
            });
        }
        action.map_err(|error| error.to_string())
    }
}
