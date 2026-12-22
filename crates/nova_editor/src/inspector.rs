use egui::{DragValue, Ui};
use nova_assets::{is_legacy_texture_path, AssetId};
use nova_core::{
    AudioSource, Camera2D, Collider, Damage, Health, RigidBody, SceneEntity, Script, Sprite,
    SpriteAnimation, SpriteClip, SpriteFrames,
};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};

use crate::document::Document;
use crate::tilemap::camera_number;

#[derive(Default)]
pub(crate) struct Inspector(Option<Draft>);

struct Draft {
    original: SceneEntity,
    entity: SceneEntity,
    asset_id: String,
    asset_path: String,
    new_clip: String,
    audio: Option<AudioDraft>,
}

#[derive(PartialEq)]
struct AudioDraft {
    clip: String,
    volume: f32,
    looping: bool,
    autoplay: bool,
}

impl From<&AudioSource> for AudioDraft {
    fn from(source: &AudioSource) -> Self {
        Self {
            clip: source.asset_id.as_str().into(),
            volume: source.volume,
            looping: source.looping,
            autoplay: source.autoplay,
        }
    }
}

impl Draft {
    fn new(entity: &SceneEntity) -> Self {
        let (asset_id, asset_path) = Self::sprite_reference_text(entity);
        Self {
            original: entity.clone(),
            entity: entity.clone(),
            asset_id: asset_id.into(),
            asset_path: asset_path.into(),
            new_clip: String::new(),
            audio: entity.audio_source.as_ref().map(AudioDraft::from),
        }
    }

    fn sprite_reference_text(entity: &SceneEntity) -> (&str, &str) {
        let Some(sprite) = &entity.sprite else {
            return ("", "");
        };
        (
            sprite.asset_id.as_ref().map_or("", AssetId::as_str),
            sprite.asset_path.as_deref().unwrap_or_default(),
        )
    }

    fn has_pending_edits(&self) -> bool {
        let (asset_id, asset_path) = Self::sprite_reference_text(&self.original);
        self.entity != self.original
            || self.asset_id != asset_id
            || self.asset_path != asset_path
            || !self.new_clip.is_empty()
            || self.audio != self.original.audio_source.as_ref().map(AudioDraft::from)
    }

    fn edited_entity(&self) -> Result<SceneEntity, UiMessage> {
        let mut entity = self.entity.clone();
        if self.original.collider.is_some() && entity.collider.is_none() {
            entity.is_trigger = false;
        }
        if let Some(sprite) = &mut entity.sprite {
            let (original_id, original_path) = Self::sprite_reference_text(&self.original);
            let original_sprite = self.original.sprite.as_ref();
            sprite.asset_id = if self.asset_id == original_id {
                original_sprite.and_then(|original| original.asset_id.clone())
            } else {
                (!self.asset_id.trim().is_empty())
                    .then(|| AssetId::new(self.asset_id.trim()))
                    .transpose()
                    .map_err(|error| UiMessage::from(error.to_string()))?
            };
            sprite.asset_path = if self.asset_path == original_path {
                original_sprite.and_then(|original| original.asset_path.clone())
            } else {
                (!self.asset_path.trim().is_empty()).then(|| self.asset_path.trim().to_owned())
            };
            if let Some(path) = sprite
                .asset_path
                .as_deref()
                .filter(|_| sprite.asset_id.is_none())
            {
                if !is_legacy_texture_path(path) {
                    return Err(message!(InvalidLegacySpritePath, format!("{path:?}")));
                }
            }
        }
        if let Some(script) = &entity.script {
            if !Script::is_valid_path(&script.path) {
                return Err(message!(InvalidScriptPath));
            }
        }
        entity.audio_source = self
            .audio
            .as_ref()
            .map(|audio| {
                let asset_id = AssetId::new(audio.clip.as_str())
                    .map_err(|error| message!(InvalidAudioClip, error))?;
                Ok::<_, UiMessage>(AudioSource {
                    asset_id,
                    volume: audio.volume,
                    looping: audio.looping,
                    autoplay: audio.autoplay,
                })
            })
            .transpose()?;
        Ok(entity)
    }
}

impl Inspector {
    pub(crate) fn has_pending_edits(&self, doc: &Document) -> bool {
        self.0.as_ref().is_some_and(|draft| {
            doc.selected() == Some(&draft.original) && draft.has_pending_edits()
        })
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        locale: Locale,
    ) -> Result<(), UiMessage> {
        let t = |key| tr(locale, key);
        let Some(selected) = doc.selected() else {
            self.0 = None;
            ui.weak(t(TextKey::InspectEmpty));
            return Ok(());
        };
        if self
            .0
            .as_ref()
            .is_none_or(|draft| draft.original != *selected)
        {
            self.0 = Some(Draft::new(selected));
        }
        let draft = self.0.as_mut().unwrap();
        let entity = &mut draft.entity;
        ui.weak(format!("{} {}", t(TextKey::Entity), entity.id()));
        text_field(ui, t(TextKey::Name), &mut entity.name);
        ui.separator();

        ui.collapsing(t(TextKey::Mechanics), |ui| {
            let project_defs = doc.project_mechanics();
            crate::mechanics_panel::attachments(
                ui,
                &mut entity.mechanics,
                &doc.scene().mechanics,
                project_defs,
                false,
                locale,
            );
        });

        optional(ui, t(TextKey::Script), &mut entity.script, || Script {
            path: String::new(),
        });
        if let Some(script) = &mut entity.script {
            text_field(ui, t(TextKey::ScriptPath), &mut script.path);
        }
        optional(
            ui,
            t(TextKey::SpriteAnimation),
            &mut entity.sprite_animation,
            default_animation,
        );
        if let Some(animation) = &mut entity.sprite_animation {
            animation_fields(ui, animation, &mut draft.new_clip, locale);
        }
        ui.separator();

        ui.strong(t(TextKey::Transform2d));
        vector(
            ui,
            t(TextKey::Position),
            &mut entity.transform.translation,
            1.0,
        );
        ui.horizontal(|ui| {
            ui.label(t(TextKey::Rotation));
            ui.add(
                DragValue::new(&mut entity.transform.rotation)
                    .speed(0.01)
                    .suffix(" rad"),
            );
        });
        vector(ui, t(TextKey::Scale), &mut entity.transform.scale, 0.01);
        ui.separator();

        optional(ui, t(TextKey::Sprite), &mut entity.sprite, || Sprite {
            asset_id: None,
            asset_path: None,
            color: [1.0; 4],
            size: [32.0; 2],
        });
        if let Some(sprite) = &mut entity.sprite {
            vector(ui, t(TextKey::Size), &mut sprite.size, 1.0);
            ui.horizontal(|ui| {
                ui.label(t(TextKey::Tint));
                let [red, green, blue, _] = sprite.color;
                let original =
                    [red, green, blue].map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8);
                let mut srgb = original;
                if ui.color_edit_button_srgb(&mut srgb).changed() {
                    for (channel, (old, new)) in
                        sprite.color.iter_mut().zip(original.into_iter().zip(srgb))
                    {
                        if old != new {
                            *channel = f32::from(new) / 255.0;
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(t(TextKey::Opacity));
                opacity(ui, &mut sprite.color[3]);
            });
            text_field(ui, t(TextKey::AssetId), &mut draft.asset_id);
            text_field(ui, t(TextKey::LegacyPath), &mut draft.asset_path);
        }
        optional(
            ui,
            t(TextKey::Camera2d),
            &mut entity.camera,
            Camera2D::default,
        );
        if let Some(camera) = &mut entity.camera {
            positive(ui, t(TextKey::Zoom), &mut camera.zoom, 0.01);
            let mut target = camera.follow_target.clone().unwrap_or_default();
            text_field(ui, t(TextKey::CameraFollowTarget), &mut target);
            camera.follow_target = (!target.is_empty()).then_some(target);
            ui.checkbox(&mut camera.clamp_to_tilemap, t(TextKey::MapClampCamera));
            camera_number(
                ui,
                t(TextKey::CameraSmoothing),
                &mut camera.smoothing,
                0.0..=100.0,
            );
            camera_number(
                ui,
                t(TextKey::CameraDeadzoneX),
                &mut camera.deadzone[0],
                0.0..=16384.0,
            );
            camera_number(
                ui,
                t(TextKey::CameraDeadzoneY),
                &mut camera.deadzone[1],
                0.0..=16384.0,
            );
        }
        optional(ui, t(TextKey::RigidBody), &mut entity.rigid_body, || {
            RigidBody::Static
        });
        if let Some(body) = &mut entity.rigid_body {
            let mut dynamic = matches!(body, RigidBody::Dynamic { .. });
            if ui.checkbox(&mut dynamic, t(TextKey::Dynamic)).changed() {
                *body = if dynamic {
                    RigidBody::Dynamic { velocity: [0.0; 2] }
                } else {
                    RigidBody::Static
                };
            }
            if let RigidBody::Dynamic { velocity } = body {
                vector(ui, t(TextKey::Velocity), velocity, 0.1);
            }
        }
        optional(ui, t(TextKey::Collider), &mut entity.collider, || {
            Collider::Box { size: [32.0; 2] }
        });
        if let Some(collider) = &mut entity.collider {
            let mut circle = matches!(collider, Collider::Circle { .. });
            egui::ComboBox::from_id_salt("collider_shape")
                .selected_text(if circle {
                    t(TextKey::Circle)
                } else {
                    t(TextKey::Box)
                })
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut circle, false, t(TextKey::Box))
                        .clicked()
                        && matches!(collider, Collider::Circle { .. })
                    {
                        *collider = Collider::Box { size: [32.0; 2] };
                    }
                    if ui
                        .selectable_value(&mut circle, true, t(TextKey::Circle))
                        .clicked()
                        && matches!(collider, Collider::Box { .. })
                    {
                        *collider = Collider::Circle { radius: 16.0 };
                    }
                });
            match collider {
                Collider::Box { size } => {
                    positive(ui, t(TextKey::Width), &mut size[0], 1.0);
                    positive(ui, t(TextKey::Height), &mut size[1], 1.0);
                }
                Collider::Circle { radius } => positive(ui, t(TextKey::Radius), radius, 1.0),
            }
            ui.checkbox(&mut entity.is_trigger, t(TextKey::IsTrigger));
        }
        optional(ui, t(TextKey::Health), &mut entity.health, || Health {
            current: 100.0,
            max: 100.0,
            invulnerable_secs: 0.0,
        });
        if let Some(health) = &mut entity.health {
            positive(ui, t(TextKey::Max), &mut health.max, 1.0);
            nonnegative(
                ui,
                t(TextKey::Current),
                &mut health.current,
                health.max,
                1.0,
            );
            nonnegative(
                ui,
                t(TextKey::Invulnerability),
                &mut health.invulnerable_secs,
                f32::MAX,
                0.01,
            );
        }
        optional(ui, t(TextKey::Damage), &mut entity.damage, || Damage {
            amount: 1.0,
            knockback: 0.0,
        });
        if let Some(damage) = &mut entity.damage {
            nonnegative(ui, t(TextKey::Amount), &mut damage.amount, f32::MAX, 1.0);
            nonnegative(
                ui,
                t(TextKey::Knockback),
                &mut damage.knockback,
                f32::MAX,
                1.0,
            );
        }

        optional(ui, t(TextKey::AudioSource), &mut draft.audio, || {
            AudioDraft {
                clip: String::new(),
                volume: 1.0,
                looping: false,
                autoplay: true,
            }
        });
        if let Some(audio) = &mut draft.audio {
            text_field(ui, t(TextKey::ClipAssetId), &mut audio.clip);
            ui.horizontal(|ui| {
                ui.label(t(TextKey::Volume));
                ui.add(
                    DragValue::new(&mut audio.volume)
                        .speed(0.01)
                        .range(0.0..=1.0),
                );
            });
            ui.checkbox(&mut audio.looping, t(TextKey::Looping));
            ui.checkbox(&mut audio.autoplay, t(TextKey::Autoplay));
        }

        let edited = draft.edited_entity();
        let changed = !edited
            .as_ref()
            .is_ok_and(|edited| *edited == draft.original);
        let has_pending_edits = draft.has_pending_edits();
        if let Err(error) = &edited {
            ui.colored_label(ui.visuals().error_fg_color, error.render(locale));
        }
        let mut result = Ok(());
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    has_pending_edits && changed && edited.is_ok(),
                    egui::Button::new(t(TextKey::Apply)),
                )
                .clicked()
            {
                result = edited.and_then(|edited| {
                    doc.edit(edited)
                        .map_err(|error| UiMessage::from(error.to_string()))
                });
                if result.is_ok() {
                    self.0 = None;
                }
            } else if ui
                .add_enabled(has_pending_edits, egui::Button::new(t(TextKey::Revert)))
                .clicked()
            {
                self.0 = None;
            }
        });
        result
    }
}

fn default_clip() -> SpriteClip {
    SpriteClip {
        frames: vec![0],
        fps: 12,
        looping: true,
    }
}

fn default_animation() -> SpriteAnimation {
    let initial_clip = "default".to_owned();
    SpriteAnimation {
        frames: SpriteFrames::Grid {
            frame_size: [32, 32],
            columns: 1,
            rows: 1,
        },
        clips: [(initial_clip.clone(), default_clip())].into(),
        initial_clip,
        triggers: Vec::new(),
    }
}

fn animation_fields(
    ui: &mut Ui,
    animation: &mut SpriteAnimation,
    new_clip: &mut String,
    locale: Locale,
) {
    let t = |key| tr(locale, key);
    egui::CollapsingHeader::new(t(TextKey::FrameLayout))
        .id_salt("frame_layout")
        .show(ui, |ui| match &mut animation.frames {
            SpriteFrames::Grid {
                frame_size,
                columns,
                rows,
            } => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(t(TextKey::GridFrame));
                    ui.add(DragValue::new(&mut frame_size[0]).range(1..=u32::MAX));
                    ui.add(DragValue::new(&mut frame_size[1]).range(1..=u32::MAX));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        DragValue::new(columns)
                            .range(1..=u32::MAX)
                            .prefix(format!("{} ", t(TextKey::Columns))),
                    );
                    ui.add(
                        DragValue::new(rows)
                            .range(1..=u32::MAX)
                            .prefix(format!("{} ", t(TextKey::Rows))),
                    );
                });
            }
            SpriteFrames::Rects(rects) => {
                ui.label(format!(
                    "{}: {}",
                    t(TextKey::ExplicitFrameRectangles),
                    rects.len()
                ));
            }
        });
    egui::ComboBox::new("initial_clip", t(TextKey::InitialClip))
        .selected_text(&animation.initial_clip)
        .show_ui(ui, |ui| {
            for name in animation.clips.keys() {
                ui.selectable_value(&mut animation.initial_clip, name.clone(), name);
            }
        });
    let mut remove_clip = None;
    let can_remove = animation.clips.len() > 1;
    for (name, clip) in &mut animation.clips {
        egui::CollapsingHeader::new(format!("{}: {name}", t(TextKey::Clip)))
            .id_salt(("animation_clip", name))
            .default_open(name == &animation.initial_clip)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        DragValue::new(&mut clip.fps)
                            .range(1..=u32::MAX)
                            .prefix("FPS "),
                    );
                    ui.checkbox(&mut clip.looping, t(TextKey::Looping));
                });
                ui.label(t(TextKey::FrameIndices));
                let mut remove_frame = None;
                for (index, frame) in clip.frames.iter_mut().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(DragValue::new(frame));
                            if ui.small_button(t(TextKey::RemoveFrame)).clicked() {
                                remove_frame = Some(index);
                            }
                        });
                    });
                }
                if let Some(index) = remove_frame {
                    clip.frames.remove(index);
                }
                ui.horizontal(|ui| {
                    if ui.small_button(t(TextKey::AddFrame)).clicked() {
                        clip.frames.push(0);
                    }
                    if ui
                        .add_enabled(can_remove, egui::Button::new(t(TextKey::RemoveClip)))
                        .clicked()
                    {
                        remove_clip = Some(name.clone());
                    }
                });
            });
    }
    if let Some(name) = remove_clip {
        animation.clips.remove(&name);
        if name == animation.initial_clip {
            if let Some(next) = animation.clips.keys().next() {
                animation.initial_clip.clone_from(next);
            }
        }
    }
    let name = new_clip.trim();
    if ui
        .add_enabled(
            !name.is_empty() && !animation.clips.contains_key(name),
            egui::Button::new(t(TextKey::AddClip)),
        )
        .clicked()
    {
        animation.clips.insert(name.to_owned(), default_clip());
        new_clip.clear();
    }
    text_field(ui, t(TextKey::NewClipName), new_clip);
    egui::CollapsingHeader::new(t(TextKey::AnimTriggersSection))
        .id_salt("inspector_animation_triggers")
        .show(ui, |ui| {
            crate::animation_studio::animation_triggers_ui(ui, animation, locale);
        });
}

fn text_field(ui: &mut Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        let label = ui.label(label);
        ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY))
            .labelled_by(label.id);
    });
}

fn vector(ui: &mut Ui, label: &str, value: &mut [f32; 2], speed: f32) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(DragValue::new(&mut value[0]).speed(speed).prefix("X "));
        ui.add(DragValue::new(&mut value[1]).speed(speed).prefix("Y "));
    });
}

fn positive(ui: &mut Ui, label: &str, value: &mut f32, speed: f32) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            DragValue::new(value)
                .speed(speed)
                .range(0.0001..=f32::MAX)
                .clamp_existing_to_range(false),
        );
    });
}

fn opacity(ui: &mut Ui, value: &mut f32) -> egui::Response {
    let response = ui.add(
        DragValue::new(value)
            .speed(0.01)
            .range(0.0..=1.0)
            .clamp_existing_to_range(false),
    );
    if response.changed() {
        *value = value.clamp(0.0, 1.0);
    }
    response
}

fn nonnegative(ui: &mut Ui, label: &str, value: &mut f32, max: f32, speed: f32) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(label);
        let response = ui.add(
            DragValue::new(value)
                .speed(speed)
                .range(0.0..=max)
                .clamp_existing_to_range(false),
        );
        if response.changed() {
            *value = value.clamp(0.0, max.max(0.0));
        }
        response
    })
    .inner
}

fn optional<T>(ui: &mut Ui, label: &str, component: &mut Option<T>, default: impl FnOnce() -> T) {
    let mut enabled = component.is_some();
    if ui.checkbox(&mut enabled, label).changed() {
        *component = enabled.then(default);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_a_trigger_collider_clears_the_flag_without_changing_other_fields() {
        let mut scene = nova_core::Scene::new("Test");
        let id = scene.spawn("Trigger", None).unwrap();
        *scene.collider_mut(id).unwrap() = Some(Collider::Circle { radius: 4.0 });
        *scene.is_trigger_mut(id).unwrap() = true;
        let mut doc = Document::new(scene, None);
        doc.selection = Some(id);
        let original = doc.selected().unwrap().clone();
        let mut draft = Draft::new(&original);
        draft.entity.collider = None;
        doc.edit(draft.edited_entity().unwrap()).unwrap();

        let mut removed = original.clone();
        removed.is_trigger = false;
        removed.collider = None;
        assert_eq!(doc.selected(), Some(&removed));
        doc.navigate(false);
        assert_eq!(doc.selected(), Some(&original));
        doc.navigate(true);
        assert_eq!(doc.selected(), Some(&removed));
    }

    #[test]
    fn editing_a_scene_without_a_collider_preserves_its_existing_trigger_flag() {
        let mut scene = nova_core::Scene::new("Test");
        let id = scene.spawn("Legacy", None).unwrap();
        *scene.is_trigger_mut(id).unwrap() = true;
        let mut draft = Draft::new(scene.entity(id).unwrap());
        draft.entity.name = "Renamed".into();
        assert!(draft.edited_entity().unwrap().is_trigger);
    }

    #[test]
    fn pending_edits_only_block_asset_assignment_for_the_current_entity() {
        let mut scene = nova_core::Scene::new("Test");
        let first = scene.spawn("First", None).unwrap();
        let second = scene.spawn("Second", None).unwrap();
        let mut doc = Document::new(scene, None);
        doc.selection = Some(first);
        let mut inspector = Inspector(Some(Draft::new(doc.selected().unwrap())));
        assert!(!inspector.has_pending_edits(&doc));
        inspector.0.as_mut().unwrap().entity.name = "Unapplied".into();
        assert!(inspector.has_pending_edits(&doc));
        doc.selection = Some(second);
        assert!(!inspector.has_pending_edits(&doc));
        doc.selection = Some(first);
        let mut draft = Draft::new(doc.selected().unwrap());
        draft.new_clip = "Unfinished clip".into();
        inspector.0 = Some(draft);
        assert!(inspector.has_pending_edits(&doc));
    }

    #[test]
    fn audio_clip_text_is_pending_even_when_it_is_invalid() {
        let scene =
            nova_core::Scene::from_ron(include_str!("../../../assets/scenes/audio.ron")).unwrap();
        let id = scene.entities()[0].id();
        let mut doc = Document::new(scene, None);
        doc.selection = Some(id);
        let mut inspector = Inspector(Some(Draft::new(doc.selected().unwrap())));
        assert!(!inspector.has_pending_edits(&doc));
        inspector
            .0
            .as_mut()
            .unwrap()
            .audio
            .as_mut()
            .unwrap()
            .clip
            .clear();
        assert!(inspector.has_pending_edits(&doc));
        assert!(inspector.0.as_ref().unwrap().edited_entity().is_err());
    }

    #[test]
    fn an_audio_edit_preserves_untouched_sprite_asset_id_and_path() {
        let mut scene =
            nova_core::Scene::from_ron(include_str!("../../../assets/scenes/audio.ron")).unwrap();
        let id = scene.entities()[0].id();
        let sprite = Sprite {
            asset_id: Some(AssetId::new(" sprite-id ").unwrap()),
            asset_path: Some(" sprite.png ".into()),
            color: [1.0; 4],
            size: [32.0; 2],
        };
        *scene.sprite_mut(id).unwrap() = Some(sprite.clone());
        let mut draft = Draft::new(scene.entity(id).unwrap());
        draft.audio.as_mut().unwrap().looping = true;
        let mut doc = Document::new(scene, None);
        doc.edit(draft.edited_entity().unwrap()).unwrap();
        let entity = doc.scene().entity(id).unwrap();
        assert!(entity.audio_source.as_ref().unwrap().looping);
        assert_eq!(entity.sprite.as_ref(), Some(&sprite));

        draft.asset_path = " replacement.png ".into();
        let edited = draft.edited_entity().unwrap().sprite.unwrap();
        assert_eq!(edited.asset_id, sprite.asset_id);
        assert_eq!(edited.asset_path.as_deref(), Some("replacement.png"));
    }

    #[test]
    fn untouched_legacy_sprite_paths_do_not_block_asset_assignment() {
        for path in [" padded.png ", "../outside.png"] {
            let mut scene = nova_core::Scene::new("Test");
            let id = scene.spawn("Sprite", None).unwrap();
            *scene.sprite_mut(id).unwrap() = Some(Sprite {
                asset_path: Some(path.into()),
                asset_id: None,
                color: [1.0; 4],
                size: [32.0; 2],
            });
            let mut doc = Document::new(scene, None);
            doc.selection = Some(id);
            let mut inspector = Inspector(Some(Draft::new(doc.selected().unwrap())));
            assert!(!inspector.has_pending_edits(&doc), "{path:?}");
            inspector.0.as_mut().unwrap().asset_path = "edited.png".into();
            assert!(inspector.has_pending_edits(&doc));
            inspector.0 = Some(Draft::new(doc.selected().unwrap()));
            assert!(!inspector.has_pending_edits(&doc));
        }
    }

    #[test]
    fn translated_grid_height_wraps_inside_a_narrow_panel() {
        for locale in [Locale::Es, Locale::Zh, Locale::Ja] {
            assert_translated_grid_fields_fit(locale);
        }
    }

    fn assert_translated_grid_fields_fit(locale: Locale) {
        let mut animation = default_animation();
        animation.frames = SpriteFrames::Grid {
            frame_size: [32, 64],
            columns: 1,
            rows: 1,
        };
        let mut new_clip = String::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(205.0, 400.0),
            )),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                animation_fields(ui, &mut animation, &mut new_clip, locale);
            });
        });
        let field = |value| {
            output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text() == value => {
                        let bounds = text.visual_bounding_rect();
                        assert!(clipped.clip_rect.contains_rect(bounds));
                        Some(bounds)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| {
                    let rendered = output
                        .shapes
                        .iter()
                        .filter_map(|clipped| match &clipped.shape {
                            egui::Shape::Text(text) => Some((text.galley.text(), text.pos)),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    panic!("frame dimension {value} was not rendered: {rendered:?}");
                })
        };
        let width = field("32");
        let height = field("64");
        let label = field(tr(locale, TextKey::GridFrame));
        if locale == Locale::Es {
            assert!(height.top() >= label.bottom());
            assert!(height.top() >= width.top());
        }
    }

    #[test]
    fn opacity_arrow_keys_stay_within_range_without_touching_rgb() {
        for (start, key, expected) in [
            (1.0, egui::Key::ArrowUp, 1.0),
            (0.0, egui::Key::ArrowDown, 0.0),
            (0.0, egui::Key::ArrowUp, 0.01),
        ] {
            let ctx = egui::Context::default();
            let mut color = [0.123, 0.456, 0.789, start];
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    opacity(ui, &mut color[3]).request_focus();
                });
            });
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    opacity(ui, &mut color[3]);
                });
            });
            assert_eq!(color, [0.123, 0.456, 0.789, expected]);
        }
    }

    #[test]
    fn combat_number_clamps_keyboard_edits_but_preserves_untouched_values() {
        for (start, key, expected) in [
            (5.0, Some(egui::Key::ArrowUp), 5.0),
            (0.0, Some(egui::Key::ArrowDown), 0.0),
            (3.0, Some(egui::Key::ArrowUp), 4.0),
            (6.0, None, 6.0),
        ] {
            let ctx = egui::Context::default();
            let mut value = start;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    nonnegative(ui, "Current", &mut value, 5.0, 1.0).request_focus();
                });
            });
            let input = egui::RawInput {
                events: key
                    .map(|key| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .into_iter()
                    .collect(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    nonnegative(ui, "Current", &mut value, 5.0, 1.0);
                });
            });
            assert_eq!(value, expected);
        }
    }

    #[test]
    fn rejects_only_active_legacy_paths_outside_the_scene_directory() {
        let mut scene = nova_core::Scene::new("Test");
        let id = scene.spawn("Sprite", None).unwrap();
        let mut draft = Draft::new(scene.entity(id).unwrap());
        draft.entity.sprite = Some(Sprite {
            asset_id: None,
            asset_path: None,
            color: [1.0; 4],
            size: [32.0; 2],
        });
        draft.asset_path = "sprites/atlas.png".into();
        assert!(draft.edited_entity().is_ok());
        draft.asset_path = "../atlas.png".into();
        assert!(draft.edited_entity().is_err());
        draft.asset_path = "sprites/../atlas.png".into();
        let error = draft.edited_entity().unwrap_err().to_string();
        assert!(error.contains("Legacy sprite path") && error.contains("parent traversal"));
        draft.asset_path = std::path::absolute("atlas.png")
            .unwrap()
            .display()
            .to_string();
        assert!(draft.edited_entity().is_err());
        draft.asset_id = "atlas".into();
        assert!(draft.edited_entity().is_ok());
    }
}
