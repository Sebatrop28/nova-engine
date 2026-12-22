use std::{
    fs, io,
    path::{Path, PathBuf},
};

use egui::{Button, Ui};
use nova_assets::{AssetKind, AssetRecord, AssetRegistry};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};

use crate::console::LogBuffer;
use crate::document::Document;
use crate::path_picker::{PathField, Pick};

const ASSET_EXTENSIONS: &[&str] = &["png", "wav", "ogg", "mp3", "flac"];

#[derive(Default)]
pub(crate) struct AssetBrowser {
    root: Option<PathBuf>,
    registry: AssetRegistry,
    error: Option<UiMessage>,
    import_path: Option<PathField>,
}

pub(crate) fn import_asset(root: &Path, source: &Path) -> Result<AssetRecord, UiMessage> {
    let source = source
        .canonicalize()
        .map_err(|error| message!(CouldNotResolvePath, source.display(), error))?;
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.contains(['\\', ':']))
        .filter(|_| {
            source.extension().is_some_and(|ext| {
                ASSET_EXTENSIONS
                    .iter()
                    .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            }) && source.is_file()
        })
        .ok_or_else(|| message!(InvalidAssetSource, source.display()))?;
    fs::create_dir_all(root)
        .map_err(|error| message!(CouldNotCreatePath, root.display(), error))?;
    let root = root
        .canonicalize()
        .map_err(|error| message!(CouldNotResolvePath, root.display(), error))?;
    let in_root = source.strip_prefix(&root);
    let relative = match in_root {
        Ok(path) => path
            .iter()
            .map(|part| part.to_str())
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| message!(InvalidAssetSource, source.display()))?
            .join("/"),
        Err(_) => {
            let destination = root.join(name);
            let sidecar = root.join(format!("{name}.meta.ron"));
            if sidecar.exists() {
                return Err(message!(PathAlreadyExists, sidecar.display()));
            }
            let mut file = fs::File::open(&source)
                .map_err(|error| message!(CouldNotOpenPath, source.display(), error))?;
            let mut copy = tempfile::NamedTempFile::new_in(&root)
                .map_err(|error| message!(CouldNotCreatePath, root.display(), error))?;
            io::copy(&mut file, &mut copy)
                .map_err(|error| message!(CouldNotWritePath, destination.display(), error))?;
            copy.persist_noclobber(&destination)
                .map_err(|error| message!(CouldNotWritePath, destination.display(), error.error))?;
            name.to_owned()
        }
    };
    match AssetRegistry::import_file(&root, &relative) {
        Ok(record) => Ok(record),
        Err(error) => {
            if !source.starts_with(&root) {
                let path = root.join(&relative);
                fs::remove_file(&path)
                    .map_err(|error| message!(CouldNotDeletePath, path.display(), error))?;
            }
            Err(message!(AssetIndexFailed, root.display(), error))
        }
    }
}

impl AssetBrowser {
    pub(crate) fn invalidate(&mut self) {
        self.root = None;
    }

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

    pub(crate) fn has_dialog(&self) -> bool {
        self.import_path.is_some()
    }

    pub(crate) fn import_dialog(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        locale: Locale,
        logs: &LogBuffer,
    ) -> bool {
        let Some(mut path) = self.import_path.take() else {
            return false;
        };
        let t = |key| tr(locale, key);
        let modal = egui::Modal::new(egui::Id::new("import_asset_file")).show(ctx, |ui| {
            ui.heading(t(TextKey::ImportAssetFile));
            ui.label(t(TextKey::FilePath));
            path.show(
                ui,
                Pick::Open(ASSET_EXTENSIONS),
                TextKey::ImportAssetFile,
                root,
                locale,
            );
            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error.render(locale));
            }
            ui.horizontal(|ui| {
                (
                    ui.add_enabled(
                        !path.path().as_os_str().is_empty(),
                        Button::new(t(TextKey::ImportAssetFile)),
                    )
                    .clicked(),
                    ui.button(t(TextKey::Cancel)).clicked(),
                )
            })
            .inner
        });
        let (import, cancel) = modal.inner;
        if cancel || modal.should_close() {
            return false;
        }
        if import {
            match import_asset(root, path.path()) {
                Ok(_) => {
                    self.reload(root, false, logs);
                    return true;
                }
                Err(error) => self.error = Some(error),
            }
        }
        self.import_path = Some(path);
        false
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
        let (import, refresh, import_file) = ui
            .horizontal_wrapped(|ui| {
                (
                    ui.button(t(TextKey::ImportAssets)).clicked(),
                    ui.button(t(TextKey::Refresh)).clicked(),
                    ui.button(t(TextKey::ImportAssetFile)).clicked(),
                )
            })
            .inner;
        if import_file {
            self.import_path = Some(PathField::default());
            self.error = None;
        }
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
    fn chosen_asset_is_indexed_in_project_without_replacing_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("assets");
        let source = dir.path().join("sound.wav");
        let sound = b"RIFF\0\0\0\0WAVE";
        fs::write(&source, sound).unwrap();
        import_asset(&root, &source).unwrap();

        let imported = root.join("sound.wav");
        assert_eq!(fs::read(&imported).unwrap(), sound);
        let id = AssetRegistry::load_imported_dir(&root)
            .unwrap()
            .id_for_path("sound.wav")
            .unwrap()
            .clone();
        assert!(import_asset(&root, &source).is_err());
        assert_eq!(fs::read(&imported).unwrap(), sound);
        import_asset(&root, &imported).unwrap();
        assert_eq!(
            AssetRegistry::load_imported_dir(&root)
                .unwrap()
                .id_for_path("sound.wav"),
            Some(&id)
        );
        let invalid = dir.path().join("invalid.png");
        fs::write(&invalid, []).unwrap();
        assert!(import_asset(&root, &invalid).is_err());
        assert!(!root.join("invalid.png").exists());
    }

    #[test]
    fn translated_refresh_wraps_inside_a_narrow_panel() {
        for locale in [Locale::Fr, Locale::Zh, Locale::Ja] {
            assert_translated_asset_buttons_fit(locale);
        }
    }

    fn assert_translated_asset_buttons_fit(locale: Locale) {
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
                    .show(ui, &mut doc, false, locale, &LogBuffer::default())
                    .unwrap();
            });
        });
        let button = |key| {
            output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text() == tr(locale, key) => {
                        let bounds = text.visual_bounding_rect();
                        assert!(clipped.clip_rect.contains_rect(bounds));
                        Some(bounds)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let refresh = button(TextKey::Refresh);
        let import = button(TextKey::ImportAssets);
        if locale == Locale::Fr {
            assert!(refresh.top() >= import.bottom());
        }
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
