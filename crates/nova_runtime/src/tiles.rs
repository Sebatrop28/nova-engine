use bevy::{asset::AssetPath, prelude::*};
use nova_core::tilemap::{nova_palette_tile, DEFAULT_TILE_COLOR};
use nova_core::{TileCell, TileCells, TileLayerKind, Tilemap};
use std::collections::HashMap;

pub(super) fn center(map: &Tilemap, x: u32, y: u32) -> Vec2 {
    Vec2::new(
        (x as f32 + 0.5) * map.tile_size[0] as f32,
        -(y as f32 + 0.5) * map.tile_size[1] as f32,
    )
}

pub(super) fn spawn(
    commands: &mut Commands,
    map: &Tilemap,
    textures: &HashMap<u32, AssetPath<'static>>,
    asset_server: Option<&AssetServer>,
    tint: [f32; 3],
) {
    let sets: HashMap<_, _> = map.tilesets.iter().map(|set| (set.id, set)).collect();
    let images: HashMap<_, Handle<Image>> = asset_server
        .into_iter()
        .flat_map(|server| {
            textures
                .iter()
                .map(|(&id, path)| (id, server.load(path.clone())))
        })
        .collect();
    for layer in &map.layers {
        if !layer.visible || layer.opacity == 0.0 || layer.kind == TileLayerKind::Collision {
            continue;
        }
        let mut spawn = |x, y, cell: TileCell| {
            let set = sets[&cell.tileset_id];
            let tile_size = Vec2::new(set.tile_size[0] as f32, set.tile_size[1] as f32);
            let atlas_pos = Vec2::new(
                (cell.tile_id % set.columns) as f32,
                (cell.tile_id / set.columns) as f32,
            ) * tile_size;
            let (image, rect, color) = if set.asset_id.is_some() || set.asset_path.is_some() {
                (
                    images.get(&cell.tileset_id).cloned().unwrap_or_default(),
                    Some(Rect::from_corners(atlas_pos, atlas_pos + tile_size)),
                    Color::WHITE,
                )
            } else {
                (Handle::default(), None, swatch(cell))
            };
            let mut tile = commands.spawn((
                Sprite {
                    image,
                    rect,
                    color: super::tint_color(color.with_alpha(layer.opacity), tint),
                    custom_size: Some(Vec2::new(map.tile_size[0] as f32, map.tile_size[1] as f32)),
                    ..default()
                },
                Transform::from_translation(center(map, x, y).extend(
                    if layer.kind == TileLayerKind::Overhead {
                        1.0 + (layer.z_order as f32).atan() * 0.5
                    } else {
                        -1.0 + (layer.z_order as f32).atan() * 0.5
                    },
                )),
            ));
            #[cfg(nova_runtime_rpg)]
            tile.insert(super::rpg_runtime::SceneOwned);
            let _ = &mut tile;
        };
        match &layer.cells {
            TileCells::Sparse(cells) => {
                for (&(x, y), &cell) in cells {
                    spawn(x, y, cell);
                }
            }
            TileCells::Dense(cells) => {
                for (index, &cell) in cells.iter().enumerate() {
                    if let Some(cell) = cell {
                        spawn(
                            (index % map.width as usize) as u32,
                            (index / map.width as usize) as u32,
                            cell,
                        );
                    }
                }
            }
        }
    }
}

fn swatch(cell: TileCell) -> Color {
    let tile = (cell.tileset_id == 0)
        .then(|| nova_palette_tile(cell.tile_id))
        .flatten();
    let [r, g, b] = tile.map_or(DEFAULT_TILE_COLOR, |tile| tile.color);
    Color::srgb_u8(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_core::{TileFlags, Tileset};

    #[test]
    fn untextured_water_uses_the_editor_palette_blue() {
        let mut map = Tilemap::new([16, 16], 1, 1);
        map.tilesets.push(Tileset::nova_palette(map.tile_size));
        map.set(
            0,
            0,
            0,
            TileCell {
                tileset_id: 0,
                tile_id: 2,
            },
        )
        .unwrap();
        let mut scene = nova_core::Scene::new("Water");
        scene.tilemap = Some(map);
        let mut app = crate::headless_app(scene);
        app.update();
        let world = app.world_mut();
        let sprite = world.query::<&Sprite>().single(world).unwrap();
        assert_eq!(sprite.color, Color::srgb_u8(52, 118, 196));
    }

    #[test]
    fn visible_tile_uses_atlas_rect_size_opacity_and_world_position() {
        let mut map = Tilemap::new([16, 8], 2, 2);
        map.tilesets.push(Tileset {
            id: 3,
            name: "Terrain".into(),
            asset_id: None,
            asset_path: Some("terrain.png".into()),
            tile_size: [32, 16],
            columns: 4,
            rows: 2,
            flags: [(5, TileFlags::default())].into(),
        });
        map.layers[0].opacity = 0.5;
        map.layers[1].visible = false;
        let cell = TileCell {
            tileset_id: 3,
            tile_id: 5,
        };
        for layer in 0..3 {
            map.set(layer, 1, 1, cell).unwrap();
        }
        let mut scene = nova_core::Scene::new("Tiles");
        scene.tilemap = Some(map);
        let mut app = crate::headless_app(scene);
        app.update();
        let world = app.world_mut();
        let mut sprites = world.query::<(&Sprite, &Transform)>();
        let (sprite, transform) = sprites.single(world).unwrap();
        assert_eq!(
            sprite.rect,
            Some(Rect::from_corners(
                Vec2::new(32.0, 16.0),
                Vec2::new(64.0, 32.0)
            ))
        );
        assert_eq!(sprite.custom_size, Some(Vec2::new(16.0, 8.0)));
        assert_eq!(sprite.color.alpha(), 0.5);
        assert_eq!(transform.translation, Vec3::new(24.0, -12.0, -1.0));
    }
}
