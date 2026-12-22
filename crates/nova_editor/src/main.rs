#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

macro_rules! message {
    ($key:ident $(, $arg:expr)* $(,)?) => {
        nova_editor::i18n::UiMessage::new(
            nova_editor::i18n::TextKey::$key,
            [$(($arg).to_string()),*],
        )
    };
}

mod animation_import;
mod animation_studio;
mod asset_browser;
mod character_preview;
mod console;
mod database;
mod display_preview;
mod document;
mod export;
mod fonts;
mod hierarchy;
mod inspector;
mod keyboard;
mod layout;
mod level3d_panel;
mod mechanics_panel;
mod path_picker;
mod project;
mod studio;
mod tilemap;
mod viewport;
mod visual_script;
mod visual_script_document;

use std::{
    path::Path,
    sync::mpsc::{Receiver, TryRecvError},
    time::Duration,
};

use bevy::ecs::system::NonSendMarker;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::window::{
    PrimaryWindow, RawHandleWrapper, WindowCloseRequested, WindowTheme, WindowThemeChanged,
};
use bevy_egui::{
    EguiContext, EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass,
    EguiTextureHandle, PrimaryEguiContext,
};
use egui::{Button, Key, KeyboardShortcut, Modifiers};
use egui_dock::{DockArea, Style, TabViewer};
use nova_core::Scene;
use nova_editor::command::CommandStack;
use nova_editor::i18n::{tr, EditorPreferences, EditorTheme, Locale, TextKey, UiMessage};

use animation_studio::AnimationStudio;
use asset_browser::AssetBrowser;
use console::{Console, LogBuffer};
use database::DatabaseEditor;
use document::{Document, Playback};
use export::{ExportResult, Target};
use hierarchy::Hierarchy;
use inspector::Inspector;
use layout::{EditorLayout, Panel};
use path_picker::{PathField, Pick};
use project::{ProjectManager, ProjectSection};
use studio::{Studio, StudioAction};
use tilemap::{layer_label, TileBrushTool, TilemapEditor, LAYERS};
use viewport::Viewport;
use visual_script::VisualScriptEditor;

const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL, Key::Z);
const REDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL, Key::Y);
const REDO_ALT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Z);

fn main() -> AppExit {
    let mut app = App::new();
    character_preview::register_source(&mut app);
    app.add_plugins(
        DefaultPlugins
            .set(character_preview::asset_plugin())
            .set(WindowPlugin {
                close_when_requested: false,
                primary_window: Some(Window {
                    title: "NOVA Editor".into(),
                    resolution: (1200, 760).into(),
                    ..default()
                }),
                ..default()
            })
            .set(LogPlugin {
                custom_layer: console::log_layer,
                ..default()
            }),
    );
    character_preview::install(&mut app);
    let logs = app.world().resource::<LogBuffer>().clone();
    let preferences = EditorPreferences::load(|message| logs.warn(message));
    app.insert_resource(EditorLayout::load(&logs))
        .insert_resource(preferences)
        .add_plugins(EguiPlugin::default())
        .add_plugins(keyboard::install)
        .add_systems(
            Startup,
            |mut commands: Commands,
             logs: Res<LogBuffer>,
             mut egui: ResMut<EguiGlobalSettings>,
             preferences: Res<EditorPreferences>| {
                egui.auto_create_primary_context = false;
                let mut context = EguiContext::default();
                context
                    .get_mut()
                    .set_fonts(fonts::definitions(preferences.locale()));
                commands.spawn((Camera2d, PrimaryEguiContext, context));
                let document = Document::startup(&logs);
                commands.insert_resource(ProjectManager::load(&document, &logs));
                commands.insert_resource(document);
                logs.info(message!(EditorStarted));
            },
        )
        .add_systems(EguiPrimaryContextPass, editor_ui)
        .add_systems(Last, layout::save_on_exit)
        .run()
}

type PrimaryEditorWindow<'w, 's> =
    Query<'w, 's, (Entity, &'static Window, &'static RawHandleWrapper), With<PrimaryWindow>>;

fn editor_ui(
    (mut contexts, mut preview): (EguiContexts, ResMut<character_preview::CharacterPreview>),
    (mut document, mut projects): (ResMut<Document>, ResMut<ProjectManager>),
    (mut layout, mut preferences): (ResMut<EditorLayout>, ResMut<EditorPreferences>),
    logs: Res<LogBuffer>,
    (mut editor, mut system_theme): (Local<Editor>, Local<Option<WindowTheme>>),
    (mut close, mut theme_changes, mut exit): (
        MessageReader<WindowCloseRequested>,
        MessageReader<WindowThemeChanged>,
        MessageWriter<AppExit>,
    ),
    (window, _main_thread): (PrimaryEditorWindow, NonSendMarker),
) -> Result {
    let preview_texture = preview
        .texture
        .clone()
        .map(|texture| contexts.add_image(EguiTextureHandle::Strong(texture)));
    let ctx = contexts.ctx_mut()?;
    editor.logs = logs.clone();
    editor.poll_playback(ctx);
    editor.poll_export(ctx);
    if close.read().last().is_some() && !editor.studio.editing_rhai() {
        projects.close();
        if editor.request_quit(&document) && editor.visual_script.confirm_quit() {
            exit.write(AppExit::Success);
            return Ok(());
        }
    }

    let locale = preferences.locale();
    let t = |key| tr(locale, key);
    let primary = window.single().ok();
    let changed_theme = theme_changes
        .read()
        .filter(|event| primary.is_some_and(|(entity, _, _)| event.window == entity))
        .last()
        .map(|event| event.theme);
    *system_theme = changed_theme
        .or(*system_theme)
        .or_else(|| primary.and_then(|(_, window, _)| window.window_theme));
    ctx.set_theme(editor_theme(preferences.theme(), *system_theme));
    egui::TopBottomPanel::top("menu").show(ctx, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(t(TextKey::MenuFile), |ui| {
                for (label, section) in [
                    (TextKey::MenuProjectManager, ProjectSection::Overview),
                    (TextKey::MenuNewProject, ProjectSection::New),
                    (TextKey::MenuOpenProject, ProjectSection::Open),
                ] {
                    if ui.button(t(label)).clicked() {
                        projects.show(section);
                        ui.close();
                    }
                }
                ui.separator();
                editor.file_menu(ui, &mut document, locale);
                ui.separator();
                if ui.button(t(TextKey::Quit)).clicked() {
                    if editor.request_quit(&document) && editor.visual_script.confirm_quit() {
                        exit.write(AppExit::Success);
                    }
                    ui.close();
                }
            });
            ui.menu_button(t(TextKey::MenuEdit), |ui| {
                if layout.visual_script_focused() {
                    editor.visual_script.edit_menu(ui, locale);
                } else if layout.panel_focused(Panel::Tilemap) {
                    if let Some(redo) = history_menu(ui, &editor.tilemap.history, locale) {
                        editor.tilemap.navigate(redo);
                    }
                } else if let Some(redo) = history_menu(ui, &document.history, locale) {
                    document.navigate(redo);
                }
            });
            ui.menu_button(t(TextKey::MenuView), |ui| {
                for (panel, key) in [
                    (Panel::AnimationStudio, TextKey::AnimationStudio),
                    (Panel::Mechanics, TextKey::Mechanics),
                    (Panel::Level3d, TextKey::Level3d),
                    (Panel::DisplayPreview, TextKey::DisplayPreview),
                    (Panel::CharacterStudio, TextKey::CharacterStudio),
                    (Panel::StageStudio, TextKey::StageStudio),
                    (Panel::EnvironmentWorkspace, TextKey::EnvironmentWorkspace),
                ] {
                    if ui.button(t(key)).clicked() {
                        layout.show_panel(panel);
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(t(TextKey::TilemapEditor)).clicked() {
                    layout.show_panel(Panel::Tilemap);
                    editor.mode = EditorMode::Map;
                    ui.close();
                }
                if ui.button(t(TextKey::RpgDatabase)).clicked() {
                    layout.show_panel(Panel::RpgDatabase);
                    ui.close();
                }
                if ui.button(t(TextKey::VisualScript)).clicked() {
                    layout.show_visual_script();
                    editor.mode = EditorMode::Event;
                    ui.close();
                }
                ui.separator();
                if ui.button(t(TextKey::ResetLayout)).clicked() {
                    layout.reset();
                    ui.close();
                }
                ui.menu_button(t(TextKey::MenuLanguage), |ui| {
                    for choice in Locale::ALL {
                        if ui
                            .selectable_label(locale == choice, choice.native_name())
                            .clicked()
                        {
                            preferences.set_locale(choice, |message| logs.warn(message));
                            if fonts::prefers_japanese(locale) != fonts::prefers_japanese(choice) {
                                ctx.set_fonts(fonts::definitions(choice));
                            }
                            ctx.request_repaint();
                            ui.close();
                        }
                    }
                });
            });
            ui.separator();
            ui.strong("NOVA Editor");
            let dirty = if document.dirty() { " *" } else { "" };
            let path = document.path.as_deref().map_or_else(
                || preferences.t(TextKey::UnsavedScene).into(),
                |path| path.display().to_string(),
            );
            ui.label(format!("{}{}", document.scene().name, dirty))
                .on_hover_text(path);
            projects.sync_document(&document, &logs);
            projects.status(ui, preferences.locale());
        });
    });

    egui::TopBottomPanel::top("rpg_toolbar").show(ctx, |ui| {
        editor.toolbar(
            ui,
            &mut document,
            &mut projects,
            &mut layout,
            &logs,
            preferences.locale(),
        );
    });

    if let Some(error) = editor.error.clone() {
        egui::TopBottomPanel::bottom("scene_error").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.small_button(preferences.t(TextKey::Dismiss)).clicked() {
                    editor.error = None;
                }
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    error.render(preferences.locale()),
                );
            });
        });
    }

    path_picker::set_owner(ctx, primary.map(|(_, _, handle)| handle));
    editor.level3d.begin_frame(preview_texture);
    let mut studio_action = None;
    DockArea::new(&mut layout.dock)
        .style(Style::from_egui(&ctx.style()))
        .show_close_buttons(false)
        .show_leaf_close_all_buttons(false)
        .show(
            ctx,
            &mut Panels {
                editor: &mut editor,
                document: &mut document,
                logs: &logs,
                locale: preferences.locale(),
                preferences: &mut preferences,
                studio_action: &mut studio_action,
            },
        );

    if editor.studio.take_assets_changed() {
        editor.assets.invalidate();
    }
    match studio_action {
        Some(StudioAction::Viewport) => layout.show_panel(Panel::Viewport),
        Some(StudioAction::OpenStage) => {
            layout.show_panel(Panel::Viewport);
            editor.dialog = Some(FileDialog::OpenStage(PathField::default()));
        }
        Some(StudioAction::Graph(path)) => match editor.visual_script.open_attached(&path) {
            Ok(()) => layout.show_visual_script(),
            Err(error) => editor.report(error),
        },
        Some(StudioAction::ResetLayout) => layout.reset(),
        None => {}
    }
    if editor.visual_script.take_drag_focus_request() {
        layout.focus_visual_script();
    }
    editor.studio.rhai_dialog(ctx, &mut document, locale);
    editor.file_dialog(ctx, &mut document, &mut exit, preferences.locale());
    if editor.dialog.is_none() {
        let unsaved = editor.has_unsaved_changes(&document);
        if let Some(replacement) = projects.modal(ctx, unsaved, preferences.locale(), &logs) {
            editor.replace(&mut document, replacement);
        }
        if !projects.is_open() && editor.visual_script.file_dialog(ctx, preferences.locale()) {
            exit.write(AppExit::Success);
        }
        if !projects.is_open()
            && !editor.visual_script.has_dialog()
            && editor
                .assets
                .import_dialog(ctx, &document.asset_root(), preferences.locale(), &logs)
        {
            editor.viewport.clear_assets();
        }
    }
    let focus = ctx.memory(|memory| memory.focused());
    let editing_text = focus.is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
    if editor.dialog.is_none()
        && !projects.is_open()
        && !editor.visual_script.has_dialog()
        && !editor.assets.has_dialog()
        && !editor.studio.editing_rhai()
        && !editing_text
    {
        if layout.visual_script_focused() {
            editor.visual_script.shortcuts(ctx);
        } else if layout.panel_focused(Panel::Tilemap) {
            let (history, draft) = editor.tilemap.history_target();
            if handle_shortcuts(ctx, history, draft) {
                editor.tilemap.sync_dimension_inputs();
                ctx.request_repaint();
            }
        } else {
            let (history, scene) = document.history_target();
            if handle_shortcuts(ctx, history, scene) {
                ctx.request_repaint();
            }
            document.validate_selection();
        }
    }
    preview.request = editor.level3d.take_preview_request();
    Ok(())
}

fn handle_shortcuts<T>(ctx: &egui::Context, history: &mut CommandStack<T>, target: &mut T) -> bool {
    let (redo, undo) = ctx.input_mut(|input| {
        let redo_alt = input.consume_shortcut(&REDO_ALT);
        let redo = input.consume_shortcut(&REDO);
        let undo = input.consume_shortcut(&UNDO);
        (redo || redo_alt, undo)
    });
    if redo {
        history.redo(target)
    } else if undo {
        history.undo(target)
    } else {
        false
    }
}

fn history_menu<T>(ui: &mut egui::Ui, history: &CommandStack<T>, locale: Locale) -> Option<bool> {
    let undo =
        Button::new(tr(locale, TextKey::Undo)).shortcut_text(ui.ctx().format_shortcut(&UNDO));
    if ui.add_enabled(history.can_undo(), undo).clicked() {
        ui.close();
        return Some(false);
    }
    let redo =
        Button::new(tr(locale, TextKey::Redo)).shortcut_text(ui.ctx().format_shortcut(&REDO));
    if ui.add_enabled(history.can_redo(), redo).clicked() {
        ui.close();
        return Some(true);
    }
    None
}

fn editor_theme(preference: EditorTheme, system: Option<WindowTheme>) -> egui::ThemePreference {
    match preference {
        EditorTheme::System => match system {
            Some(WindowTheme::Dark) => egui::ThemePreference::Dark,
            Some(WindowTheme::Light) => egui::ThemePreference::Light,
            None => egui::ThemePreference::System,
        },
        EditorTheme::Dark => egui::ThemePreference::Dark,
        EditorTheme::Light => egui::ThemePreference::Light,
    }
}

struct Panels<'a> {
    editor: &'a mut Editor,
    document: &'a mut Document,
    logs: &'a LogBuffer,
    locale: Locale,
    preferences: &'a mut EditorPreferences,
    studio_action: &'a mut Option<StudioAction>,
}

impl TabViewer for Panels<'_> {
    type Tab = Panel;

    fn title(&mut self, tab: &mut Panel) -> egui::WidgetText {
        tr(
            self.locale,
            match tab {
                Panel::Hierarchy => TextKey::Hierarchy,
                Panel::Inspector => TextKey::Inspector,
                Panel::Viewport => TextKey::Viewport,
                Panel::DisplayPreview => TextKey::DisplayPreview,
                Panel::Console => TextKey::Console,
                Panel::AssetBrowser => TextKey::AssetBrowser,
                Panel::VisualScript => TextKey::VisualScript,
                Panel::Tilemap => TextKey::TilemapEditor,
                Panel::RpgDatabase => TextKey::RpgDatabase,
                Panel::CharacterStudio => TextKey::CharacterStudio,
                Panel::StageStudio => TextKey::StageStudio,
                Panel::EnvironmentWorkspace => TextKey::EnvironmentWorkspace,
                Panel::AnimationStudio => TextKey::AnimationStudio,
                Panel::Mechanics => TextKey::Mechanics,
                Panel::Level3d => TextKey::Level3d,
            },
        )
        .into()
    }

    fn id(&mut self, tab: &mut Panel) -> egui::Id {
        egui::Id::new(("editor_panel", std::mem::discriminant(tab)))
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Panel) {
        let result = match tab {
            Panel::Hierarchy => self
                .editor
                .hierarchy
                .show(ui, self.document, self.locale)
                .map_err(UiMessage::from),
            Panel::Inspector => self.editor.inspector.show(ui, self.document, self.locale),
            Panel::Mechanics => {
                let pending = self.editor.inspector.has_pending_edits(self.document);
                self.editor
                    .mechanics
                    .show(ui, self.document, self.locale, pending)
            }
            Panel::Level3d => self.editor.level3d.show(ui, self.document, self.locale),
            Panel::Viewport => {
                self.editor
                    .viewport(ui, self.document, self.logs, self.locale);
                Ok(())
            }
            Panel::DisplayPreview => {
                self.editor
                    .display_preview(ui, self.document, self.logs, self.locale)
            }
            Panel::Console => {
                self.editor.console.show(ui, self.logs, self.locale);
                Ok(())
            }
            Panel::AssetBrowser => {
                let pending_edits = self.editor.inspector.has_pending_edits(self.document);
                self.editor
                    .assets
                    .show(ui, self.document, pending_edits, self.locale, self.logs)
                    .map(|refreshed| {
                        if refreshed {
                            self.editor.viewport.clear_assets();
                        }
                    })
            }
            Panel::VisualScript => {
                self.editor
                    .visual_script
                    .show(ui, &self.document.scene_dir(), self.locale);
                Ok(())
            }
            Panel::Tilemap => {
                let root = self
                    .document
                    .project_root()
                    .unwrap_or_else(|| self.document.scene_dir());
                self.editor.tilemap.show(ui, &root, self.locale)
            }
            Panel::RpgDatabase => {
                let root = self
                    .document
                    .project_root()
                    .unwrap_or_else(|| self.document.scene_dir());
                self.editor.database.show(ui, &root, self.locale)
            }
            Panel::CharacterStudio => self
                .editor
                .studio
                .characters(
                    ui,
                    self.document,
                    &mut self.editor.viewport,
                    self.logs,
                    self.locale,
                )
                .map(|action| {
                    if let Some(action) = action {
                        *self.studio_action = Some(action);
                    }
                }),
            Panel::StageStudio => self
                .editor
                .studio
                .stage(ui, self.document, &mut self.editor.viewport, self.locale)
                .map(|action| {
                    if let Some(action) = action {
                        *self.studio_action = Some(action);
                    }
                }),
            Panel::EnvironmentWorkspace => {
                let result = studio::environment(ui, self.document, self.locale);
                self.workspace(ui);
                result
            }
            Panel::AnimationStudio => self
                .editor
                .animation_studio
                .show(
                    ui,
                    self.document,
                    &mut self.editor.viewport,
                    self.logs,
                    self.locale,
                )
                .map(|assets_changed| {
                    if assets_changed {
                        self.editor.viewport.clear_assets();
                        self.editor.assets.invalidate();
                    }
                }),
        };
        if let Err(error) = result {
            self.editor.report(error);
        }
    }

    fn is_closeable(&self, _: &Panel) -> bool {
        false
    }

    fn scroll_bars(&self, tab: &Panel) -> [bool; 2] {
        [
            false,
            matches!(
                tab,
                Panel::Hierarchy
                    | Panel::Inspector
                    | Panel::AssetBrowser
                    | Panel::CharacterStudio
                    | Panel::StageStudio
                    | Panel::EnvironmentWorkspace
                    | Panel::AnimationStudio
                    | Panel::Mechanics
                    | Panel::Level3d
            ),
        ]
    }
}

impl Panels<'_> {
    fn workspace(&mut self, ui: &mut egui::Ui) {
        let t = |key| tr(self.locale, key);
        ui.separator();
        ui.heading(t(TextKey::Workspace));
        ui.label(t(TextKey::WorkspaceHelp));
        ui.label(t(TextKey::EditorTheme));
        ui.horizontal_wrapped(|ui| {
            for (choice, label) in [
                (EditorTheme::System, TextKey::ThemeSystem),
                (EditorTheme::Dark, TextKey::ThemeDark),
                (EditorTheme::Light, TextKey::ThemeLight),
            ] {
                if ui
                    .selectable_label(self.preferences.theme() == choice, t(label))
                    .clicked()
                {
                    self.preferences
                        .set_theme(choice, |message| self.logs.warn(message));
                    ui.ctx().request_repaint();
                }
            }
        });
        let mut show = self.editor.show_grid;
        if ui.checkbox(&mut show, t(TextKey::ToggleGrid)).changed() {
            self.editor.set_grid(show);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(t(TextKey::ResetView)).clicked() {
                self.editor.viewport.reset_view();
                *self.studio_action = Some(StudioAction::Viewport);
            }
            if ui.button(t(TextKey::ResetLayout)).clicked() {
                *self.studio_action = Some(StudioAction::ResetLayout);
            }
        });
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum EditorMode {
    Map,
    #[default]
    Entity,
    Event,
}

impl EditorMode {
    const ALL: [Self; 3] = [Self::Map, Self::Entity, Self::Event];

    fn label_key(self) -> TextKey {
        match self {
            Self::Map => TextKey::ModeMap,
            Self::Entity => TextKey::ModeEntity,
            Self::Event => TextKey::ModeEvent,
        }
    }
}

struct Editor {
    animation_studio: AnimationStudio,
    mechanics: mechanics_panel::MechanicsPanel,
    level3d: level3d_panel::Level3dPanel,
    assets: AssetBrowser,
    console: Console,
    database: DatabaseEditor,
    hierarchy: Hierarchy,
    inspector: Inspector,
    studio: Studio,
    tilemap: TilemapEditor,
    viewport: Viewport,
    display_preview: display_preview::DisplayPreview,
    visual_script: VisualScriptEditor,
    mode: EditorMode,
    show_grid: bool,
    playback: Option<Playback>,
    export: Option<(TextKey, Receiver<ExportResult>)>,
    dialog: Option<FileDialog>,
    error: Option<UiMessage>,
    logs: LogBuffer,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            animation_studio: AnimationStudio::default(),
            mechanics: mechanics_panel::MechanicsPanel::default(),
            level3d: level3d_panel::Level3dPanel::default(),
            assets: AssetBrowser::default(),
            console: Console::default(),
            database: DatabaseEditor::default(),
            hierarchy: Hierarchy::default(),
            inspector: Inspector::default(),
            studio: Studio::default(),
            tilemap: TilemapEditor::default(),
            viewport: Viewport::default(),
            display_preview: display_preview::DisplayPreview::default(),
            visual_script: VisualScriptEditor::default(),
            mode: EditorMode::default(),
            show_grid: true,
            playback: None,
            export: None,
            dialog: None,
            error: None,
            logs: LogBuffer::default(),
        }
    }
}

enum FileDialog {
    New,
    Open(PathField),
    OpenStage(PathField),
    Save { path: PathField, quit: bool },
    Export { output: PathField, target: Target },
    Quit,
}

enum QuitDecision {
    Save,
    Discard,
    Cancel,
}

impl Editor {
    fn set_grid(&mut self, show: bool) {
        self.show_grid = show;
        self.viewport.set_show_grid(show);
        self.tilemap.show_grid = show;
    }

    fn report(&mut self, error: impl Into<UiMessage>) {
        let error = error.into();
        self.logs.warn(error.clone());
        self.error = Some(error);
    }

    fn replace(&mut self, document: &mut Document, replacement: Document) {
        *document = replacement;
        let root = document
            .project_root()
            .unwrap_or_else(|| document.scene_dir());
        self.tilemap
            .use_scene_map(document.scene().tilemap.as_ref(), &root);
        self.database.sync_project_root(&root);
        self.hierarchy = Hierarchy::default();
        self.inspector = Inspector::default();
        self.viewport = Viewport::default();
        self.display_preview = display_preview::DisplayPreview::default();
        self.viewport.set_show_grid(self.show_grid);
        self.assets = AssetBrowser::default();
        self.animation_studio = AnimationStudio::default();
        self.mechanics = mechanics_panel::MechanicsPanel::default();
        self.level3d = level3d_panel::Level3dPanel::default();
        self.studio = Studio::default();
        self.error = None;
    }

    fn save_active(&mut self, document: &mut Document, layout: &EditorLayout) {
        let root = document
            .project_root()
            .unwrap_or_else(|| document.scene_dir());
        if layout.visual_script_focused() {
            self.visual_script.trigger_save(&document.scene_dir());
            return;
        }
        if layout.panel_focused(Panel::RpgDatabase) {
            match self.database.save_in_root(&root) {
                Ok(path) => {
                    self.error = None;
                    self.logs.info(message!(SavedFile, path.display()));
                }
                Err(error) => self.report(error),
            }
            return;
        }
        if layout.panel_focused(Panel::Tilemap) {
            if self.tilemap.is_embedded() {
                if let Some(path) = document.path.clone() {
                    self.save(document, &path);
                } else {
                    self.dialog = Some(FileDialog::Save {
                        path: "untitled.ron".into(),
                        quit: false,
                    });
                }
                return;
            }
            match self.tilemap.save_in_root(&root) {
                Ok(path) => {
                    self.error = None;
                    self.logs.info(message!(SavedFile, path.display()));
                }
                Err(error) => self.report(error),
            }
            return;
        }
        if let Some(path) = document.path.clone() {
            self.save(document, &path);
        } else {
            self.dialog = Some(FileDialog::Save {
                path: "untitled.ron".into(),
                quit: false,
            });
        }
    }

    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        document: &mut Document,
        projects: &mut ProjectManager,
        layout: &mut EditorLayout,
        logs: &LogBuffer,
        locale: Locale,
    ) {
        let t = |key| tr(locale, key);
        let tilemap_focused = layout.panel_focused(Panel::Tilemap);
        let visual_script_focused = layout.visual_script_focused();

        ui.horizontal_wrapped(|ui| {
            // Project & File actions
            if ui.button(t(TextKey::ToolbarNewProject)).clicked() {
                projects.show(ProjectSection::New);
            }
            if ui.button(t(TextKey::ToolbarOpenProject)).clicked() {
                projects.show(ProjectSection::Open);
            }
            if ui.button(t(TextKey::Save)).clicked() {
                self.save_active(document, layout);
            }

            ui.separator();

            // Undo / Redo
            let (can_undo, can_redo) = if visual_script_focused {
                (self.visual_script.can_undo(), self.visual_script.can_redo())
            } else if tilemap_focused {
                (
                    self.tilemap.history.can_undo(),
                    self.tilemap.history.can_redo(),
                )
            } else {
                (document.history.can_undo(), document.history.can_redo())
            };
            if ui
                .add_enabled(can_undo, Button::new(t(TextKey::Undo)))
                .clicked()
            {
                if visual_script_focused {
                    self.visual_script.navigate(false);
                } else if tilemap_focused {
                    self.tilemap.navigate(false);
                } else {
                    document.navigate(false);
                }
            }
            if ui
                .add_enabled(can_redo, Button::new(t(TextKey::Redo)))
                .clicked()
            {
                if visual_script_focused {
                    self.visual_script.navigate(true);
                } else if tilemap_focused {
                    self.tilemap.navigate(true);
                } else {
                    document.navigate(true);
                }
            }

            ui.separator();

            // Play / Stop / Export
            if ui
                .add_enabled(
                    self.playback.is_none() && self.export.is_none(),
                    Button::new(t(TextKey::Play)),
                )
                .on_disabled_hover_text(t(TextKey::WaitForExport))
                .clicked()
            {
                match self.launch_playback(document, logs, ui.ctx()) {
                    Ok(playback) => {
                        self.playback = Some(playback);
                        self.error = None;
                        logs.info(message!(PlayingScene, document.scene().name));
                    }
                    Err(error) => self.report(error),
                }
            }
            if ui
                .add_enabled(self.playback.is_some(), Button::new(t(TextKey::Stop)))
                .clicked()
            {
                self.playback = None;
                logs.info(message!(PlaybackStopped));
            }
            ui.menu_button(t(TextKey::Export), |ui| {
                for mut target in [
                    Target::Desktop,
                    Target::Android(PathField::default()),
                    Target::Wasm,
                ] {
                    if ui
                        .add_enabled(self.export.is_none(), Button::new(t(target.label_key())))
                        .on_disabled_hover_text(t(TextKey::ExportBusy))
                        .clicked()
                    {
                        let root = document
                            .project_root()
                            .unwrap_or_else(|| document.scene_dir());
                        if let Target::Android(config) = &mut target {
                            *config = root.join("android-config.ron").into();
                        }
                        self.dialog = Some(FileDialog::Export {
                            output: root.join(target.default_directory()).into(),
                            target,
                        });
                        ui.close();
                    }
                }
            });

            ui.separator();

            // Mode switcher: Map / Entity / Event
            ui.weak(t(TextKey::ToolbarMode));
            for mode in EditorMode::ALL {
                if ui
                    .selectable_label(self.mode == mode, t(mode.label_key()))
                    .clicked()
                {
                    self.mode = mode;
                    match mode {
                        EditorMode::Map => layout.show_panel(Panel::Tilemap),
                        EditorMode::Entity => layout.show_panel(Panel::Viewport),
                        EditorMode::Event => layout.show_visual_script(),
                    }
                }
            }

            ui.separator();

            // Layer selector: Ground / Decoration / Collision / Overhead
            ui.weak(t(TextKey::ToolbarLayer));
            for layer in LAYERS {
                if ui
                    .selectable_label(self.tilemap.active_layer == layer, t(layer_label(layer)))
                    .clicked()
                {
                    self.tilemap.active_layer = layer;
                    self.mode = EditorMode::Map;
                    layout.show_panel(Panel::Tilemap);
                }
            }

            ui.separator();

            // Brush tools: Pencil / Rectangle / Flood Fill / Eraser
            ui.weak(t(TextKey::ToolbarBrush));
            for tool in TileBrushTool::ALL {
                if ui
                    .selectable_label(self.tilemap.active_tool == tool, t(tool.label_key()))
                    .clicked()
                {
                    self.tilemap.active_tool = tool;
                    self.mode = EditorMode::Map;
                    layout.show_panel(Panel::Tilemap);
                }
            }

            ui.separator();

            // Grid toggle
            if ui
                .selectable_label(self.show_grid, t(TextKey::ToggleGrid))
                .clicked()
            {
                self.set_grid(!self.show_grid);
            }

            ui.separator();

            // Zoom controls
            if ui
                .small_button("-")
                .on_hover_text(t(TextKey::ZoomOut))
                .clicked()
            {
                if tilemap_focused {
                    self.tilemap.zoom_out();
                } else {
                    self.viewport.zoom_out();
                }
            }
            let active_zoom = if tilemap_focused {
                self.tilemap.zoom
            } else {
                self.viewport.zoom()
            };
            ui.label(format!("{:.0}%", active_zoom * 100.0));
            if ui
                .small_button("+")
                .on_hover_text(t(TextKey::ZoomIn))
                .clicked()
            {
                if tilemap_focused {
                    self.tilemap.zoom_in();
                } else {
                    self.viewport.zoom_in();
                }
            }
            if ui
                .small_button("1:1")
                .on_hover_text(t(TextKey::ZoomReset))
                .clicked()
            {
                if tilemap_focused {
                    self.tilemap.reset_zoom();
                } else {
                    self.viewport.reset_view();
                }
            }
        });
    }

    fn file_menu(&mut self, ui: &mut egui::Ui, document: &mut Document, locale: Locale) {
        let t = |key| tr(locale, key);
        if ui.button(t(TextKey::New)).clicked() {
            if self.has_unsaved_changes(document) {
                self.dialog = Some(FileDialog::New);
            } else {
                self.replace(
                    document,
                    Document::new(Scene::new(t(TextKey::UntitledScene)), None),
                );
            }
            ui.close();
        }
        if ui.button(t(TextKey::OpenDialog)).clicked() {
            self.dialog = Some(FileDialog::Open(PathField::default()));
            ui.close();
        }
        if ui.button(t(TextKey::Save)).clicked() {
            if let Some(path) = document.path.clone() {
                self.save(document, &path);
            } else {
                self.dialog = Some(FileDialog::Save {
                    path: "untitled.ron".into(),
                    quit: false,
                });
            }
            ui.close();
        }
        if ui.button(t(TextKey::SaveAs)).clicked() {
            let path = document
                .path
                .as_deref()
                .unwrap_or_else(|| Path::new("untitled.ron"));
            self.dialog = Some(FileDialog::Save {
                path: path.to_path_buf().into(),
                quit: false,
            });
            ui.close();
        }
        ui.separator();
        for mut target in [
            Target::Desktop,
            Target::Android(PathField::default()),
            Target::Wasm,
        ] {
            if ui
                .add_enabled(self.export.is_none(), Button::new(t(target.label_key())))
                .on_disabled_hover_text(t(TextKey::ExportBusy))
                .clicked()
            {
                let root = document
                    .project_root()
                    .unwrap_or_else(|| document.scene_dir());
                if let Target::Android(config) = &mut target {
                    *config = root.join("android-config.ron").into();
                }
                self.dialog = Some(FileDialog::Export {
                    output: root.join(target.default_directory()).into(),
                    target,
                });
                ui.close();
            }
        }
    }

    fn save(&mut self, document: &mut Document, path: &Path) -> bool {
        if document.project_mechanics_dirty()
            && std::path::absolute(path).ok().as_ref() != document.path.as_ref()
        {
            self.report(message!(SaveProjectMechanicsBeforeSaveAs));
            return false;
        }
        if let Err(error) = self.studio.commit_character_name(document) {
            self.report(error);
            return false;
        }
        if !self.save_project_mechanics(document) {
            return false;
        }
        let embedded_map = self.tilemap.embedded_map().cloned();
        let old_map = embedded_map.map(|map| document.replace_tilemap(Some(map)));
        match document.save(path) {
            Ok(()) => {
                if old_map.is_some() {
                    self.tilemap.mark_saved();
                }
                self.viewport.clear_assets();
                self.error = None;
                self.logs.info(message!(SavedFile, path.display()));
                true
            }
            Err(error) => {
                if let Some(map) = old_map {
                    document.replace_tilemap(map);
                }
                self.report(message!(CouldNotSavePath, path.display(), error));
                false
            }
        }
    }

    fn launch_playback(
        &self,
        document: &Document,
        logs: &LogBuffer,
        ctx: &egui::Context,
    ) -> Result<Playback, UiMessage> {
        Playback::launch(document, self.tilemap.play_map(), logs, ctx)
    }

    fn has_unsaved_changes(&self, document: &Document) -> bool {
        document.dirty()
            || self.has_unapplied_panel_drafts(document)
            || self.studio.has_pending_character_name(document)
            || self.animation_studio.has_unsaved_draft()
            || self.tilemap.dirty()
            || self.database.dirty()
    }

    fn has_unapplied_panel_drafts(&self, document: &Document) -> bool {
        self.mechanics.has_unapplied_draft(document) || self.level3d.has_unapplied_draft(document)
    }

    fn save_project_mechanics(&mut self, document: &mut Document) -> bool {
        match document.save_project_mechanics() {
            Ok(path) => {
                if let Some(path) = path {
                    self.logs.info(message!(SavedFile, path.display()));
                }
                true
            }
            Err(error) => {
                self.report(error);
                false
            }
        }
    }

    fn save_project_data(&mut self, document: &mut Document) -> bool {
        if !self.save_project_mechanics(document) {
            return false;
        }
        let root = document
            .project_root()
            .unwrap_or_else(|| document.scene_dir());
        let scene_path = document.path.as_deref();
        if self.tilemap.dirty() && self.tilemap.embedded_map().is_none() {
            let target = root.join("tilemap.ron");
            if scene_path == Some(target.as_path()) {
                self.report(message!(TilemapSaveOverScene, target.display()));
                return false;
            }
            match self.tilemap.save_in_root(&root) {
                Ok(path) => self.logs.info(message!(SavedFile, path.display())),
                Err(error) => {
                    self.report(error);
                    return false;
                }
            }
        }
        if self.database.dirty() {
            let target = root.join(database::DATABASE_FILENAME);
            if scene_path == Some(target.as_path()) {
                self.report(message!(DatabaseSaveOverScene, target.display()));
                return false;
            }
            match self.database.save_in_root(&root) {
                Ok(path) => self.logs.info(message!(SavedFile, path.display())),
                Err(error) => {
                    self.report(error);
                    return false;
                }
            }
        }
        self.error = None;
        true
    }

    fn request_quit(&mut self, document: &Document) -> bool {
        if !self.has_unsaved_changes(document) {
            return true;
        }
        if !matches!(
            self.dialog,
            Some(FileDialog::Quit | FileDialog::Save { quit: true, .. })
        ) {
            self.dialog = Some(FileDialog::Quit);
            self.error = None;
        }
        false
    }

    fn confirm_quit(&mut self, document: &mut Document, decision: QuitDecision) -> bool {
        self.dialog = None;
        match decision {
            QuitDecision::Discard => true,
            QuitDecision::Cancel => false,
            QuitDecision::Save => {
                if self.has_unapplied_panel_drafts(document) {
                    self.report(message!(ApplyPanelDraftsBeforeQuit));
                    self.dialog = Some(FileDialog::Quit);
                    return false;
                }
                let scene_dirty = document.scene_dirty()
                    || self.studio.has_pending_character_name(document)
                    || self.tilemap.embedded_map().is_some();
                if scene_dirty && document.path.is_none() {
                    self.dialog = Some(FileDialog::Save {
                        path: "untitled.ron".into(),
                        quit: true,
                    });
                    return false;
                }
                if (!scene_dirty
                    || document
                        .path
                        .clone()
                        .is_some_and(|path| self.save(document, &path)))
                    && self.save_project_data(document)
                {
                    return true;
                }
                self.dialog = Some(FileDialog::Quit);
                false
            }
        }
    }

    fn file_dialog(
        &mut self,
        ctx: &egui::Context,
        document: &mut Document,
        exit: &mut MessageWriter<AppExit>,
        locale: Locale,
    ) {
        let t = |key| tr(locale, key);
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        if let FileDialog::Export {
            mut output,
            mut target,
        } = dialog
        {
            let label_key = target.label_key();
            let label = t(label_key);
            let mut submit = false;
            let mut cancel = false;
            let response = egui::Modal::new(egui::Id::new("export")).show(ctx, |ui| {
                ui.heading(label);
                let config_ready = if let Target::Android(config) = &mut target {
                    ui.label(t(TextKey::AndroidConfig));
                    config.show(
                        ui,
                        Pick::Open(&["ron"]),
                        TextKey::AndroidConfig,
                        &document.scene_dir(),
                        locale,
                    );
                    !config.path().as_os_str().is_empty()
                } else {
                    true
                };
                ui.label(t(TextKey::OutputDirectory));
                output.show(
                    ui,
                    Pick::Parent(target.default_directory()),
                    TextKey::BrowseExportParent,
                    &document.scene_dir(),
                    locale,
                );
                ui.horizontal(|ui| {
                    submit = ui
                        .add_enabled(
                            !output.path().as_os_str().is_empty() && config_ready,
                            Button::new(t(TextKey::Export)),
                        )
                        .clicked();
                    cancel = ui.button(t(TextKey::Cancel)).clicked();
                });
            });
            if submit {
                let output = output.path().to_path_buf();
                let play_snapshot = self.playback.as_ref().and_then(Playback::snapshot_path);
                match export::start(
                    document,
                    target,
                    output.clone(),
                    play_snapshot.map(Path::to_path_buf),
                ) {
                    Ok(worker) => {
                        self.logs.info(
                            message!(ExportStarted, output.display()).with_context(label_key),
                        );
                        self.export = Some((label_key, worker));
                    }
                    Err(error) => self.report(error.with_context(label_key)),
                }
            } else if !cancel && !response.should_close() {
                self.dialog = Some(FileDialog::Export { output, target });
            }
            return;
        }
        if matches!(dialog, FileDialog::Quit) {
            let modal = egui::Modal::new(egui::Id::new("scene_quit")).show(ctx, |ui| {
                ui.heading(t(TextKey::QuitEditor));
                ui.label(t(TextKey::SaveBeforeQuit));
                let unapplied = self.has_unapplied_panel_drafts(document);
                if unapplied {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        t(TextKey::ApplyPanelDraftsBeforeQuit),
                    );
                }
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error.render(locale));
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!unapplied, Button::new(t(TextKey::Save)))
                        .clicked()
                    {
                        Some(QuitDecision::Save)
                    } else if ui.button(t(TextKey::Discard)).clicked() {
                        Some(QuitDecision::Discard)
                    } else if ui.button(t(TextKey::Cancel)).clicked() {
                        Some(QuitDecision::Cancel)
                    } else {
                        None
                    }
                })
                .inner
            });
            if let Some(decision) = modal.inner {
                if self.confirm_quit(document, decision) && self.visual_script.confirm_quit() {
                    exit.write(AppExit::Success);
                }
            } else if !modal.should_close() {
                self.dialog = Some(dialog);
            }
            return;
        }
        let dirty = self.has_unsaved_changes(document);
        let mut submit = false;
        let mut cancel = false;
        let response = egui::Modal::new(egui::Id::new("scene_file_dialog")).show(ctx, |ui| {
            let (title, path, saving) = match &mut dialog {
                FileDialog::New => (TextKey::NewScene, None, false),
                FileDialog::Open(path) => (TextKey::OpenScene, Some(path), false),
                FileDialog::OpenStage(path) => (TextKey::SwitchStage, Some(path), false),
                FileDialog::Save { path, .. } => (TextKey::SaveScene, Some(path), true),
                FileDialog::Quit | FileDialog::Export { .. } => unreachable!(),
            };
            ui.heading(t(title));
            let mut valid = true;
            let mut overwrite = false;
            let has_path = path.is_some();
            if let Some(path) = path {
                ui.label(t(TextKey::ScenePath));
                let scenes = document
                    .project_root()
                    .map_or_else(|| document.scene_dir(), |root| root.join("scenes"));
                let kind = if saving {
                    Pick::Save(&["ron"])
                } else {
                    Pick::Open(&["ron"])
                };
                path.show(ui, kind, title, &scenes, locale);
                valid = path
                    .path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("ron"));
                overwrite = saving && path.path().exists();
            }
            if dirty && !saving {
                ui.colored_label(ui.visuals().warn_fg_color, t(TextKey::DiscardSceneWarning));
            }
            ui.horizontal(|ui| {
                let label = match (saving, overwrite, has_path, dirty) {
                    (true, true, _, _) => TextKey::Overwrite,
                    (true, false, _, _) => TextKey::Save,
                    (false, _, true, true) => TextKey::DiscardAndOpen,
                    (false, _, true, false) => TextKey::Open,
                    _ => TextKey::DiscardAndCreate,
                };
                submit = ui.add_enabled(valid, Button::new(t(label))).clicked();
                cancel = ui.button(t(TextKey::Cancel)).clicked();
            });
        });
        if cancel || response.should_close() {
            return;
        }
        if submit {
            match &dialog {
                FileDialog::New => {
                    self.replace(
                        document,
                        Document::new(Scene::new(t(TextKey::UntitledScene)), None),
                    );
                    return;
                }
                FileDialog::Open(path) | FileDialog::OpenStage(path) => {
                    let path = path.path();
                    match Document::open(path) {
                        Ok(scene) => {
                            self.logs.info(message!(OpenedFile, path.display()));
                            self.replace(document, scene);
                            if matches!(dialog, FileDialog::OpenStage(_)) {
                                self.viewport.preview_stage();
                            }
                            return;
                        }
                        Err(error) => {
                            self.report(message!(CouldNotOpenPath, path.display(), error))
                        }
                    }
                }
                FileDialog::Save { path, quit } => {
                    if self.save(document, path.path()) {
                        if *quit {
                            if !self.save_project_data(document) {
                                self.dialog = Some(FileDialog::Quit);
                                return;
                            }
                            if self.visual_script.confirm_quit() {
                                exit.write(AppExit::Success);
                            }
                        }
                        return;
                    }
                }
                FileDialog::Quit | FileDialog::Export { .. } => unreachable!(),
            }
        }
        self.dialog = Some(dialog);
    }

    fn viewport(
        &mut self,
        ui: &mut egui::Ui,
        document: &mut Document,
        logs: &LogBuffer,
        locale: Locale,
    ) {
        let t = |key| tr(locale, key);
        ui.horizontal_wrapped(|ui| {
            if self.playback.is_some() {
                if ui.button(t(TextKey::Stop)).clicked() {
                    self.playback = None;
                    logs.info(message!(PlaybackStopped));
                }
            } else if ui
                .add_enabled(self.export.is_none(), Button::new(t(TextKey::Play)))
                .on_disabled_hover_text(t(TextKey::WaitForExport))
                .clicked()
            {
                match self.launch_playback(document, logs, ui.ctx()) {
                    Ok(playback) => {
                        self.playback = Some(playback);
                        self.error = None;
                        logs.info(message!(PlayingScene, document.scene().name));
                    }
                    Err(error) => self.report(error),
                }
            }
            if document.scene().level_3d.is_none() {
                self.viewport.view_controls(ui, locale);
            }
        });
        if let Some(level) = &document.scene().level_3d {
            match document.model_asset_root() {
                Ok(root) => self.level3d.viewport(ui, level, &root, locale),
                Err(error) => self.report(error),
            }
            return;
        }
        let pending_edits = self.inspector.has_pending_edits(document);
        if let Err(error) =
            self.viewport
                .show(ui, document, self.tilemap.view_map(), pending_edits, logs)
        {
            self.report(error);
        }
    }

    fn display_preview(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        logs: &LogBuffer,
        locale: Locale,
    ) -> Result<(), UiMessage> {
        self.display_preview.controls(ui, document, locale)?;
        if let Some((frame, painter)) = self.display_preview.frame(ui) {
            let scene_painter = painter.with_clip_rect(frame);
            if let Some(level) = &document.scene().level_3d {
                self.level3d.display_preview(
                    &scene_painter,
                    frame,
                    level,
                    &document.model_asset_root()?,
                );
            } else {
                self.viewport.display_preview(
                    &scene_painter,
                    frame,
                    self.display_preview.resolution(),
                    document,
                    self.tilemap.view_map(),
                    logs,
                );
            }
            self.display_preview.guides(&scene_painter, frame, locale);
        }
        Ok(())
    }

    fn poll_playback(&mut self, ctx: &egui::Context) {
        let Some(playback) = &mut self.playback else {
            return;
        };
        match playback.poll() {
            Ok(None) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            Ok(Some(status)) => {
                self.playback = None;
                if status.success() {
                    self.logs.info(message!(PlaybackEnded));
                } else {
                    self.report(message!(RuntimeExited, status));
                }
            }
            Err(error) => {
                self.playback = None;
                self.report(message!(RuntimeStatusCheckFailed, error));
            }
        }
    }

    fn poll_export(&mut self, ctx: &egui::Context) {
        let Some((label_key, worker)) = &self.export else {
            return;
        };
        let label_key = *label_key;
        match worker.try_recv() {
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
                return;
            }
            Ok(Ok(message)) => info!("{message}"),
            Ok(Err(error)) => self.report(error.with_context(label_key)),
            Err(TryRecvError::Disconnected) => {
                self.report(message!(ExportWorkerEnded).with_context(label_key))
            }
        }
        self.export = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use document::HISTORY_LIMIT;

    #[test]
    fn system_editor_theme_uses_the_window_theme_when_available() {
        use egui::ThemePreference::{Dark, Light, System};
        assert_eq!(
            editor_theme(EditorTheme::System, Some(WindowTheme::Light)),
            Light
        );
        assert_eq!(
            editor_theme(EditorTheme::System, Some(WindowTheme::Dark)),
            Dark
        );
        assert_eq!(editor_theme(EditorTheme::System, None), System);
        assert_eq!(
            editor_theme(EditorTheme::Dark, Some(WindowTheme::Light)),
            Dark
        );
        assert_eq!(
            editor_theme(EditorTheme::Light, Some(WindowTheme::Dark)),
            Light
        );
    }

    #[test]
    fn studio_regression_idle_panel_does_not_erase_a_queued_action() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        let mut doc = Document::new(Scene::new("Studio"), None);
        let logs = LogBuffer::default();
        let mut preferences = EditorPreferences::default();
        for mut tab in [Panel::CharacterStudio, Panel::StageStudio] {
            let mut action = Some(StudioAction::ResetLayout);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    Panels {
                        editor: &mut editor,
                        document: &mut doc,
                        logs: &logs,
                        locale: Locale::En,
                        preferences: &mut preferences,
                        studio_action: &mut action,
                    }
                    .ui(ui, &mut tab);
                });
            });
            assert!(matches!(action, Some(StudioAction::ResetLayout)));
        }
    }

    #[test]
    fn native_keyboard_handler_emits_clipboard_shortcuts() {
        use bevy::input::{
            keyboard::{Key as LogicalKey, KeyboardInput},
            ButtonState,
        };
        use bevy_egui::{
            input::{
                write_keyboard_input_messages_system, EguiInputEvent, ModifierKeysState,
                WindowToEguiContextMap,
            },
            EguiClipboard, EguiContext, EguiContextSettings,
        };

        let mut app = App::new();
        let mut modifiers = ModifierKeysState::default();
        modifiers.ctrl = true;
        modifiers.win = cfg!(target_os = "macos");
        app.add_message::<KeyboardInput>()
            .add_message::<EguiInputEvent>()
            .init_resource::<EguiClipboard>()
            .init_resource::<WindowToEguiContextMap>()
            .insert_resource(modifiers)
            .add_systems(Update, write_keyboard_input_messages_system);
        let window = app.world_mut().spawn_empty().id();
        let context = app
            .world_mut()
            .spawn((EguiContext::default(), EguiContextSettings::default()))
            .id();
        app.world_mut()
            .resource_mut::<WindowToEguiContextMap>()
            .window_to_contexts
            .entry(window)
            .or_default()
            .insert(context);
        for (code, key) in [(KeyCode::KeyC, "c"), (KeyCode::KeyX, "x")] {
            app.world_mut().write_message(KeyboardInput {
                key_code: code,
                logical_key: LogicalKey::Character(key.into()),
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window,
            });
        }
        app.update();
        let mut events = app.world_mut().resource_mut::<Messages<EguiInputEvent>>();
        let events: Vec<_> = events
            .drain()
            .filter(|event| event.context == context)
            .collect();
        assert!(events.iter().any(|event| event.event == egui::Event::Copy));
        assert!(events.iter().any(|event| event.event == egui::Event::Cut));
    }
    use nova_core::Project;
    use nova_editor::command::Command;

    struct AppendToName(char);

    #[test]
    fn save_as_cannot_persist_shared_deletion_without_saving_original_scene() {
        use nova_core::MechanicAttachment;
        use nova_scripting::mechanics::find_mechanic_template;

        let root = tempfile::tempdir().unwrap();
        let (.., original_path) = project::create_project(root.path(), "Project").unwrap();
        let manifest_path = root.path().join("project.ron");
        let mut manifest = project::ProjectManifest::read(&manifest_path).unwrap();
        let def = find_mechanic_template("world_event")
            .unwrap()
            .to_mechanic_def();
        manifest.mechanics.push(def.clone());
        manifest.save(&manifest_path).unwrap();
        let mut scene = Scene::load(&original_path).unwrap();
        scene.world_mechanics.push(MechanicAttachment::new(&def.id));
        scene.save(&original_path).unwrap();
        let mut doc = Document::open(&original_path).unwrap();
        doc.edit_project_mechanics(|scene, defs| {
            scene.world_mechanics.clear();
            defs.clear();
        })
        .unwrap();

        let mut editor = Editor::default();
        let copy = original_path.with_file_name("copy.ron");
        assert!(!editor.save(&mut doc, &copy));
        assert!(!copy.exists());
        assert_eq!(
            Scene::load(&original_path).unwrap().world_mechanics.len(),
            1
        );
        assert_eq!(
            project::ProjectManifest::read(&manifest_path)
                .unwrap()
                .mechanics,
            vec![def]
        );
        assert!(editor.save(&mut doc, &original_path));
        assert!(Scene::load(&original_path)
            .unwrap()
            .world_mechanics
            .is_empty());
        assert!(project::ProjectManifest::read(&manifest_path)
            .unwrap()
            .mechanics
            .is_empty());
        assert!(editor.save(&mut doc, &copy));
    }

    #[test]
    fn dirty_quit_cancels_discards_or_saves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        let mut document = Document::new(Scene::new("Test"), None);
        let mut editor = Editor::default();
        assert!(editor.request_quit(&document));
        document
            .create(None, nova_editor::i18n::Locale::En)
            .unwrap();
        assert!(!editor.request_quit(&document));
        assert!(matches!(editor.dialog, Some(FileDialog::Quit)));
        assert!(!editor.confirm_quit(&mut document, QuitDecision::Cancel));
        assert!(editor.dialog.is_none());
        assert!(document.dirty());
        assert!(editor.confirm_quit(&mut document, QuitDecision::Discard));
        assert!(document.dirty());
        assert!(!editor.confirm_quit(&mut document, QuitDecision::Save));
        assert!(!editor.request_quit(&document));
        assert!(matches!(
            editor.dialog,
            Some(FileDialog::Save { quit: true, .. })
        ));
        document.save(&path).unwrap();
        document
            .create(None, nova_editor::i18n::Locale::En)
            .unwrap();
        assert!(editor.confirm_quit(&mut document, QuitDecision::Save));
        assert!(!document.dirty());
        assert_eq!(&Scene::load(&path).unwrap(), document.scene());
    }

    #[test]
    fn dirty_tilemap_or_database_blocks_quit_and_saves_on_confirm() {
        use database::DatabaseEdits;
        use nova_core::TileLayerKind;

        let dir = tempfile::tempdir().unwrap();
        let scene_path = dir.path().join("scene.ron");
        let mut document = Document::new(Scene::new("Test"), None);
        document.save(&scene_path).unwrap();
        let mut editor = Editor::default();
        editor.tilemap.sync_project_root(dir.path());
        editor.database.sync_project_root(dir.path());

        editor
            .tilemap
            .draft
            .set(TileLayerKind::Ground, 0, 0, Some(2));
        editor.database.db.add_actor(Locale::En);
        assert!(!editor.request_quit(&document));
        assert!(matches!(editor.dialog, Some(FileDialog::Quit)));

        assert!(editor.confirm_quit(&mut document, QuitDecision::Save));
        assert!(!editor.tilemap.dirty());
        assert!(!editor.database.dirty());
        assert!(dir.path().join("tilemap.ron").exists());
        assert!(dir.path().join("database.ron").exists());
    }

    #[test]
    fn embedded_tile_edits_save_to_the_scene_on_quit() {
        use nova_core::TileLayerKind;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        let mut scene = Scene::new("Map");
        scene.tilemap = Some(tilemap::TilemapDraft::default().core().clone());
        scene.save(&path).unwrap();
        let mut document = Document::open(&path).unwrap();
        let mut editor = Editor::default();
        editor
            .tilemap
            .use_scene_map(document.scene().tilemap.as_ref(), dir.path());
        editor
            .tilemap
            .draft
            .set(TileLayerKind::Ground, 0, 0, Some(2));
        assert!(!document.dirty());
        assert!(editor.confirm_quit(&mut document, QuitDecision::Save));
        assert!(!editor.tilemap.dirty());
        assert_eq!(
            Scene::load(path).unwrap().tilemap.as_ref(),
            Some(editor.tilemap.draft.core())
        );
        assert!(!dir.path().join("tilemap.ron").exists());
    }

    impl Command<Project> for AppendToName {
        fn execute(&mut self, project: &mut Project) {
            project.name.push(self.0);
        }

        fn undo(&mut self, project: &mut Project) {
            assert_eq!(project.name.pop(), Some(self.0));
        }
    }

    #[test]
    fn keyboard_shortcuts_apply_undo_and_both_redo_bindings() {
        let ctx = egui::Context::default();
        let mut history = CommandStack::new(HISTORY_LIMIT);
        let mut project = Project::new("Test");
        history.execute(AppendToName('!'), &mut project);

        for (shortcut, name) in [
            (UNDO, "Test"),
            (REDO, "Test!"),
            (UNDO, "Test"),
            (REDO_ALT, "Test!"),
        ] {
            let modifiers = shortcut.modifiers.plus(Modifiers::COMMAND);
            let input = egui::RawInput {
                modifiers,
                events: vec![egui::Event::Key {
                    key: shortcut.logical_key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..default()
            };
            let _ = ctx.run(input, |ctx| {
                handle_shortcuts(ctx, &mut history, &mut project);
            });
            assert_eq!(project.name, name);
        }
    }
}
