use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver, TryRecvError},
        Mutex,
    },
    thread,
};

use nova_editor::i18n::{tr, Locale, TextKey};

#[derive(Clone, Copy)]
pub(crate) enum Pick {
    Open(&'static [&'static str]),
    Save(&'static [&'static str]),
    Folder,
    Parent(&'static str),
}

impl Pick {
    fn select(self, dialog: rfd::FileDialog) -> Option<PathBuf> {
        match self {
            Self::Open(exts) => dialog.add_filter(exts.join(", "), exts).pick_file(),
            Self::Save(exts) => dialog.add_filter(exts.join(", "), exts).save_file(),
            Self::Folder | Self::Parent(_) => dialog.pick_folder(),
        }
    }

    fn destination(self, mut selected: PathBuf, previous: &Path) -> PathBuf {
        match self {
            Self::Parent(default) => {
                selected.push(previous.file_name().unwrap_or(default.as_ref()))
            }
            Self::Save([ext, ..]) if selected.extension().is_none() => {
                selected.set_extension(ext);
            }
            _ => {}
        }
        selected
    }
}

#[derive(Default)]
struct Picker {
    pending: Option<(Pick, Mutex<Receiver<Option<PathBuf>>>)>,
}

impl Picker {
    fn start(&mut self, ui: &egui::Ui, kind: Pick, title: &str, path: &Path, fallback: &Path) {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        let directory =
            if matches!(kind, Pick::Folder) || (matches!(kind, Pick::Open(_)) && path.is_dir()) {
                path
            } else {
                path.parent().unwrap_or(Path::new(""))
            };
        if let Some(directory) = directory
            .ancestors()
            .chain(fallback.ancestors())
            .find(|path| path.is_dir())
            .and_then(|path| std::path::absolute(path).ok())
        {
            dialog = dialog.set_directory(directory);
        }
        if matches!(kind, Pick::Save(_)) {
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                dialog = dialog.set_file_name(name);
            }
        }
        let ctx = ui.ctx().clone();
        let (send, receive) = mpsc::channel();
        if thread::Builder::new()
            .name("nova-path-picker".into())
            .spawn(move || {
                let _ = send.send(kind.select(dialog));
                ctx.request_repaint();
            })
            .is_ok()
        {
            self.pending = Some((kind, Mutex::new(receive)));
        }
    }

    fn take(&mut self, previous: &Path) -> Option<PathBuf> {
        let (kind, receive) = self.pending.as_mut()?;
        let selected = match receive.get_mut().ok()?.try_recv() {
            Ok(path) => path.map(|path| kind.destination(path, previous)),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        self.pending = None;
        selected
    }

    fn button(
        &mut self,
        ui: &mut egui::Ui,
        kind: Pick,
        title: TextKey,
        path: &Path,
        fallback: &Path,
        locale: Locale,
    ) {
        let label = if matches!(kind, Pick::Parent(_)) {
            TextKey::BrowseExportParent
        } else {
            TextKey::Browse
        };
        if ui
            .add_enabled(self.pending.is_none(), egui::Button::new(tr(locale, label)))
            .clicked()
        {
            self.start(ui, kind, tr(locale, title), path, fallback);
        }
    }
}

#[derive(Default)]
pub(crate) struct PathField {
    text: String,
    selected: Option<PathBuf>,
    picker: Picker,
}

impl From<String> for PathField {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

impl From<&str> for PathField {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

impl From<PathBuf> for PathField {
    fn from(path: PathBuf) -> Self {
        Self {
            text: path.to_string_lossy().into_owned(),
            selected: Some(path),
            ..Self::default()
        }
    }
}

impl PathField {
    pub(crate) fn path(&self) -> &Path {
        self.selected
            .as_deref()
            .unwrap_or_else(|| Path::new(self.text.trim()))
    }

    fn update_selection(&mut self) {
        let previous = self
            .selected
            .as_deref()
            .unwrap_or_else(|| Path::new(self.text.trim()));
        if let Some(path) = self.picker.take(previous) {
            self.text = path.to_string_lossy().into_owned();
            self.selected = Some(path);
        }
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        kind: Pick,
        title: TextKey,
        fallback: &Path,
        locale: Locale,
    ) -> egui::Response {
        self.update_selection();
        ui.horizontal(|ui| {
            let response = ui.text_edit_singleline(&mut self.text);
            if response.changed() {
                self.selected = None;
            }
            self.picker.button(
                ui,
                kind,
                title,
                self.selected
                    .as_deref()
                    .unwrap_or_else(|| Path::new(self.text.trim())),
                fallback,
                locale,
            );
            response
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_result_sets_path_but_cancel_and_disconnect_leave_it_unchanged() {
        let mut field = PathField::from(" typed.ron ");
        let (send, receive) = mpsc::channel();
        field.picker.pending = Some((Pick::Open(&["ron"]), Mutex::new(receive)));
        field.update_selection();
        assert!(field.picker.pending.is_some());
        assert_eq!(field.path(), Path::new("typed.ron"));

        let selected = PathBuf::from("Some Scenes").join("scene.ron");
        send.send(Some(selected.clone())).unwrap();
        field.update_selection();
        assert!(field.picker.pending.is_none());
        assert_eq!(field.path(), selected);
        assert_eq!(field.text, selected.to_string_lossy());

        for cancelled in [true, false] {
            let (send, receive) = mpsc::channel();
            field.picker.pending = Some((Pick::Open(&["ron"]), Mutex::new(receive)));
            if cancelled {
                send.send(None).unwrap();
            }
            drop(send);
            field.update_selection();
            assert!(field.picker.pending.is_none());
            assert_eq!(field.path(), selected);
        }
    }

    #[test]
    fn export_parent_retains_the_new_bundle_name_and_scene_save_defaults_to_ron() {
        let folder = Path::new("downloads");
        let pick = Pick::Parent("desktop-bundle");
        assert_eq!(
            pick.destination(folder.into(), Path::new("old/custom-name")),
            folder.join("custom-name")
        );
        assert_eq!(
            pick.destination(folder.into(), Path::new("")),
            folder.join("desktop-bundle")
        );
        assert_eq!(
            Pick::Save(&["ron"]).destination(folder.join("scene"), Path::new("")),
            folder.join("scene.ron")
        );
    }
}
