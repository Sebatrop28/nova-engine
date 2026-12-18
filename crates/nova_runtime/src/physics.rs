use bevy::math::{DVec2, Vec2};
use nova_core::{Collider, TileDirection, Tilemap};
use std::collections::BTreeMap;

pub const TICKS_PER_SECOND: f64 = 120.0;
const DT: f32 = 1.0 / TICKS_PER_SECOND as f32;
const GRAVITY: f32 = -720.0;
const SOLVER_PASSES: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub position: Vec2,
    pub velocity: Vec2,
    pub dynamic: bool,
    pub collider: Option<Collider>,
    pub is_trigger: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub pair: (usize, usize),
    pub normal: Vec2,
    pub is_trigger: bool,
}

#[cfg(test)]
pub fn step(bodies: &mut [Body]) -> Vec<Contact> {
    step_with_tilemap(bodies, None)
}

pub fn step_with_tilemap(bodies: &mut [Body], map: Option<&Tilemap>) -> Vec<Contact> {
    let mut contacts = BTreeMap::new();
    for body in bodies.iter_mut().filter(|body| body.dynamic) {
        let previous_position = body.position;
        body.velocity.y += GRAVITY * DT;
        body.position += body.velocity * DT;
        if let Some(map) = map {
            resolve_tiles(body, map, previous_position);
        }
    }
    if bodies.iter().any(|body| body.is_trigger) {
        for (i, b) in bodies.iter().enumerate() {
            for (j, a) in bodies[..i].iter().enumerate() {
                if !a.is_trigger && !b.is_trigger {
                    continue;
                }
                if let Some((normal, _)) = body_contact(a, b) {
                    let pair = (j, i);
                    contacts.insert(
                        pair,
                        Contact {
                            pair,
                            normal,
                            is_trigger: true,
                        },
                    );
                }
            }
        }
    }
    for _ in 0..SOLVER_PASSES {
        for i in 1..bodies.len() {
            let (earlier, rest) = bodies.split_at_mut(i);
            let b = &mut rest[0];
            for (j, a) in earlier.iter_mut().enumerate() {
                if let Some((normal, is_trigger)) = resolve(a, b) {
                    let pair = (j, i);
                    contacts.entry(pair).or_insert(Contact {
                        pair,
                        normal,
                        is_trigger,
                    });
                }
            }
        }
    }
    for event in contacts.values_mut().filter(|event| event.is_trigger) {
        let (a, b) = event.pair;
        if let Some((normal, _)) = body_contact(&bodies[a], &bodies[b]) {
            event.normal = normal;
        }
    }
    contacts.into_values().collect()
}

pub(super) fn resolve_tiles(body: &mut Body, map: &Tilemap, previous: Vec2) {
    if !body.dynamic || body.is_trigger {
        return;
    }
    let Some(collider) = body.collider else {
        return;
    };

    let target = body.position;
    let mut position = previous.as_dvec2();
    let mut target = target.as_dvec2();
    if let Some(correction) = solid_tile_correction(map, collider, position) {
        position += correction;
        target += correction;
    }
    let mut axes = [0, 1];
    if let Some((axis, hit)) = first_diagonal_face(map, collider, position, target) {
        position[axis] = hit.coordinate;
        target[axis] = hit.coordinate;
        body.velocity = clip_axis_velocity(body.velocity, axis, hit.normal[axis]);
        axes = [1 - axis, axis];
    }
    for axis in axes {
        let Some(hit) = clip_tile_axis(map, collider, position, axis, target[axis]) else {
            position[axis] = target[axis];
            continue;
        };
        position[axis] = hit.coordinate;
        if axis == 1 && hit.normal.x != 0.0 {
            if let Collider::Circle { radius } = collider {
                let tail = DVec2::new(0.0, target.y - position.y);
                let tail = tail - hit.normal * tail.dot(hit.normal).min(0.0);
                let normal = hit.normal.as_vec2();
                body.velocity -= normal * body.velocity.dot(normal).min(0.0);

                // Split at the endpoint's height so the lateral leg below
                // the corner sees the full sides of neighboring tiles.
                let fraction = (f64::from(radius) * -hit.normal.y / tail.y).clamp(0.0, 1.0);
                for part in [tail * fraction, tail * (1.0 - fraction)] {
                    for axis in [0, 1] {
                        let goal = position[axis] + part[axis];
                        if let Some(hit) = clip_tile_axis(map, collider, position, axis, goal) {
                            position[axis] = hit.coordinate;
                            body.velocity =
                                clip_axis_velocity(body.velocity, axis, hit.normal[axis]);
                        } else {
                            position[axis] = goal;
                        }
                    }
                }
                continue;
            }
        }
        body.velocity = clip_axis_velocity(body.velocity, axis, hit.normal[axis]);
    }
    body.position = position.as_vec2();
}

fn clip_axis_velocity(mut velocity: Vec2, axis: usize, normal: f64) -> Vec2 {
    if f64::from(velocity[axis]) * normal < 0.0 {
        velocity[axis] = 0.0;
    }
    velocity
}

struct AxisHit {
    coordinate: f64,
    normal: DVec2,
}

const TILE_SKIN: f64 = 1e-5;

fn tile_half_extents(collider: Collider) -> DVec2 {
    match collider {
        Collider::Box { size } => Vec2::from_array(size).as_dvec2() * 0.5,
        Collider::Circle { radius } => DVec2::splat(f64::from(radius)),
    }
}

fn solid_tile_correction(map: &Tilemap, collider: Collider, position: DVec2) -> Option<DVec2> {
    let tile = DVec2::new(f64::from(map.tile_size[0]), f64::from(map.tile_size[1]));
    let half = tile_half_extents(collider);
    let grid = position * DVec2::new(1.0, -1.0);
    let min = ((grid - half) / tile).floor().max(DVec2::ZERO);
    let max = ((grid + half) / tile)
        .floor()
        .min(DVec2::new(f64::from(map.width), f64::from(map.height)) - DVec2::ONE);
    if min.cmpgt(max).any() {
        return None;
    }
    let (min, max) = (min.as_uvec2(), max.as_uvec2());
    let mut nearest: Option<(f64, DVec2)> = None;
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            if !map.is_solid(x, y) {
                continue;
            }
            let center = super::tiles::center(map, x, y).as_dvec2();
            let offset = position - center;
            for axis in [1, 0] {
                let cross = 1 - axis;
                let extent = match collider {
                    Collider::Box { .. } => {
                        if offset[cross].abs() >= tile[cross] * 0.5 + half[cross] {
                            continue;
                        }
                        half[axis]
                    }
                    Collider::Circle { .. } => {
                        let gap = (offset[cross].abs() - tile[cross] * 0.5).max(0.0);
                        if gap >= half[cross] {
                            continue;
                        }
                        (half[axis].powi(2) - gap.powi(2)).sqrt()
                    }
                };
                if offset[axis].abs() >= tile[axis] * 0.5 + extent {
                    continue;
                }
                for side in [-1.0, 1.0] {
                    let neighbor = match (axis, side > 0.0) {
                        (0, false) => x.checked_sub(1).map(|x| (x, y)),
                        (0, true) => (x + 1 < map.width).then_some((x + 1, y)),
                        (_, false) => (y + 1 < map.height).then_some((x, y + 1)),
                        (_, true) => y.checked_sub(1).map(|y| (x, y)),
                    };
                    if neighbor.is_some_and(|(x, y)| map.is_solid(x, y)) {
                        continue;
                    }
                    let depth = tile[axis] * 0.5 + extent - side * offset[axis];
                    if nearest.is_none_or(|(best, _)| depth < best) {
                        let mut correction = DVec2::ZERO;
                        correction[axis] = side * depth;
                        nearest = Some((depth, correction));
                    }
                }
            }
        }
    }
    let (depth, correction) = nearest?;
    let axis = usize::from(correction.x == 0.0);
    let skin = TILE_SKIN.max(position[axis].abs() * f64::from(f32::EPSILON));
    (depth > skin).then_some(correction)
}

fn clip_tile_axis(
    map: &Tilemap,
    collider: Collider,
    start: DVec2,
    axis: usize,
    target: f64,
) -> Option<AxisHit> {
    let mut end = start;
    end[axis] = target;
    tile_axis_hit(map, collider, start, end, axis, false).map(|(_, hit)| hit)
}

fn first_diagonal_face(
    map: &Tilemap,
    collider: Collider,
    start: DVec2,
    end: DVec2,
) -> Option<(usize, AxisHit)> {
    if start.x == end.x || start.y == end.y {
        return None;
    }
    let x = tile_axis_hit(map, collider, start, end, 0, true);
    let y = tile_axis_hit(map, collider, start, end, 1, true);
    match (x, y) {
        (Some((tx, hit)), Some((ty, _))) if tx < ty => Some((0, hit)),
        (_, Some((_, hit))) => Some((1, hit)),
        (Some((_, hit)), None) => Some((0, hit)),
        (None, None) => None,
    }
}

fn tile_axis_hit(
    map: &Tilemap,
    collider: Collider,
    start: DVec2,
    end: DVec2,
    axis: usize,
    diagonal: bool,
) -> Option<(f64, AxisHit)> {
    let target = end[axis];
    let direction = (target - start[axis]).signum();
    if target == start[axis] {
        return None;
    }
    let cross = 1 - axis;
    let tile = DVec2::new(f64::from(map.tile_size[0]), f64::from(map.tile_size[1]));
    let half = tile_half_extents(collider);
    let grid = DVec2::new(1.0, -1.0);
    let (a, b) = (start * grid, end * grid);
    let padding = half + DVec2::splat(TILE_SKIN);
    let min = ((a.min(b) - padding) / tile).floor().max(DVec2::ZERO);
    let max = ((a.max(b) + padding) / tile)
        .floor()
        .min(DVec2::new(f64::from(map.width), f64::from(map.height)) - DVec2::ONE);
    if min.cmpgt(max).any() {
        return None;
    }
    let (min, max) = (min.as_uvec2(), max.as_uvec2());
    let face = match (axis, direction > 0.0) {
        (0, true) => TileDirection::West,
        (0, false) => TileDirection::East,
        (_, true) => TileDirection::South,
        (_, false) => TileDirection::North,
    };
    let mut first = None;
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let solid = map.is_solid(x, y);
            if !solid && map.is_passable(x, y, face) {
                continue;
            }
            let top_left = DVec2::new(f64::from(x) * tile.x, -f64::from(y) * tile.y);
            let center = top_left + tile * grid * 0.5;
            let edge = center[axis] - direction * tile[axis] * 0.5;
            let face_time = (edge - direction * half[axis] - start[axis]) / (target - start[axis]);
            let offset = if diagonal {
                if !(0.0..1.0).contains(&face_time) {
                    continue;
                }
                start[cross] + (end[cross] - start[cross]) * face_time - center[cross]
            } else {
                start[cross] - center[cross]
            };
            let gap = (offset.abs() - tile[cross] * 0.5).max(0.0);
            let skin = TILE_SKIN.max(start[cross].abs() * f64::from(f32::EPSILON));
            let (extent, mut normal) = match collider {
                Collider::Box { .. } => {
                    let limit = tile[cross] * 0.5 + half[cross];
                    let enters_corner = diagonal
                        && (offset.abs() - limit).abs() <= f64::EPSILON
                        && offset * (end[cross] - start[cross]) < 0.0;
                    if offset.abs() + skin >= limit && !enters_corner {
                        continue;
                    }
                    (half[axis], DVec2::ZERO)
                }
                Collider::Circle { .. } => {
                    let radius = half[axis];
                    if gap + skin >= radius || (diagonal && gap > 0.0) {
                        continue;
                    }
                    let extent = (radius * radius - gap * gap).sqrt();
                    let mut normal = DVec2::ZERO;
                    normal[cross] = offset.signum() * gap / radius;
                    (extent, normal)
                }
            };
            let coordinate = edge - direction * extent;
            // Directional faces only block entry; a position already inside
            // must not be pushed out. Solid faces also catch rounding overlap.
            let tolerance = if solid {
                TILE_SKIN.max(coordinate.abs() * f64::from(f32::EPSILON))
            } else {
                0.0
            };
            if direction * (start[axis] - coordinate) > tolerance
                || direction * (target - coordinate) <= 0.0
            {
                continue;
            }
            normal[axis] = if half[axis] > 0.0 {
                -direction * extent / half[axis]
            } else {
                -direction
            };
            let coordinate = coordinate as f32;
            let coordinate =
                if direction * (f64::from(coordinate) - (edge - direction * extent)) > 0.0 {
                    if direction > 0.0 {
                        coordinate.next_down()
                    } else {
                        coordinate.next_up()
                    }
                } else {
                    coordinate
                };
            let coordinate = f64::from(coordinate);
            if first.as_ref().is_none_or(|(_, hit): &(f64, AxisHit)| {
                direction * (coordinate - hit.coordinate) < 0.0
            }) {
                first = Some((face_time, AxisHit { coordinate, normal }));
            }
        }
    }
    first
}

fn resolve(a: &mut Body, b: &mut Body) -> Option<(Vec2, bool)> {
    let (normal, depth) = body_contact(a, b)?;
    let is_trigger = a.is_trigger || b.is_trigger;
    if is_trigger || (!a.dynamic && !b.dynamic) {
        return Some((normal, is_trigger));
    }
    let share = if a.dynamic && b.dynamic { 0.5 } else { 1.0 };
    let correction = normal * (depth * share);
    let closing_speed = (a.velocity - b.velocity).dot(normal).max(0.0);
    let impulse = normal * (closing_speed * share);
    if a.dynamic {
        a.position -= correction;
        a.velocity -= impulse;
    }
    if b.dynamic {
        b.position += correction;
        b.velocity += impulse;
    }
    Some((normal, is_trigger))
}

fn body_contact(a: &Body, b: &Body) -> Option<(Vec2, f32)> {
    contact(a.collider?, b.collider?, b.position - a.position)
}

fn contact(a: Collider, b: Collider, delta: Vec2) -> Option<(Vec2, f32)> {
    match (a, b) {
        (Collider::Box { size: a }, Collider::Box { size: b }) => {
            let overlap = Vec2::from_array(a) * 0.5 + Vec2::from_array(b) * 0.5 - delta.abs();
            if overlap.min_element() <= 0.0 {
                return None;
            }
            Some(nearest_face(delta, overlap))
        }
        (Collider::Circle { radius: a }, Collider::Circle { radius: b }) => {
            radial_contact(delta, a + b)
        }
        (Collider::Box { size }, Collider::Circle { radius }) => {
            box_circle(delta, Vec2::from_array(size) * 0.5, radius)
        }
        (Collider::Circle { radius }, Collider::Box { size }) => {
            box_circle(-delta, Vec2::from_array(size) * 0.5, radius)
                .map(|(normal, depth)| (-normal, depth))
        }
    }
}

fn nearest_face(delta: Vec2, distances: Vec2) -> (Vec2, f32) {
    if distances.x < distances.y {
        (Vec2::X.copysign(delta), distances.x)
    } else {
        (Vec2::Y.copysign(delta), distances.y)
    }
}

fn radial_contact(delta: Vec2, radius: f32) -> Option<(Vec2, f32)> {
    let distance = delta.length();
    if distance >= radius {
        return None;
    }
    let normal = if distance > 0.0 {
        delta / distance
    } else {
        Vec2::X
    };
    Some((normal, radius - distance))
}

fn box_circle(delta: Vec2, half: Vec2, radius: f32) -> Option<(Vec2, f32)> {
    let edge = half - delta.abs();
    if edge.min_element() >= 0.0 {
        let (normal, distance) = nearest_face(delta, edge);
        Some((normal, radius + distance))
    } else {
        radial_contact(delta - delta.clamp(-half, half), radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_core::TilePassability;

    #[test]
    fn contact_normals_cover_each_shape_pair_and_containment() {
        let rectangle = Collider::Box { size: [4.0, 2.0] };
        let circle = Collider::Circle { radius: 1.0 };
        for (a, b, delta, normal, depth) in [
            (rectangle, rectangle, Vec2::Y, Vec2::Y, 1.0),
            (circle, circle, Vec2::X, Vec2::X, 1.0),
            (rectangle, circle, Vec2::new(2.5, 0.0), Vec2::X, 0.5),
            (circle, rectangle, Vec2::new(-2.5, 0.0), -Vec2::X, 0.5),
            (rectangle, circle, Vec2::new(1.5, 0.0), Vec2::X, 1.5),
        ] {
            assert_eq!(
                contact(a, b, delta),
                Some((normal, depth)),
                "{a:?} vs {b:?}"
            );
        }
        assert!(contact(rectangle, circle, Vec2::splat(2.8)).is_none());
    }

    #[test]
    fn colliding_dynamic_bodies_share_the_impulse() {
        let mut bodies = [-1.0, 1.0].map(|side| Body {
            position: Vec2::new(side * 2.0, 0.0),
            velocity: Vec2::new(-side * 120.0, 0.0),
            dynamic: true,
            collider: Some(Collider::Box { size: [4.0; 2] }),
            is_trigger: false,
        });
        step(&mut bodies);
        assert_eq!(bodies[0].position.x, -2.0);
        assert_eq!(bodies[1].position.x, 2.0);
        assert!(bodies[0].velocity.abs_diff_eq(Vec2::new(0.0, -6.0), 1e-6));
        assert_eq!(bodies[1].velocity, bodies[0].velocity);
    }

    #[test]
    fn hidden_solid_tiles_and_directional_edges_block_dynamic_bodies() {
        use nova_core::{TileCell, TileFlags, TilePassability, Tileset};
        let mut map = Tilemap::new([16, 8], 2, 2);
        map.tilesets.push(Tileset {
            id: 4,
            name: "Walls".into(),
            asset_id: None,
            asset_path: None,
            tile_size: [16, 8],
            columns: 2,
            rows: 1,
            flags: [
                (
                    0,
                    TileFlags {
                        solid: true,
                        ..TileFlags::default()
                    },
                ),
                (
                    1,
                    TileFlags {
                        passability: TilePassability {
                            north: false,
                            ..TilePassability::default()
                        },
                        ..TileFlags::default()
                    },
                ),
            ]
            .into(),
        });
        map.layers[2].visible = false;
        map.set(
            2,
            0,
            1,
            TileCell {
                tileset_id: 4,
                tile_id: 0,
            },
        )
        .unwrap();
        map.set(
            2,
            1,
            1,
            TileCell {
                tileset_id: 4,
                tile_id: 1,
            },
        )
        .unwrap();
        let mut bodies = [8.0, 24.0].map(|x| Body {
            position: Vec2::new(x, -6.0),
            velocity: Vec2::new(0.0, -120.0),
            dynamic: true,
            collider: Some(Collider::Box { size: [2.0; 2] }),
            is_trigger: false,
        });
        for _ in 0..10 {
            step_with_tilemap(&mut bodies, Some(&map));
        }
        assert!(bodies
            .iter()
            .all(|body| body.position.y == -7.0 && body.velocity.y == 0.0));
    }

    #[test]
    fn bodies_spawned_partly_in_solid_floor_are_pushed_up() {
        let map = solid_floor(16, 0);
        let mut bodies = [
            walking_body(Collider::Box { size: [2.0; 2] }, Vec2::new(16.0, 0.5)),
            walking_body(Collider::Circle { radius: 1.0 }, Vec2::new(24.0, 0.5)),
        ];
        for _ in 0..10 {
            step_with_tilemap(&mut bodies, Some(&map));
        }
        for body in bodies {
            assert_eq!(body.position.y, 1.0);
            assert_eq!(body.velocity.y, 0.0);
        }
    }

    #[test]
    fn walks_across_ten_solid_tiles_without_stopping_at_seams() {
        let map = solid_floor(16, 0);
        let mut body = walking_body(Collider::Box { size: [2.0; 2] }, Vec2::new(8.0, 0.999995));
        for step in 1..=144 {
            let start = body.position;
            body.position.x += 1.0;
            resolve_tiles(&mut body, &map, start);
            assert_eq!(body.position.x, 8.0 + step as f32);
        }
    }

    #[test]
    fn lands_and_walks_when_contact_rounds_to_the_same_position() {
        let map = solid_floor(16384, 1);
        let mut body = walking_body(
            Collider::Circle { radius: 1.0001 },
            Vec2::new(8.0, -16380.0),
        );
        body.velocity = Vec2::new(0.0, -600.0);
        step_with_tilemap(std::slice::from_mut(&mut body), Some(&map));
        assert_eq!(body.velocity.y, 0.0);
        assert!((body.position.y - (-16384.0 + 1.0001)).abs() < 0.002);
        body.velocity.x = 120.0;
        for x in 9..=152 {
            step_with_tilemap(std::slice::from_mut(&mut body), Some(&map));
            assert_eq!(body.position.x, x as f32);
        }
    }

    #[test]
    fn can_move_deeper_after_entering_through_an_open_side() {
        let map = directional_tile(TilePassability {
            north: false,
            ..TilePassability::default()
        });
        for collider in [
            Collider::Box { size: [2.0; 2] },
            Collider::Circle { radius: 1.0 },
        ] {
            let mut body = walking_body(collider, Vec2::new(4.0, -0.25));
            resolve_tiles(&mut body, &map, Vec2::new(-2.0, -0.25));
            assert_eq!(body.position, Vec2::new(4.0, -0.25));
            let start = body.position;
            body.position.y -= 2.0;
            resolve_tiles(&mut body, &map, start);
            assert_eq!(body.position, Vec2::new(4.0, -2.25));
        }
    }

    fn walking_body(collider: Collider, position: Vec2) -> Body {
        Body {
            position,
            velocity: Vec2::X,
            dynamic: true,
            collider: Some(collider),
            is_trigger: false,
        }
    }

    fn solid_floor(tile_height: u32, row: u32) -> Tilemap {
        use nova_core::{TileCell, Tileset};
        let mut map = Tilemap::new([16, tile_height], 10, row + 1);
        map.tilesets.push(Tileset::nova_palette(map.tile_size));
        for x in 0..10 {
            map.set(
                2,
                x,
                row,
                TileCell {
                    tileset_id: 0,
                    tile_id: 2,
                },
            )
            .unwrap();
        }
        map
    }

    #[test]
    fn corner_slide_resweeps_into_tiles_outside_the_original_path() {
        use nova_core::{TileCell, TileFlags, Tileset};
        let mut map = Tilemap::new([4, 16], 3, 1);
        let mut tileset = Tileset::nova_palette(map.tile_size);
        for (x, passability) in [
            (
                0,
                TilePassability {
                    east: false,
                    ..TilePassability::default()
                },
            ),
            (
                2,
                TilePassability {
                    north: false,
                    ..TilePassability::default()
                },
            ),
        ] {
            tileset.flags.insert(
                x + 1,
                TileFlags {
                    passability,
                    ..TileFlags::default()
                },
            );
        }
        map.tilesets.push(tileset);
        for x in [0, 2] {
            map.set(
                2,
                x,
                0,
                TileCell {
                    tileset_id: 0,
                    tile_id: x + 1,
                },
            )
            .unwrap();
        }
        let mut body = Body {
            position: Vec2::new(7.2, -10.0),
            velocity: Vec2::new(0.0, -12.0),
            dynamic: true,
            collider: Some(Collider::Circle { radius: 1.0 }),
            is_trigger: false,
        };
        resolve_tiles(&mut body, &map, Vec2::new(7.2, 2.0));
        let first = body.position;
        body.position += Vec2::new(-0.25, -0.25);
        resolve_tiles(&mut body, &map, first);
        assert!(
            (first.x - 5.0).abs() < 1e-5,
            "{first:?} -> {:?}",
            body.position
        );
        assert!((body.position.x - 5.0).abs() < 1e-5);
    }

    #[test]
    fn overlapping_directional_face_does_not_eject_boxes_or_circles() {
        let map = directional_tile(TilePassability {
            north: false,
            ..TilePassability::default()
        });
        for collider in [
            Collider::Box { size: [2.0; 2] },
            Collider::Circle { radius: 1.0 },
        ] {
            for y in [0.5, -0.25] {
                let start = Vec2::new(8.0, y);
                let mut body = Body {
                    position: start + Vec2::new(0.5, -2.0),
                    velocity: Vec2::new(0.5, -2.0),
                    dynamic: true,
                    collider: Some(collider),
                    is_trigger: false,
                };
                resolve_tiles(&mut body, &map, start);
                assert_eq!(body.position, start + Vec2::new(0.5, -2.0));
                assert_eq!(body.velocity, Vec2::new(0.5, -2.0));

                // A directional edge does not prevent leaving the tile.
                let start = Vec2::new(8.0, -0.25);
                body.velocity = Vec2::Y * 3.0;
                body.position = start + body.velocity;
                resolve_tiles(&mut body, &map, start);
                assert_eq!(body.position, Vec2::new(8.0, 2.75));
            }
        }
    }

    #[test]
    fn long_diagonal_sweep_hits_tiles_before_the_endpoint_for_both_shapes() {
        use nova_core::{TileCell, Tileset};
        let mut solid = Tilemap::new([16, 16], 1, 1);
        solid.tilesets.push(Tileset::nova_palette(solid.tile_size));
        solid
            .set(
                2,
                0,
                0,
                TileCell {
                    tileset_id: 0,
                    tile_id: 2,
                },
            )
            .unwrap();
        let directional = directional_tile(TilePassability {
            north: false,
            ..TilePassability::default()
        });
        for map in [&solid, &directional] {
            for collider in [
                Collider::Box { size: [2.0; 2] },
                Collider::Circle { radius: 1.0 },
            ] {
                let start = Vec2::new(4.0, 8.0);
                let mut body = Body {
                    position: Vec2::new(12.0, -25.0),
                    velocity: Vec2::new(8.0, -33.0),
                    dynamic: true,
                    collider: Some(collider),
                    is_trigger: false,
                };
                resolve_tiles(&mut body, map, start);
                assert!(
                    body.position.abs_diff_eq(Vec2::new(12.0, 1.0), 1e-5),
                    "{body:?}"
                );
                assert_eq!(body.velocity, Vec2::new(8.0, 0.0));
            }
        }
    }

    #[test]
    fn circle_falls_past_the_end_of_a_blocked_top_edge() {
        let map = directional_tile(TilePassability {
            north: false,
            ..TilePassability::default()
        });
        let mut body = Body {
            position: Vec2::new(-0.8, 0.8),
            velocity: Vec2::NEG_Y,
            dynamic: true,
            collider: Some(Collider::Circle { radius: 1.0 }),
            is_trigger: false,
        };
        resolve_tiles(&mut body, &map, Vec2::new(-0.8, 2.0));
        assert_eq!(body.position, Vec2::new(-0.8, 0.8));
        assert_eq!(body.velocity, Vec2::NEG_Y);

        body.position.y = 0.5;
        resolve_tiles(&mut body, &map, Vec2::new(-0.8, 0.8));
        assert!((body.position - Vec2::new(-0.848, 0.536)).length() < 1e-5);
        assert!(body.velocity.x < 0.0);
        assert!(body.velocity.y < 0.0);
    }

    fn directional_tile(passability: TilePassability) -> Tilemap {
        use nova_core::{TileCell, TileFlags, Tileset};
        let mut map = Tilemap::new([16, 16], 1, 1);
        let mut tileset = Tileset::nova_palette(map.tile_size);
        tileset.flags.insert(
            1,
            TileFlags {
                passability,
                ..TileFlags::default()
            },
        );
        map.tilesets.push(tileset);
        map.set(
            2,
            0,
            0,
            TileCell {
                tileset_id: 0,
                tile_id: 1,
            },
        )
        .unwrap();
        map
    }

    #[test]
    fn box_cannot_enter_at_the_corner_of_two_blocked_edges() {
        let map = directional_tile(TilePassability {
            north: false,
            west: false,
            ..TilePassability::default()
        });
        let mut body = Body {
            position: Vec2::ZERO,
            velocity: Vec2::new(2.0, -2.0),
            dynamic: true,
            collider: Some(Collider::Box { size: [2.0; 2] }),
            is_trigger: false,
        };
        resolve_tiles(&mut body, &map, Vec2::new(-2.0, 2.0));
        assert_eq!(body.position, Vec2::new(0.0, 1.0));
        assert_eq!(body.velocity, Vec2::new(2.0, 0.0));

        body.position = Vec2::new(0.0, 1.0);
        resolve_tiles(&mut body, &map, Vec2::new(-2.0, 1.0));
        assert_eq!(body.position, Vec2::new(0.0, 1.0));
    }

    #[test]
    fn diagonal_tick_cannot_enter_a_blocked_west_face_from_above() {
        let directional = directional_tile(TilePassability {
            west: false,
            ..TilePassability::default()
        });
        let solid = solid_floor(16, 0);
        for map in [&directional, &solid] {
            for speed in [160.0, 1200.0] {
                let start = Vec2::new(-1.8, 1.2);
                let mut body = walking_body(Collider::Box { size: [2.0; 2] }, start);
                body.velocity = Vec2::new(speed, -speed);
                body.position += body.velocity * DT;
                let target_y = body.position.y;
                resolve_tiles(&mut body, map, start);
                assert_eq!(body.position, Vec2::new(-1.0, target_y), "speed: {speed}");
            }
        }
    }

    #[test]
    fn diagonal_motion_checks_overlap_when_crossing_the_blocked_edge() {
        use nova_core::{TileCell, TileFlags, TilePassability, Tileset};
        let mut map = Tilemap::new([16, 16], 2, 1);
        let mut tileset = Tileset::nova_palette(map.tile_size);
        tileset.flags.insert(
            1,
            TileFlags {
                passability: TilePassability {
                    west: false,
                    ..TilePassability::default()
                },
                ..TileFlags::default()
            },
        );
        map.tilesets.push(tileset);
        map.set(
            2,
            1,
            0,
            TileCell {
                tileset_id: 0,
                tile_id: 1,
            },
        )
        .unwrap();

        let end = Vec2::new(19.0, -4.0);
        for (start, expected_x) in [(Vec2::new(14.0, 4.0), 19.0), (Vec2::new(14.0, 0.0), 15.0)] {
            let mut body = Body {
                position: end,
                velocity: Vec2::ZERO,
                dynamic: true,
                collider: Some(Collider::Box { size: [2.0; 2] }),
                is_trigger: false,
            };
            resolve_tiles(&mut body, &map, start);
            assert_eq!(body.position, Vec2::new(expected_x, end.y));
        }
    }

    #[test]
    fn reports_overlaps_once_in_pair_order_without_resolving_triggers() {
        let body = |x, dynamic, is_trigger| Body {
            position: Vec2::new(x, 0.0),
            velocity: Vec2::ZERO,
            dynamic,
            collider: Some(Collider::Box { size: [4.0; 2] }),
            is_trigger,
        };
        let mut bodies = [
            body(0.0, true, true),
            body(1.0, false, false),
            body(2.0, false, false),
        ];
        let mut free_body = [bodies[0].clone()];
        step(&mut free_body);
        let events = step(&mut bodies);
        assert_eq!(
            events
                .iter()
                .map(|e| (e.pair, e.is_trigger))
                .collect::<Vec<_>>(),
            [((0, 1), true), ((0, 2), true), ((1, 2), false)]
        );
        assert_eq!(bodies[0], free_body[0]);
    }

    #[test]
    fn floor_resolution_does_not_mask_a_trigger_overlap() {
        let body = |y, size, dynamic, is_trigger| Body {
            position: Vec2::new(0.0, y),
            velocity: Vec2::ZERO,
            dynamic,
            collider: Some(Collider::Box { size }),
            is_trigger,
        };
        let mut bodies = [
            body(0.0, [12.0, 2.0], false, false),
            body(1.3, [2.0, 2.0], true, false),
            body(0.0, [2.0, 1.5], false, true),
        ];
        let events = step(&mut bodies);
        assert_eq!(bodies[1].position.y, 2.0);
        assert!(
            events
                .iter()
                .any(|event| event.pair == (1, 2) && event.is_trigger),
            "{events:?}"
        );
    }

    #[test]
    fn sustained_trigger_overlap_uses_the_normal_after_solid_separation() {
        let body = |y, size, dynamic, is_trigger| Body {
            position: Vec2::new(0.0, y),
            velocity: Vec2::ZERO,
            dynamic,
            collider: Some(Collider::Box { size }),
            is_trigger,
        };
        let mut bodies = [
            body(0.0, [12.0, 2.0], false, false),
            body(1.5, [3.0, 2.0], false, true),
            body(1.3, [2.0, 2.0], true, false),
        ];
        let events = step(&mut bodies);
        assert_eq!(bodies[2].position.y, 2.0);
        assert_eq!(
            events.iter().find(|event| event.pair == (1, 2)),
            Some(&Contact {
                pair: (1, 2),
                normal: Vec2::Y,
                is_trigger: true
            })
        );
    }
}
