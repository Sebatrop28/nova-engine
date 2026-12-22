use std::{
    path::PathBuf,
    sync::{
        mpsc::{Receiver, TryRecvError},
        Mutex,
    },
};

use egui::{Color32, DragValue, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use nova_core::{
    AnimationTrigger, AnimationTriggerCondition, Sprite, SpriteAnimation, SpriteClip, SpriteFrames,
};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};

use crate::animation_import::{
    import_animated_gif, import_frame_pngs, import_sprite_sheet_png, save_authored_frames,
    ImportedAnimation, RgbaFrame,
};
use crate::console::LogBuffer;
use crate::document::Document;
use crate::path_picker::{spawn_open_file, spawn_open_files};
use crate::viewport::Viewport;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum TargetKind {
    #[default]
    Entity,
    Character,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum DrawTool {
    #[default]
    Pencil,
    Eraser,
    Fill,
}

enum PendingImport {
    SpriteSheet(Mutex<Receiver<Option<PathBuf>>>),
    FramePngs(Mutex<Receiver<Option<Vec<PathBuf>>>>),
    AnimatedGif(Mutex<Receiver<Option<PathBuf>>>),
}

pub(crate) struct AnimationStudio {
    target: TargetKind,
    character: Option<String>,
    // Preview state
    preview_clip: String,
    playing: bool,
    preview_frame: usize,
    last_time: Option<f64>,
    accum_secs: f64,
    // Clip authoring
    new_clip_name: String,
    // External import options
    import_columns: u32,
    import_rows: u32,
    import_fps: u32,
    import_looping: bool,
    pending_import: Option<PendingImport>,
    // In-editor pixel frame authorer
    draft_name: String,
    canvas_size: u32,
    draft_frames: Vec<Vec<[u8; 4]>>,
    draft_active_frame: usize,
    draft_fps: u32,
    draft_looping: bool,
    draw_tool: DrawTool,
    draw_color: Color32,
    draft_dirty: bool,
}

impl Default for AnimationStudio {
    fn default() -> Self {
        let size = 16u32;
        Self {
            target: TargetKind::Entity,
            character: None,
            preview_clip: String::new(),
            playing: true,
            preview_frame: 0,
            last_time: None,
            accum_secs: 0.0,
            new_clip_name: String::new(),
            import_columns: 4,
            import_rows: 1,
            import_fps: 8,
            import_looping: true,
            pending_import: None,
            draft_name: "custom_anim".into(),
            canvas_size: size,
            draft_frames: vec![vec![[0, 0, 0, 0]; (size * size) as usize]],
            draft_active_frame: 0,
            draft_fps: 8,
            draft_looping: true,
            draw_tool: DrawTool::Pencil,
            draw_color: Color32::from_rgb(76, 175, 255),
            draft_dirty: false,
        }
    }
}

impl AnimationStudio {
    pub(crate) fn has_unsaved_draft(&self) -> bool {
        self.draft_dirty
    }
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        viewport: &mut Viewport,
        logs: &LogBuffer,
        locale: Locale,
    ) -> Result<bool, UiMessage> {
        let t = |key| tr(locale, key);
        let mut assets_changed = false;

        // Poll any pending native file picker import.
        if let Some(imported) = self.poll_import(doc)? {
            self.apply_imported(doc, imported, logs, &mut assets_changed)?;
        }

        // Target selector (Entity vs Character Template)
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut self.target,
                TargetKind::Entity,
                t(TextKey::AnimTargetEntity),
            );
            ui.selectable_value(
                &mut self.target,
                TargetKind::Character,
                t(TextKey::AnimTargetCharacter),
            );
            if self.target == TargetKind::Character {
                let keys: Vec<String> = doc.scene().characters.keys().cloned().collect();
                if self
                    .character
                    .as_ref()
                    .is_none_or(|key| !doc.scene().characters.contains_key(key))
                {
                    self.character = keys.first().cloned();
                }
                let selected_label = self
                    .character
                    .as_deref()
                    .and_then(|k| doc.scene().characters.get(k))
                    .map(|c| c.name.as_str())
                    .unwrap_or("-");
                egui::ComboBox::from_id_salt("anim_studio_character")
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        for key in keys {
                            let label = doc
                                .scene()
                                .characters
                                .get(&key)
                                .map(|c| c.name.as_str())
                                .unwrap_or(&key);
                            ui.selectable_value(&mut self.character, Some(key.clone()), label);
                        }
                    });
            }
        });
        ui.separator();

        let target_info = self.resolve_target(doc);
        let Some((target_label, sprite_opt, anim_opt)) = target_info else {
            ui.weak(t(TextKey::AnimNoTarget));
            return Ok(assets_changed);
        };

        ui.strong(&target_label);

        // 1. Live playback preview
        if let (Some(sprite), Some(anim)) = (&sprite_opt, &anim_opt) {
            self.show_live_preview(ui, doc, viewport, sprite, anim, logs, locale);
            ui.separator();
        }

        // 2. Import external animation
        egui::CollapsingHeader::new(t(TextKey::AnimImportSection))
            .id_salt("anim_import_section")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        DragValue::new(&mut self.import_columns)
                            .range(1..=64)
                            .prefix(format!("{} ", t(TextKey::Columns))),
                    );
                    ui.add(
                        DragValue::new(&mut self.import_rows)
                            .range(1..=64)
                            .prefix(format!("{} ", t(TextKey::Rows))),
                    );
                    ui.add(
                        DragValue::new(&mut self.import_fps)
                            .range(1..=60)
                            .prefix("FPS "),
                    );
                    ui.checkbox(&mut self.import_looping, t(TextKey::Looping));
                });
                let busy = self.pending_import.is_some();
                let start_dir = doc.asset_root();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!busy, egui::Button::new(t(TextKey::AnimImportSpriteSheet)))
                        .clicked()
                    {
                        if let Some(rx) = spawn_open_file(
                            ui.ctx(),
                            t(TextKey::AnimImportSpriteSheet),
                            &["png"],
                            &start_dir,
                        ) {
                            self.pending_import = Some(PendingImport::SpriteSheet(Mutex::new(rx)));
                        }
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new(t(TextKey::AnimImportFramePngs)))
                        .clicked()
                    {
                        if let Some(rx) = spawn_open_files(
                            ui.ctx(),
                            t(TextKey::AnimImportFramePngs),
                            &["png"],
                            &start_dir,
                        ) {
                            self.pending_import = Some(PendingImport::FramePngs(Mutex::new(rx)));
                        }
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new(t(TextKey::AnimImportGif)))
                        .clicked()
                    {
                        if let Some(rx) = spawn_open_file(
                            ui.ctx(),
                            t(TextKey::AnimImportGif),
                            &["gif"],
                            &start_dir,
                        ) {
                            self.pending_import = Some(PendingImport::AnimatedGif(Mutex::new(rx)));
                        }
                    }
                });
            });

        // 3. Create animation inside editor (frame-by-frame pixel studio)
        egui::CollapsingHeader::new(t(TextKey::AnimCreateSection))
            .id_salt("anim_create_section")
            .default_open(anim_opt.is_none())
            .show(ui, |ui| {
                if let Some(saved) = self.show_pixel_creator(ui, doc, locale)? {
                    let name = self.draft_name.trim().to_owned();
                    self.apply_imported(doc, saved, logs, &mut assets_changed)?;
                    logs.info(message!(AnimSavedLog, name));
                }
                Ok::<(), UiMessage>(())
            })
            .body_returned
            .transpose()?;

        // 4. Clips & Moment/Action Triggers editor (live-committed to document)
        if let Some(mut anim) = anim_opt {
            let original = anim.clone();

            egui::CollapsingHeader::new(t(TextKey::SpriteAnimation))
                .id_salt("anim_studio_clips")
                .default_open(true)
                .show(ui, |ui| {
                    show_clips_editor(ui, &mut anim, &mut self.new_clip_name, locale);
                });

            egui::CollapsingHeader::new(t(TextKey::AnimTriggersSection))
                .id_salt("anim_studio_triggers")
                .default_open(true)
                .show(ui, |ui| {
                    animation_triggers_ui(ui, &mut anim, locale);
                });

            if anim != original && anim.validate().is_ok() {
                self.commit_animation(doc, anim)?;
            }
        }

        Ok(assets_changed)
    }

    fn resolve_target(
        &self,
        doc: &Document,
    ) -> Option<(String, Option<Sprite>, Option<SpriteAnimation>)> {
        match self.target {
            TargetKind::Entity => {
                let entity = doc.selected()?;
                let sprite = doc.scene().entity_sprite(entity).cloned();
                let anim = doc.scene().entity_animation(entity).cloned();
                Some((entity.name.clone(), sprite, anim))
            }
            TargetKind::Character => {
                let key = self.character.as_ref()?;
                let template = doc.scene().characters.get(key)?;
                Some((
                    template.name.clone(),
                    template.sprite.clone(),
                    template.sprite_animation.clone(),
                ))
            }
        }
    }

    fn commit_animation(&self, doc: &mut Document, anim: SpriteAnimation) -> Result<(), UiMessage> {
        match self.target {
            TargetKind::Entity => {
                let Some(mut entity) = doc.selected().cloned() else {
                    return Ok(());
                };
                entity.sprite_animation = Some(anim);
                doc.edit(entity)
                    .map_err(|error| UiMessage::from(error.to_string()))
            }
            TargetKind::Character => {
                let Some(key) = self.character.as_ref() else {
                    return Ok(());
                };
                let Some(mut template) = doc.scene().characters.get(key).cloned() else {
                    return Ok(());
                };
                template.sprite_animation = Some(anim);
                doc.set_character(key, template)
                    .map_err(|error| UiMessage::from(error.to_string()))
            }
        }
    }

    fn apply_imported(
        &mut self,
        doc: &mut Document,
        imported: ImportedAnimation,
        logs: &LogBuffer,
        assets_changed: &mut bool,
    ) -> Result<(), UiMessage> {
        let sprite = Sprite {
            asset_id: Some(imported.asset_id),
            asset_path: None,
            color: [1.0; 4],
            size: imported.sprite_size,
        };
        self.preview_clip = imported.animation.initial_clip.clone();
        self.preview_frame = 0;
        self.accum_secs = 0.0;

        match self.target {
            TargetKind::Entity => {
                let Some(mut entity) = doc.selected().cloned() else {
                    return Ok(());
                };
                let name = entity.name.clone();
                entity.sprite = Some(sprite);
                entity.sprite_animation = Some(imported.animation);
                doc.edit(entity)
                    .map_err(|error| UiMessage::from(error.to_string()))?;
                logs.info(message!(AnimImportedLog, name));
            }
            TargetKind::Character => {
                let Some(key) = self.character.as_ref() else {
                    return Ok(());
                };
                let Some(mut template) = doc.scene().characters.get(key).cloned() else {
                    return Ok(());
                };
                let name = template.name.clone();
                template.sprite = Some(sprite);
                template.sprite_animation = Some(imported.animation);
                doc.set_character(key, template)
                    .map_err(|error| UiMessage::from(error.to_string()))?;
                logs.info(message!(AnimImportedLog, name));
            }
        }
        *assets_changed = true;
        Ok(())
    }

    fn poll_import(&mut self, doc: &Document) -> Result<Option<ImportedAnimation>, UiMessage> {
        let Some(pending) = self.pending_import.as_mut() else {
            return Ok(None);
        };
        let asset_root = doc.asset_root();
        let outcome = match pending {
            PendingImport::SpriteSheet(rx) => match rx.get_mut().ok().map(|r| r.try_recv()) {
                Some(Ok(Some(path))) => Some(import_sprite_sheet_png(
                    &asset_root,
                    &path,
                    self.import_columns,
                    self.import_rows,
                    self.import_fps,
                    self.import_looping,
                )),
                Some(Ok(None)) | Some(Err(TryRecvError::Disconnected)) => {
                    self.pending_import = None;
                    return Ok(None);
                }
                _ => return Ok(None),
            },
            PendingImport::FramePngs(rx) => match rx.get_mut().ok().map(|r| r.try_recv()) {
                Some(Ok(Some(paths))) => Some(import_frame_pngs(
                    &asset_root,
                    &paths,
                    "frames_anim",
                    self.import_fps,
                    self.import_looping,
                )),
                Some(Ok(None)) | Some(Err(TryRecvError::Disconnected)) => {
                    self.pending_import = None;
                    return Ok(None);
                }
                _ => return Ok(None),
            },
            PendingImport::AnimatedGif(rx) => match rx.get_mut().ok().map(|r| r.try_recv()) {
                Some(Ok(Some(path))) => {
                    Some(import_animated_gif(&asset_root, &path, self.import_looping))
                }
                Some(Ok(None)) | Some(Err(TryRecvError::Disconnected)) => {
                    self.pending_import = None;
                    return Ok(None);
                }
                _ => return Ok(None),
            },
        };
        self.pending_import = None;
        match outcome {
            Some(Ok(imported)) => Ok(Some(imported)),
            Some(Err(err)) => Err(UiMessage::from(err)),
            None => Ok(None),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn show_live_preview(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        viewport: &mut Viewport,
        sprite: &Sprite,
        anim: &SpriteAnimation,
        logs: &LogBuffer,
        locale: Locale,
    ) {
        let t = |key| tr(locale, key);
        if !anim.clips.contains_key(&self.preview_clip) {
            self.preview_clip = anim.initial_clip.clone();
            self.preview_frame = 0;
            self.accum_secs = 0.0;
        }
        let Some(clip) = anim.clips.get(&self.preview_clip) else {
            return;
        };

        let now = ui.input(|i| i.time);
        if self.playing && !clip.frames.is_empty() && clip.fps > 0 {
            if let Some(prev) = self.last_time {
                let dt = (now - prev).clamp(0.0, 0.25);
                self.accum_secs += dt;
                let frame_time = 1.0 / f64::from(clip.fps);
                while self.accum_secs >= frame_time {
                    self.accum_secs -= frame_time;
                    if self.preview_frame + 1 < clip.frames.len() {
                        self.preview_frame += 1;
                    } else if clip.looping {
                        self.preview_frame = 0;
                    }
                }
            }
            ui.ctx().request_repaint();
        }
        self.last_time = Some(now);
        if !clip.frames.is_empty() {
            self.preview_frame = self.preview_frame.min(clip.frames.len() - 1);
        }

        ui.label(t(TextKey::AnimLivePreview));
        ui.horizontal(|ui| {
            let preview_size = Vec2::splat(88.0);
            let (rect, _) = ui.allocate_exact_size(preview_size, Sense::hover());
            ui.painter()
                .rect_filled(rect, 4.0, Color32::from_rgb(28, 32, 42));
            if let Some((tex_id, tex_size)) = viewport.sprite_preview(ui, doc, sprite, logs) {
                let sheet_size = sprite
                    .asset_id
                    .as_ref()
                    .and_then(|id| {
                        nova_assets::AssetRegistry::load_imported_dir(&doc.asset_root())
                            .ok()
                            .and_then(|reg| match reg.get(id).map(|rec| &rec.metadata) {
                                Some(nova_assets::AssetMetadata::Texture2d {
                                    width,
                                    height,
                                    ..
                                }) if *width > 0 && *height > 0 => {
                                    Some(Vec2::new(*width as f32, *height as f32))
                                }
                                _ => None,
                            })
                    })
                    .unwrap_or(tex_size);
                if sheet_size.x > 0.0 && sheet_size.y > 0.0 {
                    let frame_idx = clip.frames.get(self.preview_frame).copied().unwrap_or(0);
                    let uv = anim.frames.rect(frame_idx).map_or(
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        |r| {
                            Rect::from_min_max(
                                Pos2::new(
                                    r.origin[0] as f32 / sheet_size.x,
                                    r.origin[1] as f32 / sheet_size.y,
                                ),
                                Pos2::new(
                                    (r.origin[0] + r.size[0]) as f32 / sheet_size.x,
                                    (r.origin[1] + r.size[1]) as f32 / sheet_size.y,
                                ),
                            )
                        },
                    );
                    ui.painter()
                        .image(tex_id, rect.shrink(4.0), uv, Color32::WHITE);
                }
            }
            ui.painter().rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
                StrokeKind::Inside,
            );

            ui.vertical(|ui| {
                egui::ComboBox::from_id_salt("anim_preview_clip")
                    .selected_text(&self.preview_clip)
                    .show_ui(ui, |ui| {
                        for name in anim.clips.keys() {
                            if ui
                                .selectable_value(&mut self.preview_clip, name.clone(), name)
                                .clicked()
                            {
                                self.preview_frame = 0;
                                self.accum_secs = 0.0;
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    if ui
                        .button(if self.playing {
                            t(TextKey::AnimPause)
                        } else {
                            t(TextKey::Play)
                        })
                        .clicked()
                    {
                        self.playing = !self.playing;
                    }
                    if ui.small_button(t(TextKey::AnimStepPrev)).clicked()
                        && !clip.frames.is_empty()
                    {
                        self.playing = false;
                        self.preview_frame = if self.preview_frame == 0 {
                            clip.frames.len() - 1
                        } else {
                            self.preview_frame - 1
                        };
                    }
                    if ui.small_button(t(TextKey::AnimStepNext)).clicked()
                        && !clip.frames.is_empty()
                    {
                        self.playing = false;
                        self.preview_frame = (self.preview_frame + 1) % clip.frames.len();
                    }
                });
                let shown_frame = clip.frames.get(self.preview_frame).copied().unwrap_or(0);
                ui.weak(format!(
                    "{}/{} (#{shown_frame}) · {} FPS",
                    self.preview_frame + 1,
                    clip.frames.len().max(1),
                    clip.fps
                ));
            });
        });
    }

    fn show_pixel_creator(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        locale: Locale,
    ) -> Result<Option<ImportedAnimation>, UiMessage> {
        let t = |key| tr(locale, key);
        ui.horizontal(|ui| {
            ui.label(t(TextKey::AnimName));
            ui.add(egui::TextEdit::singleline(&mut self.draft_name).desired_width(130.0));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(t(TextKey::AnimCanvasSize));
            for size in [8u32, 16, 24, 32] {
                if ui
                    .selectable_label(self.canvas_size == size, format!("{size}x{size}"))
                    .clicked()
                    && self.canvas_size != size
                {
                    let old_size = self.canvas_size as usize;
                    let new_size = size as usize;
                    let copy = old_size.min(new_size);
                    for frame in &mut self.draft_frames {
                        let mut resized = vec![[0, 0, 0, 0]; new_size * new_size];
                        for y in 0..copy {
                            for x in 0..copy {
                                resized[y * new_size + x] = frame[y * old_size + x];
                            }
                        }
                        *frame = resized;
                    }
                    self.canvas_size = size;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                DragValue::new(&mut self.draft_fps)
                    .range(1..=60)
                    .prefix("FPS "),
            );
            ui.checkbox(&mut self.draft_looping, t(TextKey::Looping));
        });

        // Drawing tools & palette
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut self.draw_tool,
                DrawTool::Pencil,
                t(TextKey::AnimToolPencil),
            );
            ui.selectable_value(
                &mut self.draw_tool,
                DrawTool::Eraser,
                t(TextKey::AnimToolEraser),
            );
            ui.selectable_value(
                &mut self.draw_tool,
                DrawTool::Fill,
                t(TextKey::AnimToolFill),
            );
            egui::color_picker::color_edit_button_srgba(
                ui,
                &mut self.draw_color,
                egui::color_picker::Alpha::Opaque,
            );
        });
        ui.horizontal_wrapped(|ui| {
            for swatch in [
                Color32::from_rgb(255, 255, 255),
                Color32::from_rgb(30, 34, 44),
                Color32::from_rgb(239, 83, 80),
                Color32::from_rgb(255, 193, 7),
                Color32::from_rgb(102, 187, 106),
                Color32::from_rgb(76, 175, 255),
                Color32::from_rgb(171, 71, 188),
            ] {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                ui.painter().rect_filled(r, 2.0, swatch);
                if self.draw_color == swatch {
                    ui.painter().rect_stroke(
                        r,
                        2.0,
                        Stroke::new(2.0_f32, Color32::YELLOW),
                        StrokeKind::Inside,
                    );
                }
                if resp.clicked() {
                    self.draw_color = swatch;
                    self.draw_tool = DrawTool::Pencil;
                }
            }
        });

        // Frame strip controls
        if self.draft_frames.is_empty() {
            self.draft_frames.push(vec![
                [0, 0, 0, 0];
                (self.canvas_size * self.canvas_size) as usize
            ]);
        }
        self.draft_active_frame = self.draft_active_frame.min(self.draft_frames.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.draft_frames.len() {
                ui.selectable_value(&mut self.draft_active_frame, i, format!("#{i}"));
            }
            if ui.small_button(t(TextKey::AddFrame)).clicked() {
                self.draft_frames.push(vec![
                    [0, 0, 0, 0];
                    (self.canvas_size * self.canvas_size) as usize
                ]);
                self.draft_active_frame = self.draft_frames.len() - 1;
                self.draft_dirty = true;
            }
            if ui.small_button(t(TextKey::AnimDuplicateFrame)).clicked() {
                let cloned = self.draft_frames[self.draft_active_frame].clone();
                self.draft_frames
                    .insert(self.draft_active_frame + 1, cloned);
                self.draft_active_frame += 1;
                self.draft_dirty = true;
            }
            if ui.small_button(t(TextKey::AnimClearFrame)).clicked() {
                self.draft_frames[self.draft_active_frame].fill([0, 0, 0, 0]);
                self.draft_dirty = true;
            }
            if ui
                .add_enabled(
                    self.draft_frames.len() > 1,
                    egui::Button::new(t(TextKey::RemoveFrame)).small(),
                )
                .clicked()
            {
                self.draft_frames.remove(self.draft_active_frame);
                self.draft_active_frame = self
                    .draft_active_frame
                    .min(self.draft_frames.len().saturating_sub(1));
                self.draft_dirty = true;
            }
        });

        // Interactive pixel grid canvas
        let side = 160.0f32;
        let (canvas_rect, response) =
            ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
        let n = self.canvas_size as usize;
        let cell = side / (n as f32);
        let painter = ui.painter_at(canvas_rect);

        if let Some(pos) = response.interact_pointer_pos() {
            if response.clicked() || response.dragged() {
                let gx = ((pos.x - canvas_rect.min.x) / cell).floor() as isize;
                let gy = ((pos.y - canvas_rect.min.y) / cell).floor() as isize;
                if gx >= 0 && gy >= 0 && (gx as usize) < n && (gy as usize) < n {
                    let color = match self.draw_tool {
                        DrawTool::Pencil | DrawTool::Fill => self.draw_color.to_array(),
                        DrawTool::Eraser => [0, 0, 0, 0],
                    };
                    let frame = &mut self.draft_frames[self.draft_active_frame];
                    if self.draw_tool == DrawTool::Fill {
                        if response.clicked() {
                            flood_fill(frame, n, gx as usize, gy as usize, color);
                            self.draft_dirty = true;
                        }
                    } else {
                        frame[(gy as usize) * n + (gx as usize)] = color;
                        self.draft_dirty = true;
                    }
                }
            }
        }

        let frame = &self.draft_frames[self.draft_active_frame];
        for y in 0..n {
            for x in 0..n {
                let min = Pos2::new(
                    canvas_rect.min.x + (x as f32) * cell,
                    canvas_rect.min.y + (y as f32) * cell,
                );
                let pixel_rect = Rect::from_min_size(min, Vec2::splat(cell));
                let checker = if (x + y) % 2 == 0 {
                    Color32::from_rgb(42, 46, 56)
                } else {
                    Color32::from_rgb(52, 56, 68)
                };
                painter.rect_filled(pixel_rect, 0.0, checker);
                let px = frame[y * n + x];
                if px[3] > 0 {
                    painter.rect_filled(
                        pixel_rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]),
                    );
                }
            }
        }
        painter.rect_stroke(
            canvas_rect,
            0.0,
            Stroke::new(1.0_f32, Color32::from_gray(110)),
            StrokeKind::Inside,
        );

        let name = self.draft_name.trim();
        if ui
            .add_enabled(
                !name.is_empty(),
                egui::Button::new(t(TextKey::AnimSaveAndAttach)),
            )
            .clicked()
        {
            let frames: Vec<RgbaFrame> = self
                .draft_frames
                .iter()
                .map(|pixels| RgbaFrame {
                    width: self.canvas_size,
                    height: self.canvas_size,
                    rgba: pixels.iter().flat_map(|p| *p).collect(),
                })
                .collect();
            let imported = save_authored_frames(
                &doc.asset_root(),
                name,
                &frames,
                self.draft_fps,
                self.draft_looping,
            )
            .map_err(UiMessage::from)?;
            self.draft_dirty = false;
            return Ok(Some(imported));
        }

        Ok(None)
    }
}

fn flood_fill(frame: &mut [[u8; 4]], size: usize, sx: usize, sy: usize, replacement: [u8; 4]) {
    let target = frame[sy * size + sx];
    if target == replacement {
        return;
    }
    let mut stack = vec![(sx, sy)];
    while let Some((x, y)) = stack.pop() {
        let idx = y * size + x;
        if frame[idx] != target {
            continue;
        }
        frame[idx] = replacement;
        if x > 0 {
            stack.push((x - 1, y));
        }
        if x + 1 < size {
            stack.push((x + 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if y + 1 < size {
            stack.push((x, y + 1));
        }
    }
}

fn show_clips_editor(
    ui: &mut Ui,
    animation: &mut SpriteAnimation,
    new_clip: &mut String,
    locale: Locale,
) {
    let t = |key| tr(locale, key);
    let max_frames = match &animation.frames {
        SpriteFrames::Grid { columns, rows, .. } => columns.saturating_mul(*rows),
        SpriteFrames::Rects(rects) => rects.len() as u32,
    };
    match &mut animation.frames {
        SpriteFrames::Grid {
            frame_size,
            columns,
            rows,
        } => {
            ui.horizontal_wrapped(|ui| {
                ui.label(t(TextKey::GridFrame));
                ui.add(DragValue::new(&mut frame_size[0]).range(1..=u32::MAX));
                ui.add(DragValue::new(&mut frame_size[1]).range(1..=u32::MAX));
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
    }
    egui::ComboBox::new("anim_studio_initial_clip", t(TextKey::InitialClip))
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
            .id_salt(("anim_studio_clip", name))
            .default_open(name == &animation.initial_clip)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(DragValue::new(&mut clip.fps).range(1..=60).prefix("FPS "));
                    ui.checkbox(&mut clip.looping, t(TextKey::Looping));
                    if max_frames > 0 && ui.small_button(t(TextKey::AnimFillFrames)).clicked() {
                        clip.frames = (0..max_frames).collect();
                    }
                });
                let mut remove_frame = None;
                let frame_len = clip.frames.len();
                ui.horizontal_wrapped(|ui| {
                    for (index, frame) in clip.frames.iter_mut().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.add(DragValue::new(frame).range(0..=max_frames.saturating_sub(1)));
                            if frame_len > 1 && ui.small_button("x").clicked() {
                                remove_frame = Some(index);
                            }
                        });
                    }
                });
                if let Some(index) = remove_frame {
                    clip.frames.remove(index);
                }
                ui.horizontal(|ui| {
                    if ui.small_button(t(TextKey::AddFrame)).clicked() {
                        let next = clip
                            .frames
                            .last()
                            .map_or(0, |last| (last + 1) % max_frames.max(1));
                        clip.frames.push(next);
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
        animation.triggers.retain(|trigger| trigger.clip != name);
        for trigger in &mut animation.triggers {
            if trigger.return_to_clip.as_deref() == Some(name.as_str()) {
                trigger.return_to_clip = None;
            }
        }
        if name == animation.initial_clip {
            if let Some(next) = animation.clips.keys().next() {
                animation.initial_clip.clone_from(next);
            }
        }
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(new_clip).hint_text(t(TextKey::NewClipName)));
        let trimmed = new_clip.trim();
        if ui
            .add_enabled(
                !trimmed.is_empty() && !animation.clips.contains_key(trimmed),
                egui::Button::new(t(TextKey::AddClip)),
            )
            .clicked()
        {
            animation.clips.insert(
                trimmed.to_owned(),
                SpriteClip {
                    frames: vec![0],
                    fps: 8,
                    looping: true,
                },
            );
            new_clip.clear();
        }
    });
}

pub(crate) fn animation_triggers_ui(ui: &mut Ui, animation: &mut SpriteAnimation, locale: Locale) {
    let t = |key| tr(locale, key);
    let clip_names: Vec<String> = animation.clips.keys().cloned().collect();
    let mut remove_idx = None;

    for (idx, trigger) in animation.triggers.iter_mut().enumerate() {
        ui.push_id(("anim_trigger", idx), |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let current_kind = condition_kind(&trigger.condition);
                    egui::ComboBox::from_id_salt("cond_kind")
                        .selected_text(t(condition_label_key(current_kind)))
                        .show_ui(ui, |ui| {
                            for kind in ALL_CONDITION_KINDS {
                                if ui
                                    .selectable_label(
                                        current_kind == kind,
                                        t(condition_label_key(kind)),
                                    )
                                    .clicked()
                                    && current_kind != kind
                                {
                                    trigger.condition = default_condition(kind);
                                }
                            }
                        });
                    if ui.small_button(t(TextKey::AnimRemoveTrigger)).clicked() {
                        remove_idx = Some(idx);
                    }
                });

                match &mut trigger.condition {
                    AnimationTriggerCondition::OnTimer {
                        interval_secs,
                        repeating,
                    } => {
                        ui.horizontal(|ui| {
                            ui.add(
                                DragValue::new(interval_secs)
                                    .speed(0.1)
                                    .range(0.05..=3600.0)
                                    .prefix(format!("{} ", t(TextKey::AnimIntervalSecs))),
                            );
                            ui.checkbox(repeating, t(TextKey::AnimRepeating));
                        });
                    }
                    AnimationTriggerCondition::OnTriggerEnter { other_name }
                    | AnimationTriggerCondition::OnCollisionEnter { other_name } => {
                        let mut text = other_name.clone().unwrap_or_default();
                        ui.horizontal(|ui| {
                            ui.label(t(TextKey::AnimOtherEntityFilter));
                            if ui
                                .add(egui::TextEdit::singleline(&mut text).desired_width(120.0))
                                .changed()
                            {
                                *other_name = (!text.trim().is_empty()).then_some(text);
                            }
                        });
                    }
                    AnimationTriggerCondition::OnInputAction {
                        action,
                        just_pressed,
                    } => {
                        ui.horizontal(|ui| {
                            ui.label(t(TextKey::AnimInputActionName));
                            ui.add(egui::TextEdit::singleline(action).desired_width(110.0));
                            ui.checkbox(just_pressed, t(TextKey::AnimJustPressed));
                        });
                    }
                    AnimationTriggerCondition::OnCustomEvent { name } => {
                        ui.horizontal(|ui| {
                            ui.label(t(TextKey::AnimCustomEventName));
                            ui.add(egui::TextEdit::singleline(name).desired_width(130.0));
                        });
                    }
                    AnimationTriggerCondition::OnStart
                    | AnimationTriggerCondition::OnIdle
                    | AnimationTriggerCondition::OnMove
                    | AnimationTriggerCondition::OnInteract
                    | AnimationTriggerCondition::OnAttack => {}
                }

                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::new("target_clip", t(TextKey::AnimTriggerClip))
                        .selected_text(&trigger.clip)
                        .show_ui(ui, |ui| {
                            for name in &clip_names {
                                ui.selectable_value(&mut trigger.clip, name.clone(), name);
                            }
                        });
                    let ret_label = trigger
                        .return_to_clip
                        .as_deref()
                        .unwrap_or(t(TextKey::AnimTriggerReturnNone));
                    egui::ComboBox::new("return_clip", t(TextKey::AnimTriggerReturnTo))
                        .selected_text(ret_label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut trigger.return_to_clip,
                                None,
                                t(TextKey::AnimTriggerReturnNone),
                            );
                            for name in &clip_names {
                                ui.selectable_value(
                                    &mut trigger.return_to_clip,
                                    Some(name.clone()),
                                    name,
                                );
                            }
                        });
                    ui.add(
                        DragValue::new(&mut trigger.priority)
                            .range(-100..=100)
                            .prefix(format!("{} ", t(TextKey::AnimTriggerPriority))),
                    );
                });
            });
        });
    }

    if let Some(idx) = remove_idx {
        animation.triggers.remove(idx);
    }

    if ui
        .add_enabled(
            !clip_names.is_empty(),
            egui::Button::new(t(TextKey::AnimAddTrigger)),
        )
        .clicked()
    {
        let default_clip = clip_names
            .first()
            .cloned()
            .unwrap_or_else(|| animation.initial_clip.clone());
        animation.triggers.push(AnimationTrigger {
            condition: AnimationTriggerCondition::OnMove,
            clip: default_clip,
            return_to_clip: Some(animation.initial_clip.clone()),
            priority: 0,
        });
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ConditionKind {
    Start,
    Timer,
    TriggerEnter,
    CollisionEnter,
    Idle,
    Move,
    Interact,
    Attack,
    InputAction,
    CustomEvent,
}

const ALL_CONDITION_KINDS: [ConditionKind; 10] = [
    ConditionKind::Start,
    ConditionKind::Timer,
    ConditionKind::TriggerEnter,
    ConditionKind::CollisionEnter,
    ConditionKind::Idle,
    ConditionKind::Move,
    ConditionKind::Interact,
    ConditionKind::Attack,
    ConditionKind::InputAction,
    ConditionKind::CustomEvent,
];

fn condition_kind(cond: &AnimationTriggerCondition) -> ConditionKind {
    match cond {
        AnimationTriggerCondition::OnStart => ConditionKind::Start,
        AnimationTriggerCondition::OnTimer { .. } => ConditionKind::Timer,
        AnimationTriggerCondition::OnTriggerEnter { .. } => ConditionKind::TriggerEnter,
        AnimationTriggerCondition::OnCollisionEnter { .. } => ConditionKind::CollisionEnter,
        AnimationTriggerCondition::OnIdle => ConditionKind::Idle,
        AnimationTriggerCondition::OnMove => ConditionKind::Move,
        AnimationTriggerCondition::OnInteract => ConditionKind::Interact,
        AnimationTriggerCondition::OnAttack => ConditionKind::Attack,
        AnimationTriggerCondition::OnInputAction { .. } => ConditionKind::InputAction,
        AnimationTriggerCondition::OnCustomEvent { .. } => ConditionKind::CustomEvent,
    }
}

fn condition_label_key(kind: ConditionKind) -> TextKey {
    match kind {
        ConditionKind::Start => TextKey::AnimCondOnStart,
        ConditionKind::Timer => TextKey::AnimCondOnTimer,
        ConditionKind::TriggerEnter => TextKey::AnimCondOnTriggerEnter,
        ConditionKind::CollisionEnter => TextKey::AnimCondOnCollisionEnter,
        ConditionKind::Idle => TextKey::AnimCondOnIdle,
        ConditionKind::Move => TextKey::AnimCondOnMove,
        ConditionKind::Interact => TextKey::AnimCondOnInteract,
        ConditionKind::Attack => TextKey::AnimCondOnAttack,
        ConditionKind::InputAction => TextKey::AnimCondOnInputAction,
        ConditionKind::CustomEvent => TextKey::AnimCondOnCustomEvent,
    }
}

fn default_condition(kind: ConditionKind) -> AnimationTriggerCondition {
    match kind {
        ConditionKind::Start => AnimationTriggerCondition::OnStart,
        ConditionKind::Timer => AnimationTriggerCondition::OnTimer {
            interval_secs: 2.0,
            repeating: true,
        },
        ConditionKind::TriggerEnter => {
            AnimationTriggerCondition::OnTriggerEnter { other_name: None }
        }
        ConditionKind::CollisionEnter => {
            AnimationTriggerCondition::OnCollisionEnter { other_name: None }
        }
        ConditionKind::Idle => AnimationTriggerCondition::OnIdle,
        ConditionKind::Move => AnimationTriggerCondition::OnMove,
        ConditionKind::Interact => AnimationTriggerCondition::OnInteract,
        ConditionKind::Attack => AnimationTriggerCondition::OnAttack,
        ConditionKind::InputAction => AnimationTriggerCondition::OnInputAction {
            action: "jump".into(),
            just_pressed: true,
        },
        ConditionKind::CustomEvent => AnimationTriggerCondition::OnCustomEvent {
            name: "custom".into(),
        },
    }
}
