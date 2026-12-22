use std::{
    collections::VecDeque,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use egui::{pos2, vec2, Align2, Color32, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Ui};
use nova_core::tilemap::{nova_palette_tile, NovaPaletteTile, DEFAULT_TILE_COLOR, NOVA_PALETTE};
pub(crate) use nova_core::TileLayerKind;
use nova_core::{TileCell, TileCells, TileLayer, Tilemap, TilemapCamera, Tileset};
use nova_editor::command::{Command, CommandStack};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};

const HISTORY_LIMIT: usize = 128;
const DEFAULT_WIDTH: u32 = 20;
const DEFAULT_HEIGHT: u32 = 15;
const DEFAULT_TILE_SIZE: u32 = 32;
const MIN_MAP_DIM: u32 = 1;
const MAX_MAP_DIM: u32 = 512;
const MIN_ZOOM: f32 = 0.001;
const MAX_ZOOM: f32 = 4.0;
const PRESETS: [(TextKey, u32, u32); 5] = [
    (TextKey::MapSingleScreen, 20, 15),
    (TextKey::MapWideCorridor, 60, 15),
    (TextKey::MapTallHall, 20, 45),
    (TextKey::MapLargeArea, 60, 40),
    (TextKey::MapHugeWorld, 100, 60),
];

pub(crate) const LAYERS: [TileLayerKind; 4] = [
    TileLayerKind::Ground,
    TileLayerKind::Decoration,
    TileLayerKind::Collision,
    TileLayerKind::Overhead,
];

pub(crate) fn layer_label(kind: TileLayerKind) -> TextKey {
    match kind {
        TileLayerKind::Ground => TextKey::LayerGround,
        TileLayerKind::Decoration => TextKey::LayerDecoration,
        TileLayerKind::Collision => TextKey::LayerCollision,
        TileLayerKind::Overhead => TextKey::LayerOverhead,
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) enum TileBrushTool {
    #[default]
    Pencil,
    Rectangle,
    FloodFill,
    Eraser,
}

impl TileBrushTool {
    pub(crate) const ALL: [Self; 4] =
        [Self::Pencil, Self::Rectangle, Self::FloodFill, Self::Eraser];

    pub(crate) fn label_key(self) -> TextKey {
        match self {
            Self::Pencil => TextKey::ToolPencil,
            Self::Rectangle => TextKey::ToolRectangle,
            Self::FloodFill => TextKey::ToolFloodFill,
            Self::Eraser => TextKey::ToolEraser,
        }
    }
}

fn palette_label(id: u32) -> TextKey {
    match id {
        1 => TextKey::TileGrass,
        2 => TextKey::TileWater,
        3 => TextKey::TilePath,
        4 => TextKey::TileStoneWall,
        5 => TextKey::TileTree,
        6 => TextKey::TileWoodFloor,
        7 => TextKey::TileRoof,
        8 => TextKey::TileDoor,
        9 => TextKey::TileChest,
        10 => TextKey::TileHazard,
        11 => TextKey::TileBridge,
        12 => TextKey::TileFlowers,
        _ => unreachable!("unknown NOVA palette ID"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TilemapDraft(Tilemap);

impl std::ops::Deref for TilemapDraft {
    type Target = Tilemap;

    fn deref(&self) -> &Tilemap {
        &self.0
    }
}

impl Default for TilemapDraft {
    fn default() -> Self {
        let mut draft = Self::new(DEFAULT_WIDTH, DEFAULT_HEIGHT, DEFAULT_TILE_SIZE);
        // Seed a clean grass ground canvas so the map editor is immediately visual.
        draft.fill_rect_cells(
            TileLayerKind::Ground,
            (0, 0),
            (DEFAULT_WIDTH - 1, DEFAULT_HEIGHT - 1),
            Some(TileCell {
                tileset_id: 0,
                tile_id: 1,
            }),
        );
        draft
    }
}

impl TilemapDraft {
    pub(crate) fn new(width: u32, height: u32, tile_size: u32) -> Self {
        let width = width.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        let height = height.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        let tile_size = tile_size.clamp(8, 128);
        let mut map = Tilemap::new([tile_size; 2], width, height);
        map.tilesets.push(Tileset::nova_palette(map.tile_size));
        Self(map)
    }

    fn layer_index(&self, kind: TileLayerKind) -> usize {
        self.layers
            .iter()
            .position(|layer| layer.kind == kind)
            .expect("standard layer")
    }

    fn layer_mut(&mut self, kind: TileLayerKind) -> &mut TileLayer {
        let index = self.layer_index(kind);
        &mut self.0.layers[index]
    }

    #[cfg(test)]
    fn layer(&self, kind: TileLayerKind) -> &TileLayer {
        &self.layers[self.layer_index(kind)]
    }

    #[cfg(test)]
    fn get(&self, kind: TileLayerKind, x: u32, y: u32) -> Option<u16> {
        self.0
            .get(self.layer_index(kind), x, y)
            .and_then(|cell| u16::try_from(cell.tile_id).ok())
    }

    #[cfg(test)]
    pub(crate) fn set(&mut self, kind: TileLayerKind, x: u32, y: u32, tile: Option<u16>) -> bool {
        self.set_cell(
            kind,
            x,
            y,
            tile.map(|tile_id| TileCell {
                tileset_id: 0,
                tile_id: tile_id.into(),
            }),
        )
    }

    fn set_cell(&mut self, kind: TileLayerKind, x: u32, y: u32, tile: Option<TileCell>) -> bool {
        let layer = self.layer_index(kind);
        if self.0.get(layer, x, y) == tile {
            return false;
        }
        match tile {
            Some(cell) => self.0.set(layer, x, y, cell).is_ok(),
            None => self.0.clear(layer, x, y).is_ok(),
        }
    }

    #[cfg(test)]
    pub(crate) fn paint_line(
        &mut self,
        kind: TileLayerKind,
        from: (u32, u32),
        to: (u32, u32),
        tile: Option<u16>,
    ) -> bool {
        let tile = tile.map(|tile_id| TileCell {
            tileset_id: 0,
            tile_id: tile_id.into(),
        });
        self.paint_line_cells(kind, from, to, tile)
    }

    fn paint_line_cells(
        &mut self,
        kind: TileLayerKind,
        from: (u32, u32),
        to: (u32, u32),
        tile: Option<TileCell>,
    ) -> bool {
        let mut x0 = from.0 as i64;
        let mut y0 = from.1 as i64;
        let x1 = to.0 as i64;
        let y1 = to.1 as i64;
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let mut changed = false;
        loop {
            if x0 >= 0 && y0 >= 0 && self.set_cell(kind, x0 as u32, y0 as u32, tile) {
                changed = true;
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
        changed
    }

    #[cfg(test)]
    pub(crate) fn fill_rect(
        &mut self,
        kind: TileLayerKind,
        start: (u32, u32),
        end: (u32, u32),
        tile: Option<u16>,
    ) -> bool {
        let tile = tile.map(|tile_id| TileCell {
            tileset_id: 0,
            tile_id: tile_id.into(),
        });
        self.fill_rect_cells(kind, start, end, tile)
    }

    fn fill_rect_cells(
        &mut self,
        kind: TileLayerKind,
        start: (u32, u32),
        end: (u32, u32),
        tile: Option<TileCell>,
    ) -> bool {
        let min_x = start.0.min(end.0).min(self.width.saturating_sub(1));
        let max_x = start.0.max(end.0).min(self.width.saturating_sub(1));
        let min_y = start.1.min(end.1).min(self.height.saturating_sub(1));
        let max_y = start.1.max(end.1).min(self.height.saturating_sub(1));
        let mut changed = false;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if self.set_cell(kind, x, y, tile) {
                    changed = true;
                }
            }
        }
        changed
    }

    #[cfg(test)]
    pub(crate) fn flood_fill(
        &mut self,
        kind: TileLayerKind,
        start: (u32, u32),
        replacement: Option<u16>,
    ) -> bool {
        let replacement = replacement.map(|tile_id| TileCell {
            tileset_id: 0,
            tile_id: tile_id.into(),
        });
        self.flood_fill_cells(kind, start, replacement)
    }

    fn flood_fill_cells(
        &mut self,
        kind: TileLayerKind,
        start: (u32, u32),
        replacement: Option<TileCell>,
    ) -> bool {
        if start.0 >= self.width || start.1 >= self.height {
            return false;
        }
        let target = self.0.get(self.layer_index(kind), start.0, start.1);
        if target == replacement {
            return false;
        }
        let mut queue = VecDeque::new();
        queue.push_back(start);
        let mut changed = false;
        while let Some((x, y)) = queue.pop_front() {
            if self.0.get(self.layer_index(kind), x, y) != target {
                continue;
            }
            if !self.set_cell(kind, x, y, replacement) {
                continue;
            }
            changed = true;
            if x > 0 {
                queue.push_back((x - 1, y));
            }
            if x + 1 < self.width {
                queue.push_back((x + 1, y));
            }
            if y > 0 {
                queue.push_back((x, y - 1));
            }
            if y + 1 < self.height {
                queue.push_back((x, y + 1));
            }
        }
        changed
    }

    pub(crate) fn clear_layer(&mut self, kind: TileLayerKind) -> bool {
        let cells = &mut self.layer_mut(kind).cells;
        let occupied = match cells {
            TileCells::Sparse(cells) => !cells.is_empty(),
            TileCells::Dense(cells) => cells.iter().any(Option::is_some),
        };
        *cells = TileCells::default();
        occupied
    }

    pub(crate) fn resize(&mut self, new_width: u32, new_height: u32) -> bool {
        let new_width = new_width.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        let new_height = new_height.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        if new_width == self.width && new_height == self.height {
            return false;
        }
        let old_width = self.width as usize;
        for layer in &mut self.0.layers {
            match &mut layer.cells {
                TileCells::Sparse(cells) => {
                    cells.retain(|&(x, y), _| x < new_width && y < new_height)
                }
                TileCells::Dense(cells) => {
                    layer.cells = TileCells::Sparse(
                        cells
                            .iter()
                            .enumerate()
                            .filter_map(|(index, cell)| {
                                let (x, y) =
                                    ((index % old_width) as u32, (index / old_width) as u32);
                                cell.filter(|_| x < new_width && y < new_height)
                                    .map(|cell| ((x, y), cell))
                            })
                            .collect(),
                    );
                }
            }
        }
        self.0.width = new_width;
        self.0.height = new_height;
        true
    }

    pub(crate) fn save(&self, path: &Path) -> io::Result<()> {
        let text = self.0.to_ron().map_err(io::Error::other)?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(text.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    pub(crate) fn load(path: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        Tilemap::from_ron(&text)
            .map(Self::from_core)
            .map_err(io::Error::other)
    }

    pub(crate) fn from_core(mut map: Tilemap) -> Self {
        for kind in LAYERS {
            if !map.layers.iter().any(|layer| layer.kind == kind) {
                map.layers.push(TileLayer::new(kind));
            }
        }
        Self(map)
    }

    pub(crate) fn core(&self) -> &Tilemap {
        &self.0
    }
}

struct TilemapChange(TilemapDraft);

impl Command<TilemapDraft> for TilemapChange {
    fn execute(&mut self, draft: &mut TilemapDraft) {
        let visibilities: Vec<(TileLayerKind, bool)> = draft
            .layers
            .iter()
            .map(|layer| (layer.kind, layer.visible))
            .collect();
        std::mem::swap(draft, &mut self.0);
        for (kind, visible) in visibilities {
            draft.layer_mut(kind).visible = visible;
        }
    }

    fn undo(&mut self, draft: &mut TilemapDraft) {
        self.execute(draft);
    }
}

struct CameraChange(TilemapCamera);

impl Command<TilemapDraft> for CameraChange {
    fn execute(&mut self, draft: &mut TilemapDraft) {
        std::mem::swap(&mut self.0, &mut draft.0.camera);
    }

    fn undo(&mut self, draft: &mut TilemapDraft) {
        self.execute(draft);
    }
}

pub(crate) struct TilemapEditor {
    pub(crate) draft: TilemapDraft,
    saved: TilemapDraft,
    pub(crate) history: CommandStack<TilemapDraft>,
    pub(crate) active_layer: TileLayerKind,
    pub(crate) active_tool: TileBrushTool,
    selected_tile: TileCell,
    pub(crate) show_grid: bool,
    pub(crate) zoom: f32,
    pan: egui::Vec2,
    space_pan: bool,
    fit_map: bool,
    show_camera_frame: bool,
    stroke_snapshot: Option<TilemapDraft>,
    last_stroke_cell: Option<(u32, u32)>,
    rect_anchor: Option<(u32, u32)>,
    loaded_root: Option<PathBuf>,
    saved_external_map: bool,
    embedded: bool,
    load_error: Option<UiMessage>,
    width_input: u32,
    height_input: u32,
}

impl Default for TilemapEditor {
    fn default() -> Self {
        let draft = TilemapDraft::default();
        Self {
            width_input: draft.width,
            height_input: draft.height,
            saved: draft.clone(),
            draft,
            history: CommandStack::new(HISTORY_LIMIT),
            active_layer: TileLayerKind::Ground,
            active_tool: TileBrushTool::Pencil,
            selected_tile: TileCell {
                tileset_id: 0,
                tile_id: 1,
            },
            show_grid: true,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            space_pan: false,
            fit_map: false,
            show_camera_frame: true,
            stroke_snapshot: None,
            last_stroke_cell: None,
            rect_anchor: None,
            loaded_root: None,
            saved_external_map: false,
            embedded: false,
            load_error: None,
        }
    }
}

impl TilemapEditor {
    pub(crate) fn dirty(&self) -> bool {
        self.draft != self.saved
    }

    pub(crate) fn zoom_in(&mut self) {
        self.zoom = (self.zoom * 1.25).clamp(MIN_ZOOM, MAX_ZOOM);
    }

    pub(crate) fn zoom_out(&mut self) {
        self.zoom = (self.zoom / 1.25).clamp(MIN_ZOOM, MAX_ZOOM);
    }

    pub(crate) fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
    }

    pub(crate) fn navigate(&mut self, redo: bool) {
        let changed = if redo {
            self.history.redo(&mut self.draft)
        } else {
            self.history.undo(&mut self.draft)
        };
        if changed {
            self.width_input = self.draft.width;
            self.height_input = self.draft.height;
        }
    }

    pub(crate) fn history_target(
        &mut self,
    ) -> (&mut CommandStack<TilemapDraft>, &mut TilemapDraft) {
        (&mut self.history, &mut self.draft)
    }

    pub(crate) fn sync_dimension_inputs(&mut self) {
        self.width_input = self.draft.width;
        self.height_input = self.draft.height;
    }

    fn commit(&mut self, next: TilemapDraft) {
        if next != self.draft {
            self.history.execute(TilemapChange(next), &mut self.draft);
            self.width_input = self.draft.width;
            self.height_input = self.draft.height;
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        if (width, height) != (self.draft.width, self.draft.height) {
            let mut next = self.draft.clone();
            if next.resize(width, height) {
                self.commit(next);
            }
        }
    }

    pub(crate) fn view_map(&self) -> Option<&Tilemap> {
        (self.embedded || self.saved_external_map || self.dirty()).then_some(self.draft.core())
    }

    pub(crate) fn sync_project_root(&mut self, root: &Path) {
        if !self.embedded && self.loaded_root.as_deref() == Some(root) {
            return;
        }
        self.embedded = false;
        self.saved_external_map = false;
        self.loaded_root = Some(root.to_path_buf());
        let path = root.join("tilemap.ron");
        if path.exists() {
            match TilemapDraft::load(&path) {
                Ok(loaded) => {
                    self.saved_external_map = true;
                    self.load_error = None;
                    self.width_input = loaded.width;
                    self.height_input = loaded.height;
                    self.saved = loaded.clone();
                    self.draft = loaded;
                    self.history = CommandStack::new(HISTORY_LIMIT);
                }
                Err(error) => {
                    let default = TilemapDraft::default();
                    self.width_input = default.width;
                    self.height_input = default.height;
                    self.saved = default.clone();
                    self.draft = default;
                    self.history = CommandStack::new(HISTORY_LIMIT);
                    self.load_error = Some(message!(CouldNotLoadPath, path.display(), error));
                }
            }
            return;
        }
        self.load_error = None;
        let default = TilemapDraft::default();
        self.width_input = default.width;
        self.height_input = default.height;
        self.saved = default.clone();
        self.draft = default;
        self.history = CommandStack::new(HISTORY_LIMIT);
    }

    pub(crate) fn use_scene_map(&mut self, map: Option<&Tilemap>, root: &Path) {
        if let Some(map) = map {
            let draft = TilemapDraft::from_core(map.clone());
            self.saved = draft.clone();
            self.draft = draft;
            self.history = CommandStack::new(HISTORY_LIMIT);
            self.sync_dimension_inputs();
            self.embedded = true;
            self.load_error = None;
        } else {
            self.sync_project_root(root);
        }
    }

    pub(crate) fn embedded_map(&self) -> Option<&Tilemap> {
        (self.embedded && self.dirty()).then_some(self.draft.core())
    }

    pub(crate) fn play_map(&self) -> Option<&Tilemap> {
        self.dirty().then_some(self.draft.core())
    }

    pub(crate) fn is_embedded(&self) -> bool {
        self.embedded
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved = self.draft.clone();
    }

    pub(crate) fn save_in_root(&mut self, root: &Path) -> Result<PathBuf, UiMessage> {
        if let Some(err) = &self.load_error {
            return Err(err.clone());
        }
        let path = root.join("tilemap.ron");
        self.draft
            .save(&path)
            .map_err(|error| message!(CouldNotSavePath, path.display(), error))?;
        self.saved = self.draft.clone();
        self.loaded_root = Some(root.to_path_buf());
        self.saved_external_map = true;
        Ok(path)
    }

    pub(crate) fn reload_from_root(&mut self, root: &Path) -> Result<(), UiMessage> {
        let path = root.join("tilemap.ron");
        if !path.exists() {
            self.saved_external_map = false;
            if self.load_error.is_some() {
                let default = TilemapDraft::default();
                self.width_input = default.width;
                self.height_input = default.height;
                self.saved = default.clone();
                self.draft = default;
                self.history = CommandStack::new(HISTORY_LIMIT);
                self.load_error = None;
            }
            return Ok(());
        }
        let loaded = TilemapDraft::load(&path)
            .map_err(|err| message!(CouldNotLoadPath, path.display(), err))?;
        self.saved_external_map = true;
        self.load_error = None;
        self.width_input = loaded.width;
        self.height_input = loaded.height;
        self.saved = loaded.clone();
        self.draft = loaded;
        self.history = CommandStack::new(HISTORY_LIMIT);
        Ok(())
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        project_root: &Path,
        locale: Locale,
    ) -> Result<(), UiMessage> {
        if !self.embedded {
            self.sync_project_root(project_root);
        }
        let t = |key| tr(locale, key);

        let mut error = None;
        if let Some(load_error) = &self.load_error {
            ui.colored_label(ui.visuals().error_fg_color, load_error.render(locale));
            ui.separator();
        }
        ui.horizontal_wrapped(|ui| {
            let save_label = if self.dirty() {
                format!("{} *", t(TextKey::MapSave))
            } else {
                t(TextKey::MapSave).to_owned()
            };
            if !self.embedded && ui.button(save_label).clicked() {
                if let Err(err) = self.save_in_root(project_root) {
                    error = Some(err);
                }
            }
            if !self.embedded && ui.button(t(TextKey::MapReload)).clicked() {
                if let Err(err) = self.reload_from_root(project_root) {
                    error = Some(err);
                }
            }
            if ui.button(t(TextKey::MapClearLayer)).clicked() {
                let mut next = self.draft.clone();
                if next.clear_layer(self.active_layer) {
                    self.commit(next);
                }
            }
            ui.separator();
            egui::ComboBox::from_id_salt("map_size_presets")
                .selected_text(t(TextKey::MapSizePresets))
                .show_ui(ui, |ui| {
                    for (key, width, height) in PRESETS {
                        let selected = (width, height) == (self.draft.width, self.draft.height);
                        if ui
                            .selectable_label(selected, format!("{} ({width} × {height})", t(key)))
                            .clicked()
                        {
                            self.resize(width, height);
                            self.fit_map = true;
                        }
                    }
                });
            ui.label(t(TextKey::MapWidth));
            let w_resp = ui.add(
                egui::DragValue::new(&mut self.width_input)
                    .range(MIN_MAP_DIM..=MAX_MAP_DIM)
                    .speed(0.2),
            );
            ui.label(t(TextKey::MapHeight));
            let h_resp = ui.add(
                egui::DragValue::new(&mut self.height_input)
                    .range(MIN_MAP_DIM..=MAX_MAP_DIM)
                    .speed(0.2),
            );
            if w_resp.lost_focus()
                || h_resp.lost_focus()
                || w_resp.drag_stopped()
                || h_resp.drag_stopped()
            {
                self.resize(self.width_input, self.height_input);
            }
            let [width, height] = self.draft.world_size();
            let [screen_w, screen_h] = self.draft.camera.viewport_size;
            ui.weak(format!(
                "{width:.0} × {height:.0} px · {:.1} × {:.1} {}",
                width / screen_w.max(1.0),
                height / screen_h.max(1.0),
                t(TextKey::MapScreens),
            ));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(t(TextKey::ZoomOut)).clicked() {
                self.zoom_out();
            }
            if ui.button(t(TextKey::ZoomIn)).clicked() {
                self.zoom_in();
            }
            if ui.button(t(TextKey::MapFit)).clicked() {
                self.fit_map = true;
            }
            if ui.button(t(TextKey::ResetView)).clicked() {
                self.reset_zoom();
            }
            for direction in [
                vec2(-1.0, 0.0),
                vec2(0.0, -1.0),
                vec2(0.0, 1.0),
                vec2(1.0, 0.0),
            ] {
                let response = ui
                    .add(egui::Button::new("").min_size(vec2(20.0, 18.0)))
                    .on_hover_text(t(TextKey::MapPan));
                ui.painter().arrow(
                    response.rect.center() - direction * 4.0,
                    direction * 8.0,
                    ui.style().interact(&response).fg_stroke,
                );
                if response.clicked() {
                    self.pan -= direction * 96.0;
                }
            }
            ui.separator();
            ui.weak(t(TextKey::MapHelp));
        });
        ui.separator();

        egui::SidePanel::left(ui.id().with("tile_palette_sidebar"))
            .resizable(true)
            .default_width(210.0)
            .min_width(170.0)
            .max_width(300.0)
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.strong(t(TextKey::MapLayers));
                    for kind in LAYERS {
                        ui.horizontal(|ui| {
                            let visible = &mut self.draft.layer_mut(kind).visible;
                            ui.checkbox(visible, "")
                                .on_hover_text(t(TextKey::MapLayerVisible));
                            if ui
                                .selectable_label(self.active_layer == kind, t(layer_label(kind)))
                                .clicked()
                            {
                                self.active_layer = kind;
                            }
                        });
                    }
                    ui.separator();
                    ui.collapsing(t(TextKey::Camera2d), |ui| {
                        ui.checkbox(&mut self.show_camera_frame, t(TextKey::MapCameraFrame));
                        let mut camera = self.draft.camera;
                        ui.checkbox(&mut camera.follow_player, t(TextKey::MapFollowPlayer));
                        ui.checkbox(&mut camera.clamp_to_bounds, t(TextKey::MapClampCamera));
                        camera_number(
                            ui,
                            t(TextKey::MapViewportWidth),
                            &mut camera.viewport_size[0],
                            1.0..=16384.0,
                        );
                        camera_number(
                            ui,
                            t(TextKey::MapViewportHeight),
                            &mut camera.viewport_size[1],
                            1.0..=16384.0,
                        );
                        camera_number(
                            ui,
                            t(TextKey::CameraSmoothing),
                            &mut camera.smoothing,
                            0.0..=100.0,
                        );
                        camera_number(
                            ui,
                            t(TextKey::CameraDeadzoneX),
                            &mut camera.deadzone[0],
                            0.0..=16384.0,
                        );
                        camera_number(
                            ui,
                            t(TextKey::CameraDeadzoneY),
                            &mut camera.deadzone[1],
                            0.0..=16384.0,
                        );
                        if camera != self.draft.camera {
                            self.history.execute(CameraChange(camera), &mut self.draft);
                        }
                    });
                    ui.separator();
                    ui.strong(t(TextKey::TilePalette));
                    ui.add_space(4.0);
                    for set in &self.draft.tilesets {
                        if set.id == 0
                            && set.asset_id.is_none()
                            && set.asset_path.is_none()
                            && set.name == "NOVA"
                        {
                            continue;
                        }
                        if ui
                            .selectable_label(self.selected_tile.tileset_id == set.id, &set.name)
                            .clicked()
                        {
                            self.selected_tile = TileCell {
                                tileset_id: set.id,
                                tile_id: 0,
                            };
                        }
                        if self.selected_tile.tileset_id == set.id {
                            ui.add(
                                egui::DragValue::new(&mut self.selected_tile.tile_id).range(
                                    0..=set.columns.saturating_mul(set.rows).saturating_sub(1),
                                ),
                            );
                        }
                    }
                    let builtin = self.draft.tilesets.iter().any(|set| {
                        set.id == 0
                            && set.name == "NOVA"
                            && set.asset_id.is_none()
                            && set.asset_path.is_none()
                    });
                    if builtin {
                        egui::Grid::new(ui.id().with("palette_grid"))
                            .num_columns(2)
                            .spacing([6.0, 6.0])
                            .show(ui, |ui| {
                                for (idx, entry) in NOVA_PALETTE.iter().enumerate() {
                                    let selected = self.selected_tile
                                        == (TileCell {
                                            tileset_id: 0,
                                            tile_id: entry.id,
                                        })
                                        && self.active_tool != TileBrushTool::Eraser;
                                    let (rect, response) =
                                        ui.allocate_exact_size(vec2(84.0, 34.0), Sense::click());
                                    let bg = if selected {
                                        ui.visuals().selection.bg_fill
                                    } else if response.hovered() {
                                        ui.visuals().widgets.hovered.bg_fill
                                    } else {
                                        ui.visuals().widgets.inactive.bg_fill
                                    };
                                    let border = if selected {
                                        Stroke::new(2.0_f32, Color32::WHITE)
                                    } else {
                                        Stroke::new(1.0_f32, Color32::from_gray(70))
                                    };
                                    ui.painter().rect(
                                        rect,
                                        4.0,
                                        bg,
                                        border,
                                        egui::StrokeKind::Inside,
                                    );
                                    let swatch = Rect::from_min_size(
                                        pos2(rect.min.x + 5.0, rect.min.y + 5.0),
                                        vec2(24.0, 24.0),
                                    );
                                    paint_tile_swatch(ui.painter(), swatch, entry);
                                    let text_pos = pos2(swatch.max.x + 6.0, rect.center().y);
                                    ui.painter().text(
                                        text_pos,
                                        Align2::LEFT_CENTER,
                                        t(palette_label(entry.id)),
                                        FontId::proportional(11.0),
                                        ui.visuals().text_color(),
                                    );
                                    let tooltip = if entry.solid {
                                        format!(
                                            "#{} {} ({})",
                                            entry.id,
                                            t(palette_label(entry.id)),
                                            t(TextKey::MapCollisionTag)
                                        )
                                    } else {
                                        format!("#{} {}", entry.id, t(palette_label(entry.id)))
                                    };
                                    if response.on_hover_text(tooltip).clicked() {
                                        self.selected_tile = TileCell {
                                            tileset_id: 0,
                                            tile_id: entry.id,
                                        };
                                        if self.active_tool == TileBrushTool::Eraser {
                                            self.active_tool = TileBrushTool::Pencil;
                                        }
                                    }
                                    if idx % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });
                    }
                });
            });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            self.show_canvas(ui, locale);
        });

        if let Some(err) = error {
            return Err(err);
        }
        Ok(())
    }

    fn show_canvas(&mut self, ui: &mut Ui, locale: Locale) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 0.0, Color32::from_rgb(15, 20, 28));
        let [width, height] = self.draft.world_size();
        let world_size = vec2(width, height);
        if std::mem::take(&mut self.fit_map) {
            self.pan = egui::Vec2::ZERO;
            self.zoom = (0.9 * (rect.size() / world_size).min_elem()).clamp(MIN_ZOOM, MAX_ZOOM);
        }
        let minimap = minimap_rect(rect, world_size);
        let mini_response = ui.interact(
            minimap,
            response.id.with("minimap"),
            Sense::click_and_drag(),
        );
        let navigating = mini_response.dragged_by(PointerButton::Primary)
            || mini_response.clicked_by(PointerButton::Primary);
        if navigating {
            if let Some(pointer) = mini_response.interact_pointer_pos() {
                let fraction = ((pointer - minimap.min) / minimap.size())
                    .clamp(egui::Vec2::ZERO, egui::Vec2::splat(1.0));
                self.pan = (egui::Vec2::splat(0.5) - fraction) * world_size * self.zoom;
            }
        }

        let space_pan = primary_pan(&response, &mut self.space_pan);
        if response.dragged_by(PointerButton::Middle)
            || response.dragged_by(PointerButton::Secondary)
            || space_pan && response.dragged_by(PointerButton::Primary)
        {
            self.pan += response.drag_delta();
        }
        if let Some(cursor) = response.hover_pos().filter(|pos| !minimap.contains(*pos)) {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.abs() > f32::EPSILON {
                let old = self.zoom;
                self.zoom = (old * (scroll * 0.004).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
                self.pan += (cursor - rect.center() - self.pan) * (1.0 - self.zoom / old);
            }
        }

        let cell_px = vec2(
            self.draft.tile_size[0] as f32,
            self.draft.tile_size[1] as f32,
        ) * self.zoom;
        let map_size = world_size * self.zoom;
        let origin = rect.center() - map_size * 0.5 + self.pan;
        let map_rect = Rect::from_min_size(origin, map_size);

        let hovered_cell = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
            .filter(|pos| !minimap.contains(*pos))
            .and_then(|pos| cell_at(pos, origin, cell_px, self.draft.width, self.draft.height));
        let press_cell = ui
            .input(|input| input.pointer.press_origin())
            .filter(|pos| !minimap.contains(*pos))
            .and_then(|pos| cell_at(pos, origin, cell_px, self.draft.width, self.draft.height));

        if !space_pan && !navigating {
            self.handle_painting(&response, hovered_cell, press_cell);
        }

        // Draw map backdrop
        painter.rect_filled(map_rect, 0.0, Color32::from_rgb(24, 30, 42));

        // Draw layers in order
        let mut layers: Vec<_> = self.draft.layers.iter().enumerate().collect();
        layers.sort_by_key(|(_, layer)| layer.z_order);
        let (xs, ys) = visible_cells(rect, origin, cell_px, self.draft.width, self.draft.height);
        for &(index, layer) in &layers {
            if !layer.visible {
                continue;
            }
            let paint_cell = |x, y, cell: TileCell| {
                let cell_rect =
                    Rect::from_min_size(origin + vec2(x as f32, y as f32) * cell_px, cell_px);
                if layer.kind == TileLayerKind::Collision {
                    painter.rect_filled(
                        cell_rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(220, 64, 64, 110),
                    );
                    let stroke =
                        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 160, 140, 200));
                    painter.line_segment([cell_rect.left_top(), cell_rect.right_bottom()], stroke);
                    painter.line_segment([cell_rect.right_top(), cell_rect.left_bottom()], stroke);
                } else if let Some(entry) = (cell.tileset_id == 0)
                    .then(|| nova_palette_tile(cell.tile_id))
                    .flatten()
                {
                    paint_tile_swatch(&painter, cell_rect, entry);
                } else {
                    let [r, g, b] = DEFAULT_TILE_COLOR;
                    painter.rect_filled(cell_rect, 0.0, Color32::from_rgb(r, g, b));
                }
            };
            match &layer.cells {
                TileCells::Sparse(cells) if cells.len() < xs.len().saturating_mul(ys.len()) => {
                    for (&(x, y), &cell) in cells {
                        if xs.contains(&x) && ys.contains(&y) {
                            paint_cell(x, y, cell);
                        }
                    }
                }
                _ => {
                    for y in ys.clone() {
                        for x in xs.clone() {
                            if let Some(cell) = self.draft.core().get(index, x, y) {
                                paint_cell(x, y, cell);
                            }
                        }
                    }
                }
            }
        }

        // Rectangle drag preview
        if self.active_tool == TileBrushTool::Rectangle {
            if let (Some(anchor), Some(current)) = (self.rect_anchor, hovered_cell) {
                let min_x = anchor.0.min(current.0);
                let max_x = anchor.0.max(current.0);
                let min_y = anchor.1.min(current.1);
                let max_y = anchor.1.max(current.1);
                let preview = Rect::from_min_size(
                    pos2(
                        origin.x + min_x as f32 * cell_px.x,
                        origin.y + min_y as f32 * cell_px.y,
                    ),
                    vec2(
                        (max_x - min_x + 1) as f32 * cell_px.x,
                        (max_y - min_y + 1) as f32 * cell_px.y,
                    ),
                );
                painter.rect(
                    preview,
                    0.0,
                    Color32::from_rgba_unmultiplied(96, 180, 255, 70),
                    Stroke::new(2.0_f32, Color32::from_rgb(120, 204, 255)),
                    egui::StrokeKind::Inside,
                );
            }
        }

        // Grid overlay
        if self.show_grid && cell_px.min_elem() >= 5.0 && map_rect.intersects(rect) {
            let grid_stroke =
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 34));
            for x in 0..=self.draft.width {
                let px = origin.x + x as f32 * cell_px.x;
                if px >= rect.min.x && px <= rect.max.x {
                    painter.line_segment(
                        [
                            pos2(px, map_rect.min.y.max(rect.min.y)),
                            pos2(px, map_rect.max.y.min(rect.max.y)),
                        ],
                        grid_stroke,
                    );
                }
            }
            for y in 0..=self.draft.height {
                let py = origin.y + y as f32 * cell_px.y;
                if py >= rect.min.y && py <= rect.max.y {
                    painter.line_segment(
                        [
                            pos2(map_rect.min.x.max(rect.min.x), py),
                            pos2(map_rect.max.x.min(rect.max.x), py),
                        ],
                        grid_stroke,
                    );
                }
            }
        }

        painter.rect_stroke(
            map_rect,
            0.0,
            Stroke::new(1.5_f32, Color32::from_rgb(100, 128, 168)),
            egui::StrokeKind::Outside,
        );

        if self.show_camera_frame {
            let point = (rect.center() - origin) / self.zoom;
            paint_camera_frame(
                &painter,
                self.draft.core(),
                origin,
                self.zoom,
                [point.x, -point.y],
                1.0,
                self.draft.camera.clamp_to_bounds,
            );
        }

        // Hovered cell cursor
        if let Some((cx, cy)) = hovered_cell {
            let cell_rect = Rect::from_min_size(
                pos2(
                    origin.x + cx as f32 * cell_px.x,
                    origin.y + cy as f32 * cell_px.y,
                ),
                cell_px,
            );
            let cursor_color = if self.active_tool == TileBrushTool::Eraser {
                Color32::from_rgb(245, 110, 110)
            } else {
                Color32::from_rgb(255, 224, 110)
            };
            painter.rect_stroke(
                cell_rect,
                0.0,
                Stroke::new(2.0_f32, cursor_color),
                egui::StrokeKind::Inside,
            );
        }
        paint_minimap(
            &painter,
            minimap,
            map_rect,
            rect,
            self.draft.core(),
            &layers,
        );
        mini_response.on_hover_text(tr(locale, TextKey::MapMinimap));
    }

    fn handle_painting(
        &mut self,
        response: &egui::Response,
        hovered_cell: Option<(u32, u32)>,
        press_cell: Option<(u32, u32)>,
    ) {
        let brush_value = match self.active_tool {
            TileBrushTool::Eraser => None,
            _ => Some(self.selected_tile),
        };
        let primary_down = response.is_pointer_button_down_on()
            && response.ctx.input(|input| input.pointer.primary_down());

        match self.active_tool {
            TileBrushTool::Pencil | TileBrushTool::Eraser => {
                if response.clicked_by(PointerButton::Primary) {
                    if let Some((x, y)) = hovered_cell {
                        let mut next = self.draft.clone();
                        if next.set_cell(self.active_layer, x, y, brush_value) {
                            self.commit(next);
                        }
                    }
                } else if response.drag_started_by(PointerButton::Primary) {
                    self.stroke_snapshot = Some(self.draft.clone());
                    let start = press_cell.or(hovered_cell);
                    let end = hovered_cell.or(start);
                    if let (Some(start), Some(end)) = (start, end) {
                        self.draft
                            .paint_line_cells(self.active_layer, start, end, brush_value);
                        self.last_stroke_cell = Some(end);
                    }
                } else if primary_down && self.stroke_snapshot.is_some() {
                    if let Some(cell) = hovered_cell {
                        let start = self.last_stroke_cell.unwrap_or(cell);
                        self.draft
                            .paint_line_cells(self.active_layer, start, cell, brush_value);
                        self.last_stroke_cell = Some(cell);
                    }
                } else if let Some(before) = self.stroke_snapshot.take() {
                    self.last_stroke_cell = None;
                    if before != self.draft {
                        let after = std::mem::replace(&mut self.draft, before);
                        self.commit(after);
                    }
                }
            }
            TileBrushTool::Rectangle => {
                if response.drag_started_by(PointerButton::Primary) {
                    self.rect_anchor = self.rect_anchor.or(press_cell).or(hovered_cell);
                } else if primary_down && self.rect_anchor.is_none() {
                    self.rect_anchor = press_cell.or(hovered_cell);
                } else if response.drag_stopped_by(PointerButton::Primary) {
                    if let (Some(anchor), Some(end)) = (self.rect_anchor.take(), hovered_cell) {
                        let mut next = self.draft.clone();
                        if next.fill_rect_cells(self.active_layer, anchor, end, brush_value) {
                            self.commit(next);
                        }
                    }
                } else if response.clicked_by(PointerButton::Primary) {
                    let anchor = self.rect_anchor.take().or(press_cell).or(hovered_cell);
                    if let (Some(anchor), Some(end)) = (anchor, hovered_cell) {
                        let mut next = self.draft.clone();
                        if next.fill_rect_cells(self.active_layer, anchor, end, brush_value) {
                            self.commit(next);
                        }
                    }
                } else if !primary_down {
                    self.rect_anchor = None;
                }
            }
            TileBrushTool::FloodFill => {
                if response.clicked_by(PointerButton::Primary) {
                    if let Some(cell) = hovered_cell {
                        let mut next = self.draft.clone();
                        if next.flood_fill_cells(self.active_layer, cell, brush_value) {
                            self.commit(next);
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn camera_number(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(value)
                .range(range)
                .update_while_editing(false),
        );
    });
}

pub(crate) fn primary_pan(response: &egui::Response, active: &mut bool) -> bool {
    let (started, down) = response.ctx.input(|input| {
        (
            input.key_down(egui::Key::Space)
                && input.pointer.button_pressed(PointerButton::Primary),
            input.pointer.primary_down(),
        )
    });
    if started && response.is_pointer_button_down_on() {
        *active = true;
    }
    let panning = *active;
    *active &= down;
    panning
}

pub(crate) fn paint_camera_frame(
    painter: &egui::Painter,
    map: &Tilemap,
    origin: Pos2,
    zoom: f32,
    center: [f32; 2],
    projection_scale: f32,
    clamp: bool,
) {
    let size = map
        .camera
        .viewport_size
        .map(|value| value * projection_scale);
    if !size
        .into_iter()
        .all(|value| value.is_finite() && value > 0.0)
    {
        return;
    }
    let [x, y] = if clamp {
        map.clamp_camera_position(center, size)
    } else {
        center
    };
    let frame = Rect::from_center_size(origin + vec2(x, -y) * zoom, vec2(size[0], size[1]) * zoom);
    painter.rect_stroke(
        frame,
        0.0,
        Stroke::new(2.0_f32, Color32::from_rgb(102, 219, 214)),
        egui::StrokeKind::Inside,
    );
}

fn minimap_rect(canvas: Rect, world_size: egui::Vec2) -> Rect {
    let limit = (canvas.size() * 0.28).min(vec2(160.0, 110.0));
    let scale = (limit / world_size).min_elem();
    let size = (world_size * scale).max(vec2(8.0, 8.0));
    let corner = canvas.right_bottom() - vec2(12.0, 12.0);
    Rect::from_min_max(corner - size, corner)
}

fn minimap_block_cells(
    tiles: &Tilemap,
    layers: &[(usize, &TileLayer)],
    skip_x: u32,
    skip_y: u32,
) -> Vec<Option<TileCell>> {
    let columns = tiles.width.div_ceil(skip_x) as usize;
    let mut blocks = vec![None; columns * tiles.height.div_ceil(skip_y) as usize];
    let mut visit = |x: u32, y: u32, cell| {
        if x >= tiles.width || y >= tiles.height {
            return;
        }
        let index = (y / skip_y) as usize * columns + (x / skip_x) as usize;
        blocks[index].get_or_insert(cell);
    };
    for &(_, layer) in layers.iter().rev() {
        if !layer.visible || layer.kind == TileLayerKind::Collision {
            continue;
        }
        match &layer.cells {
            TileCells::Sparse(cells) => {
                for (&(x, y), &cell) in cells {
                    visit(x, y, cell);
                }
            }
            TileCells::Dense(cells) => {
                let width = tiles.width as usize;
                for (index, &cell) in cells.iter().enumerate() {
                    if let Some(cell) = cell {
                        visit((index % width) as u32, (index / width) as u32, cell);
                    }
                }
            }
        }
    }
    blocks
}

fn paint_minimap(
    painter: &egui::Painter,
    minimap: Rect,
    map: Rect,
    canvas: Rect,
    tiles: &Tilemap,
    layers: &[(usize, &TileLayer)],
) {
    painter.rect_filled(minimap.expand(3.0), 3.0, Color32::from_rgb(13, 18, 26));
    painter.rect_filled(minimap, 0.0, Color32::from_rgb(58, 77, 103));
    let skip_x = tiles.width.div_ceil(64);
    let skip_y = tiles.height.div_ceil(48);
    let pixel = minimap.size() / vec2(tiles.width as f32, tiles.height as f32);
    let columns = tiles.width.div_ceil(skip_x);
    for (index, cell) in minimap_block_cells(tiles, layers, skip_x, skip_y)
        .into_iter()
        .enumerate()
    {
        if let Some(cell) = cell {
            let x = (index as u32 % columns) * skip_x;
            let y = (index as u32 / columns) * skip_y;
            let [r, g, b] = (cell.tileset_id == 0)
                .then(|| nova_palette_tile(cell.tile_id))
                .flatten()
                .map_or(DEFAULT_TILE_COLOR, |tile| tile.color);
            painter.rect_filled(
                Rect::from_min_size(
                    minimap.min + vec2(x as f32, y as f32) * pixel,
                    vec2(
                        skip_x.min(tiles.width - x) as f32,
                        skip_y.min(tiles.height - y) as f32,
                    ) * pixel,
                ),
                0.0,
                Color32::from_rgb(r, g, b),
            );
        }
    }
    let project = |point| minimap.min + (point - map.min) / map.size() * minimap.size();
    let visible = Rect::from_min_max(project(canvas.min), project(canvas.max)).intersect(minimap);
    if visible.is_positive() {
        painter.rect(
            visible,
            0.0,
            Color32::from_rgba_unmultiplied(102, 219, 214, 56),
            Stroke::new(1.5_f32, Color32::from_rgb(102, 219, 214)),
            egui::StrokeKind::Inside,
        );
    }
}

fn visible_cells(
    canvas: Rect,
    origin: Pos2,
    cell: egui::Vec2,
    width: u32,
    height: u32,
) -> (std::ops::Range<u32>, std::ops::Range<u32>) {
    let start = (canvas.min - origin) / cell;
    let end = (canvas.max - origin) / cell;
    (
        (start.x.floor() as u32).min(width)..(end.x.ceil() as u32).min(width),
        (start.y.floor() as u32).min(height)..(end.y.ceil() as u32).min(height),
    )
}

fn cell_at(
    pos: Pos2,
    origin: Pos2,
    cell_px: egui::Vec2,
    width: u32,
    height: u32,
) -> Option<(u32, u32)> {
    let rel = pos - origin;
    if rel.x < 0.0 || rel.y < 0.0 {
        return None;
    }
    let x = (rel.x / cell_px.x).floor() as u32;
    let y = (rel.y / cell_px.y).floor() as u32;
    if x < width && y < height {
        Some((x, y))
    } else {
        None
    }
}

fn paint_tile_swatch(painter: &egui::Painter, rect: Rect, entry: &NovaPaletteTile) {
    let [r, g, b] = entry.color;
    let [ar, ag, ab] = entry.accent;
    painter.rect_filled(rect, 0.0, Color32::from_rgb(r, g, b));
    let inset = rect.shrink(rect.width().min(rect.height()) * 0.22);
    if inset.width() >= 2.0 && inset.height() >= 2.0 {
        painter.rect_filled(inset, 2.0, Color32::from_rgb(ar, ag, ab));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimap_blocks_include_isolated_tiles_and_prefer_the_top_visible_layer() {
        let mut map = TilemapDraft::new(129, 97, 32);
        assert!(map.set(TileLayerKind::Decoration, 1, 1, Some(2)));
        assert!(map.set(TileLayerKind::Collision, 0, 1, Some(4)));
        assert!(map.set(TileLayerKind::Overhead, 2, 1, Some(5)));
        map.layer_mut(TileLayerKind::Overhead).visible = false;
        let mut dense = vec![None; 129 * 97];
        dense[96 * 129 + 128] = Some(TileCell {
            tileset_id: 0,
            tile_id: 3,
        });
        dense[0] = Some(TileCell {
            tileset_id: 0,
            tile_id: 1,
        });
        dense[7 * 129 + 7] = dense[0];
        map.layer_mut(TileLayerKind::Ground).cells = TileCells::Dense(dense);
        let mut layers: Vec<_> = map.layers.iter().enumerate().collect();
        layers.sort_by_key(|(_, layer)| layer.z_order);
        let tiles = minimap_block_cells(map.core(), &layers, 3, 3);
        assert_eq!(tiles[0].unwrap().tile_id, 2);
        assert_eq!(tiles[2 * 43 + 2].unwrap().tile_id, 1);
        assert_eq!(tiles.last().unwrap().unwrap().tile_id, 3);
        assert_eq!(tiles.iter().flatten().count(), 3);
        assert_eq!(tiles[1], None);
    }

    #[test]
    fn extended_map_painting_uses_the_panned_and_zoomed_cell_coordinates() {
        let mut map = TilemapDraft::new(512, 512, 32);
        let origin = pos2(-8000.0, -8000.0);
        let cell = vec2(16.0, 16.0);
        let edge = origin + cell * 511.0;
        let canvas = Rect::from_min_size(edge - cell, cell * 2.0);
        assert_eq!(
            visible_cells(canvas, origin, cell, map.width, map.height),
            (510..512, 510..512)
        );
        let point = edge + cell * 0.5;
        let (x, y) = cell_at(point, origin, cell, map.width, map.height).unwrap();
        assert_eq!((x, y), (511, 511));
        assert!(map.set(TileLayerKind::Ground, x, y, Some(1)));
        assert_eq!(map.get(TileLayerKind::Ground, x, y), Some(1));
        assert_eq!(
            cell_at(edge + cell, origin, cell, map.width, map.height),
            None
        );
        let offscreen = Rect::from_min_size(origin - cell * 3.0, cell);
        assert_eq!(
            visible_cells(offscreen, origin, cell, map.width, map.height),
            (0..0, 0..0)
        );
    }

    #[test]
    fn resizing_and_camera_edits_undo_independently() {
        let mut editor = TilemapEditor::default();
        editor.resize(60, 40);
        editor.history.execute(
            CameraChange(TilemapCamera {
                clamp_to_bounds: false,
                ..editor.draft.camera
            }),
            &mut editor.draft,
        );
        assert_eq!(editor.view_map().unwrap().world_size(), [1920.0, 1280.0]);
        assert!(!editor.draft.camera.clamp_to_bounds);
        editor.navigate(false);
        assert!(editor.draft.camera.clamp_to_bounds);
        assert_eq!(editor.draft.width, 60);
        editor.navigate(false);
        assert!(editor.view_map().is_none());
    }

    #[test]
    fn pencil_eraser_and_layer_isolation() {
        let mut map = TilemapDraft::new(6, 5, 32);
        assert!(map.set(TileLayerKind::Ground, 2, 3, Some(1)));
        assert!(!map.set(TileLayerKind::Ground, 2, 3, Some(1)));
        assert_eq!(map.get(TileLayerKind::Ground, 2, 3), Some(1));
        assert_eq!(map.get(TileLayerKind::Decoration, 2, 3), None);

        assert!(map.set(TileLayerKind::Collision, 2, 3, Some(4)));
        assert_eq!(map.get(TileLayerKind::Collision, 2, 3), Some(4));
        assert!(map.set(TileLayerKind::Ground, 2, 3, None));
        assert_eq!(map.get(TileLayerKind::Ground, 2, 3), None);
        assert_eq!(map.get(TileLayerKind::Collision, 2, 3), Some(4));
    }

    #[test]
    fn rectangle_fill_works_in_any_drag_direction() {
        let mut map = TilemapDraft::new(8, 8, 32);
        assert!(map.fill_rect(TileLayerKind::Decoration, (4, 5), (2, 3), Some(7)));
        for y in 3..=5 {
            for x in 2..=4 {
                assert_eq!(map.get(TileLayerKind::Decoration, x, y), Some(7));
            }
        }
        assert_eq!(map.get(TileLayerKind::Decoration, 1, 3), None);
        assert_eq!(map.get(TileLayerKind::Decoration, 5, 5), None);
    }

    #[test]
    fn flood_fill_respects_boundaries_and_ignores_same_tile() {
        let mut map = TilemapDraft::new(5, 5, 32);
        // Build a vertical wall at x = 2
        for y in 0..5 {
            map.set(TileLayerKind::Ground, 2, y, Some(4));
        }
        assert!(map.flood_fill(TileLayerKind::Ground, (0, 0), Some(2)));
        // Left side filled, wall intact, right side untouched
        assert_eq!(map.get(TileLayerKind::Ground, 0, 0), Some(2));
        assert_eq!(map.get(TileLayerKind::Ground, 1, 4), Some(2));
        assert_eq!(map.get(TileLayerKind::Ground, 2, 2), Some(4));
        assert_eq!(map.get(TileLayerKind::Ground, 3, 0), None);
        // Same-tile flood fill is a no-op
        assert!(!map.flood_fill(TileLayerKind::Ground, (0, 0), Some(2)));
    }

    #[test]
    fn resize_preserves_overlapping_tiles_and_undo_restores() {
        let mut editor = TilemapEditor::default();
        let mut next = TilemapDraft::new(4, 4, 32);
        next.set(TileLayerKind::Overhead, 1, 2, Some(9));
        editor.commit(next);

        let mut resized = editor.draft.clone();
        assert!(resized.resize(6, 3));
        editor.commit(resized);
        assert_eq!(editor.draft.width, 6);
        assert_eq!(editor.draft.height, 3);
        assert_eq!(editor.draft.get(TileLayerKind::Overhead, 1, 2), Some(9));

        editor.navigate(false);
        assert_eq!(editor.draft.width, 4);
        assert_eq!(editor.draft.height, 4);
        editor.navigate(true);
        assert_eq!(editor.draft.width, 6);
        assert_eq!(editor.draft.height, 3);
    }

    #[test]
    fn tilemap_ron_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tilemap.ron");
        let mut map = TilemapDraft::new(10, 8, 32);
        map.fill_rect(TileLayerKind::Ground, (0, 0), (9, 7), Some(1));
        map.set(TileLayerKind::Collision, 3, 4, Some(4));
        map.save(&path).unwrap();

        let loaded = TilemapDraft::load(&path).unwrap();
        assert_eq!(loaded, map);
    }

    #[test]
    fn undo_preserves_layer_visibility() {
        let mut editor = TilemapEditor::default();
        let mut next = editor.draft.clone();
        next.set(TileLayerKind::Decoration, 1, 1, Some(5));
        editor.commit(next);

        editor.draft.layer_mut(TileLayerKind::Decoration).visible = false;
        editor.navigate(false);

        assert_eq!(editor.draft.get(TileLayerKind::Decoration, 1, 1), None);
        assert!(!editor.draft.layer(TileLayerKind::Decoration).visible);
    }

    #[test]
    fn paint_line_interpolates_continuous_strokes_without_gaps() {
        let mut map = TilemapDraft::new(8, 8, 32);
        assert!(map.paint_line(TileLayerKind::Ground, (1, 1), (5, 3), Some(3)));
        for (x, y) in [(1, 1), (2, 2), (3, 2), (4, 3), (5, 3)] {
            assert_eq!(map.get(TileLayerKind::Ground, x, y), Some(3));
        }
        assert!(map.paint_line(TileLayerKind::Ground, (1, 1), (5, 3), None));
        for (x, y) in [(1, 1), (2, 2), (3, 2), (4, 3), (5, 3)] {
            assert_eq!(map.get(TileLayerKind::Ground, x, y), None);
        }
    }

    #[test]
    fn corrupt_tilemap_ron_is_not_overwritten_by_default_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tilemap.ron");
        fs::write(&path, "corrupt tilemap {{{").unwrap();

        let mut editor = TilemapEditor::default();
        editor.sync_project_root(dir.path());
        assert!(editor.load_error.is_some());
        assert!(editor.save_in_root(dir.path()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "corrupt tilemap {{{");

        // Repairing and reloading clears load_error and unlocks saving
        TilemapDraft::new(12, 10, 32).save(&path).unwrap();
        editor.reload_from_root(dir.path()).unwrap();
        assert!(editor.load_error.is_none());
        assert_eq!(editor.draft.width, 12);
        assert!(editor.save_in_root(dir.path()).is_ok());
    }
}
