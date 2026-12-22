use bevy::math::{EulerRot, Quat, Vec3};
use egui::ecolor::{gamma_from_linear, linear_from_gamma};
use egui::{Button, Color32, ComboBox, DragValue, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use nova_core::level3d::{
    Camera3dConfig, Camera3dPreset, Level3d, Material3d, Object3d, Shape3d, SkyPreset3d,
};
use nova_core::model3d::{import_model, ModelInfo3d};
use nova_core::{
    ActionAnimation3d, Character3d, CharacterAction3d, ModelAsset3d, ModelFormat3d, Transform3d,
};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};
use nova_runtime::model3d::model_transform;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError},
};

use crate::character_preview::{PreviewRequest, ASPECT};
use crate::document::Document;
use crate::path_picker;

#[derive(Default)]
pub(crate) struct Level3dPanel {
    original: Option<Level3d>,
    draft: Option<Level3d>,
    selected: Option<usize>,
    preview: Preview,
    models: ModelCache,
    asset_root: PathBuf,
    picker: ModelPicker,
    character: CharacterPreviewUi,
    preview_request: Option<PreviewRequest>,
    texture: Option<egui::TextureId>,
}

type ModelCache = HashMap<ModelAsset3d, Result<ModelInfo3d, String>>;
type ModelPicker = Option<(ImportRole, Receiver<Option<PathBuf>>)>;
type ImportedModel = (ImportRole, String, ModelAsset3d, ModelInfo3d);

#[derive(Clone, Copy)]
enum ImportRole {
    Prop,
    Character,
}

const SHAPES: [(Shape3d, TextKey); 6] = [
    (Shape3d::Cube, TextKey::ShapeCube),
    (Shape3d::Sphere, TextKey::ShapeSphere),
    (Shape3d::Cylinder, TextKey::ShapeCylinder),
    (Shape3d::Plane, TextKey::ShapePlane),
    (Shape3d::Capsule, TextKey::ShapeCapsule),
    (Shape3d::Prism, TextKey::ShapePrism),
];

impl Level3dPanel {
    pub(crate) fn begin_frame(&mut self, texture: Option<egui::TextureId>) {
        self.texture = texture;
        self.preview_request = None;
    }

    pub(crate) fn take_preview_request(&mut self) -> Option<PreviewRequest> {
        self.preview_request.take()
    }

    pub(crate) fn has_unapplied_draft(&self, doc: &Document) -> bool {
        self.original == doc.scene().level_3d && self.draft != self.original
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        locale: Locale,
    ) -> Result<(), UiMessage> {
        let t = |key| tr(locale, key);
        ui.heading(t(TextKey::Level3d));

        if self.original != doc.scene().level_3d {
            self.original.clone_from(&doc.scene().level_3d);
            self.draft.clone_from(&self.original);
            self.selected = None;
            self.preview = Preview::default();
            self.character = CharacterPreviewUi::default();
            self.picker = None;
        }
        let root = doc.model_asset_root()?;
        let imported = poll_import(&mut self.picker, &root)?;
        let Some(level) = &mut self.draft else {
            ui.label(t(TextKey::Level3dHelp));
            if ui.button(t(TextKey::LevelEnable)).clicked() {
                doc.edit_world(|scene| scene.level_3d = Some(Level3d::default()))
                    .map_err(|error| message!(LevelEditFailed, error))?;
            }
            return Ok(());
        };
        if let Some((role, name, model, info)) = imported {
            let position = [0.0, level.terrain.elevation - info.bounds[0].y, 0.0];
            match role {
                ImportRole::Prop => {
                    let mut object = Object3d {
                        name,
                        model: Some(model.clone()),
                        ..Object3d::default()
                    };
                    object.transform.position = position;
                    self.selected = Some(level.objects.len());
                    level.objects.push(object);
                }
                ImportRole::Character => {
                    if let Some(character) = &mut level.character {
                        character.model = model.clone();
                        character.animations.clear();
                    } else {
                        let mut character = Character3d::new(model.clone());
                        character.transform.position = position;
                        level.character = Some(character);
                    }
                    self.character = CharacterPreviewUi::default();
                }
            }
            sync_models(&mut self.models, &mut self.asset_root, &root, level);
            self.models.insert(model, Ok(info));
        } else {
            sync_models(&mut self.models, &mut self.asset_root, &root, level);
        }

        let error = level.validate().err();
        let changed = Some(&*level) != self.original.as_ref();
        let mut remove_level = false;
        let mut apply = false;
        let mut discard = false;
        ui.horizontal_wrapped(|ui| {
            apply = ui
                .add_enabled(changed && error.is_none(), Button::new(t(TextKey::Apply)))
                .clicked();
            discard = ui
                .add_enabled(changed, Button::new(t(TextKey::Cancel)))
                .clicked();
            remove_level = ui
                .button(t(TextKey::LevelDisable))
                .on_hover_text(t(TextKey::LevelDisableHelp))
                .clicked();
        });
        if remove_level {
            doc.edit_world(|scene| scene.level_3d = None)
                .map_err(|error| message!(LevelEditFailed, error))?;
            return Ok(());
        }
        if discard {
            self.draft.clone_from(&self.original);
            self.selected = None;
            return Ok(());
        }
        if apply {
            let next = level.clone();
            doc.edit_world(|scene| scene.level_3d = Some(next.clone()))
                .map_err(|error| message!(LevelEditFailed, error))?;
            self.original = Some(next);
        }
        if let Some(error) = error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("{}: {error}", t(TextKey::LevelInvalid)),
            );
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (role, label) in [
                (ImportRole::Prop, TextKey::ModelImportProp),
                (ImportRole::Character, TextKey::ModelImportCharacter),
            ] {
                if ui
                    .add_enabled(self.picker.is_none(), Button::new(t(label)))
                    .clicked()
                {
                    self.picker = path_picker::spawn_open_file(
                        ui.ctx(),
                        t(label),
                        ModelFormat3d::EXTENSIONS,
                        &root,
                    )
                    .map(|receiver| (role, receiver));
                }
            }
        });
        ui.weak(t(TextKey::ModelImportHelp));
        egui::CollapsingHeader::new(t(TextKey::LevelObjects))
            .default_open(true)
            .show(ui, |ui| {
                objects(ui, level, &mut self.selected, locale);
                if let Some(model) = self
                    .selected
                    .and_then(|index| level.objects.get(index))
                    .and_then(|object| object.model.as_ref())
                {
                    if let Some(Err(error)) = self.models.get(model) {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            message!(ModelImportFailed, error).render(locale),
                        );
                    }
                }
            });
        ui.separator();
        self.preview_request = self.character.show(
            ui,
            &mut level.character,
            CharacterPreviewContext {
                root: &root,
                models: &self.models,
                locale,
                texture: self.texture,
            },
        );
        ui.separator();
        if level.validate().is_ok() {
            self.preview
                .show(ui, level, &mut self.selected, locale, 230.0, &self.models);
        }
        ui.separator();
        ui.collapsing(t(TextKey::LevelTerrain), |ui| {
            let terrain = &mut level.terrain;
            numbers(
                ui,
                t(TextKey::Size),
                &mut terrain.size,
                ["X", "Z"],
                0.05,
                0.01..=f32::MAX,
            );
            number(
                ui,
                t(TextKey::LevelElevation),
                &mut terrain.elevation,
                0.05,
                f32::MIN..=f32::MAX,
            );
            ui.checkbox(&mut terrain.show_grid, t(TextKey::ToggleGrid));
            if terrain.show_grid {
                number(
                    ui,
                    t(TextKey::LevelGridSpacing),
                    &mut terrain.grid_spacing,
                    0.05,
                    0.01..=f32::MAX,
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(t(TextKey::LevelGridColor));
                    edit_srgba(ui, &mut terrain.grid_color);
                });
            }
            material(ui, &mut terrain.material, locale);
        });
        ui.collapsing(t(TextKey::LevelLighting), |ui| lighting(ui, level, locale));
        ui.collapsing(t(TextKey::LevelCamera), |ui| {
            camera(ui, &mut level.camera, locale)
        });
        Ok(())
    }

    pub(crate) fn viewport(&mut self, ui: &mut Ui, level: &Level3d, root: &Path, locale: Locale) {
        let height = (ui.available_height() - 48.0).max(32.0);
        let visible = if self.original.as_ref() == Some(level) {
            self.draft
                .as_ref()
                .filter(|draft| draft.validate().is_ok())
                .unwrap_or(level)
        } else {
            level
        };
        sync_models(&mut self.models, &mut self.asset_root, root, visible);
        self.preview.show(
            ui,
            visible,
            &mut self.selected,
            locale,
            height,
            &self.models,
        );
    }
}

fn sync_models(cache: &mut ModelCache, current: &mut PathBuf, root: &Path, level: &Level3d) {
    if current != root {
        cache.clear();
        *current = root.to_owned();
    }
    for model in level.models() {
        if !cache.contains_key(model) {
            cache.insert(model.clone(), model.inspect(root));
        }
    }
}

fn poll_import(picker: &mut ModelPicker, root: &Path) -> Result<Option<ImportedModel>, UiMessage> {
    let Some((role, receiver)) = picker else {
        return Ok(None);
    };
    let result = match receiver.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return Ok(None),
        Err(TryRecvError::Disconnected) => None,
    };
    let role = *role;
    *picker = None;
    let Some(source) = result else {
        return Ok(None);
    };
    let (asset, info) =
        import_model(root, &source).map_err(|error| message!(ModelImportFailed, error))?;
    let name = source
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    Ok(Some((role, name, asset, info)))
}

struct CharacterPreviewContext<'a> {
    root: &'a Path,
    models: &'a ModelCache,
    locale: Locale,
    texture: Option<egui::TextureId>,
}

struct CharacterPreviewUi {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    action: Option<CharacterAction3d>,
    revision: u64,
}

impl Default for CharacterPreviewUi {
    fn default() -> Self {
        Self {
            yaw: 0.35,
            pitch: -0.15,
            zoom: 0.0,
            action: None,
            revision: 0,
        }
    }
}

impl CharacterPreviewUi {
    fn show(
        &mut self,
        ui: &mut Ui,
        character: &mut Option<Character3d>,
        context: CharacterPreviewContext<'_>,
    ) -> Option<PreviewRequest> {
        let t = |key| tr(context.locale, key);
        let mut remove = false;
        let request = egui::CollapsingHeader::new(t(TextKey::Character3d))
            .default_open(true)
            .show(ui, |ui| {
                let Some(character) = character else {
                    ui.weak(t(TextKey::Character3dEmpty));
                    return None;
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(&character.model.path);
                    remove = ui.small_button(t(TextKey::Delete)).clicked();
                });
                transform(ui, &mut character.transform, context.locale);
                number(
                    ui,
                    t(TextKey::CharacterMoveSpeed),
                    &mut character.movement_speed,
                    0.1,
                    0.0..=1000.0,
                );
                let info = match context.models.get(&character.model)? {
                    Ok(info) => info,
                    Err(error) => {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            message!(ModelImportFailed, error).render(context.locale),
                        );
                        return None;
                    }
                };
                self.viewport(ui, &context);
                if info.clips.is_empty() {
                    ui.weak(t(if character.model.format() == Ok(ModelFormat3d::Obj) {
                        TextKey::CharacterObjStatic
                    } else {
                        TextKey::CharacterNoClips
                    }));
                }
                if !info.clips.is_empty() || !character.animations.is_empty() {
                    self.animations(ui, character, info, context.locale);
                }
                Some(PreviewRequest {
                    asset_root: context.root.to_path_buf(),
                    model: character.model.clone(),
                    transform: character.transform.clone(),
                    bounds: info.bounds,
                    yaw: self.yaw,
                    pitch: self.pitch,
                    zoom: self.zoom,
                    playback: self
                        .action
                        .and_then(|action| character.animations.get(&action).copied())
                        .filter(|setting| info.clips.contains_key(&setting.clip)),
                    playback_revision: self.revision,
                })
            })
            .body_returned
            .flatten();
        if remove {
            *character = None;
            *self = Self::default();
            None
        } else {
            request
        }
    }

    fn viewport(&mut self, ui: &mut Ui, context: &CharacterPreviewContext<'_>) {
        let t = |key| tr(context.locale, key);
        ui.horizontal_wrapped(|ui| {
            if ui.small_button(t(TextKey::ResetView)).clicked() {
                let default = Self::default();
                (self.yaw, self.pitch, self.zoom) = (default.yaw, default.pitch, default.zoom);
            }
            ui.weak(t(TextKey::CharacterPreviewHelp));
        });
        let Some(texture) = context.texture else {
            return;
        };
        let width = ui.available_width().clamp(32.0, 512.0);
        let response = ui.add(
            egui::Image::new((texture, Vec2::new(width, width / ASPECT))).sense(Sense::drag()),
        );
        if response.dragged_by(egui::PointerButton::Primary) {
            let delta = response.drag_delta();
            self.yaw -= delta.x * 0.01;
            self.pitch = (self.pitch - delta.y * 0.01).clamp(-1.5, 1.5);
        }
        if response.hovered() {
            let scroll = ui.input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta.y));
            self.zoom = (self.zoom - scroll * 0.006).clamp(-1.5, 1.5);
        }
    }

    fn animations(
        &mut self,
        ui: &mut Ui,
        character: &mut Character3d,
        info: &ModelInfo3d,
        locale: Locale,
    ) {
        let t = |key| tr(locale, key);
        ui.label(t(TextKey::CharacterActionClips));
        for action in CharacterAction3d::ALL {
            let label = match action {
                CharacterAction3d::Idle => TextKey::AnimCondOnIdle,
                CharacterAction3d::Walk => TextKey::CharacterWalk,
                CharacterAction3d::Attack => TextKey::AnimCondOnAttack,
                CharacterAction3d::Interact => TextKey::AnimCondOnInteract,
            };
            ui.push_id(action as u8, |ui| {
                ui.label(t(label));
                let previous = character
                    .animations
                    .get(&action)
                    .map(|setting| setting.clip);
                let mut selected = previous;
                ui.horizontal_wrapped(|ui| {
                    ComboBox::from_id_salt("clip")
                        .selected_text(selected.map_or_else(
                            || t(TextKey::CharacterNoClip).to_owned(),
                            |index| clip_label(info, index, locale),
                        ))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut selected, None, t(TextKey::CharacterNoClip));
                            for &index in info.clips.keys() {
                                ui.selectable_value(
                                    &mut selected,
                                    Some(index),
                                    clip_label(info, index, locale),
                                );
                            }
                        });
                    if selected != previous {
                        if let Some(clip) = selected {
                            character
                                .animations
                                .entry(action)
                                .and_modify(|setting| setting.clip = clip)
                                .or_insert(ActionAnimation3d {
                                    clip,
                                    repeat: action.repeats_by_default(),
                                    speed: 1.0,
                                });
                        } else {
                            character.animations.remove(&action);
                        }
                    }
                    if let Some(setting) = character
                        .animations
                        .get_mut(&action)
                        .filter(|setting| info.clips.contains_key(&setting.clip))
                    {
                        if ui.small_button(t(TextKey::AnimTriggerClip)).clicked() {
                            self.action = Some(action);
                            self.revision = self.revision.wrapping_add(1);
                        }
                        if self.action == Some(action)
                            && ui.small_button(t(TextKey::Stop)).clicked()
                        {
                            self.action = None;
                        }
                        ui.checkbox(&mut setting.repeat, t(TextKey::Looping));
                        number(
                            ui,
                            t(TextKey::CharacterClipSpeed),
                            &mut setting.speed,
                            0.05,
                            0.05..=10.0,
                        );
                    }
                });
            });
        }
    }
}

fn clip_label(info: &ModelInfo3d, index: usize, locale: Locale) -> String {
    let number = index.saturating_add(1);
    match info.clips.get(&index) {
        Some(Some(name)) => format!("{number} · {name}"),
        Some(None) => message!(CharacterUnnamedClip, number).render(locale),
        None => message!(CharacterMissingClip, number).render(locale),
    }
}

fn lighting(ui: &mut Ui, level: &mut Level3d, locale: Locale) {
    let t = |key| tr(locale, key);
    let light = &mut level.lighting;
    let old = light.preset;
    let preset = choice(
        ui,
        "lighting",
        old,
        &[
            (SkyPreset3d::Day, TextKey::SkyDay),
            (SkyPreset3d::Sunset, TextKey::SkySunset),
            (SkyPreset3d::Night, TextKey::SkyNight),
            (SkyPreset3d::Overcast, TextKey::SkyOvercast),
            (SkyPreset3d::Custom, TextKey::SkyCustom),
        ],
        locale,
    );
    if preset != old {
        if preset != SkyPreset3d::Custom {
            *light = preset.settings();
        } else {
            light.preset = preset;
        }
    }

    let before = light.clone();
    rgb(ui, t(TextKey::SkyColor), &mut light.sky_color);
    let direction = Vec3::from_array(light.sun_direction).normalize_or_zero();
    let mut angles = [
        direction.x.atan2(direction.z).to_degrees(),
        (-direction.y).asin().to_degrees(),
    ];
    if numbers(
        ui,
        t(TextKey::SunAngle),
        &mut angles,
        [t(TextKey::SunAzimuth), t(TextKey::SunAltitude)],
        0.5,
        -360.0..=360.0,
    ) {
        let [azimuth, altitude] = angles.map(f32::to_radians);
        let (sin, cos) = altitude.sin_cos();
        light.sun_direction = [azimuth.sin() * cos, -sin, azimuth.cos() * cos];
    }
    rgb(ui, t(TextKey::SunColor), &mut light.sun_color);
    number(
        ui,
        t(TextKey::SunIntensity),
        &mut light.sun_intensity,
        50.0,
        0.0..=f32::MAX,
    );
    rgb(ui, t(TextKey::AmbientColor), &mut light.ambient_color);
    number(
        ui,
        t(TextKey::AmbientIntensity),
        &mut light.ambient_brightness,
        0.5,
        0.0..=f32::MAX,
    );
    ui.checkbox(&mut light.fog.enabled, t(TextKey::LevelFog));
    if light.fog.enabled {
        rgb(ui, t(TextKey::LevelFogColor), &mut light.fog.color);
        let mut start = light.fog.start;
        if number(ui, t(TextKey::FogStart), &mut start, 0.1, 0.0..=1.0e8) {
            light.fog.start = start;
            light.fog.end = light.fog.end.max(start + (start * 1.0e-6).max(0.01));
        }
        let mut end = light.fog.end;
        let start = light.fog.start;
        if number(ui, t(TextKey::FogEnd), &mut end, 0.1, 0.01..=1.0e8) {
            light.fog.end = end.max(start + (start * 1.0e-6).max(0.01));
        }
    }
    if *light != before {
        light.preset = SkyPreset3d::Custom;
    }
}

fn camera(ui: &mut Ui, camera: &mut Camera3dConfig, locale: Locale) {
    let t = |key| tr(locale, key);
    let preset = choice(
        ui,
        "camera",
        camera.preset,
        &[
            (Camera3dPreset::Perspective, TextKey::CameraPerspective),
            (Camera3dPreset::Isometric, TextKey::CameraIsometric),
            (Camera3dPreset::ThirdPerson, TextKey::CameraThirdPerson),
            (Camera3dPreset::TopDown, TextKey::CameraTopDown),
        ],
        locale,
    );
    if preset != camera.preset {
        *camera = preset.settings();
    }
    vector(
        ui,
        t(TextKey::Position),
        &mut camera.position,
        f32::MIN..=f32::MAX,
    );
    vector(
        ui,
        t(TextKey::CameraLookAt),
        &mut camera.look_at,
        f32::MIN..=f32::MAX,
    );
    number(
        ui,
        t(TextKey::CameraFov),
        &mut camera.fov_degrees,
        0.1,
        1.0..=179.0,
    );
}

fn objects(ui: &mut Ui, level: &mut Level3d, selected: &mut Option<usize>, locale: Locale) {
    let t = |key| tr(locale, key);
    ui.horizontal_wrapped(|ui| {
        ui.menu_button(t(TextKey::LevelAddObject), |ui| {
            for (shape, label) in SHAPES {
                if ui.button(t(label)).clicked() {
                    let mut object = Object3d {
                        shape,
                        name: t(label).into(),
                        ..Object3d::default()
                    };
                    let height = if shape == Shape3d::Plane { 0.01 } else { 0.5 };
                    object.transform.position[1] = level.terrain.elevation + height;
                    *selected = Some(level.objects.len());
                    level.objects.push(object);
                    ui.close();
                }
            }
        });
        if let Some(index) = selected.filter(|index| *index < level.objects.len()) {
            if ui.button(t(TextKey::Duplicate)).clicked() {
                let mut copy = level.objects[index].clone();
                copy.transform.position[0] += 1.0;
                *selected = Some(level.objects.len());
                level.objects.push(copy);
            } else if ui.button(t(TextKey::Delete)).clicked() {
                level.objects.remove(index);
                *selected = None;
            }
        }
    });

    ComboBox::from_id_salt("level_objects")
        .selected_text(
            selected
                .and_then(|index| level.objects.get(index))
                .map_or(t(TextKey::LevelSelectObject), |object| object.name.as_str()),
        )
        .show_ui(ui, |ui| {
            for (index, object) in level.objects.iter().enumerate() {
                let label = format!("{} · {}", index + 1, object.name);
                ui.selectable_value(selected, Some(index), label);
            }
        });
    let Some(object) = selected.and_then(|index| level.objects.get_mut(index)) else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(t(TextKey::Name));
        ui.text_edit_singleline(&mut object.name);
    });
    if let Some(model) = &object.model {
        ui.label(&model.path);
    } else {
        object.shape = choice(ui, "shape", object.shape, &SHAPES, locale);
    }
    transform(ui, &mut object.transform, locale);
    ui.checkbox(&mut object.collidable, t(TextKey::LevelCollision));
    if !object
        .model
        .as_ref()
        .is_some_and(|model| model.format().is_ok_and(ModelFormat3d::supports_animation))
    {
        material(ui, &mut object.material, locale);
    }
}

fn transform(ui: &mut Ui, transform: &mut Transform3d, locale: Locale) {
    let t = |key| tr(locale, key);
    vector(
        ui,
        t(TextKey::Position),
        &mut transform.position,
        f32::MIN..=f32::MAX,
    );
    vector(
        ui,
        t(TextKey::Rotation),
        &mut transform.rotation_degrees,
        f32::MIN..=f32::MAX,
    );
    vector(ui, t(TextKey::Scale), &mut transform.scale, 0.01..=f32::MAX);
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    mut value: T,
    options: &[(T, TextKey)],
    locale: Locale,
) -> T {
    let key = options.iter().find(|(item, _)| *item == value).unwrap().1;
    ComboBox::from_id_salt(id)
        .selected_text(tr(locale, key))
        .show_ui(ui, |ui| {
            for &(item, key) in options {
                ui.selectable_value(&mut value, item, tr(locale, key));
            }
        });
    value
}

fn vector(ui: &mut Ui, label: &str, values: &mut [f32; 3], range: std::ops::RangeInclusive<f32>) {
    numbers(ui, label, values, ["X", "Y", "Z"], 0.05, range);
}

fn numbers<const N: usize>(
    ui: &mut Ui,
    label: &str,
    values: &mut [f32; N],
    axes: [&str; N],
    speed: f64,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        let mut changed = false;
        for (value, axis) in values.iter_mut().zip(axes) {
            ui.label(axis);
            changed |= ui
                .add(
                    DragValue::new(value)
                        .speed(speed)
                        .range(range.clone())
                        .clamp_existing_to_range(false),
                )
                .changed();
        }
        changed
    })
    .inner
}

fn number(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    speed: f64,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        ui.add(
            DragValue::new(value)
                .speed(speed)
                .range(range)
                .clamp_existing_to_range(false),
        )
        .changed()
    })
    .inner
}

fn rgb(ui: &mut Ui, label: &str, value: &mut [f32; 3]) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        let mut linear = value.map(linear_from_gamma);
        if ui.color_edit_button_rgb(&mut linear).changed() {
            *value = linear.map(gamma_from_linear);
        }
    });
}

fn edit_srgba(ui: &mut Ui, value: &mut [f32; 4]) {
    let [r, g, b, a] = *value;
    let [r, g, b] = [r, g, b].map(linear_from_gamma);
    let mut linear = [r, g, b, a];
    if ui
        .color_edit_button_rgba_unmultiplied(&mut linear)
        .changed()
    {
        let [r, g, b, a] = linear;
        let [r, g, b] = [r, g, b].map(gamma_from_linear);
        *value = [r, g, b, a];
    }
}

fn material(ui: &mut Ui, material: &mut Material3d, locale: Locale) {
    let t = |key| tr(locale, key);
    ui.horizontal_wrapped(|ui| {
        ui.label(t(TextKey::LevelColor));
        edit_srgba(ui, &mut material.color);
    });
    number(
        ui,
        t(TextKey::LevelMetallic),
        &mut material.metallic,
        0.01,
        0.0..=1.0,
    );
    number(
        ui,
        t(TextKey::LevelRoughness),
        &mut material.roughness,
        0.01,
        0.0..=1.0,
    );
    rgb(ui, t(TextKey::LevelEmissive), &mut material.emissive);
}

#[derive(Default)]
struct Preview {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: Vec3,
}

impl Preview {
    fn show(
        &mut self,
        ui: &mut Ui,
        level: &Level3d,
        selected: &mut Option<usize>,
        locale: Locale,
        height: f32,
        models: &ModelCache,
    ) {
        let t = |key| tr(locale, key);
        ui.horizontal_wrapped(|ui| {
            if ui.button(t(TextKey::ResetView)).clicked() {
                *self = Self::default();
            }
            ui.weak(t(TextKey::LevelPreviewHelp));
        });
        let (response, painter) = ui.allocate_painter(
            Vec2::new(ui.available_width().max(32.0), height),
            Sense::click_and_drag(),
        );
        let rect = response.rect;
        painter.rect_filled(rect, 4.0, color(level.lighting.sky_color, 1.0));
        let mut view = View::new(&level.camera, self, rect);
        if response.dragged_by(egui::PointerButton::Primary) {
            let delta = response.drag_delta();
            self.yaw -= delta.x * 0.01;
            let offset =
                Vec3::from_array(level.camera.position) - Vec3::from_array(level.camera.look_at);
            let elevation = offset.y.atan2(offset.x.hypot(offset.z));
            let limit = std::f32::consts::FRAC_PI_2;
            self.pitch = (self.pitch + delta.y * 0.01).clamp(-limit - elevation, limit - elevation);
        }
        if response.dragged_by(egui::PointerButton::Secondary) {
            let delta = response.drag_delta();
            let speed = if view.orthographic {
                1.0
            } else {
                view.distance
            } / view.focal;
            self.pan += (view.right * -delta.x + view.up * delta.y) * speed;
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            self.zoom = (self.zoom - scroll * 0.006).clamp(-3.0, 3.0);
        }
        view = View::new(&level.camera, self, rect);
        let mut faces = Vec::new();
        terrain_faces(level, &view, &mut faces);
        for (index, object) in level.objects.iter().enumerate() {
            if let Some(model) = &object.model {
                if let Some(Ok(info)) = models.get(model) {
                    faces.extend(model_faces(
                        info,
                        &object.transform,
                        &view,
                        level,
                        Some(index),
                        (model.format() == Ok(ModelFormat3d::Obj)).then_some(&object.material),
                    ));
                }
                continue;
            }
            let [x, y, z] = object.transform.rotation_degrees.map(f32::to_radians);
            let rotation = Quat::from_euler(EulerRot::XYZ, x, y, z);
            let scale = Vec3::from_array(object.transform.scale);
            let position = Vec3::from_array(object.transform.position);
            for mut face in primitive(object.shape) {
                face.iter_mut()
                    .for_each(|vertex| *vertex = rotation * (*vertex * scale) + position);
                if let Some(face) = project_face(&view, &face, &object.material, level, Some(index))
                {
                    faces.push(face);
                }
            }
        }
        if let Some(character) = &level.character {
            if let Some(Ok(info)) = models.get(&character.model) {
                faces.extend(model_faces(
                    info,
                    &character.transform,
                    &view,
                    level,
                    None,
                    None,
                ));
            }
        }
        faces.sort_by(|a, b| b.depth.total_cmp(&a.depth));
        if response.clicked() {
            if let Some(point) = response.interact_pointer_pos() {
                *selected = faces
                    .iter()
                    .rev()
                    .find(|face| face.contains(point))
                    .and_then(|face| face.object);
            }
        }
        for face in faces {
            if face.points.len() == 2 {
                painter.line_segment(
                    [face.points[0], face.points[1]],
                    Stroke::new(1.0_f32, face.color),
                );
                continue;
            }
            let stroke = if face.object.is_some() && face.object == *selected {
                Stroke::new(1.0_f32, Color32::GOLD)
            } else {
                Stroke::NONE
            };
            painter.add(Shape::convex_polygon(face.points, face.color, stroke));
        }
    }
}

fn model_faces<'a>(
    info: &'a ModelInfo3d,
    config: &Transform3d,
    view: &'a View,
    level: &'a Level3d,
    index: Option<usize>,
    material: Option<&'a Material3d>,
) -> impl Iterator<Item = Face> + 'a {
    let transform = model_transform(config);
    info.triangles.iter().filter_map(move |triangle| {
        let vertices = triangle
            .vertices
            .map(|point| transform.transform_point(point));
        let tint = Material3d {
            color: [
                gamma_from_linear(triangle.color[0]),
                gamma_from_linear(triangle.color[1]),
                gamma_from_linear(triangle.color[2]),
                triangle.color[3],
            ],
            ..Material3d::default()
        };
        project_face(view, &vertices, material.unwrap_or(&tint), level, index)
    })
}

struct View {
    origin: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    focal: f32,
    distance: f32,
    orthographic: bool,
    rect: Rect,
}

const NEAR: f32 = 0.05;

impl View {
    fn new(camera: &Camera3dConfig, preview: &Preview, rect: Rect) -> Self {
        let target = Vec3::from_array(camera.look_at) + preview.pan;
        let offset = Vec3::from_array(camera.position) - Vec3::from_array(camera.look_at);
        let orthographic = matches!(
            camera.preset,
            Camera3dPreset::Isometric | Camera3dPreset::TopDown
        );
        let zoom = preview.zoom.exp();
        let distance = if orthographic {
            offset.length()
        } else {
            offset.length() * zoom
        };
        let elevation = offset.y.atan2(offset.x.hypot(offset.z));
        let (sin_yaw, cos_yaw) = (offset.x.atan2(offset.z) + preview.yaw).sin_cos();
        let (sin_pitch, cos_pitch) = (elevation + preview.pitch).sin_cos();
        let direction = Vec3::new(sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch);
        let forward = -direction;
        let mut right = Vec3::new(cos_yaw, 0.0, -sin_yaw);
        if offset.y > 0.0 && offset.x == 0.0 && offset.z == 0.0 {
            right = -right;
        }
        let up = right.cross(forward);
        let mut focal = rect.height() * 0.5 / (camera.fov_degrees.to_radians() * 0.5).tan();
        if orthographic {
            focal /= distance * zoom;
        }
        Self {
            origin: target + direction * distance,
            forward,
            right,
            up,
            focal,
            distance,
            orthographic,
            rect,
        }
    }

    fn local(&self, point: Vec3) -> Vec3 {
        let offset = point - self.origin;
        Vec3::new(
            offset.dot(self.right),
            offset.dot(self.up),
            offset.dot(self.forward),
        )
    }

    fn project(&self, point: Vec3) -> Pos2 {
        let scale = if self.orthographic {
            self.focal
        } else {
            self.focal / point.z.max(NEAR)
        };
        self.rect.center() + Vec2::new(point.x, -point.y) * scale
    }
}

struct Face {
    points: Vec<Pos2>,
    depth: f32,
    color: Color32,
    object: Option<usize>,
}

impl Face {
    fn contains(&self, point: Pos2) -> bool {
        if self.points.len() < 3 {
            return false;
        }
        let sides = self
            .points
            .iter()
            .zip(self.points.iter().cycle().skip(1))
            .map(|(start, end)| {
                (end.x - start.x) * (point.y - start.y) - (end.y - start.y) * (point.x - start.x)
            });
        let (mut positive, mut negative) = (false, false);
        for side in sides {
            positive |= side > 0.0;
            negative |= side < 0.0;
            if positive && negative {
                return false;
            }
        }
        positive || negative
    }
}

fn clip_near(vertices: &[Vec3]) -> Vec<Vec3> {
    let mut clipped = Vec::with_capacity(vertices.len() + 2);
    let mut previous = vertices[vertices.len() - 1];
    for &next in vertices {
        if (previous.z >= NEAR) != (next.z >= NEAR) {
            clipped.push(previous.lerp(next, (NEAR - previous.z) / (next.z - previous.z)));
        }
        if next.z >= NEAR {
            clipped.push(next);
        }
        previous = next;
    }
    clipped
}

fn project_face(
    view: &View,
    vertices: &[Vec3],
    mat: &Material3d,
    level: &Level3d,
    object: Option<usize>,
) -> Option<Face> {
    let n = (vertices[1] - vertices[0])
        .cross(vertices[2] - vertices[0])
        .normalize_or_zero();
    let to_camera = if view.orthographic {
        -view.forward
    } else {
        (view.origin - vertices[0]).normalize_or_zero()
    };
    if n.dot(to_camera) < 0.0 && object.is_some() {
        return None;
    }
    let local: Vec<_> = vertices.iter().map(|&vertex| view.local(vertex)).collect();
    let clipped = clip_near(&local);
    if clipped.len() < 3 {
        return None;
    }
    let depth = local.iter().map(|point| point.z).sum::<f32>() / local.len() as f32;
    let points: Vec<_> = clipped.iter().map(|&point| view.project(point)).collect();
    if points.iter().any(|point| !point.is_finite()) {
        return None;
    }
    let light = &level.lighting;
    let sun = -Vec3::from_array(light.sun_direction).normalize_or_zero();
    let direct = n.dot(sun).max(0.0) * (light.sun_intensity / 14_000.0).min(2.0);
    let ambient = 0.25 + (light.ambient_brightness / 400.0).min(0.75);
    let specular = n
        .dot((sun + to_camera).normalize_or_zero())
        .max(0.0)
        .powf(4.0 + 48.0 * (1.0 - mat.roughness))
        * (1.0 - mat.roughness)
        * (0.15 + 0.35 * mat.metallic)
        * direct;
    let fog = &light.fog;
    let fog_factor = if fog.enabled {
        ((depth - fog.start) / (fog.end - fog.start)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let linear_rgb = std::array::from_fn(|i| {
        let sun_color = linear_from_gamma(light.sun_color[i]);
        let shade = linear_from_gamma(mat.color[i])
            * (ambient * linear_from_gamma(light.ambient_color[i]) + 0.65 * direct * sun_color)
            + linear_from_gamma(mat.emissive[i])
            + specular * sun_color;
        shade.clamp(0.0, 1.0) * (1.0 - fog_factor) + linear_from_gamma(fog.color[i]) * fog_factor
    });
    Some(Face {
        points,
        depth,
        color: linear_color(linear_rgb, mat.color[3]),
        object,
    })
}

fn color(rgb: [f32; 3], alpha: f32) -> Color32 {
    linear_color(rgb.map(linear_from_gamma), alpha)
}

fn linear_color(rgb: [f32; 3], alpha: f32) -> Color32 {
    egui::Rgba::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], alpha).into()
}

fn terrain_faces(level: &Level3d, view: &View, faces: &mut Vec<Face>) {
    let terrain = &level.terrain;
    let [width, depth] = terrain.size;
    let y = terrain.elevation;
    // Tiling keeps the distance fog gradient across the ground.
    let divisions = 16;
    for row in 0..divisions {
        for col in 0..divisions {
            let coord = |i| (i as f32 / divisions as f32) - 0.5;
            let quad = [
                Vec3::new(coord(col) * width, y, coord(row) * depth),
                Vec3::new(coord(col) * width, y, coord(row + 1) * depth),
                Vec3::new(coord(col + 1) * width, y, coord(row + 1) * depth),
                Vec3::new(coord(col + 1) * width, y, coord(row) * depth),
            ];
            if let Some(mut face) = project_face(view, &quad, &terrain.material, level, None) {
                // Ground and its grid are drawn before props in this layout preview.
                face.depth = f32::INFINITY;
                faces.push(face);
            }
        }
    }
    if !terrain.show_grid {
        return;
    }
    let [r, g, b, a] = terrain.grid_color;
    let line_color = color([r, g, b], a);
    for (spread, length, swap) in [(width, depth, false), (depth, width, true)] {
        let half_count = (spread * 0.5 / terrain.grid_spacing).floor();
        let stride = (half_count / 128.0).ceil().max(1.0);
        let count = (half_count / stride) as i32;
        for i in -count..=count {
            let offset = i as f32 * stride * terrain.grid_spacing;
            let p = |edge| {
                if swap {
                    Vec3::new(edge, y, offset)
                } else {
                    Vec3::new(offset, y, edge)
                }
            };
            let [mut a, mut b] = [view.local(p(-length * 0.5)), view.local(p(length * 0.5))];
            if a.z < NEAR && b.z < NEAR {
                continue;
            }
            if a.z < NEAR {
                a = a.lerp(b, (NEAR - a.z) / (b.z - a.z));
            } else if b.z < NEAR {
                b = b.lerp(a, (NEAR - b.z) / (a.z - b.z));
            }
            let points = vec![view.project(a), view.project(b)];
            if points.iter().all(|point| point.is_finite()) {
                faces.push(Face {
                    points,
                    depth: f32::MAX,
                    color: line_color,
                    object: None,
                });
            }
        }
    }
}

fn primitive(shape: Shape3d) -> Vec<Vec<Vec3>> {
    let point = Vec3::new;
    let bottom = [
        point(-0.5, -0.5, -0.5),
        point(0.5, -0.5, -0.5),
        point(0.5, -0.5, 0.5),
        point(-0.5, -0.5, 0.5),
    ];
    let top = bottom.map(|vertex| vertex + Vec3::Y);
    match shape {
        Shape3d::Cube => ring_faces(&[bottom.to_vec(), top.to_vec()], true),
        Shape3d::Plane => vec![bottom
            .into_iter()
            .rev()
            .map(|v| v + Vec3::Y * 0.5)
            .collect()],
        Shape3d::Prism => {
            let a = point(-0.5, -0.5, -0.5);
            let b = point(0.5, -0.5, -0.5);
            let c = point(0.0, 0.5, -0.5);
            let [d, e, f] = [a, b, c].map(|v| v + Vec3::Z);
            vec![
                vec![c, b, a],
                vec![d, e, f],
                vec![a, b, e, d],
                vec![b, c, f, e],
                vec![c, a, d, f],
            ]
        }
        Shape3d::Cylinder => ring_faces(&[ring(-0.5, 0.5), ring(0.5, 0.5)], true),
        Shape3d::Sphere | Shape3d::Capsule => {
            let radius = if shape == Shape3d::Sphere { 0.5 } else { 0.25 };
            let cylinder = if shape == Shape3d::Sphere { 0.0 } else { 0.25 };
            let rings: Vec<_> = (0..=8)
                .flat_map(|i| {
                    let angle = (i as f32 / 8.0 - 0.5) * std::f32::consts::PI;
                    let y = angle.sin() * radius;
                    let r = (angle.cos() * radius).max(0.0001);
                    if i == 4 && cylinder != 0.0 {
                        vec![ring(-cylinder, r), ring(cylinder, r)]
                    } else {
                        vec![ring(y + angle.signum() * cylinder, r)]
                    }
                })
                .collect();
            ring_faces(&rings, true)
        }
    }
}

fn ring(height: f32, radius: f32) -> Vec<Vec3> {
    (0..16)
        .map(|i| {
            let (sin, cos) = (i as f32 * std::f32::consts::TAU / 16.0).sin_cos();
            Vec3::new(radius * cos, height, radius * sin)
        })
        .collect()
}

fn ring_faces(rings: &[Vec<Vec3>], caps: bool) -> Vec<Vec<Vec3>> {
    let mut faces = Vec::new();
    for pair in rings.windows(2) {
        let [bottom, top] = [&pair[0], &pair[1]];
        for i in 0..bottom.len() {
            let j = (i + 1) % bottom.len();
            faces.push(vec![bottom[i], top[i], top[j], bottom[j]]);
        }
    }
    if caps {
        faces.push(rings[0].clone());
        faces.push(rings[rings.len() - 1].iter().copied().rev().collect());
    }
    faces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_down_orbit_preserves_screen_orientation_at_the_pole() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0));
        let camera = Camera3dPreset::TopDown.settings();
        let initial = View::new(&camera, &Preview::default(), rect);
        for pitch in [-0.01, -0.05, -0.1] {
            let dragged = View::new(
                &camera,
                &Preview {
                    pitch,
                    ..Default::default()
                },
                rect,
            );
            assert!(initial.up.dot(dragged.up) > 0.99);
            assert!(initial.right.dot(dragged.right) > 0.99);
        }
    }

    #[test]
    fn orthographic_zoom_magnifies_without_moving_the_near_plane() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0));
        for preset in [Camera3dPreset::Isometric, Camera3dPreset::TopDown] {
            let camera = preset.settings();
            let normal = View::new(&camera, &Preview::default(), rect);
            let zoomed = View::new(
                &camera,
                &Preview {
                    zoom: -3.0,
                    ..Default::default()
                },
                rect,
            );
            let centered_prop_surface = Vec3::from_array(camera.look_at) - normal.forward * 2.0;
            assert!(zoomed.local(centered_prop_surface).z > NEAR);
            assert_eq!(zoomed.origin, normal.origin);
            assert!(zoomed.focal > normal.focal);
        }
    }

    #[test]
    fn preview_interprets_model_colors_as_srgb() {
        assert_eq!(
            color([128.0 / 255.0; 3], 1.0),
            Color32::from_rgb(128, 128, 128)
        );
        assert_eq!(
            color([1.0, 0.0, 0.0], 0.5),
            Color32::from_rgba_unmultiplied(255, 0, 0, 128)
        );
    }

    #[test]
    fn unapplied_level_changes_are_distinct_from_saved_scene_data() {
        let mut scene = nova_core::Scene::new("test");
        let level = Level3d::default();
        scene.level_3d = Some(level.clone());
        let doc = Document::new(scene, None);
        let mut panel = Level3dPanel {
            original: Some(level.clone()),
            draft: Some(level),
            ..Default::default()
        };
        assert!(!panel.has_unapplied_draft(&doc));
        panel.draft.as_mut().unwrap().terrain.elevation = 1.0;
        assert!(panel.has_unapplied_draft(&doc));
        assert!(!doc.dirty());
    }

    #[test]
    fn camera_presets_project_their_target_to_the_center() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0));
        for preset in [
            Camera3dPreset::Perspective,
            Camera3dPreset::Isometric,
            Camera3dPreset::ThirdPerson,
            Camera3dPreset::TopDown,
        ] {
            let camera = preset.settings();
            let view = View::new(&camera, &Preview::default(), rect);
            let local = view.local(Vec3::from_array(camera.look_at));
            assert!(local.z > NEAR);
            assert!(view.project(local).distance(rect.center()) < 0.001);
        }
    }

    #[test]
    fn near_plane_clipping_keeps_visible_geometry() {
        let face = [
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(0.0, 1.0, 1.0),
        ];
        let clipped = clip_near(&face);
        assert_eq!(clipped.len(), 4);
        assert!(clipped.iter().all(|vertex| vertex.z + 1.0e-6 >= NEAR));
    }
}
