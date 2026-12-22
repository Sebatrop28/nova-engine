use bevy::{math::Mat2, prelude::*, transform::helper::TransformHelper, window::PrimaryWindow};
use nova_core::{Camera2D, DisplaySettings, Tilemap};

#[derive(Component)]
pub(super) struct MapCamera {
    target: Option<Entity>,
    clamp: bool,
    smoothing: f32,
    deadzone: [f32; 2],
    initialized: bool,
}

impl MapCamera {
    pub(super) fn new(
        map: Option<&Tilemap>,
        camera: Option<&Camera2D>,
        target: Option<Entity>,
    ) -> Option<Self> {
        let map_camera = map.map(|map| map.camera);
        let clamp = map.is_some()
            && (camera.is_some_and(|camera| camera.clamp_to_tilemap)
                || map_camera.is_some_and(|camera| camera.clamp_to_bounds));
        let defaults = Camera2D::default();
        let map_camera = map_camera.unwrap_or_default();
        let explicit_mode =
            camera.is_some_and(|camera| camera.follow_target.is_some() || camera.clamp_to_tilemap);
        let smoothing = camera
            .filter(|camera| explicit_mode || camera.smoothing != defaults.smoothing)
            .map_or(map_camera.smoothing, |camera| camera.smoothing);
        let deadzone = camera
            .filter(|camera| explicit_mode || camera.deadzone != defaults.deadzone)
            .map_or(map_camera.deadzone, |camera| camera.deadzone);
        (target.is_some() || clamp).then_some(Self {
            target,
            clamp,
            smoothing,
            deadzone,
            initialized: false,
        })
    }
}

fn viewport_size(map: Option<&Tilemap>) -> [f32; 2] {
    let defaults = nova_core::TilemapCamera::default().viewport_size;
    std::array::from_fn(|axis| {
        let value = map.map_or(defaults[axis], |map| map.camera.viewport_size[axis]);
        if value.is_finite() && value >= 1.0 {
            value
        } else {
            defaults[axis]
        }
    })
}

pub(super) fn window_resolution(
    scene: &nova_core::Scene,
    display: Option<DisplaySettings>,
) -> (u32, u32) {
    if let Some(display) = display {
        return display.oriented_resolution();
    }
    scene
        .tilemap
        .as_ref()
        .filter(|_| scene.level_3d.is_none())
        .map_or((800, 540), |map| {
            let [width, height] = viewport_size(Some(map));
            (width as u32, height as u32)
        })
}

fn aabb_size(linear: Mat2, size: Vec2) -> Vec2 {
    linear.x_axis.abs() * size.x + linear.y_axis.abs() * size.y
}

fn visible_deadzone(deadzone: [f32; 2], size: Vec2, linear: Mat2) -> [f32; 2] {
    let radius = Vec2::from_array(deadzone)
        .max(Vec2::ZERO)
        .min(aabb_size(linear, size) * 0.45);
    if linear.determinant() == 0.0 {
        return [0.0; 2];
    }
    let view_fraction = (aabb_size(linear.inverse(), radius) / (size * 0.45)).max_element();
    (radius / view_fraction.max(1.0)).to_array()
}

pub(super) fn follow(
    scene: Res<super::GameScene>,
    time: Res<Time>,
    windows: Query<&Window, With<PrimaryWindow>>,
    parents: Query<&ChildOf>,
    mut cameras: Query<(Entity, &mut MapCamera, &Projection, Option<&ChildOf>)>,
    mut transforms: ParamSet<(TransformHelper, Query<&mut Transform>)>,
) {
    let Ok((id, mut camera, projection, parent)) = cameras.single_mut() else {
        return;
    };
    if camera.target == Some(id) {
        return;
    }
    let helper = transforms.p0();
    let Ok(global) = helper.compute_global_transform(id) else {
        return;
    };
    let Projection::Orthographic(projection) = projection else {
        return;
    };
    let map = scene.0.tilemap.as_ref();
    let size = windows
        .single()
        .ok()
        .map(|window| Vec2::new(window.width(), window.height()))
        .filter(|size| size.cmpgt(Vec2::ZERO).all())
        .unwrap_or_else(|| Vec2::from_array(viewport_size(map)))
        * projection.scale;
    let matrix = global.affine().matrix3;
    let linear = Mat2::from_cols(matrix.x_axis.truncate(), matrix.y_axis.truncate());
    if !linear.is_finite() || !size.is_finite() || !size.cmpgt(Vec2::ZERO).all() {
        return;
    }
    let current = global.translation();
    let mut position = current.truncate();
    if let Some(target) = camera
        .target
        .filter(|&target| {
            !parents
                .iter_ancestors::<ChildOf>(target)
                .any(|ancestor| ancestor == id)
        })
        .and_then(|target| helper.compute_global_transform(target).ok())
        .map(|transform| transform.translation().truncate())
        .filter(|target| target.is_finite())
    {
        let desired = if camera.initialized {
            Vec2::from_array(Tilemap::apply_deadzone(
                position.to_array(),
                target.to_array(),
                visible_deadzone(camera.deadzone, size, linear),
            ))
        } else {
            target
        };
        position = if camera.initialized && camera.smoothing.is_finite() && camera.smoothing > 0.0 {
            position.lerp(desired, 1.0 - (-camera.smoothing * time.delta_secs()).exp())
        } else {
            desired
        };
        camera.initialized = true;
    }
    if camera.clamp {
        if let Some(map) = map {
            position = Vec2::from_array(
                map.clamp_camera_position(position.to_array(), aabb_size(linear, size).to_array()),
            );
        }
    }
    if position == current.truncate() {
        return;
    }
    let mut translation = position.extend(current.z);
    if let Some(parent) = parent {
        let Ok(transform) = helper.compute_global_transform(parent.parent()) else {
            return;
        };
        translation = transform.affine().inverse().transform_point3(translation);
    }
    if translation.is_finite() {
        if let Ok(mut transform) = transforms.p1().get_mut(id) {
            transform.translation = translation;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn scene(width: u32, height: u32) -> (nova_core::Scene, nova_core::EntityId) {
        let mut scene = nova_core::Scene::new("Scrolling room");
        scene.tilemap = Some(Tilemap::new([32; 2], width, height));
        let player = scene.spawn("Player", None).unwrap();
        scene.transform_mut(player).unwrap().translation = [500.0, -400.0];
        (scene, player)
    }

    fn camera_position(app: &mut App) -> Vec2 {
        let world = app.world_mut();
        world
            .query_filtered::<&GlobalTransform, With<Camera2d>>()
            .single(world)
            .unwrap()
            .translation()
            .truncate()
    }

    fn move_player(app: &mut App, position: Vec2) {
        let world = app.world_mut();
        let (_, mut transform) = world
            .query::<(&Name, &mut Transform)>()
            .iter_mut(world)
            .find(|(name, _)| name.as_str() == "Player")
            .unwrap();
        transform.translation = position.extend(0.0);
        app.update();
    }

    #[test]
    fn follows_with_a_deadzone_and_smooth_damping() {
        let mut app = crate::headless_app(scene(60, 40).0);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
        app.update();
        assert_eq!(camera_position(&mut app), Vec2::new(500.0, -400.0));
        move_player(&mut app, Vec2::new(515.0, -405.0));
        assert_eq!(camera_position(&mut app), Vec2::new(500.0, -400.0));
        move_player(&mut app, Vec2::new(650.0, -550.0));
        let expected =
            Vec2::new(500.0, -400.0).lerp(Vec2::new(618.0, -526.0), 1.0 - (-0.8_f32).exp());
        assert!(camera_position(&mut app).abs_diff_eq(expected, 0.001));
    }

    #[test]
    fn clamps_to_all_four_borders_using_window_size_and_projection_scale() {
        let (mut scene, _) = scene(60, 40);
        scene.tilemap.as_mut().unwrap().camera.smoothing = 0.0;
        let camera = scene.spawn("Camera", None).unwrap();
        *scene.camera_mut(camera).unwrap() = Some(Camera2D {
            zoom: 2.0,
            ..default()
        });
        let mut app = crate::headless_app(scene);
        app.world_mut().spawn((
            Window {
                resolution: (800, 600).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        app.update();
        move_player(&mut app, Vec2::ZERO);
        assert_eq!(camera_position(&mut app), Vec2::new(200.0, -150.0));
        move_player(&mut app, Vec2::new(1920.0, -1280.0));
        assert_eq!(camera_position(&mut app), Vec2::new(1720.0, -1130.0));
    }

    #[test]
    fn centers_a_small_map_without_a_player() {
        let mut scene = nova_core::Scene::new("Empty room");
        scene.tilemap = Some(Tilemap::new([32; 2], 10, 8));
        let mut app = crate::headless_app(scene);
        app.update();
        assert_eq!(camera_position(&mut app), Vec2::new(160.0, -128.0));
    }

    #[test]
    fn explicit_follow_uses_world_space_and_preserves_a_parented_camera() {
        let (mut scene, player) = scene(60, 40);
        scene.tilemap.as_mut().unwrap().camera.follow_player = false;
        scene.transform_mut(player).unwrap().translation = [0.0; 2];
        let parent = scene.spawn("Parent", None).unwrap();
        scene.transform_mut(parent).unwrap().translation = [1100.0, -650.0];
        let guide = scene.spawn("Guide", Some(parent)).unwrap();
        scene.transform_mut(guide).unwrap().translation = [50.0, -20.0];
        let camera = scene.spawn("Camera", Some(parent)).unwrap();
        *scene.camera_mut(camera).unwrap() = Some(Camera2D {
            follow_target: Some("Guide".into()),
            ..default()
        });
        let mut app = crate::headless_app(scene);
        app.update();
        assert_eq!(camera_position(&mut app), Vec2::new(1150.0, -670.0));
    }

    #[test]
    fn camera_on_player_never_moves_the_player_to_clamp_the_view() {
        let (mut scene, player) = scene(60, 40);
        *scene.camera_mut(player).unwrap() = Some(Camera2D::default());
        scene.transform_mut(player).unwrap().translation = [8.0, -8.0];
        let mut app = crate::headless_app(scene);
        app.update();
        assert_eq!(camera_position(&mut app), Vec2::new(8.0, -8.0));
        move_player(&mut app, Vec2::new(1900.0, -1260.0));
        assert_eq!(camera_position(&mut app), Vec2::new(1900.0, -1260.0));
    }

    #[test]
    fn does_not_follow_a_nested_descendant_of_the_camera() {
        let (mut scene, _) = scene(60, 40);
        let camera = scene.spawn("Camera", None).unwrap();
        let child = scene.spawn("Child", Some(camera)).unwrap();
        let guide = scene.spawn("Guide", Some(child)).unwrap();
        scene.transform_mut(camera).unwrap().translation = [500.0, -400.0];
        scene.transform_mut(guide).unwrap().translation = [200.0, -100.0];
        *scene.camera_mut(camera).unwrap() = Some(Camera2D {
            follow_target: Some("Guide".into()),
            ..default()
        });
        let mut app = crate::headless_app(scene);
        app.update();
        assert_eq!(camera_position(&mut app), Vec2::new(500.0, -400.0));
    }

    #[test]
    fn clamping_includes_inherited_rotation_and_scale() {
        let (mut scene, player) = scene(60, 40);
        scene.transform_mut(player).unwrap().translation = [0.0; 2];
        let parent = scene.spawn("Camera rig", None).unwrap();
        let transform = scene.transform_mut(parent).unwrap();
        transform.rotation = std::f32::consts::FRAC_PI_6;
        transform.scale = [2.0, 1.5];
        let camera = scene.spawn("Camera", Some(parent)).unwrap();
        *scene.camera_mut(camera).unwrap() = Some(Camera2D {
            zoom: 2.0,
            ..default()
        });
        let mut app = crate::headless_app(scene);
        app.update();
        let (sin, cos) = std::f32::consts::FRAC_PI_6.sin_cos();
        let expected = Vec2::new(320.0 * cos + 180.0 * sin, -320.0 * sin - 180.0 * cos);
        assert!(camera_position(&mut app).abs_diff_eq(expected, 0.001));
    }

    #[test]
    fn inherited_player_follow_honors_camera_overrides_and_caps_deadzone_at_high_zoom() {
        let (mut scene, _) = scene(60, 40);
        let camera = scene.spawn("Camera", None).unwrap();
        *scene.camera_mut(camera).unwrap() = Some(Camera2D {
            zoom: 10.0,
            smoothing: 0.0,
            deadzone: [1000.0, 10.0],
            ..default()
        });
        let mut app = crate::headless_app(scene);
        app.update();
        move_player(&mut app, Vec2::new(540.0, -440.0));
        assert!(camera_position(&mut app).abs_diff_eq(Vec2::new(511.2, -430.0), 0.001));
    }

    #[test]
    fn capped_deadzone_corners_stay_inside_a_rotated_viewport() {
        let linear = Mat2::from_angle(std::f32::consts::FRAC_PI_4);
        let size = Vec2::new(60.0, 40.0);
        let radius = Vec2::from_array(visible_deadzone([1000.0; 2], size, linear));
        assert!(radius.cmpgt(Vec2::ZERO).all());
        for sign in [
            Vec2::ONE,
            Vec2::NEG_ONE,
            Vec2::new(-1.0, 1.0),
            Vec2::new(1.0, -1.0),
        ] {
            assert!((linear.inverse() * (radius * sign))
                .abs()
                .cmplt(size * 0.5)
                .all());
        }
    }
}
