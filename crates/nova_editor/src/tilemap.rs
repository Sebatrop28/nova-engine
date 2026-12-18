use std::{
    collections::VecDeque,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use egui::{pos2, vec2, Align2, Color32, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Ui};
use nova_editor::command::{Command, CommandStack};
use nova_editor::i18n::{tr, Locale, TextKey};
use serde::{Deserialize, Serialize};

const HISTORY_LIMIT: usize = 128;
const DEFAULT_WIDTH: u32 = 20;
const DEFAULT_HEIGHT: u32 = 15;
const DEFAULT_TILE_SIZE: u32 = 32;
const MIN_MAP_DIM: u32 = 1;
const MAX_MAP_DIM: u32 = 256;
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub(crate) enum TileLayerKind {
    #[default]
    Ground,
    Decoration,
    Collision,
    Overhead,
}

impl TileLayerKind {
    pub(crate) const ALL: [Self; 4] = [
        Self::Ground,
        Self::Decoration,
        Self::Collision,
        Self::Overhead,
    ];

    pub(crate) fn label_key(self) -> TextKey {
        match self {
            Self::Ground => TextKey::LayerGround,
            Self::Decoration => TextKey::LayerDecoration,
            Self::Collision => TextKey::LayerCollision,
            Self::Overhead => TextKey::LayerOverhead,
        }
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

#[derive(Clone, Copy, Debug)]
pub(crate) struct TilePaletteEntry {
    pub(crate) id: u16,
    pub(crate) label_key: TextKey,
    pub(crate) color: [u8; 3],
    pub(crate) accent: [u8; 3],
    pub(crate) solid: bool,
}

const DEFAULT_PALETTE: [TilePaletteEntry; 12] = [
    TilePaletteEntry {
        id: 1,
        label_key: TextKey::TileGrass,
        color: [74, 148, 76],
        accent: [98, 174, 92],
        solid: false,
    },
    TilePaletteEntry {
        id: 2,
        label_key: TextKey::TileWater,
        color: [52, 118, 196],
        accent: [96, 162, 232],
        solid: true,
    },
    TilePaletteEntry {
        id: 3,
        label_key: TextKey::TilePath,
        color: [186, 152, 104],
        accent: [212, 180, 132],
        solid: false,
    },
    TilePaletteEntry {
        id: 4,
        label_key: TextKey::TileStoneWall,
        color: [112, 118, 130],
        accent: [148, 154, 166],
        solid: true,
    },
    TilePaletteEntry {
        id: 5,
        label_key: TextKey::TileTree,
        color: [38, 104, 56],
        accent: [66, 138, 76],
        solid: true,
    },
    TilePaletteEntry {
        id: 6,
        label_key: TextKey::TileWoodFloor,
        color: [152, 104, 62],
        accent: [178, 128, 82],
        solid: false,
    },
    TilePaletteEntry {
        id: 7,
        label_key: TextKey::TileRoof,
        color: [164, 68, 58],
        accent: [198, 96, 84],
        solid: false,
    },
    TilePaletteEntry {
        id: 8,
        label_key: TextKey::TileDoor,
        color: [120, 74, 42],
        accent: [214, 184, 96],
        solid: false,
    },
    TilePaletteEntry {
        id: 9,
        label_key: TextKey::TileChest,
        color: [176, 122, 46],
        accent: [238, 204, 88],
        solid: true,
    },
    TilePaletteEntry {
        id: 10,
        label_key: TextKey::TileHazard,
        color: [192, 54, 64],
        accent: [242, 128, 96],
        solid: false,
    },
    TilePaletteEntry {
        id: 11,
        label_key: TextKey::TileBridge,
        color: [134, 94, 58],
        accent: [164, 122, 82],
        solid: false,
    },
    TilePaletteEntry {
        id: 12,
        label_key: TextKey::TileFlowers,
        color: [86, 162, 88],
        accent: [244, 198, 88],
        solid: false,
    },
];

fn palette_entry(tile_id: u16) -> Option<&'static TilePaletteEntry> {
    DEFAULT_PALETTE.iter().find(|entry| entry.id == tile_id)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct TilemapLayer {
    pub(crate) kind: TileLayerKind,
    pub(crate) visible: bool,
    pub(crate) cells: Vec<Option<u16>>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct TilemapDraft {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) tile_size: u32,
    pub(crate) layers: Vec<TilemapLayer>,
}

#[derive(Deserialize, Serialize)]
enum SavedTilemap {
    V1(TilemapDraft),
}

impl Default for TilemapDraft {
    fn default() -> Self {
        let mut draft = Self::new(DEFAULT_WIDTH, DEFAULT_HEIGHT, DEFAULT_TILE_SIZE);
        // Seed a clean grass ground canvas so the map editor is immediately visual.
        draft.fill_rect(
            TileLayerKind::Ground,
            (0, 0),
            (DEFAULT_WIDTH - 1, DEFAULT_HEIGHT - 1),
            Some(1),
        );
        draft
    }
}

impl TilemapDraft {
    pub(crate) fn new(width: u32, height: u32, tile_size: u32) -> Self {
        let width = width.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        let height = height.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        let tile_size = tile_size.clamp(8, 128);
        let cell_count = (width as usize) * (height as usize);
        let layers = TileLayerKind::ALL
            .into_iter()
            .map(|kind| TilemapLayer {
                kind,
                visible: true,
                cells: vec![None; cell_count],
            })
            .collect();
        Self {
            width,
            height,
            tile_size,
            layers,
        }
    }

    fn normalize(&mut self) {
        self.width = self.width.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        self.height = self.height.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        self.tile_size = self.tile_size.clamp(8, 128);
        let cell_count = (self.width as usize) * (self.height as usize);
        for kind in TileLayerKind::ALL {
            if let Some(layer) = self.layers.iter_mut().find(|layer| layer.kind == kind) {
                layer.cells.resize(cell_count, None);
            } else {
                self.layers.push(TilemapLayer {
                    kind,
                    visible: true,
                    cells: vec![None; cell_count],
                });
            }
        }
    }

    fn index(&self, x: u32, y: u32) -> Option<usize> {
        if x < self.width && y < self.height {
            Some((y as usize) * (self.width as usize) + (x as usize))
        } else {
            None
        }
    }

    pub(crate) fn layer(&self, kind: TileLayerKind) -> &TilemapLayer {
        self.layers
            .iter()
            .find(|layer| layer.kind == kind)
            .expect("all 4 standard tile layers exist")
    }

    pub(crate) fn layer_mut(&mut self, kind: TileLayerKind) -> &mut TilemapLayer {
        self.layers
            .iter_mut()
            .find(|layer| layer.kind == kind)
            .expect("all 4 standard tile layers exist")
    }

    pub(crate) fn get(&self, kind: TileLayerKind, x: u32, y: u32) -> Option<u16> {
        let index = self.index(x, y)?;
        self.layer(kind).cells.get(index).copied().flatten()
    }

    pub(crate) fn set(&mut self, kind: TileLayerKind, x: u32, y: u32, tile: Option<u16>) -> bool {
        let Some(index) = self.index(x, y) else {
            return false;
        };
        let cell = &mut self.layer_mut(kind).cells[index];
        if *cell == tile {
            return false;
        }
        *cell = tile;
        true
    }

    pub(crate) fn paint_line(
        &mut self,
        kind: TileLayerKind,
        from: (u32, u32),
        to: (u32, u32),
        tile: Option<u16>,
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
            if x0 >= 0 && y0 >= 0 && self.set(kind, x0 as u32, y0 as u32, tile) {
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

    pub(crate) fn fill_rect(
        &mut self,
        kind: TileLayerKind,
        start: (u32, u32),
        end: (u32, u32),
        tile: Option<u16>,
    ) -> bool {
        let min_x = start.0.min(end.0).min(self.width.saturating_sub(1));
        let max_x = start.0.max(end.0).min(self.width.saturating_sub(1));
        let min_y = start.1.min(end.1).min(self.height.saturating_sub(1));
        let max_y = start.1.max(end.1).min(self.height.saturating_sub(1));
        let mut changed = false;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if self.set(kind, x, y, tile) {
                    changed = true;
                }
            }
        }
        changed
    }

    pub(crate) fn flood_fill(
        &mut self,
        kind: TileLayerKind,
        start: (u32, u32),
        replacement: Option<u16>,
    ) -> bool {
        if start.0 >= self.width || start.1 >= self.height {
            return false;
        }
        let target = self.get(kind, start.0, start.1);
        if target == replacement {
            return false;
        }
        let mut queue = VecDeque::new();
        queue.push_back(start);
        let mut changed = false;
        while let Some((x, y)) = queue.pop_front() {
            if self.get(kind, x, y) != target {
                continue;
            }
            self.set(kind, x, y, replacement);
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
        let layer = self.layer_mut(kind);
        if layer.cells.iter().all(Option::is_none) {
            return false;
        }
        layer.cells.fill(None);
        true
    }

    pub(crate) fn resize(&mut self, new_width: u32, new_height: u32) -> bool {
        let new_width = new_width.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        let new_height = new_height.clamp(MIN_MAP_DIM, MAX_MAP_DIM);
        if new_width == self.width && new_height == self.height {
            return false;
        }
        let old_width = self.width;
        let old_height = self.height;
        let copy_w = old_width.min(new_width) as usize;
        let copy_h = old_height.min(new_height) as usize;
        for layer in &mut self.layers {
            let mut next = vec![None; (new_width as usize) * (new_height as usize)];
            for y in 0..copy_h {
                let old_row = y * (old_width as usize);
                let new_row = y * (new_width as usize);
                next[new_row..new_row + copy_w]
                    .copy_from_slice(&layer.cells[old_row..old_row + copy_w]);
            }
            layer.cells = next;
        }
        self.width = new_width;
        self.height = new_height;
        true
    }

    pub(crate) fn save(&self, path: &Path) -> io::Result<()> {
        let pretty = ron::ser::PrettyConfig::new()
            .depth_limit(4)
            .separate_tuple_members(true);
        let text = ron::ser::to_string_pretty(&SavedTilemap::V1(self.clone()), pretty)
            .map_err(io::Error::other)?;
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
        let SavedTilemap::V1(mut draft) = ron::from_str(&text).map_err(io::Error::other)?;
        draft.normalize();
        Ok(draft)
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

pub(crate) struct TilemapEditor {
    pub(crate) draft: TilemapDraft,
    saved: TilemapDraft,
    pub(crate) history: CommandStack<TilemapDraft>,
    pub(crate) active_layer: TileLayerKind,
    pub(crate) active_tool: TileBrushTool,
    pub(crate) selected_tile: u16,
    pub(crate) show_grid: bool,
    pub(crate) zoom: f32,
    pan: egui::Vec2,
    stroke_snapshot: Option<TilemapDraft>,
    last_stroke_cell: Option<(u32, u32)>,
    rect_anchor: Option<(u32, u32)>,
    loaded_root: Option<PathBuf>,
    load_error: Option<String>,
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
            selected_tile: 1,
            show_grid: true,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            stroke_snapshot: None,
            last_stroke_cell: None,
            rect_anchor: None,
            loaded_root: None,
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

    pub(crate) fn sync_project_root(&mut self, root: &Path) {
        if self.loaded_root.as_deref() == Some(root) {
            return;
        }
        self.loaded_root = Some(root.to_path_buf());
        let path = root.join("tilemap.ron");
        if path.exists() {
            match TilemapDraft::load(&path) {
                Ok(loaded) => {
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
                    self.load_error = Some(format!("Could not load {}: {error}", path.display()));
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

    pub(crate) fn save_in_root(&mut self, root: &Path) -> Result<PathBuf, String> {
        if let Some(err) = &self.load_error {
            return Err(err.clone());
        }
        let path = root.join("tilemap.ron");
        self.draft
            .save(&path)
            .map_err(|error| format!("Could not save {}: {error}", path.display()))?;
        self.saved = self.draft.clone();
        self.loaded_root = Some(root.to_path_buf());
        Ok(path)
    }

    pub(crate) fn reload_from_root(&mut self, root: &Path) -> Result<(), String> {
        let path = root.join("tilemap.ron");
        if !path.exists() {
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
            .map_err(|err| format!("Could not load {}: {err}", path.display()))?;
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
    ) -> Result<(), String> {
        self.sync_project_root(project_root);
        let t = |key| tr(locale, key);

        let mut error = None;
        if let Some(load_error) = &self.load_error {
            ui.colored_label(ui.visuals().error_fg_color, load_error);
            ui.separator();
        }
        ui.horizontal_wrapped(|ui| {
            let save_label = if self.dirty() {
                format!("{} *", t(TextKey::MapSave))
            } else {
                t(TextKey::MapSave).to_owned()
            };
            if ui.button(save_label).clicked() {
                if let Err(err) = self.save_in_root(project_root) {
                    error = Some(err);
                }
            }
            if ui.button(t(TextKey::MapReload)).clicked() {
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
            if (w_resp.lost_focus()
                || h_resp.lost_focus()
                || w_resp.drag_stopped()
                || h_resp.drag_stopped())
                && (self.width_input != self.draft.width || self.height_input != self.draft.height)
            {
                let mut next = self.draft.clone();
                if next.resize(self.width_input, self.height_input) {
                    self.commit(next);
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
                    for kind in TileLayerKind::ALL {
                        ui.horizontal(|ui| {
                            let visible = &mut self.draft.layer_mut(kind).visible;
                            ui.checkbox(visible, "")
                                .on_hover_text(t(TextKey::MapLayerVisible));
                            if ui
                                .selectable_label(self.active_layer == kind, t(kind.label_key()))
                                .clicked()
                            {
                                self.active_layer = kind;
                            }
                        });
                    }
                    ui.separator();
                    ui.strong(t(TextKey::TilePalette));
                    ui.add_space(4.0);
                    egui::Grid::new(ui.id().with("palette_grid"))
                        .num_columns(2)
                        .spacing([6.0, 6.0])
                        .show(ui, |ui| {
                            for (idx, entry) in DEFAULT_PALETTE.iter().enumerate() {
                                let selected = self.selected_tile == entry.id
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
                                ui.painter()
                                    .rect(rect, 4.0, bg, border, egui::StrokeKind::Inside);
                                let swatch = Rect::from_min_size(
                                    pos2(rect.min.x + 5.0, rect.min.y + 5.0),
                                    vec2(24.0, 24.0),
                                );
                                paint_tile_swatch(ui.painter(), swatch, entry);
                                let text_pos = pos2(swatch.max.x + 6.0, rect.center().y);
                                ui.painter().text(
                                    text_pos,
                                    Align2::LEFT_CENTER,
                                    t(entry.label_key),
                                    FontId::proportional(11.0),
                                    ui.visuals().text_color(),
                                );
                                let tooltip = if entry.solid {
                                    format!(
                                        "#{} {} ({})",
                                        entry.id,
                                        t(entry.label_key),
                                        t(TextKey::MapCollisionTag)
                                    )
                                } else {
                                    format!("#{} {}", entry.id, t(entry.label_key))
                                };
                                if response.on_hover_text(tooltip).clicked() {
                                    self.selected_tile = entry.id;
                                    if self.active_tool == TileBrushTool::Eraser {
                                        self.active_tool = TileBrushTool::Pencil;
                                    }
                                }
                                if idx % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });
            });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            self.show_canvas(ui);
        });

        if let Some(err) = error {
            return Err(err);
        }
        Ok(())
    }

    fn show_canvas(&mut self, ui: &mut Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 0.0, Color32::from_rgb(15, 20, 28));

        if response.dragged_by(PointerButton::Middle)
            || response.dragged_by(PointerButton::Secondary)
        {
            self.pan += response.drag_delta();
        }
        if let Some(cursor) = response.hover_pos() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.abs() > f32::EPSILON {
                let old = self.zoom;
                self.zoom = (old * (scroll * 0.004).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
                self.pan += (cursor - rect.center() - self.pan) * (1.0 - self.zoom / old);
            }
        }

        let cell_px = (self.draft.tile_size as f32 * self.zoom).max(4.0);
        let map_size = vec2(
            self.draft.width as f32 * cell_px,
            self.draft.height as f32 * cell_px,
        );
        let origin = rect.center() - map_size * 0.5 + self.pan;
        let map_rect = Rect::from_min_size(origin, map_size);

        let hovered_cell = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
            .and_then(|pos| cell_at(pos, origin, cell_px, self.draft.width, self.draft.height));
        let press_cell = ui
            .input(|input| input.pointer.press_origin())
            .and_then(|pos| cell_at(pos, origin, cell_px, self.draft.width, self.draft.height));

        self.handle_painting(&response, hovered_cell, press_cell);

        // Draw map backdrop
        painter.rect_filled(map_rect, 0.0, Color32::from_rgb(24, 30, 42));

        // Draw layers in order
        for kind in TileLayerKind::ALL {
            let layer = self.draft.layer(kind);
            if !layer.visible {
                continue;
            }
            for y in 0..self.draft.height {
                for x in 0..self.draft.width {
                    let Some(tile_id) = self.draft.get(kind, x, y) else {
                        continue;
                    };
                    let cell_rect = Rect::from_min_size(
                        pos2(origin.x + x as f32 * cell_px, origin.y + y as f32 * cell_px),
                        vec2(cell_px, cell_px),
                    );
                    if !cell_rect.intersects(rect) {
                        continue;
                    }
                    if kind == TileLayerKind::Collision {
                        painter.rect_filled(
                            cell_rect,
                            0.0,
                            Color32::from_rgba_unmultiplied(220, 64, 64, 110),
                        );
                        let stroke = Stroke::new(
                            1.5_f32,
                            Color32::from_rgba_unmultiplied(255, 160, 140, 200),
                        );
                        painter
                            .line_segment([cell_rect.left_top(), cell_rect.right_bottom()], stroke);
                        painter
                            .line_segment([cell_rect.right_top(), cell_rect.left_bottom()], stroke);
                    } else if let Some(entry) = palette_entry(tile_id) {
                        paint_tile_swatch(&painter, cell_rect, entry);
                    } else {
                        painter.rect_filled(cell_rect, 0.0, Color32::from_rgb(130, 96, 168));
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
                        origin.x + min_x as f32 * cell_px,
                        origin.y + min_y as f32 * cell_px,
                    ),
                    vec2(
                        (max_x - min_x + 1) as f32 * cell_px,
                        (max_y - min_y + 1) as f32 * cell_px,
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
        if self.show_grid {
            let grid_stroke =
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 34));
            for x in 0..=self.draft.width {
                let px = origin.x + x as f32 * cell_px;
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
                let py = origin.y + y as f32 * cell_px;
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

        // Hovered cell cursor
        if let Some((cx, cy)) = hovered_cell {
            let cell_rect = Rect::from_min_size(
                pos2(
                    origin.x + cx as f32 * cell_px,
                    origin.y + cy as f32 * cell_px,
                ),
                vec2(cell_px, cell_px),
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
                        if next.set(self.active_layer, x, y, brush_value) {
                            self.commit(next);
                        }
                    }
                } else if response.drag_started_by(PointerButton::Primary) {
                    self.stroke_snapshot = Some(self.draft.clone());
                    let start = press_cell.or(hovered_cell);
                    let end = hovered_cell.or(start);
                    if let (Some(start), Some(end)) = (start, end) {
                        self.draft
                            .paint_line(self.active_layer, start, end, brush_value);
                        self.last_stroke_cell = Some(end);
                    }
                } else if primary_down && self.stroke_snapshot.is_some() {
                    if let Some(cell) = hovered_cell {
                        let start = self.last_stroke_cell.unwrap_or(cell);
                        self.draft
                            .paint_line(self.active_layer, start, cell, brush_value);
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
                        if next.fill_rect(self.active_layer, anchor, end, brush_value) {
                            self.commit(next);
                        }
                    }
                } else if response.clicked_by(PointerButton::Primary) {
                    let anchor = self.rect_anchor.take().or(press_cell).or(hovered_cell);
                    if let (Some(anchor), Some(end)) = (anchor, hovered_cell) {
                        let mut next = self.draft.clone();
                        if next.fill_rect(self.active_layer, anchor, end, brush_value) {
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
                        if next.flood_fill(self.active_layer, cell, brush_value) {
                            self.commit(next);
                        }
                    }
                }
            }
        }
    }
}

fn cell_at(pos: Pos2, origin: Pos2, cell_px: f32, width: u32, height: u32) -> Option<(u32, u32)> {
    let rel = pos - origin;
    if rel.x < 0.0 || rel.y < 0.0 {
        return None;
    }
    let x = (rel.x / cell_px).floor() as u32;
    let y = (rel.y / cell_px).floor() as u32;
    if x < width && y < height {
        Some((x, y))
    } else {
        None
    }
}

fn paint_tile_swatch(painter: &egui::Painter, rect: Rect, entry: &TilePaletteEntry) {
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
