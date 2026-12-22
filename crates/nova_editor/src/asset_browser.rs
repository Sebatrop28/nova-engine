use std::path::{Path, PathBuf};

use egui::{Button, Ui};
use nova_assets::{AssetKind, AssetRegistry};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};

use crate::console::LogBuffer;
use crate::document::Document;

#[derive(Default)]
pub(crate) struct AssetBrowser {
    root: Option<PathBuf>,
    registry: AssetRegistry,
    error: Option<UiMessage>,
}

impl AssetBrowser {
    fn reload(&mut self, root: &Path, import: bool, logs: &LogBuffer) {
        self.root = Some(root.into());
        let result = if import {
            AssetRegistry::import_dir(root)
        } else if root.is_dir() {
            AssetRegistry::load_imported_dir(root)
        } else {
            Ok(AssetRegistry::default())
        };
        match result {
            Ok(registry) => {
                self.registry = registry;
                self.error = None;
            }
            Err(error) => {
                self.registry = AssetRegistry::default();
                let error = message!(AssetIndexFailed, root.display(), error);
                logs.warn(error.clone());
                self.error = Some(error);
            }
        }
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        has_inspector_edits: bool,
        locale: Locale,
        logs: &LogBuffer,
    ) -> Result<bool, UiMessage> {
        let t = |key| tr(locale, key);
        let root = doc.asset_root();
        ui.label(root.display().to_string());
        let (import, refresh) = ui
            .horizontal_wrapped(|ui| {
                (
                    ui.button(t(TextKey::ImportAssets)).clicked(),
                    ui.button(t(TextKey::Refresh)).clicked(),
                )
            })
            .inner;
        let reloaded = import || refresh || self.root.as_ref() != Some(&root);
        if reloaded {
            self.reload(&root, import, logs);
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error.render(locale));
        } else if self.registry.is_empty() {
            ui.weak(t(TextKey::NoAssets));
        }
        let has_sprite = doc.selected().is_some_and(|entity| entity.sprite.is_some());
        let has_audio = doc
            .selected()
            .is_some_and(|entity| entity.audio_source.is_some());
        let mut records: Vec<_> = self.registry.records().collect();
        records.sort_unstable_by_key(|record| &record.relative_path);
        for record in records {
            ui.separator();
            ui.strong(&record.relative_path);
            let (has_component, label, missing) = match record.kind {
                AssetKind::Texture2d => (
                    has_sprite,
                    t(TextKey::AssignSprite),
                    t(TextKey::SelectSprite),
                ),
                AssetKind::Audio => (has_audio, t(TextKey::AssignAudio), t(TextKey::SelectAudio)),
            };
            if ui
                .add_enabled(has_component && !has_inspector_edits, Button::new(label))
                .on_disabled_hover_text(if has_component {
                    t(TextKey::FinishInspectorEdits)
                } else {
                    missing
                })
                .clicked()
            {
                match record.kind {
                    AssetKind::Texture2d => doc.assign_sprite_asset(record.id.clone())?,
                    AssetKind::Audio => doc.assign_audio_asset(record.id.clone())?,
                }
            }
            ui.monospace(record.id.as_str());
        }
        Ok(reloaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn translated_refresh_wraps_inside_a_narrow_panel() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::new(
            nova_core::Scene::new("Test"),
            Some(dir.path().join("scene.ron")),
        );
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(170.0, 200.0),
            )),
            ..Default::default()
        };
        let mut browser = AssetBrowser::default();
        let output = egui::Context::default().run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                browser
                    .show(ui, &mut doc, false, Locale::Fr, &LogBuffer::default())
                    .unwrap();
            });
        });
        let button = |key| {
            output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text() == tr(Locale::Fr, key) => {
                        let bounds = text.visual_bounding_rect();
                        assert!(clipped.clip_rect.contains_rect(bounds));
                        Some(bounds)
                    }
                    _ => None,
                })
                .unwrap()
        };
        assert!(button(TextKey::Refresh).top() >= button(TextKey::ImportAssets).bottom());
    }

    #[test]
    fn import_and_refresh_index_the_same_texture_and_audio_ids() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join("sheet.png"),
            include_bytes!("../../../assets/scenes/signal-sheet.png"),
        )
        .unwrap();
        fs::write(root.join("sound.wav"), b"RIFF\0\0\0\0WAVE").unwrap();
        let mut browser = AssetBrowser::default();
        browser.reload(root, false, &LogBuffer::default());
        assert!(browser.registry.is_empty());
        browser.reload(root, true, &LogBuffer::default());
        assert!(browser.error.is_none());
        let texture = browser.registry.id_for_path("sheet.png").unwrap().clone();
        let audio = browser.registry.id_for_path("sound.wav").unwrap().clone();
        browser.reload(root, false, &LogBuffer::default());
        assert_eq!(
            browser.registry.get(&texture).unwrap().kind,
            AssetKind::Texture2d
        );
        assert_eq!(browser.registry.get(&audio).unwrap().kind, AssetKind::Audio);
    }
}
