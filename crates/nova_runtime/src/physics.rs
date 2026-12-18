use bevy::math::Vec2;
use nova_core::Collider;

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
}

pub fn step(bodies: &mut [Body]) {
    for body in bodies.iter_mut().filter(|body| body.dynamic) {
        body.velocity.y += GRAVITY * DT;
        body.position += body.velocity * DT;
    }
    for _ in 0..SOLVER_PASSES {
        for i in 1..bodies.len() {
            let (earlier, rest) = bodies.split_at_mut(i);
            let b = &mut rest[0];
            for a in earlier.iter_mut() {
                resolve(a, b);
            }
        }
    }
}

fn resolve(a: &mut Body, b: &mut Body) {
    if !a.dynamic && !b.dynamic {
        return;
    }
    let (Some(shape_a), Some(shape_b)) = (a.collider, b.collider) else {
        return;
    };
    let delta = b.position - a.position;
    let Some((normal, depth)) = contact(shape_a, shape_b, delta) else {
        return;
    };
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
        });
        step(&mut bodies);
        assert_eq!(bodies[0].position.x, -2.0);
        assert_eq!(bodies[1].position.x, 2.0);
        assert!(bodies[0].velocity.abs_diff_eq(Vec2::new(0.0, -6.0), 1e-6));
        assert_eq!(bodies[1].velocity, bodies[0].velocity);
    }
}
