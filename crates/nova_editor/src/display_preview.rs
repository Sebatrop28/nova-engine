use std::path::PathBuf;

use egui::{Align2, Color32, FontId, Painter, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use nova_core::{DisplayOrientation, DisplaySettings};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};

use crate::document::Document;
use crate::project::ProjectManifest;

const PRESETS: [(TextKey, (u32, u32)); 6] = [
    (TextKey::DisplayDesktop169, (1920, 1080)),
    (TextKey::DisplayDesktop1610, (1920, 1200)),
    (TextKey::DisplayDesktop43, (1600, 1200)),
    (TextKey::DisplayPhone169, (1280, 720)),
    (TextKey::DisplayPhone1959, (2340, 1080)),
    (TextKey::DisplayTablet, (2048, 1536)),
];

pub(crate) struct DisplayPreview {
    settings: DisplaySettings,
    saved: Option<DisplaySettings>,
    manifest: Option<PathBuf>,
    guides: bool,
}

impl Default for DisplayPreview {
    fn default() -> Self {
        Self {
            settings: DisplaySettings {
                orientation: DisplayOrientation::Landscape,
                resolution: PRESETS[0].1,
            },
            saved: None,
            manifest: None,
            guides: true,
        }
    }
}

impl DisplayPreview {
    pub(crate) fn controls(
        &mut self,
        ui: &mut Ui,
        document: &Document,
        locale: Locale,
    ) -> Result<(), UiMessage> {
        let manifest_path = document.project_manifest_path();
        let path = manifest_path.as_deref();
        if self.manifest.as_deref() != path {
            self.manifest = path.map(ToOwned::to_owned);
            self.saved = path
                .map(ProjectManifest::read)
                .transpose()?
                .and_then(|manifest| manifest.display);
            if let Some(settings) = self.saved {
                let (width, height) = settings.oriented_resolution();
                self.settings = DisplaySettings {
                    orientation: if width < height {
                        DisplayOrientation::Portrait
                    } else {
                        DisplayOrientation::Landscape
                    },
                    resolution: (width.max(height), width.min(height)),
                };
            }
        }
        let t = |key| tr(locale, key);
        let mut apply = false;
        ui.horizontal_wrapped(|ui| {
            let name = PRESETS
                .iter()
                .find(|(_, size)| *size == self.settings.resolution)
                .map_or(TextKey::DisplayCustom, |(key, _)| *key);
            egui::ComboBox::from_id_salt("display_preset")
                .selected_text(t(name))
                .show_ui(ui, |ui| {
                    for (key, size) in PRESETS {
                        ui.selectable_value(&mut self.settings.resolution, size, t(key));
                    }
                });
            ui.selectable_value(
                &mut self.settings.orientation,
                DisplayOrientation::Landscape,
                t(TextKey::DisplayLandscape),
            );
            ui.selectable_value(
                &mut self.settings.orientation,
                DisplayOrientation::Portrait,
                t(TextKey::DisplayPortrait),
            );
            ui.checkbox(&mut self.guides, t(TextKey::DisplaySafeArea))
                .on_hover_text(t(TextKey::DisplaySafeAreaHelp));
        });
        let resolution = self.resolution();
        let project_settings = DisplaySettings {
            resolution,
            ..self.settings
        };
        ui.horizontal_wrapped(|ui| {
            ui.monospace(format!("{} × {}", resolution.0, resolution.1));
            let saved = self.saved.is_some_and(|settings| {
                settings.orientation == project_settings.orientation
                    && settings.oriented_resolution() == resolution
            });
            let response = ui.add_enabled(
                path.is_some() && !saved,
                egui::Button::new(t(if saved {
                    TextKey::DisplayProjectApplied
                } else {
                    TextKey::DisplayApplyProject
                })),
            );
            apply = response.clicked();
            if path.is_none() {
                response.on_disabled_hover_text(t(TextKey::DisplayNeedsProject));
            }
        });
        if let Some(path) = path.filter(|_| apply) {
            let mut manifest = ProjectManifest::read(path)?;
            manifest.display = Some(project_settings);
            manifest.save(path)?;
            self.saved = manifest.display;
        }
        Ok(())
    }

    pub(crate) fn resolution(&self) -> (u32, u32) {
        self.settings.oriented_resolution()
    }

    pub(crate) fn frame(&self, ui: &mut Ui) -> Option<(Rect, Painter)> {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
        let available = response.rect.shrink(12.0);
        if !available.is_positive() {
            return None;
        }
        let frame = fit_frame(available, self.resolution());
        painter.rect_filled(frame.expand(6.0), 8.0, Color32::from_rgb(24, 28, 38));
        painter.rect_stroke(
            frame.expand(6.0),
            8.0,
            Stroke::new(1.0_f32, Color32::from_gray(125)),
            StrokeKind::Inside,
        );
        Some((frame, painter))
    }

    pub(crate) fn guides(&self, painter: &Painter, frame: Rect, locale: Locale) {
        if !self.guides || frame.width() < 32.0 || frame.height() < 32.0 {
            return;
        }
        let inset = frame.size() * 0.05;
        let safe = Rect::from_min_max(frame.min + inset, frame.max - inset);
        let accent = Color32::from_rgb(85, 224, 208);
        painter.rect_stroke(safe, 3.0, Stroke::new(1.0_f32, accent), StrokeKind::Inside);
        painter.text(
            safe.left_top() + Vec2::splat(4.0),
            Align2::LEFT_TOP,
            tr(locale, TextKey::DisplaySafeArea),
            FontId::proportional(11.0),
            accent,
        );
    }
}

fn fit_frame(available: Rect, (width, height): (u32, u32)) -> Rect {
    let size = Vec2::new(width as f32, height as f32);
    let scale = (available.width() / size.x).min(available.height() / size.y);
    Rect::from_center_size(available.center(), size * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_landscape_and_portrait_in_the_same_dock_without_stretching() {
        let available = Rect::from_min_size(egui::pos2(20.0, 30.0), Vec2::new(700.0, 400.0));
        for (resolution, expected) in [
            ((1920, 1080), Vec2::new(700.0, 393.75)),
            ((1080, 2340), Vec2::new(400.0 * 1080.0 / 2340.0, 400.0)),
        ] {
            let frame = fit_frame(available, resolution);
            assert!(available.contains_rect(frame));
            assert!(frame.center().distance(available.center()) < 0.001);
            assert!((frame.size() - expected).length() < 0.001);
        }
    }
}
