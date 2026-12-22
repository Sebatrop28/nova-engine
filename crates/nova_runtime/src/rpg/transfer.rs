use bevy::{
    math::{Affine2, Vec2},
    prelude::Resource,
};
use nova_core::{EntityId, Scene};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub struct MapTransfer {
    pub scene: PathBuf,
    pub player: EntityId,
    pub position: [f32; 2],
}

impl MapTransfer {
    /// Parses the destination RON and places its player in world coordinates before spawning.
    pub fn load(
        &self,
        read_ron: impl FnOnce(&Path) -> Result<String, String>,
    ) -> Result<Scene, String> {
        let scene = Scene::from_ron(&read_ron(&self.scene)?)
            .map_err(|error| format!("{}: {error}", self.scene.display()))?;
        self.place_player(scene)
    }

    pub fn place_player(&self, mut scene: Scene) -> Result<Scene, String> {
        let player = scene
            .entity(self.player)
            .ok_or_else(|| format!("{}: missing player {}", self.scene.display(), self.player))?;
        let mut parent_world = Affine2::IDENTITY;
        let mut parent = player.parent();
        while let Some(id) = parent {
            let entity = scene.entity(id).expect("RON scene validates hierarchy");
            let transform = entity.transform;
            parent_world = Affine2::from_scale_angle_translation(
                Vec2::from_array(transform.scale),
                transform.rotation,
                Vec2::from_array(transform.translation),
            ) * parent_world;
            parent = entity.parent();
        }
        let determinant = parent_world.matrix2.determinant();
        if determinant == 0.0 || !determinant.is_finite() {
            return Err(format!(
                "{}: invalid player spawn transform",
                self.scene.display()
            ));
        }
        let position = parent_world
            .inverse()
            .transform_point2(Vec2::from_array(self.position));
        if !position.is_finite() {
            return Err(format!(
                "{}: invalid player spawn transform",
                self.scene.display()
            ));
        }
        scene
            .transform_mut(self.player)
            .expect("player exists")
            .translation = position.to_array();
        Ok(scene)
    }
}

#[derive(Debug, Default, Resource)]
pub struct MapTransferQueue(VecDeque<MapTransfer>);

impl MapTransferQueue {
    pub fn enqueue(&mut self, request: MapTransfer) {
        self.0.push_back(request);
    }

    pub fn pop_next(&mut self) -> Option<MapTransfer> {
        self.0.pop_front()
    }
}
