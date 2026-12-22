use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, Image, ImageFormat, ImageSampler, ImageType},
    math::{Affine2, Vec2},
};
use egui::{pos2, vec2, Color32, Pos2, Rect, Shape, Stroke, TextureHandle, Ui};
use nova_assets::{resolve_legacy_texture_path, AssetKind, AssetRegistry};
use nova_core::tilemap::{nova_palette_tile, DEFAULT_TILE_COLOR};
use nova_core::{
    AtmospherePreset, Collider, EntityId, Environment, Scene, Sprite, StageBackground,
    TileLayerKind, Tilemap,
};
use nova_editor::i18n::{tr, Locale, TextKey};

use crate::console::LogBuffer;
use crate::document::Document;
use crate::tilemap::{paint_camera_frame, primary_pan};

const GRID_STEP: f32 = 32.0;
const MIN_ZOOM: f32 = 0.01;

pub(crate) struct Viewport {
    pan: egui::Vec2,
    zoom: f32,
    assets: Option<AssetRegistry>,
    loaded_registry: bool,
    textures: HashMap<PathBuf, Option<ViewportTexture>>,
    snap_to_grid: bool,
    show_grid: bool,
    drag: Option<MoveDrag>,
    space_pan: bool,
    fit_stage: bool,
}

struct ViewportTexture {
    handle: TextureHandle,
    source_size: egui::Vec2,
}

struct MoveDrag {
    id: EntityId,
    pointer: Pos2,
    translation: Vec2,
    preview: Vec2,
    parent: Affine2,
    zoom: f32,
}

impl MoveDrag {
    fn update_preview(&mut self, pointer: Option<Pos2>, snap: bool) {
        if let Some(translation) = pointer
            .map(|pointer| self.translation_at(pointer, snap))
            .filter(|translation| translation.is_finite())
        {
            self.preview = translation;
        }
    }

    fn translation_at(&self, pointer: Pos2, snap: bool) -> Vec2 {
        let delta = (pointer - self.pointer) / self.zoom;
        if delta == egui::Vec2::ZERO {
            return self.translation;
        }
        let world_delta = Vec2::new(delta.x, -delta.y);
        let inverse = self.parent.inverse();
        if snap {
            let end = self.parent.transform_point2(self.translation) + world_delta;
            let snapped = (end / GRID_STEP).round() * GRID_STEP;
            inverse.transform_point2(snapped)
        } else {
            self.translation + inverse.transform_vector2(world_delta)
        }
    }
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            pan: egui::Vec2::ZERO,
            zoom: 1.0,
            assets: None,
            loaded_registry: false,
            textures: HashMap::new(),
            snap_to_grid: false,
            show_grid: true,
            drag: None,
            space_pan: false,
            fit_stage: false,
        }
    }
}

impl Viewport {
    pub(crate) fn preview_stage(&mut self) {
        self.fit_stage = true;
    }

    pub(crate) fn sprite_preview(
        &mut self,
        ui: &Ui,
        doc: &Document,
        sprite: &Sprite,
        logs: &LogBuffer,
    ) -> Option<(egui::TextureId, egui::Vec2)> {
        self.texture(ui.ctx(), &doc.scene_dir(), &doc.asset_root(), sprite, logs)
            .map(|texture| (texture.handle.id(), texture.handle.size_vec2()))
    }

    pub(crate) fn zoom(&self) -> f32 {
        self.zoom
    }

    pub(crate) fn zoom_in(&mut self) {
        self.zoom = (self.zoom * 1.25).clamp(MIN_ZOOM, 16.0);
    }

    pub(crate) fn zoom_out(&mut self) {
        self.zoom = (self.zoom / 1.25).clamp(MIN_ZOOM, 16.0);
    }

    pub(crate) fn set_show_grid(&mut self, show: bool) {
        self.show_grid = show;
    }

    pub(crate) fn view_controls(&mut self, ui: &mut Ui, locale: Locale) {
        let t = |key| tr(locale, key);
        if ui.button(t(TextKey::ResetView)).clicked() {
            self.reset_view();
        }
        ui.checkbox(&mut self.snap_to_grid, t(TextKey::SnapToGrid));
        ui.weak(t(TextKey::ViewportHelp));
    }

    pub(crate) fn reset_view(&mut self) {
        self.pan = egui::Vec2::ZERO;
        self.zoom = 1.0;
        self.drag = None;
    }

    pub(crate) fn clear_assets(&mut self) {
        self.assets = None;
        self.loaded_registry = false;
        self.textures.clear();
    }

    pub(crate) fn display_preview(
        &mut self,
        painter: &egui::Painter,
        frame: Rect,
        resolution: (u32, u32),
        doc: &Document,
        map: Option<&Tilemap>,
        logs: &LogBuffer,
    ) {
        let scene = doc.scene();
        let map = map.or(scene.tilemap.as_ref());
        let transforms = world_transforms(scene, None);
        let camera = display_camera(scene, map, &transforms, resolution);
        let project = |world: Vec2| {
            let point = camera.transform_point2(world);
            frame.center() + vec2(point.x, -point.y) * (frame.height() / resolution.1 as f32)
        };
        let scene_dir = doc.scene_dir();
        let asset_root = doc.asset_root();
        let palette = scene
            .environment
            .as_ref()
            .map_or_else(|| AtmospherePreset::Default.palette(), Environment::palette);
        let ambient = palette
            .ambient_tint
            .map(|channel| channel * palette.light_intensity);
        let [r, g, b] = palette.background_color;
        painter.rect_filled(
            frame,
            0.0,
            Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8),
        );
        if let Some((stage, background)) = scene.stage.as_ref().and_then(|stage| {
            stage
                .background
                .as_ref()
                .map(|background| (stage, background))
        }) {
            let (asset_id, asset_path) = match background {
                StageBackground::Asset(id) => (Some(id.clone()), None),
                StageBackground::Path(path) => (None, Some(path.clone())),
            };
            let sprite = Sprite {
                asset_id,
                asset_path,
                color: [1.0; 4],
                size: stage.size,
            };
            let points = quad(Vec2::from_array(stage.size)).map(project);
            if let Some(texture) =
                self.texture(painter.ctx(), &scene_dir, &asset_root, &sprite, logs)
            {
                paint_sprite(
                    painter,
                    points,
                    sprite_tint([ambient[0], ambient[1], ambient[2], 1.0]),
                    texture.handle.id(),
                    FULL_UV,
                );
            }
        }
        let mut tile_layers = map
            .into_iter()
            .flat_map(|map| map.layers.iter().enumerate())
            .filter(|(_, layer)| {
                layer.visible && layer.opacity > 0.0 && layer.kind != TileLayerKind::Collision
            })
            .collect::<Vec<_>>();
        tile_layers
            .sort_by_key(|(_, layer)| (layer.kind == TileLayerKind::Overhead, layer.z_order));
        let paint_tiles = |viewport: &mut Self, overhead| {
            let Some(map) = map else { return };
            let inverse = camera.inverse();
            let corners = quad(Vec2::new(resolution.0 as f32, resolution.1 as f32))
                .map(|point| inverse.transform_point2(point));
            let min = corners
                .into_iter()
                .fold(Vec2::splat(f32::INFINITY), Vec2::min);
            let max = corners
                .into_iter()
                .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max);
            let tile_size = Vec2::new(map.tile_size[0] as f32, map.tile_size[1] as f32);
            let xs = ((min.x / tile_size.x).floor() as u32).min(map.width)
                ..((max.x / tile_size.x).ceil() as u32).min(map.width);
            let ys = ((-max.y / tile_size.y).floor() as u32).min(map.height)
                ..((-min.y / tile_size.y).ceil() as u32).min(map.height);
            let sets: HashMap<_, _> = map.tilesets.iter().map(|set| (set.id, set)).collect();
            for &(index, layer) in &tile_layers {
                if (layer.kind == TileLayerKind::Overhead) != overhead {
                    continue;
                }
                for y in ys.clone() {
                    for x in xs.clone() {
                        let Some(cell) = map.get(index, x, y) else {
                            continue;
                        };
                        let center = Vec2::new(x as f32 + 0.5, -(y as f32 + 0.5)) * tile_size;
                        let points = quad(tile_size).map(|point| project(center + point));
                        let Some(set) = sets.get(&cell.tileset_id) else {
                            continue;
                        };
                        let sprite = Sprite {
                            asset_id: set.asset_id.clone(),
                            asset_path: set.asset_path.clone(),
                            color: [1.0; 4],
                            size: tile_size.to_array(),
                        };
                        if let Some(texture) =
                            viewport.texture(painter.ctx(), &scene_dir, &asset_root, &sprite, logs)
                        {
                            let [width, height] = set.tile_size;
                            let uv = atlas_uv(
                                [
                                    cell.tile_id % set.columns * width,
                                    cell.tile_id / set.columns * height,
                                ],
                                [width, height],
                                texture.source_size,
                            );
                            let tint =
                                sprite_tint([ambient[0], ambient[1], ambient[2], layer.opacity]);
                            paint_sprite(painter, points, tint, texture.handle.id(), uv);
                        } else {
                            let palette = (cell.tileset_id == 0)
                                .then(|| nova_palette_tile(cell.tile_id))
                                .flatten();
                            let [r, g, b] = palette.map_or(DEFAULT_TILE_COLOR, |tile| tile.color);
                            let tint = sprite_tint([
                                r as f32 / 255.0 * ambient[0],
                                g as f32 / 255.0 * ambient[1],
                                b as f32 / 255.0 * ambient[2],
                                layer.opacity,
                            ]);
                            paint_flat_sprite(painter, points, tint);
                        }
                    }
                }
            }
        };
        paint_tiles(self, false);
        for entity in scene.entities() {
            let Some(sprite) = scene.entity_sprite(entity) else {
                continue;
            };
            let world = transforms[&entity.id()];
            let points = quad(Vec2::from_array(sprite.size))
                .map(|point| project(world.transform_point2(point)));
            if !points.iter().all(|point| point.is_finite()) {
                continue;
            }
            let [r, g, b, a] = sprite.color;
            let tint = sprite_tint([r * ambient[0], g * ambient[1], b * ambient[2], a]);
            if let Some(texture) =
                self.texture(painter.ctx(), &scene_dir, &asset_root, sprite, logs)
            {
                let uv = scene
                    .entity_animation(entity)
                    .and_then(|animation| {
                        let index = *animation
                            .clips
                            .get(&animation.initial_clip)?
                            .frames
                            .first()?;
                        animation.frames.rect(index)
                    })
                    .map_or(FULL_UV, |frame| {
                        atlas_uv(frame.origin, frame.size, texture.source_size)
                    });
                paint_sprite(painter, points, tint, texture.handle.id(), uv);
            } else {
                paint_flat_sprite(painter, points, tint);
            }
        }
        paint_tiles(self, true);
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        map: Option<&Tilemap>,
        has_inspector_edits: bool,
        logs: &LogBuffer,
    ) -> Result<(), String> {
        let (response, painter) =
            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let primary = egui::PointerButton::Primary;
        let rect = response.rect;
        let panning = primary_pan(&response, &mut self.space_pan);
        let starting = response.drag_started_by(primary) && !panning;
        if self.drag.is_none() && !starting {
            if response.dragged_by(egui::PointerButton::Middle)
                || response.dragged_by(egui::PointerButton::Secondary)
                || panning && response.dragged_by(primary)
            {
                self.pan += response.drag_delta();
            }
            if let Some(cursor) = response.hover_pos() {
                let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                let old = self.zoom;
                self.zoom = (old * (scroll * 0.005).exp()).clamp(MIN_ZOOM, 16.0);
                self.pan += (cursor - rect.center() - self.pan) * (1.0 - self.zoom / old);
            }
        }

        if std::mem::take(&mut self.fit_stage) {
            if let Some(stage) = &doc.scene().stage {
                self.reset_view();
                let fit = (rect.width() / stage.size[0]).min(rect.height() / stage.size[1]);
                self.zoom = (fit * 0.9).clamp(MIN_ZOOM, 16.0);
            }
        }
        let origin = rect.center() + self.pan;
        let mut grid = GRID_STEP * self.zoom;
        while grid < 16.0 {
            grid *= 2.0;
        }
        let scene = doc.scene();
        let scene_dir = doc.scene_dir();
        let asset_root = doc.asset_root();
        let palette = scene
            .environment
            .as_ref()
            .map_or_else(|| AtmospherePreset::Default.palette(), Environment::palette);
        let ambient = palette
            .ambient_tint
            .map(|channel| channel * palette.light_intensity);
        let [r, g, b] = palette.background_color;
        let clear = Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8);
        painter.rect_filled(rect, 0.0, clear);
        if let Some(stage) = &scene.stage {
            let size = vec2(stage.size[0], stage.size[1]) * self.zoom;
            if size.is_finite() {
                let bounds = Rect::from_center_size(origin, size);
                if let Some(background) = &stage.background {
                    let mut sprite = Sprite {
                        asset_id: None,
                        asset_path: None,
                        color: [ambient[0], ambient[1], ambient[2], 1.0],
                        size: stage.size,
                    };
                    match background {
                        StageBackground::Asset(id) => sprite.asset_id = Some(id.clone()),
                        StageBackground::Path(path) => sprite.asset_path = Some(path.clone()),
                    }
                    if let Some(texture) =
                        self.texture(ui.ctx(), &scene_dir, &asset_root, &sprite, logs)
                    {
                        painter.image(
                            texture.handle.id(),
                            bounds,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            sprite_tint(sprite.color),
                        );
                    }
                }
                painter.rect_stroke(
                    bounds,
                    0.0,
                    Stroke::new(1.0_f32, Color32::LIGHT_GRAY),
                    egui::StrokeKind::Inside,
                );
            }
            for (name, &[x, y]) in &stage.spawn_points {
                let point = origin + vec2(x, -y) * self.zoom;
                if rect.expand(12.0).contains(point) {
                    painter.circle_filled(point, 5.0, Color32::LIGHT_GREEN);
                    painter.text(
                        point + vec2(8.0, -8.0),
                        egui::Align2::LEFT_BOTTOM,
                        name,
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                    );
                }
            }
        }
        if self.show_grid {
            paint_grid(&painter, rect, origin, grid);
        }

        let mut transforms = world_transforms(doc.scene(), None);
        let cancelled = has_inspector_edits
            || ui.input(|input| !input.focused || input.key_pressed(egui::Key::Escape));
        if let Some(mut drag) = self.drag.take() {
            if !cancelled
                && doc.selected().is_some_and(|entity| {
                    entity.id() == drag.id
                        && entity.transform.translation == drag.translation.to_array()
                        && parent_transform(&transforms, entity.parent()) == drag.parent
                })
            {
                if response.drag_stopped_by(primary) {
                    doc.move_entity(drag.id, drag.preview.to_array())
                        .map_err(|error| error.to_string())?;
                    transforms = world_transforms(doc.scene(), None);
                } else if response.dragged_by(primary) {
                    drag.update_preview(response.interact_pointer_pos(), self.snap_to_grid);
                    transforms = world_transforms(doc.scene(), Some((drag.id, drag.preview)));
                    self.drag = Some(drag);
                }
            }
        }

        let scene = doc.scene();
        let click = response
            .interact_pointer_pos()
            .filter(|_| response.clicked_by(primary) && !panning);
        let drag_origin = (starting && !cancelled)
            .then(|| ui.input(|input| input.pointer.press_origin()))
            .flatten();
        let pick = click.or(drag_origin);
        let zoom = self.zoom;
        if let Some(map) = map.or(scene.tilemap.as_ref()) {
            let [width, height] = map.world_size();
            painter.rect_stroke(
                Rect::from_min_size(origin, vec2(width, height) * zoom),
                0.0,
                Stroke::new(1.5_f32, Color32::from_rgb(100, 128, 168)),
                egui::StrokeKind::Inside,
            );
            let explicit = scene
                .entities()
                .iter()
                .find(|entity| entity.camera.is_some());
            let camera = explicit.and_then(|entity| entity.camera.as_ref());
            let target_name = camera
                .and_then(|camera| camera.follow_target.as_deref())
                .or_else(|| map.camera.follow_player.then_some("Player"));
            let target = target_name
                .and_then(|name| scene.entities().iter().find(|entity| entity.name == name));
            let center = target.or(explicit).map_or([0.0; 2], |entity| {
                transforms[&entity.id()].translation.to_array()
            });
            let scale = camera.map_or(1.0, |camera| camera.zoom.recip());
            let clamp =
                map.camera.clamp_to_bounds || camera.is_some_and(|camera| camera.clamp_to_tilemap);
            paint_camera_frame(&painter, map, origin, zoom, center, scale, clamp);
        }
        let mut hit = None;
        let mut highlight = Vec::new();
        let mut handle = None;

        for entity in scene.entities() {
            let transform = transforms[&entity.id()];
            let project = |point: Vec2| {
                let world = transform.transform_point2(point);
                origin + vec2(world.x, -world.y) * zoom
            };
            let center = project(Vec2::ZERO);
            let mut outlines = Vec::new();
            let mut collider_hit = false;
            if let Some(sprite) = scene.entity_sprite(entity) {
                let points = quad(Vec2::from_array(sprite.size)).map(project);
                if points.iter().all(|point| point.is_finite()) {
                    let [r, g, b, a] = sprite.color;
                    let tint = sprite_tint([r * ambient[0], g * ambient[1], b * ambient[2], a]);
                    if let Some(texture) =
                        self.texture(ui.ctx(), &scene_dir, &asset_root, sprite, logs)
                    {
                        paint_sprite(&painter, points, tint, texture.handle.id(), FULL_UV);
                    } else {
                        paint_flat_sprite(&painter, points, tint);
                    }
                    outlines.push(points.to_vec());
                }
            }
            if let Some(collider) = entity.collider {
                let (points, hit) = collider_geometry(collider, center, zoom, pick);
                if points.iter().all(|point| point.is_finite()) {
                    painter.add(Shape::closed_line(
                        points.clone(),
                        Stroke::new(1.0_f32, Color32::from_rgb(112, 213, 165)),
                    ));
                    collider_hit = hit;
                    if doc.selection == Some(entity.id()) {
                        highlight = vec![points];
                    }
                }
            } else if outlines.is_empty() {
                if !center.is_finite() {
                    continue;
                }
                let mark = Rect::from_center_size(center, vec2(12.0, 12.0));
                let stroke = Stroke::new(1.0_f32, Color32::from_rgb(144, 158, 185));
                painter.line_segment([mark.left_center(), mark.right_center()], stroke);
                painter.line_segment([mark.center_top(), mark.center_bottom()], stroke);
                outlines.push(vec![
                    mark.left_top(),
                    mark.right_top(),
                    mark.right_bottom(),
                    mark.left_bottom(),
                ]);
            }
            let body_hit = collider_hit
                || pick.is_some_and(|point| outlines.iter().any(|points| contains(points, point)));
            if body_hit {
                hit = Some(entity.id());
            }
            if doc.selection == Some(entity.id()) {
                highlight.extend(outlines);
                if center.is_finite() {
                    handle = Some(center);
                    let grab_handle = Rect::from_center_size(center, vec2(16.0, 16.0));
                    if let Some(pointer) =
                        drag_origin.filter(|pointer| body_hit || grab_handle.contains(*pointer))
                    {
                        let parent = parent_transform(&transforms, entity.parent());
                        if parent.inverse().is_finite() {
                            let translation = Vec2::from_array(entity.transform.translation);
                            let mut drag = MoveDrag {
                                id: entity.id(),
                                pointer,
                                translation,
                                preview: translation,
                                parent,
                                zoom,
                            };
                            drag.update_preview(response.interact_pointer_pos(), self.snap_to_grid);
                            self.drag = Some(drag);
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }
        }

        let selection = Stroke::new(2.0_f32, Color32::from_rgb(112, 221, 255));
        for points in highlight {
            painter.add(Shape::closed_line(points, selection));
        }
        if let Some(center) = handle {
            painter.circle_filled(center, 7.0, Color32::from_rgb(17, 22, 32));
            painter.circle_stroke(center, 7.0, selection);
            painter.line_segment(
                [center - vec2(4.0, 0.0), center + vec2(4.0, 0.0)],
                selection,
            );
            painter.line_segment(
                [center - vec2(0.0, 4.0), center + vec2(0.0, 4.0)],
                selection,
            );
        }
        if click.is_some() {
            doc.selection = hit;
        }
        Ok(())
    }

    fn texture<'a>(
        &'a mut self,
        ctx: &egui::Context,
        scene_dir: &Path,
        asset_root: &Path,
        sprite: &Sprite,
        logs: &LogBuffer,
    ) -> Option<&'a ViewportTexture> {
        let path = if let Some(id) = &sprite.asset_id {
            if !self.loaded_registry {
                self.assets = AssetRegistry::load_imported_dir(asset_root)
                    .map_err(|error| {
                        logs.warn(message!(LoadViewportAssetsFailed, error));
                    })
                    .ok();
                self.loaded_registry = true;
            }
            let record = self.assets.as_ref()?.get(id)?;
            (record.kind == AssetKind::Texture2d).then(|| asset_root.join(&record.relative_path))?
        } else {
            resolve_legacy_texture_path(scene_dir, sprite.asset_path.as_ref()?).ok()?
        };
        self.textures
            .entry(path.clone())
            .or_insert_with(|| match load_texture(ctx, &path) {
                Ok(texture) => Some(texture),
                Err(error) => {
                    logs.warn(message!(PreviewAssetFailed, path.display(), error));
                    None
                }
            })
            .as_ref()
    }
}

fn display_camera(
    scene: &Scene,
    map: Option<&Tilemap>,
    transforms: &HashMap<EntityId, Affine2>,
    resolution: (u32, u32),
) -> Affine2 {
    let explicit = scene
        .entities()
        .iter()
        .find(|entity| entity.camera.is_some());
    let mut world = explicit.map_or(Affine2::IDENTITY, |entity| transforms[&entity.id()]);
    let camera = explicit.and_then(|entity| entity.camera.as_ref());
    let target = camera
        .and_then(|camera| camera.follow_target.as_deref())
        .or_else(|| map.filter(|map| map.camera.follow_player).map(|_| "Player"));
    if let Some(target) = scene
        .entities()
        .iter()
        .find(|entity| Some(entity.name.as_str()) == target)
    {
        world.translation = transforms[&target.id()].translation;
    }
    let zoom = camera.map_or(1.0, |camera| camera.zoom);
    if let Some(map) = map.filter(|map| {
        map.camera.clamp_to_bounds || camera.is_some_and(|camera| camera.clamp_to_tilemap)
    }) {
        let view_size = Vec2::new(resolution.0 as f32, resolution.1 as f32) / zoom;
        let aabb =
            world.matrix2.x_axis.abs() * view_size.x + world.matrix2.y_axis.abs() * view_size.y;
        world.translation = Vec2::from_array(
            map.clamp_camera_position(world.translation.to_array(), aabb.to_array()),
        );
    }
    if world.matrix2.determinant() == 0.0 {
        world.matrix2 = bevy::math::Mat2::IDENTITY;
    }
    Affine2::from_scale(Vec2::splat(zoom)) * world.inverse()
}

fn load_texture(
    ctx: &egui::Context,
    path: &Path,
) -> Result<ViewportTexture, Box<dyn std::error::Error>> {
    let image = decode_png(path)?.try_into_dynamic()?;
    let source_size = vec2(image.width() as f32, image.height() as f32);
    let max_side = u32::try_from(ctx.input(|input| input.max_texture_side)).unwrap_or(u32::MAX);
    if max_side == 0 {
        return Err(std::io::Error::other("viewport texture limit is zero").into());
    }
    let image = if image.width() > max_side || image.height() > max_side {
        image.thumbnail(max_side, max_side)
    } else {
        image
    }
    .into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let handle = ctx.load_texture(
        path.display().to_string(),
        egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
        egui::TextureOptions::LINEAR,
    );
    Ok(ViewportTexture {
        handle,
        source_size,
    })
}

pub(crate) fn validate_png(path: &Path) -> Result<[f32; 2], Box<dyn std::error::Error>> {
    Ok(decode_png(path)?.size().as_vec2().to_array())
}

fn decode_png(path: &Path) -> Result<Image, Box<dyn std::error::Error>> {
    Ok(Image::from_buffer(
        &fs::read(path)?,
        ImageType::Format(ImageFormat::Png),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::MAIN_WORLD,
    )?)
}

fn paint_grid(painter: &egui::Painter, rect: Rect, origin: Pos2, step: f32) {
    let stroke = Stroke::new(1.0_f32, Color32::from_rgb(29, 38, 53));
    let mut x = rect.left() + (origin.x - rect.left()).rem_euclid(step);
    while x < rect.right() {
        painter.vline(x, rect.y_range(), stroke);
        x += step;
    }
    let mut y = rect.top() + (origin.y - rect.top()).rem_euclid(step);
    while y < rect.bottom() {
        painter.hline(rect.x_range(), y, stroke);
        y += step;
    }
    let axis = Stroke::new(1.0_f32, Color32::from_rgb(48, 62, 84));
    painter.hline(rect.x_range(), origin.y, axis);
    painter.vline(origin.x, rect.y_range(), axis);
}

fn parent_transform(transforms: &HashMap<EntityId, Affine2>, parent: Option<EntityId>) -> Affine2 {
    parent.map_or(Affine2::IDENTITY, |id| transforms[&id])
}

fn world_transforms(
    scene: &Scene,
    preview: Option<(EntityId, Vec2)>,
) -> HashMap<EntityId, Affine2> {
    let mut children = HashMap::<_, Vec<_>>::new();
    for entity in scene.entities() {
        children.entry(entity.parent()).or_default().push(entity);
    }
    let mut pending = vec![(None, Affine2::IDENTITY)];
    let mut transforms = HashMap::new();
    while let Some((parent, world)) = pending.pop() {
        for entity in children.get(&parent).into_iter().flatten() {
            let local = entity.transform;
            let translation = preview
                .filter(|(id, _)| *id == entity.id())
                .map_or(Vec2::from_array(local.translation), |(_, translation)| {
                    translation
                });
            let global = world
                * Affine2::from_scale_angle_translation(
                    Vec2::from_array(local.scale),
                    local.rotation,
                    translation,
                );
            transforms.insert(entity.id(), global);
            pending.push((Some(entity.id()), global));
        }
    }
    transforms
}

fn quad(size: Vec2) -> [Vec2; 4] {
    let half = size * 0.5;
    [
        -half,
        Vec2::new(half.x, -half.y),
        half,
        Vec2::new(-half.x, half.y),
    ]
}

fn collider_geometry(
    collider: Collider,
    center: Pos2,
    zoom: f32,
    pick: Option<Pos2>,
) -> (Vec<Pos2>, bool) {
    match collider {
        Collider::Box { size } => {
            let rect = Rect::from_center_size(center, vec2(size[0], size[1]) * zoom);
            (
                vec![
                    rect.left_top(),
                    rect.right_top(),
                    rect.right_bottom(),
                    rect.left_bottom(),
                ],
                pick.is_some_and(|point| rect.contains(point)),
            )
        }
        Collider::Circle { radius } => {
            let radius = radius * zoom;
            let points = (0..32)
                .map(|step| {
                    let angle = step as f32 * std::f32::consts::TAU / 32.0;
                    center + radius * vec2(angle.cos(), angle.sin())
                })
                .collect();
            (
                points,
                pick.is_some_and(|point| center.distance(point) <= radius),
            )
        }
    }
}

fn contains(points: &[Pos2], point: Pos2) -> bool {
    let mut positive = false;
    let mut negative = false;
    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let side = cross(b - a, point - a);
        positive |= side > 0.0;
        negative |= side < 0.0;
    }
    (positive ^ negative) && Rect::from_points(points).contains(point)
}

fn cross(a: egui::Vec2, b: egui::Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

pub(crate) fn sprite_tint([red, green, blue, alpha]: [f32; 4]) -> Color32 {
    let alpha = alpha.clamp(0.0, 1.0);
    // bevy_egui decodes the vertex RGB to linear before premultiplied blending.
    let [red, green, blue] = [red, green, blue].map(|channel| {
        let linear = egui::ecolor::linear_from_gamma(channel.clamp(0.0, 1.0));
        egui::ecolor::gamma_u8_from_linear_f32(linear * alpha)
    });
    Color32::from_rgba_premultiplied(red, green, blue, (alpha * 255.0).round() as u8)
}

fn paint_sprite(
    painter: &egui::Painter,
    points: [Pos2; 4],
    tint: Color32,
    texture: egui::TextureId,
    uv: Rect,
) {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (pos, uv) in points.into_iter().zip([
        uv.left_bottom(),
        uv.right_bottom(),
        uv.right_top(),
        uv.left_top(),
    ]) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: tint,
        });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    painter.add(mesh);
}

const FULL_UV: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

fn atlas_uv(origin: [u32; 2], size: [u32; 2], atlas: egui::Vec2) -> Rect {
    let min = pos2(origin[0] as f32 / atlas.x, origin[1] as f32 / atlas.y);
    Rect::from_min_size(
        min,
        vec2(size[0] as f32 / atlas.x, size[1] as f32 / atlas.y),
    )
}

fn paint_flat_sprite(painter: &egui::Painter, points: [Pos2; 4], tint: Color32) {
    let mut fill = points.to_vec();
    if cross(points[1] - points[0], points[2] - points[0]) < 0.0 {
        fill.reverse();
    }
    painter.add(Shape::convex_polygon(fill, tint, Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_camera_follows_and_clamps_for_the_selected_resolution() {
        let mut scene = Scene::new("Camera preview");
        let player = scene.spawn("Player", None).unwrap();
        scene.transform_mut(player).unwrap().translation = [100.0, -100.0];
        let camera = scene.spawn("Camera", None).unwrap();
        *scene.camera_mut(camera).unwrap() = Some(nova_core::Camera2D {
            follow_target: Some("Player".into()),
            clamp_to_tilemap: true,
            zoom: 2.0,
            ..Default::default()
        });
        let map = Tilemap::new([16, 16], 100, 100);
        let transforms = world_transforms(&scene, None);
        let landscape = display_camera(&scene, Some(&map), &transforms, (800, 400));
        let portrait = display_camera(&scene, Some(&map), &transforms, (400, 800));
        assert_eq!(
            landscape.transform_point2(Vec2::new(200.0, -100.0)),
            Vec2::ZERO
        );
        assert_eq!(
            portrait.transform_point2(Vec2::new(100.0, -200.0)),
            Vec2::ZERO
        );
    }

    #[test]
    fn sprite_tint_premultiplies_in_linear_space_for_the_viewport_shader() {
        let [r, g, b, _] = [0.94, 0.75, 0.38, 1.0];
        assert_eq!(sprite_tint([r, g, b, 0.5]).to_array(), [176, 140, 69, 128]);
        assert_eq!(sprite_tint([r, g, b, 1.0]).to_array(), [240, 191, 97, 255]);
        assert_eq!(sprite_tint([r, g, b, 0.0]), Color32::TRANSPARENT);
    }

    #[test]
    fn colliders_use_world_center_and_unscaled_axis_aligned_dimensions() {
        let center = pos2(10.0, 20.0);
        let shape = Collider::Box { size: [4.0, 2.0] };
        let (points, hit) = collider_geometry(shape, center, 2.0, Some(pos2(13.5, 21.5)));
        assert_eq!(
            Rect::from_points(&points),
            Rect::from_min_max(pos2(6.0, 18.0), pos2(14.0, 22.0))
        );
        assert!(hit);
        assert!(!collider_geometry(shape, center, 2.0, Some(pos2(10.0, 23.0))).1);
        let circle = Collider::Circle { radius: 2.0 };
        assert!(collider_geometry(circle, center, 2.0, Some(pos2(10.0, 24.0))).1);
        assert!(!collider_geometry(circle, center, 2.0, Some(pos2(14.0, 24.0))).1);
    }

    #[test]
    fn texture_preview_fits_the_active_egui_limit() {
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let texture = dir.path().join("wide.png");
        Image::new_fill(
            Extent3d {
                width: 4096,
                height: 32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[120, 150, 180, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD,
        )
        .try_into_dynamic()
        .unwrap()
        .save(&texture)
        .unwrap();
        let input = egui::RawInput {
            max_texture_side: Some(2048),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            let texture = load_texture(ctx, &texture).unwrap();
            assert_eq!(texture.handle.size(), [2048, 16]);
            let right_half = atlas_uv([2048, 0], [2048, 32], texture.source_size);
            assert_eq!(
                right_half,
                Rect::from_min_max(pos2(0.5, 0.0), pos2(1.0, 1.0))
            );
        });
    }

    #[test]
    fn world_transforms_follow_parent_links_even_when_parent_is_later_in_scene() {
        let mut scene = Scene::new("World");
        let child = scene.spawn("Child", None).unwrap();
        let parent = scene.spawn("Parent", None).unwrap();
        scene.reparent(child, Some(parent)).unwrap();
        scene.transform_mut(child).unwrap().translation = [3.0, 0.0];
        let transform = scene.transform_mut(parent).unwrap();
        transform.translation = [4.0, 2.0];
        transform.scale = [2.0, 1.0];
        transform.rotation = std::f32::consts::FRAC_PI_2;
        assert!(world_transforms(&scene, None)[&child]
            .translation
            .abs_diff_eq(Vec2::new(4.0, 8.0), 0.0001));
    }

    #[test]
    fn primary_drag_previews_then_commits_once_with_world_grid_snapping() {
        let mut scene = Scene::new("World");
        let parent = scene.spawn("Parent", None).unwrap();
        let child = scene.spawn("Child", Some(parent)).unwrap();
        scene.transform_mut(parent).unwrap().scale = [2.0, 4.0];
        let mut doc = Document::new(scene.clone(), None);
        doc.selection = Some(child);
        let mut viewport = Viewport {
            snap_to_grid: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
        let start = screen.center();
        let middle = start + vec2(40.0, 32.0);
        let end = start + vec2(70.0, 32.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events, doc: &mut Document| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        viewport
                            .show(ui, doc, None, false, &LogBuffer::default())
                            .unwrap();
                    });
                },
            );
        };
        frame(vec![], &mut doc);
        frame(
            vec![egui::Event::PointerMoved(start), button(start, true)],
            &mut doc,
        );
        frame(vec![egui::Event::PointerMoved(middle)], &mut doc);
        frame(vec![egui::Event::PointerMoved(end)], &mut doc);
        assert_eq!(doc.scene(), &scene);
        assert!(!doc.history.can_undo());
        frame(
            vec![
                button(end, false),
                egui::Event::PointerMoved(end + vec2(64.0, 64.0)),
            ],
            &mut doc,
        );
        assert_eq!(doc.selected().unwrap().transform.translation, [32.0, -8.0]);
        doc.navigate(false);
        assert_eq!(doc.scene(), &scene);
        assert!(!doc.history.can_undo());
        doc.navigate(true);
        assert_eq!(doc.selected().unwrap().transform.translation, [32.0, -8.0]);
    }

    #[test]
    fn picking_checks_polygon_not_just_bounds_and_accepts_reflection() {
        let mut points = [
            pos2(0.0, 2.0),
            pos2(2.0, 0.0),
            pos2(4.0, 2.0),
            pos2(2.0, 4.0),
        ];
        assert!(!contains(&points, pos2(0.0, 0.0)));
        assert!(contains(&points, pos2(2.0, 2.0)));
        points.reverse();
        assert!(contains(&points, pos2(2.0, 2.0)));
        assert!(!contains(&[pos2(0.0, 0.0); 4], pos2(0.0, 0.0)));
    }
}
