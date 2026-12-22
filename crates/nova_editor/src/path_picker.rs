use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver, TryRecvError},
        Mutex,
    },
    thread,
};

use bevy::window::RawHandleWrapper;
use nova_editor::i18n::{tr, Locale, TextKey};

const OWNER_ID: &str = "nova_path_picker_owner";

pub(crate) fn set_owner(ctx: &egui::Context, owner: Option<&RawHandleWrapper>) {
    let id = egui::Id::new(OWNER_ID);
    ctx.data_mut(|data| match owner {
        Some(owner) => data.insert_temp(id, owner.clone()),
        None => data.remove::<RawHandleWrapper>(id),
    });
}

fn dialog_with_owner(dialog: rfd::FileDialog, owner: Option<&RawHandleWrapper>) -> rfd::FileDialog {
    if let Some(owner) = owner {
        // SAFETY: editor_ui runs on the main thread, and set_parent only copies the handles.
        dialog.set_parent(&unsafe { owner.get_handle() })
    } else {
        dialog
    }
}

pub(crate) fn spawn_open_file(
    ctx: &egui::Context,
    title: &str,
    extensions: &'static [&'static str],
    directory: &Path,
) -> Option<Receiver<Option<PathBuf>>> {
    let ctx = ctx.clone();
    let owner = ctx.data(|data| data.get_temp::<RawHandleWrapper>(egui::Id::new(OWNER_ID)));
    let mut dialog = dialog_with_owner(rfd::FileDialog::new().set_title(title), owner.as_ref())
        .add_filter(extensions.join(", "), &filter_extensions(extensions));
    if let Some(dir) = directory
        .ancestors()
        .find(|path| path.is_dir())
        .and_then(|path| std::path::absolute(path).ok())
    {
        dialog = dialog.set_directory(dir);
    }
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .name("nova-anim-file-picker".into())
        .spawn(move || {
            let _owner = owner;
            let _ = send.send(dialog.pick_file());
            ctx.request_repaint();
        })
        .ok()?;
    Some(receive)
}

pub(crate) fn spawn_open_files(
    ctx: &egui::Context,
    title: &str,
    extensions: &'static [&'static str],
    directory: &Path,
) -> Option<Receiver<Option<Vec<PathBuf>>>> {
    let ctx = ctx.clone();
    let owner = ctx.data(|data| data.get_temp::<RawHandleWrapper>(egui::Id::new(OWNER_ID)));
    let mut dialog = dialog_with_owner(rfd::FileDialog::new().set_title(title), owner.as_ref())
        .add_filter(extensions.join(", "), &filter_extensions(extensions));
    if let Some(dir) = directory
        .ancestors()
        .find(|path| path.is_dir())
        .and_then(|path| std::path::absolute(path).ok())
    {
        dialog = dialog.set_directory(dir);
    }
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .name("nova-anim-files-picker".into())
        .spawn(move || {
            let _owner = owner;
            let _ = send.send(dialog.pick_files());
            ctx.request_repaint();
        })
        .ok()?;
    Some(receive)
}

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
            Self::Open(exts) => dialog
                .add_filter(exts.join(", "), &filter_extensions(exts))
                .pick_file(),
            Self::Save(exts) => dialog
                .add_filter(exts.join(", "), &filter_extensions(exts))
                .save_file(),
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

fn filter_extensions(extensions: &[&str]) -> Vec<String> {
    extensions
        .iter()
        .flat_map(|ext| [(*ext).to_owned(), ext.to_ascii_uppercase()])
        .collect()
}

#[derive(Default)]
struct Picker {
    pending: Option<(Pick, Mutex<Receiver<Option<PathBuf>>>)>,
}

impl Picker {
    fn start(&mut self, ui: &egui::Ui, kind: Pick, title: &str, path: &Path, fallback: &Path) {
        let ctx = ui.ctx().clone();
        let owner = ctx.data(|data| data.get_temp::<RawHandleWrapper>(egui::Id::new(OWNER_ID)));
        let mut dialog = dialog_with_owner(rfd::FileDialog::new().set_title(title), owner.as_ref());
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
        let (send, receive) = mpsc::channel();
        if thread::Builder::new()
            .name("nova-path-picker".into())
            .spawn(move || {
                // Keep the native window alive until rfd finishes using its copied handles.
                let _owner = owner;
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
            .unwrap_or_else(|| Self::text_path(&self.text))
    }

    fn text_path(text: &str) -> &Path {
        let trimmed = text.trim();
        let unquoted = trimmed
            .strip_prefix('"')
            .and_then(|path| path.strip_suffix('"'))
            .unwrap_or(trimmed);
        Path::new(unquoted)
    }

    fn update_selection(&mut self) {
        let previous = self
            .selected
            .as_deref()
            .unwrap_or_else(|| Self::text_path(&self.text));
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
                    .unwrap_or_else(|| Self::text_path(&self.text)),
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
    fn picker_filters_include_uppercase_without_changing_the_default_extension() {
        assert_eq!(
            filter_extensions(&["png", "ron", "vscript.ron"]),
            ["png", "PNG", "ron", "RON", "vscript.ron", "VSCRIPT.RON"]
        );
    }

    #[test]
    fn pasted_paths_ignore_outer_whitespace_and_one_pair_of_double_quotes() {
        let field = PathField::from(r#"  "C:\My Scenes\scene.ron"  "#);
        assert_eq!(field.path(), Path::new(r"C:\My Scenes\scene.ron"));
        assert_eq!(field.path().extension().unwrap(), "ron");
        let field = PathField::from("\"\"scene.ron\"\"");
        assert_eq!(field.path(), Path::new("\"scene.ron\""));
        let field = PathField::from("\"scene.ron");
        assert_eq!(field.path(), Path::new("\"scene.ron"));
    }

    #[test]
    fn a_headless_context_can_configure_a_picker_without_an_owner() {
        let ctx = egui::Context::default();
        set_owner(&ctx, None);
        let owner = ctx.data(|data| data.get_temp::<RawHandleWrapper>(egui::Id::new(OWNER_ID)));
        assert!(owner.is_none());
        let _dialog = dialog_with_owner(rfd::FileDialog::new(), owner.as_ref());
    }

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
