use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use egui::{vec2, Button, ComboBox, DragValue, Ui};
use nova_core::{
    AtmospherePreset, CharacterTemplate, Environment, Script, Sprite, Stage, StageBackground,
};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};

use crate::{
    asset_browser::import_asset,
    console::LogBuffer,
    document::Document,
    path_picker::{PathField, Pick},
    viewport::{sprite_tint, validate_png, Viewport},
};

#[derive(Default)]
pub(crate) struct Studio {
    character: Option<String>,
    edited_name: Option<String>,
    sprite: PathField,
    script: PathField,
    spawn: Option<String>,
    stage_image: PathField,
    point_name: String,
    rhai: Option<RhaiDraft>,
    assets_changed: bool,
}

pub(crate) enum StudioAction {
    Viewport,
    OpenStage,
    Graph(PathBuf),
    ResetLayout,
}

struct RhaiDraft {
    character: String,
    relative: String,
    source: String,
    new: bool,
    error: Option<UiMessage>,
}

impl Studio {
    pub(crate) fn characters(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        viewport: &mut Viewport,
        logs: &LogBuffer,
        locale: Locale,
    ) -> Result<Option<StudioAction>, UiMessage> {
        let t = |key| tr(locale, key);
        ui.heading(t(TextKey::CharacterStudio));
        ui.label(t(TextKey::CharacterStudioHelp));
        let mut selected = self
            .character
            .as_ref()
            .filter(|key| doc.scene().characters.contains_key(*key))
            .or_else(|| doc.scene().characters.keys().next())
            .cloned();
        let new = ui
            .horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("character")
                    .selected_text(selected.as_ref().map_or(t(TextKey::NoCharacters), |key| {
                        doc.scene().characters[key].name.as_str()
                    }))
                    .show_ui(ui, |ui| {
                        for (key, template) in &doc.scene().characters {
                            ui.selectable_value(&mut selected, Some(key.clone()), &template.name)
                                .on_hover_text(key);
                        }
                    });
                ui.button(t(TextKey::NewCharacter)).clicked()
            })
            .inner;
        if new || self.character != selected {
            self.commit_character_name(doc)?;
        }
        if new {
            let (number, key) = next_character(doc);
            doc.set_character(
                &key,
                CharacterTemplate {
                    name: message!(DefaultActorName, number).render(locale),
                    sprite: None,
                    sprite_animation: None,
                    stats: Default::default(),
                    properties: Default::default(),
                    script: None,
                },
            )
            .map_err(|error| message!(CharacterEditFailed, error))?;
            selected = Some(key);
        }
        if self.character != selected {
            self.character = selected;
            self.sprite = PathField::default();
            self.script = PathField::default();
        }
        let Some(key) = self.character.as_ref() else {
            return Ok(None);
        };
        let mut template = doc.scene().characters[key].clone();
        ui.separator();
        ui.label(t(TextKey::Name));
        let mut name = self
            .edited_name
            .take()
            .unwrap_or_else(|| template.name.clone());
        let label = ui.text_edit_singleline(&mut name);
        if label.has_focus() {
            self.edited_name = Some(name);
        } else if !name.trim().is_empty() {
            template.name = name;
        }
        ui.separator();
        ui.strong(t(TextKey::SpritePreview));
        if let Some(sprite) = &template.sprite {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 120.0), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 5.0, ui.visuals().extreme_bg_color);
            if let Some((id, size)) = viewport.sprite_preview(ui, doc, sprite, logs) {
                let maximum = rect.size() - vec2(12.0, 12.0);
                let drawable = size * (maximum.x / size.x).min(maximum.y / size.y).max(0.0);
                painter.image(
                    id,
                    egui::Rect::from_center_size(rect.center(), drawable),
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    sprite_tint(sprite.color),
                );
            } else {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    t(TextKey::NoSpriteImage),
                    egui::FontId::proportional(14.0),
                    ui.visuals().text_color(),
                );
            }
        } else {
            ui.weak(t(TextKey::NoSpriteImage));
        }
        let sprite_action = png_picker(
            ui,
            &mut self.sprite,
            &doc.asset_root(),
            TextKey::UseSpritePng,
            template.sprite.is_some(),
            locale,
        );
        match sprite_action {
            ImageAction::Import => {
                import_sprite(doc, &mut template, self.sprite.path())?;
                viewport.clear_assets();
                self.assets_changed = true;
                self.sprite = PathField::default();
            }
            ImageAction::Remove => {
                template.sprite = None;
                template.sprite_animation = None;
            }
            ImageAction::None => {}
        }
        if let Some(sprite) = &mut template.sprite {
            dimensions(ui, &mut sprite.size, [1.0; 2], locale);
        }

        ui.separator();
        ui.strong(t(TextKey::CharacterFunctions));
        ui.label(t(TextKey::CharacterFunctionsHelp));
        studio_path(
            ui,
            &mut self.script,
            Pick::Open(&["rhai", "ron"]),
            TextKey::AttachFunction,
            &doc.scene_dir(),
            locale,
        );
        let (attach, new, edit, detach) = ui
            .horizontal_wrapped(|ui| {
                (
                    ui.add_enabled(
                        !self.script.path().as_os_str().is_empty(),
                        Button::new(t(TextKey::AttachFunction)),
                    )
                    .clicked(),
                    ui.button(t(TextKey::NewRhaiFunction)).clicked(),
                    ui.add_enabled(
                        template.script.is_some(),
                        Button::new(t(TextKey::EditFunction)),
                    )
                    .clicked(),
                    ui.add_enabled(template.script.is_some(), Button::new(t(TextKey::Remove)))
                        .clicked(),
                )
            })
            .inner;
        if attach {
            template.script = Some(Script {
                path: relative_script(&doc.scene_dir(), self.script.path())?,
            });
            self.script = PathField::default();
        }
        if detach {
            template.script = None;
        }
        let mut action = None;
        if let Some(script) = &template.script {
            ui.monospace(&script.path);
            if edit && !detach {
                let relative = relative_script(&doc.scene_dir(), Path::new(&script.path))?;
                let path = doc.scene_dir().join(&relative);
                if Script::is_visual_script_path(&relative) {
                    action = Some(StudioAction::Graph(path));
                } else {
                    let source = fs::read_to_string(&path)
                        .map_err(|error| message!(CouldNotOpenPath, path.display(), error))?;
                    self.rhai = Some(RhaiDraft {
                        character: key.clone(),
                        relative,
                        source,
                        new: false,
                        error: None,
                    });
                }
            }
        }
        if new {
            let root = doc.scene_dir();
            let relative = (1..)
                .map(|n| format!("character-function-{n}.rhai"))
                .find(|name| !root.join(name).exists())
                .expect("unused function filename");
            self.rhai = Some(RhaiDraft {
                character: key.clone(),
                relative,
                source: "fn on_start() {\n}\n".into(),
                new: true,
                error: None,
            });
        }

        if template != doc.scene().characters[key] {
            doc.set_character(key, template)
                .map_err(|error| message!(CharacterEditFailed, error))?;
        }
        ui.separator();
        ui.strong(t(TextKey::CharacterPlacement));
        let points = doc.scene().stage.as_ref().map(|stage| &stage.spawn_points);
        if self
            .spawn
            .as_ref()
            .is_some_and(|name| !points.is_some_and(|points| points.contains_key(name)))
        {
            self.spawn = None;
        }
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("spawn")
                .selected_text(self.spawn.as_deref().unwrap_or(t(TextKey::SceneOrigin)))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.spawn, None, t(TextKey::SceneOrigin));
                    if let Some(points) = points {
                        for name in points.keys() {
                            ui.selectable_value(&mut self.spawn, Some(name.clone()), name);
                        }
                    }
                });
            if ui.button(t(TextKey::PlaceCharacter)).clicked() {
                action = Some(StudioAction::Viewport);
            }
        });
        if matches!(action, Some(StudioAction::Viewport)) {
            doc.spawn_character(key, self.spawn.as_deref())
                .map_err(|error| message!(CharacterEditFailed, error))?;
        }
        Ok(action)
    }

    pub(crate) fn stage(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        viewport: &mut Viewport,
        locale: Locale,
    ) -> Result<Option<StudioAction>, UiMessage> {
        let t = |key| tr(locale, key);
        ui.heading(t(TextKey::StageStudio));
        ui.label(t(TextKey::StageStudioHelp));
        let (create, preview, open) = ui
            .horizontal_wrapped(|ui| {
                (
                    doc.scene().stage.is_none() && ui.button(t(TextKey::CreateStage)).clicked(),
                    ui.add_enabled(
                        doc.scene().stage.is_some(),
                        Button::new(t(TextKey::PreviewStage)),
                    )
                    .clicked(),
                    ui.button(t(TextKey::SwitchStage)).clicked(),
                )
            })
            .inner;
        let mut stage = doc.scene().stage.clone();
        if create {
            stage = Some(blank_stage());
        }
        ui.separator();
        ui.strong(t(TextKey::StageBackground));
        match png_picker(
            ui,
            &mut self.stage_image,
            &doc.asset_root(),
            TextKey::UseStagePng,
            stage
                .as_ref()
                .is_some_and(|stage| stage.background.is_some()),
            locale,
        ) {
            ImageAction::Import => {
                let (asset, size) = import_png(&doc.asset_root(), self.stage_image.path())?;
                stage
                    .get_or_insert_with(|| Stage {
                        size,
                        ..blank_stage()
                    })
                    .background = Some(StageBackground::Asset(asset));
                self.stage_image = PathField::default();
                viewport.clear_assets();
                self.assets_changed = true;
            }
            ImageAction::Remove => {
                if let Some(stage) = &mut stage {
                    stage.background = None;
                }
            }
            ImageAction::None => {}
        }
        if let Some(mut stage) = stage {
            let min = stage
                .spawn_points
                .values()
                .fold([1.0_f32; 2], |min, &[x, y]| {
                    [min[0].max(2.0 * x.abs()), min[1].max(2.0 * y.abs())]
                });
            dimensions(ui, &mut stage.size, min, locale);
            ui.separator();
            ui.strong(t(TextKey::StageSpawnPoints));
            ui.label(t(TextKey::StageSpawnHelp));
            let mut remove = None;
            for (name, [x, y]) in &mut stage.spawn_points {
                ui.push_id(name, |ui| {
                    ui.strong(name);
                    ui.horizontal_wrapped(|ui| {
                        let [half_x, half_y] = stage.size.map(|value| value * 0.5);
                        ui.add(
                            DragValue::new(x)
                                .prefix("X: ")
                                .range(-half_x..=half_x)
                                .speed(1.0),
                        );
                        ui.add(
                            DragValue::new(y)
                                .prefix("Y: ")
                                .range(-half_y..=half_y)
                                .speed(1.0),
                        );
                        if ui.small_button(t(TextKey::Remove)).clicked() {
                            remove = Some(name.clone());
                        }
                    });
                });
            }
            if let Some(name) = remove {
                stage.spawn_points.remove(&name);
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.point_name)
                        .desired_width(140.0)
                        .hint_text(t(TextKey::Name)),
                );
                let name = self.point_name.trim();
                if ui
                    .add_enabled(
                        !name.is_empty() && !stage.spawn_points.contains_key(name),
                        Button::new(t(TextKey::AddSpawnPoint)),
                    )
                    .clicked()
                {
                    stage.spawn_points.insert(name.into(), [0.0; 2]);
                    self.point_name.clear();
                }
            });
            if doc.scene().stage.as_ref() != Some(&stage) {
                doc.set_stage(stage)
                    .map_err(|error| message!(StageEditFailed, error))?;
            }
        }
        if preview {
            viewport.preview_stage();
            return Ok(Some(StudioAction::Viewport));
        }
        Ok(open.then_some(StudioAction::OpenStage))
    }

    fn pending_character_name<'a>(&'a self, doc: &Document) -> Option<(&'a str, &'a str)> {
        let key = self.character.as_deref()?;
        let name = self.edited_name.as_deref()?;
        let template = doc.scene().characters.get(key)?;
        (!name.trim().is_empty() && name != template.name).then_some((key, name))
    }

    pub(crate) fn has_pending_character_name(&self, doc: &Document) -> bool {
        self.pending_character_name(doc).is_some()
    }

    pub(crate) fn commit_character_name(&mut self, doc: &mut Document) -> Result<(), UiMessage> {
        if let Some((key, name)) = self.pending_character_name(doc) {
            let mut template = doc.scene().characters[key].clone();
            template.name = name.into();
            doc.set_character(key, template)
                .map_err(|error| message!(CharacterEditFailed, error))?;
        }
        self.edited_name = None;
        Ok(())
    }

    pub(crate) fn editing_rhai(&self) -> bool {
        self.rhai.is_some()
    }

    pub(crate) fn take_assets_changed(&mut self) -> bool {
        std::mem::take(&mut self.assets_changed)
    }

    pub(crate) fn rhai_dialog(&mut self, ctx: &egui::Context, doc: &mut Document, locale: Locale) {
        let Some(mut draft) = self.rhai.take() else {
            return;
        };
        let t = |key| tr(locale, key);
        let modal = egui::Modal::new(egui::Id::new("character_rhai")).show(ctx, |ui| {
            ui.heading(t(TextKey::EditFunction));
            let actions = ui
                .horizontal_wrapped(|ui| {
                    (
                        ui.button(t(TextKey::Save)).clicked(),
                        ui.button(t(TextKey::DiscardChanges)).clicked(),
                    )
                })
                .inner;
            ui.monospace(&draft.relative);
            if let Some(error) = &draft.error {
                ui.colored_label(ui.visuals().error_fg_color, error.render(locale));
            }
            egui::ScrollArea::vertical()
                .max_height(
                    (ui.clip_rect().bottom() - ui.next_widget_position().y).clamp(0.0, 340.0),
                )
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut draft.source)
                            .code_editor()
                            .desired_width(520.0)
                            .desired_rows(14),
                    );
                });
            actions
        });
        if modal.inner.1 {
            return;
        }
        if modal.inner.0 {
            match save_rhai(doc, &draft) {
                Ok(()) => return,
                Err(error) => draft.error = Some(error),
            }
        }
        self.rhai = Some(draft);
    }
}

pub(crate) fn environment(
    ui: &mut Ui,
    doc: &mut Document,
    locale: Locale,
) -> Result<(), UiMessage> {
    let t = |key| tr(locale, key);
    ui.heading(t(TextKey::EnvironmentWorkspace));
    ui.label(t(TextKey::EnvironmentHelp));
    let original = doc.scene().environment.clone().unwrap_or_default();
    let mut environment = original.clone();
    let choices = [
        (AtmospherePreset::Default, TextKey::AtmosphereDefault),
        (AtmospherePreset::Day, TextKey::AtmosphereDay),
        (AtmospherePreset::Dusk, TextKey::AtmosphereDusk),
        (AtmospherePreset::Night, TextKey::AtmosphereNight),
        (AtmospherePreset::Fog, TextKey::AtmosphereFog),
        (AtmospherePreset::Rain, TextKey::AtmosphereRain),
    ];
    ui.strong(t(TextKey::Atmosphere));
    ui.horizontal_wrapped(|ui| {
        for (preset, label) in choices {
            if ui
                .selectable_label(environment.preset == preset, t(label))
                .clicked()
            {
                environment = Environment {
                    preset,
                    ..Default::default()
                };
            }
        }
    });
    let palette = environment.palette();
    for (key, value, override_value) in [
        (
            TextKey::BackgroundColor,
            palette.background_color,
            &mut environment.background_color,
        ),
        (
            TextKey::AmbientTint,
            palette.ambient_tint,
            &mut environment.ambient_tint,
        ),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(t(key));
            let mut color = value.map(|channel| (channel * 255.0).round() as u8);
            if ui.color_edit_button_srgb(&mut color).changed() {
                *override_value = Some(color.map(|channel| f32::from(channel) / 255.0));
            }
        });
    }
    let mut light = palette.light_intensity;
    if ui
        .add(egui::Slider::new(&mut light, 0.0..=1.0).text(t(TextKey::LightLevel)))
        .changed()
    {
        environment.light_intensity = Some(light);
    }
    if ui.button(t(TextKey::ResetAtmosphere)).clicked() {
        environment = Environment {
            preset: environment.preset,
            ..Default::default()
        };
    }
    if environment != original {
        doc.set_environment((environment != Environment::default()).then_some(environment))
            .map_err(|error| message!(EnvironmentEditFailed, error))?;
    }
    Ok(())
}

fn next_character(doc: &Document) -> (u32, String) {
    (1..)
        .map(|n| (n, format!("character-{n}")))
        .find(|(_, key)| !doc.scene().characters.contains_key(key))
        .expect("unused template key")
}

fn blank_stage() -> Stage {
    Stage {
        size: [800.0, 450.0],
        background: None,
        spawn_points: Default::default(),
    }
}

fn dimensions(ui: &mut Ui, size: &mut [f32; 2], min: [f32; 2], locale: Locale) {
    ui.horizontal_wrapped(|ui| {
        for ((key, value), min) in [TextKey::Width, TextKey::Height]
            .into_iter()
            .zip(size)
            .zip(min)
        {
            ui.label(tr(locale, key));
            ui.add(
                DragValue::new(value)
                    .range(min..=f32::MAX)
                    .clamp_existing_to_range(false)
                    .speed(1.0),
            );
        }
    });
}

enum ImageAction {
    Import,
    Remove,
    None,
}

fn studio_path(
    ui: &mut Ui,
    field: &mut PathField,
    kind: Pick,
    key: TextKey,
    root: &Path,
    locale: Locale,
) {
    ui.scope(|ui| {
        ui.spacing_mut().text_edit_width = 146.0;
        field.show(ui, kind, key, root, locale);
    });
}

fn png_picker(
    ui: &mut Ui,
    field: &mut PathField,
    root: &Path,
    key: TextKey,
    attached: bool,
    locale: Locale,
) -> ImageAction {
    studio_path(ui, field, Pick::Open(&["png"]), key, root, locale);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !field.path().as_os_str().is_empty(),
                Button::new(tr(locale, key)),
            )
            .clicked()
        {
            ImageAction::Import
        } else if ui
            .add_enabled(attached, Button::new(tr(locale, TextKey::Remove)))
            .clicked()
        {
            ImageAction::Remove
        } else {
            ImageAction::None
        }
    })
    .inner
}

fn import_png(root: &Path, source: &Path) -> Result<(nova_assets::AssetId, [f32; 2]), UiMessage> {
    if !source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        return Err(message!(PngRequired));
    }
    let size = validate_png(source)
        .map_err(|error| message!(PreviewAssetFailed, source.display(), error))?;
    Ok((import_asset(root, source)?.id, size))
}

fn import_sprite(
    doc: &Document,
    template: &mut CharacterTemplate,
    source: &Path,
) -> Result<(), UiMessage> {
    let (asset_id, size) = import_png(&doc.asset_root(), source)?;
    let sprite = template.sprite.get_or_insert(Sprite {
        asset_id: None,
        asset_path: None,
        color: [1.0; 4],
        size,
    });
    let same_sprite = match &sprite.asset_id {
        Some(previous) => previous == &asset_id,
        None => sprite
            .asset_path
            .as_deref()
            .and_then(|relative| {
                nova_assets::resolve_legacy_texture_path(&doc.scene_dir(), relative).ok()
            })
            .and_then(|path| path.canonicalize().ok())
            .is_some_and(|previous| source.canonicalize().is_ok_and(|path| path == previous)),
    };
    if !same_sprite {
        template.sprite_animation = None;
    }
    sprite.asset_id = Some(asset_id);
    sprite.asset_path = None;
    Ok(())
}

fn relative_script(root: &Path, input: &Path) -> Result<String, UiMessage> {
    let full = root.join(input);
    let root = root
        .canonicalize()
        .map_err(|error| message!(CouldNotResolvePath, root.display(), error))?;
    let path = full
        .canonicalize()
        .map_err(|error| message!(CouldNotOpenPath, full.display(), error))?;
    let relative = path.strip_prefix(root).ok().and_then(|path| {
        path.iter()
            .map(|part| part.to_str())
            .collect::<Option<Vec<_>>>()
            .map(|parts| parts.join("/"))
    });
    relative
        .filter(|relative| path.is_file() && Script::is_valid_path(relative))
        .ok_or_else(|| message!(InvalidScriptPath))
}

fn save_rhai(doc: &mut Document, draft: &RhaiDraft) -> Result<(), UiMessage> {
    let root = doc.scene_dir();
    let path = if draft.new {
        root.join(&draft.relative)
    } else {
        root.join(relative_script(&root, Path::new(&draft.relative))?)
    };
    let write_error = |error: std::io::Error| message!(CouldNotWritePath, path.display(), error);
    let directory = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(directory).map_err(write_error)?;
    file.write_all(draft.source.as_bytes())
        .map_err(write_error)?;
    file.as_file().sync_all().map_err(write_error)?;
    if draft.new {
        file.persist_noclobber(&path)
            .map_err(|error| write_error(error.error))?;
        if let Some(mut template) = doc.scene().characters.get(&draft.character).cloned() {
            template.script = Some(Script {
                path: draft.relative.clone(),
            });
            doc.set_character(&draft.character, template)
                .map_err(|error| message!(CharacterEditFailed, error))?;
        }
    } else {
        file.persist(&path)
            .map_err(|error| write_error(error.error))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_core::{Scene, SpriteAnimation, SpriteClip, SpriteFrames};

    fn editor_with_pending_rename(path: &Path) -> (crate::Editor, Document) {
        let mut doc = Document::new(Scene::new("Studio"), Some(path.into()));
        doc.set_character(
            "hero",
            CharacterTemplate {
                name: "Hero".into(),
                sprite: None,
                sprite_animation: None,
                stats: Default::default(),
                properties: Default::default(),
                script: None,
            },
        )
        .unwrap();
        let mut editor = crate::Editor::default();
        editor.studio.character = Some("hero".into());
        editor.studio.edited_name = Some("Renamed Hero".into());
        (editor, doc)
    }

    #[test]
    fn studio_regression_new_character_commits_previous_rename() {
        let (mut editor, mut doc) = editor_with_pending_rename(Path::new("scene.ron"));
        let pending = editor.studio.edited_name.take();
        let ctx = egui::Context::default();
        let mut render = |events| {
            ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        editor
                            .studio
                            .characters(
                                ui,
                                &mut doc,
                                &mut editor.viewport,
                                &editor.logs,
                                Locale::En,
                            )
                            .unwrap();
                    });
                },
            )
        };
        let output = render(vec![]);
        let button = output
            .shapes
            .iter()
            .find_map(|shape| {
                let egui::Shape::Text(text) = &shape.shape else {
                    return None;
                };
                (text.galley.text() == tr(Locale::En, TextKey::NewCharacter))
                    .then(|| text.pos + text.galley.rect.center().to_vec2())
            })
            .unwrap();
        editor.studio.edited_name = pending;
        let _ = ctx.run(
            egui::RawInput {
                events: [true, false]
                    .into_iter()
                    .map(|pressed| egui::Event::PointerButton {
                        pos: button,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .collect(),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    editor
                        .studio
                        .characters(ui, &mut doc, &mut editor.viewport, &editor.logs, Locale::En)
                        .unwrap();
                });
            },
        );
        assert_eq!(doc.scene().characters.len(), 2);
        assert_eq!(doc.scene().characters["hero"].name, "Renamed Hero");
    }

    #[test]
    fn studio_regression_toolbar_save_writes_pending_rename() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.ron");
        let (mut editor, mut doc) = editor_with_pending_rename(&path);
        let mut layout = crate::EditorLayout::load(&editor.logs);
        layout.reset();
        layout.show_panel(crate::Panel::CharacterStudio);
        editor.save_active(&mut doc, &layout);
        assert_eq!(
            Scene::load(&path).unwrap().characters["hero"].name,
            "Renamed Hero"
        );
    }

    #[test]
    fn reimporting_the_same_sprite_preserves_inherited_animation() {
        let temp = tempfile::tempdir().unwrap();
        let sheet = temp.path().join("sheet.png");
        let replacement = temp.path().join("replacement.png");
        let png = include_bytes!("../../../assets/scenes/signal-sheet.png");
        fs::write(&sheet, png).unwrap();
        fs::write(&replacement, png).unwrap();
        let mut doc = Document::new(Scene::new("Studio"), Some(temp.path().join("studio.ron")));
        let animation = SpriteAnimation {
            frames: SpriteFrames::Grid {
                frame_size: [8, 8],
                columns: 2,
                rows: 1,
            },
            clips: [(
                "idle".into(),
                SpriteClip {
                    frames: vec![0, 1],
                    fps: 2,
                    looping: true,
                },
            )]
            .into(),
            initial_clip: "idle".into(),
            triggers: Vec::new(),
        };
        let mut template = CharacterTemplate {
            name: "Hero".into(),
            sprite: Some(Sprite {
                asset_id: None,
                asset_path: Some("sheet.png".into()),
                color: [1.0; 4],
                size: [8.0; 2],
            }),
            sprite_animation: Some(animation.clone()),
            stats: Default::default(),
            properties: Default::default(),
            script: None,
        };

        import_sprite(&doc, &mut template, &sheet).unwrap();
        assert_eq!(template.sprite_animation.as_ref(), Some(&animation));
        assert!(template.sprite.as_ref().unwrap().asset_id.is_some());
        import_sprite(&doc, &mut template, &sheet).unwrap();
        doc.set_character("hero", template.clone()).unwrap();
        doc.spawn_character("hero", None).unwrap();
        assert_eq!(
            doc.scene().entity_animation(doc.selected().unwrap()),
            Some(&animation)
        );

        import_sprite(&doc, &mut template, &replacement).unwrap();
        assert!(template.sprite_animation.is_none());
    }

    #[test]
    fn implicit_rhai_dismissal_keeps_unsaved_source() {
        let ctx = egui::Context::default();
        let mut doc = Document::new(Scene::new("Studio"), None);
        let mut studio = Studio {
            rhai: Some(RhaiDraft {
                character: "hero".into(),
                relative: "hero.rhai".into(),
                source: "fn on_start() { print(42); }".into(),
                new: true,
                error: None,
            }),
            ..Default::default()
        };
        let corner = egui::pos2(5.0, 5.0);
        for events in [
            vec![],
            vec![true, false]
                .into_iter()
                .map(|pressed| egui::Event::PointerButton {
                    pos: corner,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect(),
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(900.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| studio.rhai_dialog(ctx, &mut doc, Locale::En));
            assert_eq!(
                studio.rhai.as_ref().map(|draft| draft.source.as_str()),
                Some("fn on_start() { print(42); }")
            );
        }
    }

    #[test]
    fn short_rhai_dialog_keeps_save_and_discard_reachable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hero.rhai");
        let mut doc = Document::new(Scene::new("Studio"), Some(dir.path().join("scene.ron")));
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(600.0, 220.0));
        for action in [TextKey::DiscardChanges, TextKey::Save] {
            fs::write(&path, "").unwrap();
            let ctx = egui::Context::default();
            let source = "print(42);\n".repeat(40);
            let mut studio = Studio {
                rhai: Some(RhaiDraft {
                    character: "hero".into(),
                    relative: "hero.rhai".into(),
                    source: source.clone(),
                    new: false,
                    error: None,
                }),
                ..Default::default()
            };
            let mut render = |events| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        studio.rhai_dialog(ctx, &mut doc, Locale::En);
                    },
                )
            };
            let _ = render(vec![]);
            let output = render(vec![]);
            let button = output
                .shapes
                .iter()
                .find_map(|shape| {
                    let egui::Shape::Text(text) = &shape.shape else {
                        return None;
                    };
                    (text.galley.text() == tr(Locale::En, action))
                        .then(|| text.pos + text.galley.rect.center().to_vec2())
                        .filter(|pos| screen.contains(*pos) && shape.clip_rect.contains(*pos))
                })
                .expect("Rhai action must be visible in the short window");
            let _ = render(
                [true, false]
                    .into_iter()
                    .map(|pressed| egui::Event::PointerButton {
                        pos: button,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .collect(),
            );
            assert!(!studio.editing_rhai());
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                if action == TextKey::Save { &source } else { "" }
            );
        }
    }

    #[test]
    fn authored_world_round_trips_and_placement_uses_current_template_and_stage() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("studio.ron");
        let mut doc = Document::new(Scene::new("Studio"), Some(path.clone()));
        let external = tempfile::tempdir().unwrap();
        let png = external.path().join("sprite.png");
        fs::write(
            &png,
            include_bytes!("../../../assets/scenes/signal-sheet.png"),
        )
        .unwrap();
        let (asset, size) = import_png(&doc.asset_root(), &png).unwrap();
        let mut stage = blank_stage();
        stage.background = Some(StageBackground::Asset(asset.clone()));
        stage.spawn_points.insert("Entry".into(), [43.0, -20.0]);
        doc.set_stage(stage).unwrap();
        doc.set_environment(Some(Environment {
            preset: AtmospherePreset::Dusk,
            light_intensity: Some(0.5),
            ..Default::default()
        }))
        .unwrap();
        doc.set_character(
            "hero",
            CharacterTemplate {
                name: "Hero".into(),
                sprite: Some(Sprite {
                    asset_id: Some(asset.clone()),
                    asset_path: None,
                    color: [1.0; 4],
                    size,
                }),
                sprite_animation: None,
                stats: Default::default(),
                properties: Default::default(),
                script: None,
            },
        )
        .unwrap();
        let mut studio = Studio::default();
        let mut viewport = Viewport::default();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(450.0, 650.0),
            )),
            ..Default::default()
        };
        let _ = egui::Context::default().run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                studio
                    .characters(
                        ui,
                        &mut doc,
                        &mut viewport,
                        &LogBuffer::default(),
                        Locale::En,
                    )
                    .unwrap();
            });
        });
        let draft = RhaiDraft {
            character: "hero".into(),
            relative: "hero.rhai".into(),
            source: "fn on_start() {}".into(),
            new: true,
            error: None,
        };
        save_rhai(&mut doc, &draft).unwrap();
        assert!(save_rhai(&mut doc, &draft).is_err());
        doc.spawn_character("hero", Some("Entry")).unwrap();
        let id = doc.selected().unwrap().id();
        doc.navigate(false);
        assert!(doc.scene().entity(id).is_none());
        doc.navigate(true);
        doc.save(&path).unwrap();
        let reopened = Document::open(&path).unwrap();
        assert_eq!(doc.scene(), reopened.scene());
        let scene = reopened.scene();
        let entity = scene.entity(id).unwrap();
        assert_eq!(entity.transform.translation, [43.0, -20.0]);
        assert_eq!(entity.character(), Some("hero"));
        assert_eq!(
            scene.entity_sprite(entity).unwrap().asset_id.as_ref(),
            Some(&asset)
        );
        assert_eq!(scene.entity_script(entity).unwrap().path, "hero.rhai");
        assert_eq!(
            scene
                .environment
                .as_ref()
                .unwrap()
                .palette()
                .light_intensity,
            0.5
        );
    }

    #[test]
    fn attachment_paths_are_scene_relative_and_keep_script_format() {
        let scene = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let graph = scene.path().join("example.vscript.ron");
        let external = outside.path().join("external.rhai");
        fs::write(&graph, "").unwrap();
        fs::write(&external, "").unwrap();
        let found = relative_script(scene.path(), &graph).unwrap();
        assert_eq!(found, "example.vscript.ron");
        assert!(Script::is_visual_script_path(&found));
        assert!(relative_script(scene.path(), &external).is_err());
    }
}
