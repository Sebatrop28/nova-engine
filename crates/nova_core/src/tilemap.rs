use nova_assets::AssetId;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TileDirection {
    North,
    East,
    South,
    West,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct TilePassability {
    pub north: bool,
    pub east: bool,
    pub south: bool,
    pub west: bool,
}

impl Default for TilePassability {
    fn default() -> Self {
        Self {
            north: true,
            east: true,
            south: true,
            west: true,
        }
    }
}

impl TilePassability {
    pub fn allows(self, direction: TileDirection) -> bool {
        match direction {
            TileDirection::North => self.north,
            TileDirection::East => self.east,
            TileDirection::South => self.south,
            TileDirection::West => self.west,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct TileFlags {
    pub solid: bool,
    pub passability: TilePassability,
    pub terrain_tag: u32,
}

impl TileFlags {
    pub fn is_passable(self, direction: TileDirection) -> bool {
        !self.solid && self.passability.allows(direction)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Tileset {
    pub id: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<AssetId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_path: Option<String>,
    pub tile_size: [u32; 2],
    pub columns: u32,
    pub rows: u32,
    /// Metadata keyed by zero-based, row-major atlas index.
    #[serde(default)]
    pub flags: BTreeMap<u32, TileFlags>,
}

impl Tileset {
    pub fn contains_tile(&self, tile_id: u32) -> bool {
        tile_id
            .checked_div(self.columns)
            .is_some_and(|row| row < self.rows)
    }

    pub fn tile_flags(&self, tile_id: u32) -> Option<TileFlags> {
        self.contains_tile(tile_id)
            .then(|| self.flags.get(&tile_id).copied().unwrap_or_default())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TileCell {
    pub tileset_id: u32,
    pub tile_id: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TileLayerKind {
    Ground,
    Decoration,
    Collision,
    Overhead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum TileCells {
    Sparse(BTreeMap<(u32, u32), TileCell>),
    /// Row-major cells, including one entry for every unoccupied position.
    Dense(Vec<Option<TileCell>>),
}

impl Default for TileCells {
    fn default() -> Self {
        Self::Sparse(BTreeMap::new())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct TileLayer {
    pub kind: TileLayerKind,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub z_order: i32,
    #[serde(default)]
    pub cells: TileCells,
}

impl TileLayer {
    pub fn new(kind: TileLayerKind) -> Self {
        let (name, z_order) = match kind {
            TileLayerKind::Ground => ("Ground", 0),
            TileLayerKind::Decoration => ("Decoration", 1),
            TileLayerKind::Collision => ("Collision", 2),
            TileLayerKind::Overhead => ("Overhead", 3),
        };
        Self {
            kind,
            name: name.into(),
            visible: true,
            opacity: 1.0,
            z_order,
            cells: TileCells::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct TilemapCamera {
    pub follow_player: bool,
    pub clamp_to_bounds: bool,
    pub viewport_size: [f32; 2],
    pub smoothing: f32,
    pub deadzone: [f32; 2],
}

impl Default for TilemapCamera {
    fn default() -> Self {
        Self {
            follow_player: true,
            clamp_to_bounds: true,
            viewport_size: [640.0, 480.0],
            smoothing: 8.0,
            deadzone: [32.0, 24.0],
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Tilemap {
    pub tile_size: [u32; 2],
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub camera: TilemapCamera,
    #[serde(default)]
    pub tilesets: Vec<Tileset>,
    #[serde(default)]
    pub layers: Vec<TileLayer>,
}

impl Tilemap {
    pub fn new(tile_size: [u32; 2], width: u32, height: u32) -> Self {
        Self {
            tile_size,
            width,
            height,
            camera: TilemapCamera::default(),
            tilesets: Vec::new(),
            layers: [
                TileLayerKind::Ground,
                TileLayerKind::Decoration,
                TileLayerKind::Collision,
                TileLayerKind::Overhead,
            ]
            .into_iter()
            .map(TileLayer::new)
            .collect(),
        }
    }

    pub fn world_size(&self) -> [f32; 2] {
        [
            self.width as f32 * self.tile_size[0] as f32,
            self.height as f32 * self.tile_size[1] as f32,
        ]
    }

    pub fn world_bounds(&self) -> ([f32; 2], [f32; 2]) {
        let [width, height] = self.world_size();
        ([0.0, -height], [width, 0.0])
    }

    pub fn clamp_camera_position(&self, desired: [f32; 2], viewport_size: [f32; 2]) -> [f32; 2] {
        let (min, max) = self.world_bounds();
        std::array::from_fn(|axis| {
            let half = viewport_size[axis].max(0.0) * 0.5;
            let low = min[axis] + half;
            let high = max[axis] - half;
            if low >= high {
                (min[axis] + max[axis]) * 0.5
            } else {
                desired[axis].clamp(low, high)
            }
        })
    }

    pub fn apply_deadzone(current: [f32; 2], target: [f32; 2], deadzone: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| {
            let radius = deadzone[axis].max(0.0);
            current[axis].clamp(target[axis] - radius, target[axis] + radius)
        })
    }

    pub fn get(&self, layer: usize, x: u32, y: u32) -> Option<TileCell> {
        if x >= self.width || y >= self.height {
            return None;
        }
        match &self.layers.get(layer)?.cells {
            TileCells::Sparse(cells) => cells.get(&(x, y)).copied(),
            TileCells::Dense(cells) => cells.get(dense_index(self.width, x, y)?).copied().flatten(),
        }
    }

    pub fn set(
        &mut self,
        layer: usize,
        x: u32,
        y: u32,
        cell: TileCell,
    ) -> Result<(), TilemapError> {
        if self.cell_flags(cell).is_none() {
            return Err(TilemapError::InvalidCell { layer, cell });
        }
        self.write_cell(layer, x, y, Some(cell))
    }

    pub fn clear(&mut self, layer: usize, x: u32, y: u32) -> Result<(), TilemapError> {
        self.write_cell(layer, x, y, None)
    }

    fn write_cell(
        &mut self,
        layer: usize,
        x: u32,
        y: u32,
        cell: Option<TileCell>,
    ) -> Result<(), TilemapError> {
        let cells = &mut self
            .layers
            .get_mut(layer)
            .ok_or(TilemapError::UnknownLayer(layer))?
            .cells;
        if x >= self.width || y >= self.height {
            return Err(TilemapError::OutOfBounds { layer, x, y });
        }
        match cells {
            TileCells::Sparse(cells) => {
                if let Some(cell) = cell {
                    cells.insert((x, y), cell);
                } else {
                    cells.remove(&(x, y));
                }
            }
            TileCells::Dense(cells) => {
                let expected = dense_len(self.width, self.height);
                if expected != Some(cells.len()) {
                    return Err(TilemapError::InvalidDenseLength {
                        layer,
                        expected,
                        actual: cells.len(),
                    });
                }
                let index = dense_index(self.width, x, y).ok_or(TilemapError::OutOfBounds {
                    layer,
                    x,
                    y,
                })?;
                cells[index] = cell;
            }
        }
        Ok(())
    }

    pub fn cell_flags(&self, cell: TileCell) -> Option<TileFlags> {
        self.tilesets
            .iter()
            .find(|set| set.id == cell.tileset_id)?
            .tile_flags(cell.tile_id)
    }

    /// Tests the given side of this cell across all layers, irrespective of visibility.
    pub fn is_passable(&self, x: u32, y: u32, direction: TileDirection) -> bool {
        self.allows_at(x, y, |flags| flags.is_passable(direction))
    }

    pub fn is_solid(&self, x: u32, y: u32) -> bool {
        !self.allows_at(x, y, |flags| !flags.solid)
    }

    fn allows_at(&self, x: u32, y: u32, allows: impl Fn(TileFlags) -> bool) -> bool {
        x < self.width
            && y < self.height
            && (0..self.layers.len()).all(|layer| {
                self.get(layer, x, y)
                    .is_none_or(|cell| self.cell_flags(cell).is_some_and(&allows))
            })
    }

    pub fn validate(&self) -> Result<(), TilemapError> {
        if self.width == 0 || self.height == 0 || self.tile_size.contains(&0) {
            return Err(TilemapError::InvalidDimensions);
        }
        let mut tilesets = BTreeMap::new();
        for set in &self.tilesets {
            if tilesets.insert(set.id, set).is_some() {
                return Err(TilemapError::DuplicateTileset(set.id));
            }
            if set.name.trim().is_empty()
                || set.tile_size.contains(&0)
                || set.columns == 0
                || set.rows == 0
            {
                return Err(TilemapError::InvalidTileset(set.id));
            }
            if let Some(&tile_id) = set
                .flags
                .keys()
                .find(|&&tile_id| !set.contains_tile(tile_id))
            {
                return Err(TilemapError::InvalidFlags {
                    tileset: set.id,
                    tile_id,
                });
            }
        }
        for (layer, data) in self.layers.iter().enumerate() {
            if data.name.trim().is_empty() || !(0.0..=1.0).contains(&data.opacity) {
                return Err(TilemapError::InvalidLayer(layer));
            }
            let validate_cell = |&cell: &TileCell| {
                if tilesets
                    .get(&cell.tileset_id)
                    .is_some_and(|set| set.contains_tile(cell.tile_id))
                {
                    Ok(())
                } else {
                    Err(TilemapError::InvalidCell { layer, cell })
                }
            };
            match &data.cells {
                TileCells::Sparse(cells) => {
                    for (&(x, y), cell) in cells {
                        if x >= self.width || y >= self.height {
                            return Err(TilemapError::OutOfBounds { layer, x, y });
                        }
                        validate_cell(cell)?;
                    }
                }
                TileCells::Dense(cells) => {
                    let expected = dense_len(self.width, self.height);
                    if expected != Some(cells.len()) {
                        return Err(TilemapError::InvalidDenseLength {
                            layer,
                            expected,
                            actual: cells.len(),
                        });
                    }
                    cells.iter().flatten().try_for_each(validate_cell)?;
                }
            }
        }
        Ok(())
    }

    pub fn from_ron(source: &str) -> Result<Self, TilemapError> {
        let map: Self = match ron::from_str(source) {
            Ok(map) => map,
            Err(error) => match ron::from_str(source) {
                Ok(LegacyTilemap::V1(map)) => map.into_tilemap()?,
                Err(_) => return Err(TilemapError::Decode(error)),
            },
        };
        map.validate()?;
        Ok(map)
    }

    pub fn to_ron(&self) -> Result<String, TilemapError> {
        self.validate()?;
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(TilemapError::Encode)
    }
}

#[derive(Deserialize)]
enum LegacyTilemap {
    V1(LegacyMap),
}

#[derive(Deserialize)]
struct LegacyMap {
    width: u32,
    height: u32,
    tile_size: u32,
    layers: Vec<LegacyLayer>,
}

#[derive(Deserialize)]
struct LegacyLayer {
    kind: TileLayerKind,
    visible: bool,
    cells: Vec<Option<u16>>,
}

impl LegacyMap {
    fn into_tilemap(self) -> Result<Tilemap, TilemapError> {
        let mut map = Tilemap::new(
            [self.tile_size.clamp(8, 128); 2],
            self.width.clamp(1, 256),
            self.height.clamp(1, 256),
        );
        map.tilesets.push(Tileset::nova_palette(map.tile_size));
        for layer in self.layers {
            let index = map
                .layers
                .iter()
                .position(|entry| entry.kind == layer.kind)
                .unwrap();
            map.layers[index].visible = layer.visible;
            for (i, cell) in layer
                .cells
                .into_iter()
                .take((map.width * map.height) as usize)
                .enumerate()
            {
                if let Some(id) = cell {
                    map.set(
                        index,
                        i as u32 % map.width,
                        i as u32 / map.width,
                        TileCell {
                            tileset_id: 0,
                            tile_id: id.into(),
                        },
                    )?;
                }
            }
        }
        Ok(map)
    }
}

pub struct NovaPaletteTile {
    pub id: u32,
    pub color: [u8; 3],
    pub accent: [u8; 3],
    pub solid: bool,
}

pub const NOVA_PALETTE: &[NovaPaletteTile] = &[
    NovaPaletteTile {
        id: 1,
        color: [74, 148, 76],
        accent: [98, 174, 92],
        solid: false,
    },
    NovaPaletteTile {
        id: 2,
        color: [52, 118, 196],
        accent: [96, 162, 232],
        solid: true,
    },
    NovaPaletteTile {
        id: 3,
        color: [186, 152, 104],
        accent: [212, 180, 132],
        solid: false,
    },
    NovaPaletteTile {
        id: 4,
        color: [112, 118, 130],
        accent: [148, 154, 166],
        solid: true,
    },
    NovaPaletteTile {
        id: 5,
        color: [38, 104, 56],
        accent: [66, 138, 76],
        solid: true,
    },
    NovaPaletteTile {
        id: 6,
        color: [152, 104, 62],
        accent: [178, 128, 82],
        solid: false,
    },
    NovaPaletteTile {
        id: 7,
        color: [164, 68, 58],
        accent: [198, 96, 84],
        solid: false,
    },
    NovaPaletteTile {
        id: 8,
        color: [120, 74, 42],
        accent: [214, 184, 96],
        solid: false,
    },
    NovaPaletteTile {
        id: 9,
        color: [176, 122, 46],
        accent: [238, 204, 88],
        solid: true,
    },
    NovaPaletteTile {
        id: 10,
        color: [192, 54, 64],
        accent: [242, 128, 96],
        solid: false,
    },
    NovaPaletteTile {
        id: 11,
        color: [134, 94, 58],
        accent: [164, 122, 82],
        solid: false,
    },
    NovaPaletteTile {
        id: 12,
        color: [86, 162, 88],
        accent: [244, 198, 88],
        solid: false,
    },
];

pub const DEFAULT_TILE_COLOR: [u8; 3] = [130, 96, 168];

pub fn nova_palette_tile(id: u32) -> Option<&'static NovaPaletteTile> {
    NOVA_PALETTE.iter().find(|tile| tile.id == id)
}

impl Tileset {
    pub fn nova_palette(tile_size: [u32; 2]) -> Self {
        Self {
            id: 0,
            name: "NOVA".into(),
            asset_id: None,
            asset_path: None,
            tile_size,
            columns: NOVA_PALETTE.last().map_or(1, |tile| tile.id + 1),
            rows: 1,
            flags: NOVA_PALETTE
                .iter()
                .filter(|tile| tile.solid)
                .map(|tile| {
                    (
                        tile.id,
                        TileFlags {
                            solid: true,
                            ..TileFlags::default()
                        },
                    )
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod legacy_tests {
    use super::*;

    #[test]
    fn old_tilemap_and_partial_camera_use_defaults() {
        let map = Tilemap::from_ron("(tile_size: (16, 16), width: 2, height: 3)").unwrap();
        assert_eq!(map.camera, TilemapCamera::default());
        let camera: TilemapCamera = ron::from_str("(follow_player: false)").unwrap();
        assert_eq!(
            camera,
            TilemapCamera {
                follow_player: false,
                ..map.camera
            }
        );
    }

    #[test]
    fn map_bounds_and_camera_clamping_support_different_axis_sizes() {
        let map = Tilemap::new([32, 16], 60, 40);
        assert_eq!(map.world_size(), [1920.0, 640.0]);
        assert_eq!(map.world_bounds(), ([0.0, -640.0], [1920.0, 0.0]));
        assert_eq!(
            map.clamp_camera_position([-1.0, 1.0], [640.0, 480.0]),
            [320.0, -240.0]
        );
        assert_eq!(
            map.clamp_camera_position([2000.0, -700.0], [640.0, 480.0]),
            [1600.0, -400.0]
        );
        let small = Tilemap::new([32, 16], 10, 8);
        assert_eq!(
            small.clamp_camera_position([10.0, -100.0], [640.0, 480.0]),
            [160.0, -64.0]
        );
        assert_eq!(
            map.clamp_camera_position([500.0, 5.0], [640.0, 800.0]),
            [500.0, -320.0]
        );
    }

    #[test]
    fn deadzone_only_moves_axes_outside_its_radius() {
        assert_eq!(
            Tilemap::apply_deadzone([100.0, 50.0], [125.0, -20.0], [32.0, 24.0]),
            [100.0, 4.0]
        );
        assert_eq!(
            Tilemap::apply_deadzone([0.0; 2], [8.0, -4.0], [0.0, -1.0]),
            [8.0, -4.0]
        );
    }

    #[test]
    fn v1_palette_maps_keep_cells_visibility_and_collision() {
        let map = Tilemap::from_ron(
            "V1((width: 2, height: 1, tile_size: 16, layers: [(kind: Ground, visible: false, cells: [Some(2), Some(1)])]))",
        ).unwrap();
        assert!(!map.layers[0].visible);
        assert!(map.is_solid(0, 0));
        assert_eq!(map.get(0, 1, 0).unwrap().tile_id, 1);
        assert_eq!(Tilemap::from_ron(&map.to_ron().unwrap()).unwrap(), map);
    }
}

fn dense_len(width: u32, height: u32) -> Option<usize> {
    usize::try_from(u64::from(width) * u64::from(height)).ok()
}

fn dense_index(width: u32, x: u32, y: u32) -> Option<usize> {
    usize::try_from(u64::from(y) * u64::from(width) + u64::from(x)).ok()
}

#[derive(Debug)]
pub enum TilemapError {
    Decode(ron::error::SpannedError),
    Encode(ron::Error),
    InvalidDimensions,
    DuplicateTileset(u32),
    InvalidTileset(u32),
    InvalidFlags {
        tileset: u32,
        tile_id: u32,
    },
    InvalidLayer(usize),
    UnknownLayer(usize),
    OutOfBounds {
        layer: usize,
        x: u32,
        y: u32,
    },
    InvalidDenseLength {
        layer: usize,
        expected: Option<usize>,
        actual: usize,
    },
    InvalidCell {
        layer: usize,
        cell: TileCell,
    },
}

impl fmt::Display for TilemapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(error) => write!(f, "invalid tilemap RON: {error}"),
            Self::Encode(error) => write!(f, "could not encode tilemap RON: {error}"),
            Self::InvalidDimensions => write!(f, "tilemap and tile dimensions must be positive"),
            Self::DuplicateTileset(id) => write!(f, "duplicate tileset ID {id}"),
            Self::InvalidTileset(id) => write!(
                f,
                "tileset {id} requires a name and positive grid and tile dimensions"
            ),
            Self::InvalidFlags { tileset, tile_id } => write!(
                f,
                "metadata for tile {tile_id} is outside tileset {tileset}"
            ),
            Self::InvalidLayer(layer) => {
                write!(f, "layer {layer} requires a name and opacity in 0..=1")
            }
            Self::UnknownLayer(layer) => write!(f, "unknown tile layer {layer}"),
            Self::OutOfBounds { layer, x, y } => {
                write!(f, "cell ({x}, {y}) in layer {layer} is outside the map")
            }
            Self::InvalidDenseLength {
                layer,
                expected: Some(expected),
                actual,
            } => write!(f, "layer {layer} has {actual} cells, expected {expected}"),
            Self::InvalidDenseLength {
                layer,
                expected: None,
                ..
            } => write!(f, "layer {layer} is too large for dense storage"),
            Self::InvalidCell { layer, cell } => write!(
                f,
                "layer {layer} references missing tile {} in tileset {}",
                cell.tile_id, cell.tileset_id
            ),
        }
    }
}

impl std::error::Error for TilemapError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decode(error) => Some(error),
            Self::Encode(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> Tilemap {
        let mut map = Tilemap::new([16, 16], 3, 2);
        map.tilesets.push(Tileset {
            id: 1,
            name: "Overworld".into(),
            asset_id: None,
            asset_path: Some("tiles.png".into()),
            tile_size: [16, 16],
            columns: 3,
            rows: 1,
            flags: BTreeMap::from([
                (
                    1,
                    TileFlags {
                        passability: TilePassability {
                            north: false,
                            ..TilePassability::default()
                        },
                        terrain_tag: 2,
                        ..TileFlags::default()
                    },
                ),
                (
                    2,
                    TileFlags {
                        solid: true,
                        ..TileFlags::default()
                    },
                ),
            ]),
        });
        map.layers[2].cells = TileCells::Dense(vec![None; 6]);
        map.layers[2].visible = false;
        map
    }

    #[test]
    fn sparse_and_dense_layers_round_trip_and_compose_collision() {
        let mut map = map();
        let ledge = TileCell {
            tileset_id: 1,
            tile_id: 1,
        };
        let wall = TileCell {
            tileset_id: 1,
            tile_id: 2,
        };
        assert_eq!(
            map.layers
                .iter()
                .map(|layer| layer.name.as_str())
                .collect::<Vec<_>>(),
            ["Ground", "Decoration", "Collision", "Overhead"]
        );
        assert_eq!(map.get(0, 2, 1), None);
        assert!(map.is_passable(2, 1, TileDirection::North));
        map.set(0, 2, 1, ledge).unwrap();
        assert!(!map.is_passable(2, 1, TileDirection::North));
        assert!(map.is_passable(2, 1, TileDirection::South));
        assert!(!map.is_solid(2, 1));
        map.set(2, 2, 1, wall).unwrap();
        assert!(map.is_solid(2, 1));
        assert!(!map.is_passable(2, 1, TileDirection::South));
        assert_eq!(map.cell_flags(ledge).unwrap().terrain_tag, 2);
        assert_eq!(map.get(0, 2, 1), Some(ledge));
        assert_eq!(map.get(2, 2, 1), Some(wall));
        assert_eq!(Tilemap::from_ron(&map.to_ron().unwrap()).unwrap(), map);
        map.clear(2, 2, 1).unwrap();
        map.clear(0, 2, 1).unwrap();
        assert!(map.is_passable(2, 1, TileDirection::North));
    }

    #[test]
    fn rejects_invalid_storage_and_references() {
        let mut map = map();
        assert!(matches!(
            map.clear(0, 3, 0),
            Err(TilemapError::OutOfBounds { .. })
        ));
        assert!(matches!(
            map.clear(4, 0, 0),
            Err(TilemapError::UnknownLayer(4))
        ));
        assert!(matches!(
            map.set(
                0,
                0,
                0,
                TileCell {
                    tileset_id: 1,
                    tile_id: 3
                }
            ),
            Err(TilemapError::InvalidCell { .. })
        ));
        map.layers[0].cells = TileCells::Sparse(BTreeMap::from([(
            (7, 0),
            TileCell {
                tileset_id: 1,
                tile_id: 0,
            },
        )]));
        assert!(matches!(
            map.validate(),
            Err(TilemapError::OutOfBounds { .. })
        ));
        map.layers[0].cells = TileCells::default();
        map.layers[2].cells = TileCells::Dense(vec![None; 2]);
        assert!(matches!(
            map.to_ron(),
            Err(TilemapError::InvalidDenseLength { .. })
        ));
        map.tilesets.push(map.tilesets[0].clone());
        assert!(matches!(
            map.validate(),
            Err(TilemapError::DuplicateTileset(1))
        ));
        assert!(matches!(
            Tilemap::from_ron("()"),
            Err(TilemapError::Decode(_))
        ));
    }

    #[test]
    fn empty_map_and_sparse_metadata_use_passable_defaults() {
        let map = Tilemap::from_ron("(tile_size: (16, 16), width: 1, height: 1)").unwrap();
        assert!(map.layers.is_empty());
        assert!(map.is_passable(0, 0, TileDirection::West));
        assert!(!map.is_passable(1, 0, TileDirection::West));
        assert_eq!(
            ron::from_str::<TileFlags>("()").unwrap(),
            TileFlags::default()
        );
    }
}
