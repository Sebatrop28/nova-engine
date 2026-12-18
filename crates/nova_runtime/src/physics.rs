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
    let Some(collider) = body.collider.filter(|_| body.dynamic && !body.is_trigger) else {
        return;
    };
    let grid = TileGrid::new(map, collider);
    let start = previous.as_dvec2();
    let position = grid.recover(start);
    let motion = body.position.as_dvec2() - start;
    let (position, velocity) = grid.advance(position, motion, body.velocity.as_dvec2(), |_, _| {});
    body.position = position.as_vec2();
    body.velocity = velocity.as_vec2();
}

const TILE_SKIN: f64 = 1e-5;

struct TileGrid<'a> {
    map: &'a Tilemap,
    size: DVec2,
    half: DVec2,
    radius: Option<f64>,
}

#[derive(Clone, Copy)]
struct TileHit {
    time: f64,
    normal: DVec2,
    position: DVec2,
}

fn round_out(coordinate: f64, outward: f64) -> f64 {
    let nearest = coordinate as f32;
    let rounded = f64::from(nearest);
    if outward > 0.0 && rounded < coordinate {
        f64::from(nearest.next_up())
    } else if outward < 0.0 && rounded > coordinate {
        f64::from(nearest.next_down())
    } else {
        rounded
    }
}

impl<'a> TileGrid<'a> {
    fn new(map: &'a Tilemap, collider: Collider) -> Self {
        let (half, radius) = match collider {
            Collider::Box { size } => (Vec2::from_array(size).as_dvec2() * 0.5, None),
            Collider::Circle { radius } => {
                (DVec2::splat(f64::from(radius)), Some(f64::from(radius)))
            }
        };
        Self {
            map,
            size: DVec2::new(f64::from(map.tile_size[0]), f64::from(map.tile_size[1])),
            half,
            radius,
        }
    }

    fn tiles(&self, start: DVec2, end: DVec2) -> impl Iterator<Item = (u32, u32, DVec2)> + '_ {
        let flip = DVec2::new(1.0, -1.0);
        let (a, b) = (start * flip, end * flip);
        let pad = self.half + DVec2::splat(TILE_SKIN);
        let min = ((a.min(b) - pad) / self.size).floor().max(DVec2::ZERO);
        let max = ((a.max(b) + pad) / self.size)
            .floor()
            .min(DVec2::new(f64::from(self.map.width), f64::from(self.map.height)) - DVec2::ONE);
        let empty = min.cmpgt(max).any();
        let (min, max) = (min.as_uvec2(), max.as_uvec2());
        (min.y..=max.y)
            .take_while(move |_| !empty)
            .flat_map(move |y| {
                (min.x..=max.x).map(move |x| {
                    let center = (DVec2::new(f64::from(x), f64::from(y)) + 0.5) * self.size * flip;
                    (x, y, center)
                })
            })
    }

    fn overlaps(&self, position: DVec2, center: DVec2) -> bool {
        let gap = (position - center).abs() - self.size * 0.5;
        match self.radius {
            Some(radius) => gap.max(DVec2::ZERO).length() < radius - TILE_SKIN,
            None => (self.half - gap).min_element() > TILE_SKIN,
        }
    }

    fn recover(&self, start: DVec2) -> DVec2 {
        let mut best = None;
        for (x, y, center) in self.tiles(start, start) {
            if !self.map.is_solid(x, y) || !self.overlaps(start, center) {
                continue;
            }
            for axis in [1, 0] {
                let cross = 1 - axis;
                let gap = ((start[cross] - center[cross]).abs() - self.size[cross] * 0.5).max(0.0);
                let extent = self
                    .radius
                    .map_or(self.half[axis], |r| (r * r - gap * gap).sqrt());
                // Try only the facing side(s); never move through the embedded tile.
                for sign in [-1.0, 1.0] {
                    if sign * (start[axis] - center[axis]) < 0.0 {
                        continue;
                    }
                    let mut end = start;
                    end[axis] =
                        round_out(center[axis] + sign * (self.size[axis] * 0.5 + extent), sign);
                    let distance = (end[axis] - start[axis]).abs();
                    if best.is_some_and(|(length, _)| distance >= length)
                        || self
                            .tiles(end, end)
                            .any(|(x, y, c)| self.map.is_solid(x, y) && self.overlaps(end, c))
                        || self
                            .first_hit(start, end - start)
                            .is_some_and(|hit| hit.time < 1.0)
                    {
                        continue;
                    }
                    best = Some((distance, end));
                }
            }
        }
        best.map_or(start, |(_, end)| end)
    }

    fn advance(
        &self,
        mut position: DVec2,
        mut motion: DVec2,
        mut velocity: DVec2,
        mut segment: impl FnMut(DVec2, DVec2),
    ) -> (DVec2, DVec2) {
        // Flat faces remove an axis; rounded top endpoints can redirect the
        // tail. Only advance along checked segments, even at the contact cap.
        for _ in 0..8 {
            if motion.length_squared() < f64::EPSILON {
                break;
            }
            let hit = self.first_hit(position, motion);
            let end = position + motion * hit.map_or(1.0, |hit| hit.time);
            segment(position, end);
            position = hit.map_or(end, |hit| hit.position);
            let Some(hit) = hit else { break };
            motion *= 1.0 - hit.time;
            motion -= hit.normal * motion.dot(hit.normal).min(0.0);
            velocity -= hit.normal * velocity.dot(hit.normal).min(0.0);
        }
        (position, velocity)
    }

    fn first_hit(&self, start: DVec2, motion: DVec2) -> Option<TileHit> {
        let mut first: Option<TileHit> = None;
        let mut record = |time: f64, normal: DVec2, position: DVec2| {
            if (0.0..=1.0).contains(&time) && first.is_none_or(|hit| time < hit.time - 1e-12) {
                first = Some(TileHit {
                    time,
                    normal,
                    position,
                });
            }
        };
        for (x, y, center) in self.tiles(start, start + motion) {
            let solid = self.map.is_solid(x, y);
            for (axis, sign, side) in [
                (1, 1.0, TileDirection::North),
                (1, -1.0, TileDirection::South),
                (0, -1.0, TileDirection::West),
                (0, 1.0, TileDirection::East),
            ] {
                if !solid && self.map.is_passable(x, y, side) {
                    continue;
                }
                let cross = 1 - axis;
                let edge = center[axis] + sign * self.size[axis] * 0.5;
                let mut normal = DVec2::ZERO;
                normal[axis] = sign;
                let approach = -sign * motion[axis];
                let distance = sign * (start[axis] - edge);
                let skin = if solid {
                    TILE_SKIN.max(start[axis].abs() * f64::from(f32::EPSILON))
                } else {
                    1e-12
                };
                let perpendicular = start[cross] - center[cross];
                let width = self.size[cross] * 0.5;
                if approach > 1e-12 && distance >= self.half[axis] - skin {
                    let time = ((distance - self.half[axis]) / approach).max(0.0);
                    let offset = perpendicular + motion[cross] * time;
                    let limit = width + self.radius.map_or(self.half[cross], |_| 0.0);
                    let seam_skin = TILE_SKIN.max(start[cross].abs() * f64::from(f32::EPSILON));
                    if offset.abs() < limit - seam_skin
                        || (self.radius.is_some() && offset.abs() <= limit)
                        || (offset.abs() <= limit + 1e-12 && offset * motion[cross] < -1e-12)
                    {
                        let mut contact = start + motion * time;
                        contact[axis] = round_out(edge + sign * self.half[axis], sign);
                        record(time, normal, contact);
                    }
                }
                let Some(radius) = self.radius else { continue };
                for end in [-1.0, 1.0] {
                    let mut offset = start - center;
                    offset[axis] = start[axis] - edge;
                    offset[cross] -= width * end;
                    let speed_sq = motion.length_squared();
                    if speed_sq == 0.0 || offset.length() < radius - TILE_SKIN {
                        continue;
                    }
                    let closest = -offset.dot(motion) / speed_sq;
                    let gap = offset + motion * closest;
                    let chord_sq = radius * radius - gap.length_squared();
                    if chord_sq <= 0.0 {
                        continue;
                    }
                    let time = (closest - (chord_sq / speed_sq).sqrt()).max(0.0);
                    let at = offset + motion * time;
                    if at[axis] * sign < -1e-12
                        || at[cross] * end < -1e-12
                        || at.dot(motion) >= -1e-12
                        || (!solid && distance < -1e-12)
                    {
                        continue;
                    }
                    let normal = if axis == 1 && sign > 0.0 && motion.y < 0.0 {
                        at.normalize()
                    } else if approach > 0.0 {
                        normal
                    } else {
                        continue;
                    };
                    let contact = start + motion * time;
                    let contact =
                        DVec2::new(round_out(contact.x, at.x), round_out(contact.y, at.y));
                    record(time, normal, contact);
                }
            }
        }
        first
    }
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
    fn depenetration_cannot_move_into_another_solid() {
        let mut map = solid_floor(16, 1);
        put_solid(&mut map, 0, 0);
        let start = Vec2::new(16.0, -17.1);
        let mut body = walking_body(Collider::Box { size: [2.0; 2] }, start);
        resolve_tiles(&mut body, &map, start);
        assert_eq!(body.position, start);
    }

    #[test]
    fn diagonal_circle_hits_solid_corner_before_lower_floor() {
        let mut map = solid_floor(16, 2);
        put_solid(&mut map, 1, 0);
        let start = Vec2::new(14.0, 2.0);
        let mut body = walking_body(Collider::Circle { radius: 1.0 }, Vec2::new(40.0, -37.0));
        body.velocity = body.position - start;
        resolve_tiles(&mut body, &map, start);
        assert!(body.position.x < 16.0, "{body:?}");
        assert!(body.position.y > -31.0, "{body:?}");
    }

    #[test]
    fn landing_does_not_replay_motion_past_a_wall_already_cleared_above() {
        use nova_core::TileCell;
        let mut map = solid_floor(16, 1);
        let mut directional = directional_tile(TilePassability {
            west: false,
            ..TilePassability::default()
        });
        map.tilesets[0]
            .flags
            .insert(1, directional.tilesets[0].flags.remove(&1).unwrap());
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
        let start = Vec2::new(-3.0, 10.0);
        let mut body = walking_body(Collider::Box { size: [2.0; 2] }, Vec2::new(12.0, -24.0));
        resolve_tiles(&mut body, &map, start);
        assert_eq!(body.position, Vec2::new(12.0, -15.0));
    }

    fn put_solid(map: &mut Tilemap, x: u32, y: u32) {
        map.set(
            2,
            x,
            y,
            nova_core::TileCell {
                tileset_id: 0,
                tile_id: 2,
            },
        )
        .unwrap();
    }

    #[test]
    fn generated_tile_paths_respect_solids_directional_faces_and_clear_space() {
        use nova_core::{TileCell, TileFlags, Tileset};
        let mut seed = 0xee7b_3301u32;
        let mut random = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed >> 16
        };
        let mut clear_paths = 0;
        let mut recoveries = 0;
        for case in 0..1200 {
            if case % 12 == 3 {
                let height = 4 + random() % 13;
                let x = 48.0 + (random() % 1024) as f32 / 64.0;
                let embed = (1 + random() % 16) as f32 / 32.0;
                let collider = if case % 24 == 3 {
                    Collider::Box {
                        size: [2.0, height as f32],
                    }
                } else {
                    Collider::Circle {
                        radius: height as f32 * 0.5,
                    }
                };
                assert_recovers_in_exact_fit_passage(height, collider, x, embed);
            }
            if case % 12 == 6 {
                let row = random() % 8;
                let face = -((row + 1) as f32) * 16.0;
                let radius = 1.25_f32;
                let gap = if case % 24 == 6 {
                    0.75
                } else {
                    (1 + random() % 19) as f32 / 16.0
                };
                let x = if random() % 2 == 0 { -gap } else { 16.0 + gap };
                let contact =
                    f64::from(face) - (f64::from(radius).powi(2) - f64::from(gap).powi(2)).sqrt();
                let start_y = if case % 24 == 6 {
                    face - 1.0
                } else {
                    face - 2.0
                };
                let ceiling = directional_tile_at(
                    row,
                    TilePassability {
                        south: false,
                        ..TilePassability::default()
                    },
                );
                let mut body = walking_body(Collider::Circle { radius }, Vec2::new(x, face + 1.0));
                body.velocity = Vec2::Y;
                resolve_tiles(&mut body, &ceiling, Vec2::new(x, start_y));
                assert!(
                    f64::from(body.position.y) <= contact,
                    "case {case}: crossed south endpoint"
                );
                assert!(
                    f64::from(body.position.y.next_up()) >= contact,
                    "case {case}: stopped before contact {contact} at {:?}",
                    body.position
                );
                assert_eq!(body.velocity.y, 0.0);
            }
            if case % 12 == 0 {
                let row = 1 + random() % 8;
                let face = -(row as f32) * 16.0;
                let x = 2.0 + (random() % 120) as f32 / 10.0;
                let radius = if case % 24 == 0 { 0.7 } else { 1.0 };
                let collider = if random() % 2 == 0 {
                    Collider::Circle { radius }
                } else {
                    Collider::Box {
                        size: [2.0, 2.0 * radius],
                    }
                };
                let platform = directional_tile_at(
                    row,
                    TilePassability {
                        north: false,
                        ..TilePassability::default()
                    },
                );
                let start = Vec2::new(x, face + if radius == 1.0 { 1.0 } else { 2.0 });
                let mut body = walking_body(collider, Vec2::new(x, face));
                let contact = f64::from(face) + f64::from(radius);
                resolve_tiles(&mut body, &platform, start);
                let landed = body.position.y;
                assert!(
                    f64::from(landed) >= contact,
                    "case {case}: rounded into platform"
                );
                step_with_tilemap(std::slice::from_mut(&mut body), Some(&platform));
                assert_eq!(
                    body.position.y, landed,
                    "case {case}: fell through platform"
                );
            }
            let mut map = Tilemap::new([8, 8], 5, 4);
            let mut set = Tileset::nova_palette(map.tile_size);
            set.flags.insert(
                1,
                TileFlags {
                    passability: TilePassability {
                        west: false,
                        ..TilePassability::default()
                    },
                    ..TileFlags::default()
                },
            );
            map.tilesets.push(set);
            let mut cells = Vec::new();
            for y in 0..4 {
                for x in 0..5 {
                    let kind = random() % 5;
                    if kind == 1 || kind == 2 {
                        map.set(
                            2,
                            x,
                            y,
                            TileCell {
                                tileset_id: 0,
                                tile_id: kind,
                            },
                        )
                        .unwrap();
                        cells.push((
                            kind,
                            DVec2::new(f64::from(x) * 8.0, -f64::from(y) * 8.0 - 8.0),
                        ));
                    }
                }
            }
            let start = DVec2::new(
                f64::from(random() % 481) / 10.0 - 4.0,
                f64::from(random() % 401) / 10.0 - 36.0,
            );
            let motion = DVec2::new(
                f64::from(random() % 501) / 10.0 - 25.0,
                f64::from(random() % 501) / 10.0 - 25.0,
            );
            let collider = if case % 2 == 0 {
                Collider::Box { size: [2.0; 2] }
            } else {
                Collider::Circle { radius: 1.0 }
            };
            let intersects = |p: DVec2, lower: DVec2| {
                let nearest = p.clamp(lower, lower + DVec2::splat(8.0));
                let gap = (p - nearest).abs();
                match collider {
                    Collider::Circle { .. } => gap.length() < 1.0 - TILE_SKIN,
                    Collider::Box { .. } => gap.max_element() < 1.0 - TILE_SKIN,
                }
            };
            let grid = TileGrid::new(&map, collider);
            let recovered = grid.recover(start);
            let check_segment = |a: DVec2, b: DVec2| {
                let mut clear = true;
                for &(kind, lower) in &cells {
                    if kind == 2 {
                        if intersects(a, lower) {
                            continue;
                        }
                        for step in 0..=256 {
                            if intersects(a.lerp(b, f64::from(step) / 256.0), lower) {
                                clear = false;
                                break;
                            }
                        }
                    } else {
                        let edge = lower.x - 1.0;
                        if a.x <= edge + 1e-10 && b.x > edge + 1e-10 {
                            let y = a.y + (b.y - a.y) * ((edge - a.x) / (b.x - a.x));
                            let padding = if case % 2 == 0 { 1.0 } else { 0.0 };
                            if y > lower.y - padding + TILE_SKIN
                                && y < lower.y + 8.0 + padding - TILE_SKIN
                            {
                                clear = false;
                            }
                        }
                    }
                }
                clear
            };
            if recovered != start {
                recoveries += 1;
                assert!(!cells
                    .iter()
                    .any(|&(kind, lower)| kind == 2 && intersects(recovered, lower)));
                assert!(recovered.x == start.x || recovered.y == start.y);
                assert!(
                    check_segment(start, recovered),
                    "case {case}: unsafe recovery"
                );
            }
            let (end, _) = grid.advance(recovered, motion, motion, |a, b| {
                assert!(check_segment(a, b), "case {case}: {a:?} -> {b:?}");
            });
            for &(kind, lower) in &cells {
                if kind == 2 && intersects(end, lower) {
                    assert!(
                        intersects(start, lower),
                        "case {case}: {start:?} -> {end:?}, tile {lower:?}"
                    );
                }
            }
            if recovered == start
                && !cells
                    .iter()
                    .any(|&(kind, lower)| kind == 2 && intersects(start, lower))
                && check_segment(start, start + motion)
                && case % 2 == 0
                && cells.iter().all(|&(kind, lower)| {
                    kind != 1 || start.x > lower.x - 1.0 || start.x + motion.x < lower.x - 1.0
                })
            {
                // Sampling can miss grazing contact, so use a second, wider
                // clearance check before requiring completely unimpeded motion.
                if cells.iter().all(|&(kind, lower)| {
                    kind != 2
                        || (0..=256).all(|step| {
                            let p = start.lerp(start + motion, f64::from(step) / 256.0);
                            (p - p.clamp(lower, lower + DVec2::splat(8.0)))
                                .abs()
                                .max_element()
                                >= 1.1
                        })
                }) {
                    clear_paths += 1;
                    assert_eq!(end, start + motion);
                }
            }
        }
        assert!(clear_paths > 20 && recoveries > 20);
    }

    #[test]
    fn recovers_from_floor_in_exact_fit_passage() {
        assert_recovers_in_exact_fit_passage(16, Collider::Box { size: [2.0, 16.0] }, 56.0, 0.25);
    }

    fn assert_recovers_in_exact_fit_passage(height: u32, collider: Collider, x: f32, embed: f32) {
        let mut map = solid_floor(height, 2);
        for x in 0..map.width {
            put_solid(&mut map, x, 0);
        }
        let resting = Vec2::new(x, -1.5 * height as f32);
        let mut body = walking_body(collider, resting - Vec2::Y * embed);
        body.velocity = Vec2::ZERO;
        step_with_tilemap(std::slice::from_mut(&mut body), Some(&map));
        assert_eq!(body.position, resting);
        assert_eq!(body.velocity, Vec2::ZERO);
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

    #[test]
    fn landing_rounds_outside_a_one_way_platform() {
        let collider = Collider::Box { size: [2.0, 1.4] };
        let mut body = walking_body(collider, Vec2::new(8.0, -16.0));
        // The same one-way top, translated to a row whose contact point
        // cannot be represented exactly in f32.
        let map = directional_tile_at(
            1,
            TilePassability {
                north: false,
                ..TilePassability::default()
            },
        );
        resolve_tiles(&mut body, &map, Vec2::new(8.0, -14.0));
        let landed = body.position;
        step_with_tilemap(std::slice::from_mut(&mut body), Some(&map));
        assert_eq!(body.position.y, landed.y);
        assert!(f64::from(landed.y) >= -16.0 + f64::from(0.7_f32));
    }

    #[test]
    fn circle_walks_over_solid_seam_after_fractional_landing() {
        let map = solid_floor(16, 1);
        let mut body = walking_body(Collider::Circle { radius: 0.7 }, Vec2::new(15.0, -16.0));
        resolve_tiles(&mut body, &map, Vec2::new(15.0, -14.0));
        let landed = body.position;
        body.position.x = 17.0;
        resolve_tiles(&mut body, &map, landed);
        assert_eq!(body.position.x, 17.0);
    }

    #[test]
    fn rising_circle_hits_the_end_of_a_blocked_south_face() {
        let map = directional_tile(TilePassability {
            south: false,
            ..TilePassability::default()
        });
        let mut body = walking_body(Collider::Circle { radius: 1.0 }, Vec2::new(-0.8, -15.5));
        body.velocity = Vec2::Y;
        resolve_tiles(&mut body, &map, Vec2::new(-0.8, -18.0));
        assert!((body.position.y + 16.6).abs() < 1e-5, "{body:?}");
        assert_eq!(body.velocity, Vec2::ZERO);
    }

    fn directional_tile(passability: TilePassability) -> Tilemap {
        directional_tile_at(0, passability)
    }

    fn directional_tile_at(row: u32, passability: TilePassability) -> Tilemap {
        use nova_core::{TileCell, TileFlags, Tileset};
        let mut map = Tilemap::new([16, 16], 1, row + 1);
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
            row,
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
