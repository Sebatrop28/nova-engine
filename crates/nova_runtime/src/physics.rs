use bevy::math::Vec2;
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
    let mut end = body.position;
    body.position = previous;
    for _ in 0..SOLVER_PASSES {
        let remaining = end - body.position;
        let Some(hit) = first_tile_hit(map, collider, body.position, remaining) else {
            body.position = end;
            return;
        };
        body.position += remaining * hit.time + hit.normal * hit.depth;
        end = body.position + slide(remaining * (1.0 - hit.time), hit.normal);
        body.velocity = slide(body.velocity, hit.normal);
    }
}

fn slide(delta: Vec2, normal: Vec2) -> Vec2 {
    delta - normal * delta.dot(normal).min(0.0)
}

#[derive(Clone, Copy)]
struct TileHit {
    time: f32,
    normal: Vec2,
    depth: f32,
}

impl TileHit {
    fn sweep(time: f32, normal: Vec2) -> Self {
        Self {
            time,
            normal,
            depth: 0.0,
        }
    }

    fn overlap(normal: Vec2, depth: f32) -> Self {
        Self {
            time: 0.0,
            normal,
            depth,
        }
    }

    fn precedes(self, other: Self) -> bool {
        match (self.depth > 0.0, other.depth > 0.0) {
            (true, true) => self.depth < other.depth,
            (true, false) => true,
            (false, true) => false,
            (false, false) => self.time < other.time,
        }
    }
}

fn first_tile_hit(map: &Tilemap, collider: Collider, start: Vec2, delta: Vec2) -> Option<TileHit> {
    let tile = Vec2::new(map.tile_size[0] as f32, map.tile_size[1] as f32);
    let half = match collider {
        Collider::Box { size } => Vec2::from_array(size) * 0.5,
        Collider::Circle { radius } => Vec2::splat(radius),
    };
    let grid_start = start * Vec2::new(1.0, -1.0);
    let grid_end = (start + delta) * Vec2::new(1.0, -1.0);
    let min = ((grid_start.min(grid_end) - half) / tile)
        .floor()
        .max(Vec2::ZERO);
    let max = ((grid_start.max(grid_end) + half) / tile)
        .floor()
        .min(Vec2::new(map.width as f32, map.height as f32) - Vec2::ONE);
    if min.cmpgt(max).any() {
        return None;
    }
    let (min, max) = (min.as_uvec2(), max.as_uvec2());
    let mut first = None;
    let mut record = |hit: TileHit| {
        if first.is_none_or(|other| hit.precedes(other)) {
            first = Some(hit);
        }
    };
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let center = super::tiles::center(map, x, y);
            let solid = map.is_solid(x, y);
            if solid {
                let wall = Collider::Box {
                    size: tile.to_array(),
                };
                if let Some((normal, depth)) = contact(wall, collider, start - center) {
                    if depth > TILE_CONTACT_EPSILON {
                        record(TileHit::overlap(normal, depth));
                        continue;
                    }
                }
            }
            for (direction, normal) in [
                (TileDirection::North, Vec2::Y),
                (TileDirection::South, Vec2::NEG_Y),
                (TileDirection::West, Vec2::NEG_X),
                (TileDirection::East, Vec2::X),
            ] {
                if !solid && map.is_passable(x, y, direction) {
                    continue;
                }
                let tangent = Vec2::ONE - normal.abs();
                let edge = center + normal * (tile * 0.5).dot(normal.abs());
                let edge_half = (tile * 0.5).dot(tangent);
                let relative = start - edge;
                let distance = relative.dot(normal);
                let approach = -delta.dot(normal);
                let extent = half.dot(normal.abs());
                let offset = relative.dot(tangent);
                let limit = edge_half + half.dot(tangent);

                // Only the exterior side is blocked, unless motion is carrying an
                // already intersecting body farther through that face.
                let face_overlap = match collider {
                    Collider::Box { .. } => offset.abs() < limit,
                    Collider::Circle { .. } => offset.abs() <= edge_half,
                };
                if !solid
                    && face_overlap
                    && distance > -extent
                    && (distance >= 0.0 || approach > 0.0)
                    && extent - distance > TILE_CONTACT_EPSILON
                {
                    record(TileHit::overlap(normal, extent - distance));
                    continue;
                }

                let hit = match collider {
                    Collider::Box { .. } => face_crossing(distance, approach, extent)
                        .filter(|&time| {
                            let offset = offset + delta.dot(tangent) * time;
                            offset.abs() < limit
                                || (offset.abs() == limit && delta.dot(tangent) * offset < 0.0)
                        })
                        .map(|time| TileHit::sweep(time, normal)),
                    Collider::Circle { radius } => {
                        circle_edge_crossing(relative, delta, normal, tangent, edge_half, radius)
                    }
                };
                if let Some(hit) = hit {
                    record(hit);
                }
            }
        }
    }
    first
}

const TILE_CONTACT_EPSILON: f32 = 1e-5;

fn face_crossing(distance: f32, approach: f32, extent: f32) -> Option<f32> {
    (approach > 0.0 && distance >= extent - TILE_CONTACT_EPSILON && distance - approach < extent)
        .then(|| ((distance - extent) / approach).max(0.0))
}

fn circle_edge_crossing(
    start: Vec2,
    delta: Vec2,
    normal: Vec2,
    tangent: Vec2,
    edge_half: f32,
    radius: f32,
) -> Option<TileHit> {
    let distance = start.dot(normal);
    if distance < 0.0 || radius <= 0.0 {
        return None;
    }
    let mut hit = face_crossing(distance, -delta.dot(normal), radius)
        .filter(|&time| (start + delta * time).dot(tangent).abs() <= edge_half)
        .map(|time| TileHit::sweep(time, normal));
    let speed_squared = delta.length_squared();
    for side in [-1.0, 1.0] {
        let offset = start - tangent * (edge_half * side);
        if offset.dot(tangent) * side > 0.0 {
            let length = offset.length();
            if radius - length > TILE_CONTACT_EPSILON {
                return Some(TileHit::overlap(offset / length, radius - length));
            }
        }
        if speed_squared == 0.0 {
            continue;
        }
        let closest_time = -offset.dot(delta) / speed_squared;
        let closest = offset + delta * closest_time;
        let chord_squared = radius * radius - closest.length_squared();
        if chord_squared <= 0.0 {
            continue;
        }
        let time = (closest_time - (chord_squared / speed_squared).sqrt()).max(0.0);
        let contact = offset + delta * time;
        if time < 1.0
            && contact.dot(normal) >= 0.0
            && contact.dot(tangent) * side >= 0.0
            && delta.dot(contact) < -TILE_CONTACT_EPSILON
            && hit.is_none_or(|earlier| time < earlier.time)
        {
            hit = Some(TileHit::sweep(time, contact.normalize()));
        }
    }
    hit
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
    fn overlapping_blocked_face_recovers_boxes_and_circles_on_either_side() {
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
                assert_eq!(body.position, Vec2::new(8.5, 1.0));
                assert_eq!(body.velocity, Vec2::new(0.5, 0.0));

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
