use std::path::Path;

use bevy::asset::AssetPath;
use egui::{DragValue, Ui};
use nova_assets::AssetId;
use nova_core::{Camera2D, Collider, RigidBody, SceneEntity, Sprite};

use crate::document::Document;

#[derive(Default)]
pub(crate) struct Inspector(Option<Draft>);

struct Draft {
    original: SceneEntity,
    entity: SceneEntity,
    asset_id: String,
    asset_path: String,
}

impl Draft {
    fn new(entity: &SceneEntity) -> Self {
        let sprite = entity.sprite.as_ref();
        Self {
            original: entity.clone(),
            entity: entity.clone(),
            asset_id: sprite
                .and_then(|sprite| sprite.asset_id.as_ref())
                .map_or("", AssetId::as_str)
                .into(),
            asset_path: sprite
                .and_then(|sprite| sprite.asset_path.as_deref())
                .unwrap_or_default()
                .into(),
        }
    }

    fn with_sprite_references(&self) -> Result<SceneEntity, String> {
        let mut entity = self.entity.clone();
        if let Some(sprite) = &mut entity.sprite {
            sprite.asset_id = (!self.asset_id.trim().is_empty())
                .then(|| AssetId::new(self.asset_id.trim()))
                .transpose()
                .map_err(|error| error.to_string())?;
            sprite.asset_path =
                (!self.asset_path.trim().is_empty()).then(|| self.asset_path.trim().to_owned());
            if let Some(path) = sprite
                .asset_path
                .as_deref()
                .filter(|_| sprite.asset_id.is_none())
            {
                if AssetPath::from_path(Path::new(path)).is_unapproved() {
                    return Err(format!("Legacy sprite path {path:?} must be relative to and stay inside the scene directory."));
                }
            }
        }
        Ok(entity)
    }
}

impl Inspector {
    pub(crate) fn show(&mut self, ui: &mut Ui, doc: &mut Document) -> Result<(), String> {
        let Some(selected) = doc.selected() else {
            self.0 = None;
            ui.weak("Select an entity to inspect it.");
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
        ui.weak(format!("Entity {}", entity.id()));
        text_field(ui, "Name", &mut entity.name);
        ui.separator();
        ui.strong("Transform 2D");
        vector(ui, "Position", &mut entity.transform.translation, 1.0);
        ui.horizontal(|ui| {
            ui.label("Rotation");
            ui.add(
                DragValue::new(&mut entity.transform.rotation)
                    .speed(0.01)
                    .suffix(" rad"),
            );
        });
        vector(ui, "Scale", &mut entity.transform.scale, 0.01);
        ui.separator();

        optional(ui, "Sprite", &mut entity.sprite, || Sprite {
            asset_id: None,
            asset_path: None,
            color: [1.0; 4],
            size: [32.0; 2],
        });
        if let Some(sprite) = &mut entity.sprite {
            vector(ui, "Size", &mut sprite.size, 1.0);
            ui.horizontal(|ui| {
                ui.label("Tint");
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
                ui.label("Opacity");
                opacity(ui, &mut sprite.color[3]);
            });
            text_field(ui, "Asset ID", &mut draft.asset_id);
            text_field(ui, "Legacy path", &mut draft.asset_path);
        }
        optional(ui, "Camera2D", &mut entity.camera, Camera2D::default);
        if let Some(camera) = &mut entity.camera {
            positive(ui, "Zoom", &mut camera.zoom, 0.01);
        }
        optional(ui, "RigidBody", &mut entity.rigid_body, || {
            RigidBody::Static
        });
        if let Some(body) = &mut entity.rigid_body {
            let mut dynamic = matches!(body, RigidBody::Dynamic { .. });
            if ui.checkbox(&mut dynamic, "Dynamic").changed() {
                *body = if dynamic {
                    RigidBody::Dynamic { velocity: [0.0; 2] }
                } else {
                    RigidBody::Static
                };
            }
            if let RigidBody::Dynamic { velocity } = body {
                vector(ui, "Velocity", velocity, 0.1);
            }
        }
        optional(ui, "Collider", &mut entity.collider, || Collider::Box {
            size: [32.0; 2],
        });
        if let Some(collider) = &mut entity.collider {
            let mut circle = matches!(collider, Collider::Circle { .. });
            egui::ComboBox::from_id_salt("collider_shape")
                .selected_text(if circle { "Circle" } else { "Box" })
                .show_ui(ui, |ui| {
                    if ui.selectable_value(&mut circle, false, "Box").clicked()
                        && matches!(collider, Collider::Circle { .. })
                    {
                        *collider = Collider::Box { size: [32.0; 2] };
                    }
                    if ui.selectable_value(&mut circle, true, "Circle").clicked()
                        && matches!(collider, Collider::Box { .. })
                    {
                        *collider = Collider::Circle { radius: 16.0 };
                    }
                });
            match collider {
                Collider::Box { size } => {
                    positive(ui, "Width", &mut size[0], 1.0);
                    positive(ui, "Height", &mut size[1], 1.0);
                }
                Collider::Circle { radius } => positive(ui, "Radius", radius, 1.0),
            }
        }

        let edited = draft.with_sprite_references();
        let changed = !edited
            .as_ref()
            .is_ok_and(|edited| *edited == draft.original);
        if let Err(error) = &edited {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let mut result = Ok(());
        ui.horizontal(|ui| {
            if ui
                .add_enabled(changed && edited.is_ok(), egui::Button::new("Apply"))
                .clicked()
            {
                result =
                    edited.and_then(|edited| doc.edit(edited).map_err(|error| error.to_string()));
                if result.is_ok() {
                    self.0 = None;
                }
            } else if ui
                .add_enabled(changed, egui::Button::new("Revert"))
                .clicked()
            {
                self.0 = None;
            }
        });
        result
    }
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
        assert!(draft.with_sprite_references().is_ok());
        draft.asset_path = "../atlas.png".into();
        assert!(draft.with_sprite_references().is_err());
        draft.asset_path = std::path::absolute("atlas.png")
            .unwrap()
            .display()
            .to_string();
        assert!(draft.with_sprite_references().is_err());
        draft.asset_id = "atlas".into();
        assert!(draft.with_sprite_references().is_ok());
    }
}
