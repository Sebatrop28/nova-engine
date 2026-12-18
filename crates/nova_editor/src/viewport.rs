use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use bevy::{
    asset::{AssetPath, RenderAssetUsages},
    image::{CompressedImageFormats, Image, ImageFormat, ImageSampler, ImageType},
    math::{Affine2, Vec2},
};
use egui::{pos2, vec2, Color32, Pos2, Rect, Shape, Stroke, TextureHandle, Ui};
use nova_assets::{AssetKind, AssetRegistry};
use nova_core::{Collider, EntityId, Scene, Sprite};

use crate::document::Document;

pub(crate) struct Viewport {
    pan: egui::Vec2,
    zoom: f32,
    assets: Option<AssetRegistry>,
    loaded_registry: bool,
    textures: HashMap<PathBuf, Option<TextureHandle>>,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            pan: egui::Vec2::ZERO,
            zoom: 1.0,
            assets: None,
            loaded_registry: false,
            textures: HashMap::new(),
        }
    }
}

impl Viewport {
    pub(crate) fn reset_view(&mut self) {
        self.pan = egui::Vec2::ZERO;
        self.zoom = 1.0;
    }

    pub(crate) fn clear_assets(&mut self) {
        self.assets = None;
        self.loaded_registry = false;
        self.textures.clear();
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, doc: &mut Document) {
        let (response, painter) =
            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let rect = response.rect;
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            self.pan += response.drag_delta();
        }
        if let Some(cursor) = response.hover_pos() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            let old = self.zoom;
            self.zoom = (old * (scroll * 0.005).exp()).clamp(0.10, 16.0);
            self.pan += (cursor - rect.center() - self.pan) * (1.0 - self.zoom / old);
        }

        let origin = rect.center() + self.pan;
        let grid = (32.0 * self.zoom).max(16.0);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(17, 22, 32));
        paint_grid(&painter, rect, origin, grid);

        let scene = doc.scene();
        let transforms = world_transforms(scene);
        let scene_dir = doc.scene_dir();
        let asset_root = doc.asset_root();
        let pick = response
            .interact_pointer_pos()
            .filter(|_| response.clicked());
        let zoom = self.zoom;
        let mut hit = None;
        let mut highlight = Vec::new();

        for entity in scene.entities() {
            let transform = transforms[&entity.id()];
            let project = |point: Vec2| {
                let world = transform.transform_point2(point);
                origin + vec2(world.x, -world.y) * zoom
            };
            let center = project(Vec2::ZERO);
            let mut outlines = Vec::new();
            let mut collider_hit = false;
            if let Some(sprite) = &entity.sprite {
                let points = quad(Vec2::from_array(sprite.size)).map(project);
                if points.iter().all(|point| point.is_finite()) {
                    let tint = sprite_tint(sprite.color);
                    if let Some(texture) = self.texture(ui.ctx(), &scene_dir, &asset_root, sprite) {
                        paint_sprite(&painter, points, tint, texture);
                    } else {
                        let mut fill = points.to_vec();
                        if cross(points[1] - points[0], points[2] - points[0]) < 0.0 {
                            fill.reverse();
                        }
                        painter.add(Shape::convex_polygon(fill, tint, Stroke::NONE));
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
            if collider_hit
                || pick.is_some_and(|point| outlines.iter().any(|points| contains(points, point)))
            {
                hit = Some(entity.id());
            }
            if doc.selection == Some(entity.id()) {
                highlight.extend(outlines);
            }
        }

        let selection = Stroke::new(2.0_f32, Color32::from_rgb(112, 221, 255));
        for points in highlight {
            painter.add(Shape::closed_line(points, selection));
        }
        if pick.is_some() {
            doc.selection = hit;
        }
    }

    fn texture(
        &mut self,
        ctx: &egui::Context,
        scene_dir: &Path,
        asset_root: &Path,
        sprite: &Sprite,
    ) -> Option<egui::TextureId> {
        let path = if let Some(id) = &sprite.asset_id {
            if !self.loaded_registry {
                self.assets = AssetRegistry::load_imported_dir(asset_root)
                    .map_err(|error| {
                        bevy::log::warn!("Could not load viewport assets: {error}");
                    })
                    .ok();
                self.loaded_registry = true;
            }
            let record = self.assets.as_ref()?.get(id)?;
            (record.kind == AssetKind::Texture2d).then(|| asset_root.join(&record.relative_path))?
        } else {
            let path = Path::new(sprite.asset_path.as_ref()?);
            if AssetPath::from_path(path).is_unapproved() {
                return None;
            }
            scene_dir.join(path)
        };
        self.textures
            .entry(path.clone())
            .or_insert_with(|| match load_texture(ctx, &path) {
                Ok(texture) => Some(texture),
                Err(error) => {
                    bevy::log::warn!("Could not preview {}: {error}", path.display());
                    None
                }
            })
            .as_ref()
            .map(TextureHandle::id)
    }
}

fn load_texture(
    ctx: &egui::Context,
    path: &Path,
) -> Result<TextureHandle, Box<dyn std::error::Error>> {
    let image = Image::from_buffer(
        &fs::read(path)?,
        ImageType::Format(ImageFormat::Png),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::MAIN_WORLD,
    )?
    .try_into_dynamic()?;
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
    Ok(ctx.load_texture(
        path.display().to_string(),
        egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
        egui::TextureOptions::LINEAR,
    ))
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

fn world_transforms(scene: &Scene) -> HashMap<EntityId, Affine2> {
    let mut children = HashMap::<_, Vec<_>>::new();
    for entity in scene.entities() {
        children.entry(entity.parent()).or_default().push(entity);
    }
    let mut pending = vec![(None, Affine2::IDENTITY)];
    let mut transforms = HashMap::new();
    while let Some((parent, world)) = pending.pop() {
        for entity in children.get(&parent).into_iter().flatten() {
            let local = entity.transform;
            let global = world
                * Affine2::from_scale_angle_translation(
                    Vec2::from_array(local.scale),
                    local.rotation,
                    Vec2::from_array(local.translation),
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

fn sprite_tint([red, green, blue, alpha]: [f32; 4]) -> Color32 {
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
) {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (pos, uv) in points.into_iter().zip([
        pos2(0.0, 1.0),
        pos2(1.0, 1.0),
        pos2(1.0, 0.0),
        pos2(0.0, 0.0),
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

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(load_texture(ctx, &texture).unwrap().size(), [2048, 16]);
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
        assert!(world_transforms(&scene)[&child]
            .translation
            .abs_diff_eq(Vec2::new(4.0, 8.0), 0.0001));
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
