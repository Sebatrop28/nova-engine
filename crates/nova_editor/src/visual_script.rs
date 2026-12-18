use std::{collections::BTreeMap, path::Path};

use egui::{
    epaint::CubicBezierShape, pos2, vec2, Align2, Button, Color32, FontId, Id, Pos2, Rect, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use nova_scripting::visual::{
    Comparison, NodeId, NodeKind, PortRef, PortSpec, PortType, VisualNode, VisualScriptGraph,
};

use crate::{handle_shortcuts, history_menu, visual_script_document::GraphDocument};

const NODE_WIDTH: f32 = 165.0;
const HEADER_HEIGHT: f32 = 26.0;
const PORT_HEIGHT: f32 = 21.0;

#[derive(Default)]
pub(crate) struct VisualScriptEditor {
    document: GraphDocument,
    selection: Option<usize>,
    parameters: Option<(usize, NodeKind)>,
    output: Option<(PortRef, PortType)>,
    drag: Option<(NodeId, [f32; 2])>,
    drag_focus_requested: bool,
    pan: Vec2,
    feedback: Option<String>,
    dialog: Option<GraphDialog>,
    preview: Option<(VisualScriptGraph, Result<String, String>)>,
}

enum GraphDialog {
    New,
    Open(String),
    Save(String),
    Export(String),
    Quit,
}

impl VisualScriptEditor {
    pub(crate) fn show(&mut self, ui: &mut Ui, scene_dir: &Path) {
        let mut add = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("New").clicked() {
                if self.document.dirty() {
                    self.open_dialog(GraphDialog::New);
                } else {
                    self.replace(GraphDocument::default());
                }
            }
            let graph_path = || scene_dir.join("untitled.vscript.ron").display().to_string();
            if ui.button("Open…").clicked() {
                self.open_dialog(GraphDialog::Open(graph_path()));
            }
            if ui.button("Save").clicked() {
                if let Some(path) = self.document.path.clone() {
                    self.feedback = self.document.save(&path).err();
                } else {
                    self.open_dialog(GraphDialog::Save(graph_path()));
                }
            }
            if ui.button("Save As…").clicked() {
                let path = self
                    .document
                    .path
                    .as_ref()
                    .map_or_else(graph_path, |path| path.display().to_string());
                self.open_dialog(GraphDialog::Save(path));
            }
            ui.separator();
            if ui
                .add_enabled(self.document.history.can_undo(), Button::new("Undo"))
                .clicked()
            {
                self.navigate(false);
            }
            if ui
                .add_enabled(self.document.history.can_redo(), Button::new("Redo"))
                .clicked()
            {
                self.navigate(true);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Add Node", |ui| {
                for kind in palette() {
                    if ui.button(node_name(&kind)).clicked() {
                        add = Some(kind);
                        ui.close();
                    }
                }
            });
            if ui
                .add_enabled(self.selection.is_some(), Button::new("Remove Node"))
                .clicked()
            {
                if let Some(index) = self.selection.take() {
                    self.document.remove(index);
                    self.reset_interaction();
                }
            }
            if ui.button("Reset View").clicked() {
                self.pan = Vec2::ZERO;
            }
            let name = self
                .document
                .path
                .as_deref()
                .and_then(Path::file_name)
                .map_or_else(|| "Untitled graph".into(), |name| name.to_string_lossy());
            ui.strong(format!(
                "{name}{}",
                if self.document.dirty() { " *" } else { "" }
            ));
        });
        self.update_preview();
        egui::TopBottomPanel::bottom(ui.id().with("rhai_preview"))
            .resizable(true)
            .min_height(58.0)
            .default_height(142.0)
            .show_inside(ui, |ui| {
                ui.set_min_height(ui.available_height());
                self.parameter_ui(ui);
                ui.separator();
                self.preview_ui(ui, scene_dir);
            });
        let instructions = if self.output.is_some() {
            "Select an input of the same type · Esc cancels"
        } else {
            "Click output, then input · Right-click wire to disconnect · Middle-drag to pan"
        };
        ui.label(instructions);
        if self.dialog.is_none() {
            if let Some(feedback) = &self.feedback {
                ui.colored_label(ui.visuals().error_fg_color, feedback);
            }
        }
        self.canvas(ui, add);
        self.update_preview();
    }

    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        if handle_shortcuts(ctx, &mut self.document.history, &mut self.document.state) {
            self.reset_interaction();
            ctx.request_repaint();
        }
    }

    pub(crate) fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub(crate) fn take_drag_focus_request(&mut self) -> bool {
        std::mem::take(&mut self.drag_focus_requested)
    }

    pub(crate) fn edit_menu(&mut self, ui: &mut Ui) {
        if let Some(redo) = history_menu(ui, &self.document.history) {
            self.navigate(redo);
        }
    }

    fn navigate(&mut self, redo: bool) {
        let changed = if redo {
            self.document.history.redo(&mut self.document.state)
        } else {
            self.document.history.undo(&mut self.document.state)
        };
        if changed {
            self.reset_interaction();
        }
    }

    fn reset_interaction(&mut self) {
        self.selection = None;
        self.parameters = None;
        self.output = None;
        self.drag = None;
        self.feedback = None;
    }

    fn replace(&mut self, document: GraphDocument) {
        self.document = document;
        self.pan = Vec2::ZERO;
        self.reset_interaction();
    }

    fn parameter_ui(&mut self, ui: &mut Ui) {
        let Some(index) = self.selection else {
            ui.label("Select a node to edit its parameters");
            return;
        };
        let node = &self.document.state.graph.nodes[index];
        let id = node.id;
        let original = node.kind.clone();
        if self
            .parameters
            .as_ref()
            .is_none_or(|(selected, _)| *selected != index)
        {
            self.parameters = Some((index, node.kind.clone()));
        }
        let (_, draft) = self.parameters.as_mut().expect("selected parameters");
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{} #{id}", node_name(&original)));
            match draft {
                NodeKind::Number(value) => {
                    ui.label("Value");
                    ui.add(egui::DragValue::new(value).speed(0.1));
                }
                NodeKind::GetAxis { negative, positive } => {
                    ui.label("Negative");
                    ui.add(egui::TextEdit::singleline(negative).desired_width(75.0));
                    ui.label("Positive");
                    ui.add(egui::TextEdit::singleline(positive).desired_width(75.0));
                }
                NodeKind::IsActionPressed { action } | NodeKind::IsActionJustPressed { action } => {
                    ui.label("Action");
                    ui.add(egui::TextEdit::singleline(action).desired_width(130.0));
                }
                NodeKind::Compare(value) => {
                    egui::ComboBox::from_id_salt("comparison")
                        .selected_text(comparison_label(*value))
                        .show_ui(ui, |ui| {
                            for option in [
                                Comparison::Equal,
                                Comparison::NotEqual,
                                Comparison::Less,
                                Comparison::LessOrEqual,
                                Comparison::Greater,
                                Comparison::GreaterOrEqual,
                            ] {
                                ui.selectable_value(value, option, comparison_label(option));
                            }
                        });
                }
                NodeKind::Log { message } => {
                    ui.label("Message");
                    ui.add(egui::TextEdit::singleline(message).desired_width(170.0));
                }
                _ => return,
            }
            let changed = *draft != original;
            if ui.add_enabled(changed, Button::new("Apply")).clicked() {
                self.document.set_parameters(index, draft.clone());
            } else if ui.add_enabled(changed, Button::new("Revert")).clicked() {
                *draft = original;
            }
        });
    }

    fn update_preview(&mut self) {
        let graph = &self.document.state.graph;
        if self
            .preview
            .as_ref()
            .is_some_and(|(cached, _)| cached == graph)
        {
            return;
        }
        let result = graph
            .validate()
            .map_err(|error| format!("Validation: {error}"))
            .and_then(|()| {
                graph
                    .compile_rhai()
                    .map_err(|error| format!("Compilation: {error}"))
            });
        self.preview = Some((graph.clone(), result));
    }

    fn preview_ui(&mut self, ui: &mut Ui, scene_dir: &Path) {
        let result = &self.preview.as_ref().expect("preview refreshed").1;
        let mut export = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Rhai Preview");
            export = ui
                .add_enabled(result.is_ok(), Button::new("Export Compiled .rhai"))
                .clicked();
        });
        match result {
            Ok(source) => {
                let mut text = source.as_str();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut text)
                            .code_editor()
                            .desired_width(f32::INFINITY),
                    );
                });
            }
            Err(error) => {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        }
        if export {
            let name = self
                .document
                .path
                .as_deref()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".vscript.ron"))
                .unwrap_or("compiled");
            self.open_dialog(GraphDialog::Export(
                scene_dir.join(format!("{name}.rhai")).display().to_string(),
            ));
        }
    }

    fn canvas(&mut self, ui: &mut Ui, add: Option<NodeKind>) {
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size().max(Vec2::ZERO), Sense::click_and_drag());
        ui.set_clip_rect(ui.clip_rect().intersect(rect));
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::from_rgb(25, 29, 37));
        if response.drag_started_by(egui::PointerButton::Middle) {
            self.drag_focus_requested = true;
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            self.pan += response.drag_delta();
        }
        let origin = rect.min + self.pan;
        for x in (0..)
            .map(|i| rect.left() + self.pan.x.rem_euclid(24.0) + i as f32 * 24.0)
            .take_while(|x| *x < rect.right())
        {
            for y in (0..)
                .map(|i| rect.top() + self.pan.y.rem_euclid(24.0) + i as f32 * 24.0)
                .take_while(|y| *y < rect.bottom())
            {
                painter.circle_filled(pos2(x, y), 0.8, Color32::from_rgb(55, 64, 78));
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            if let Some((id, xy)) = self.drag.take() {
                self.document.move_node(id, xy);
            }
        }
        if let Some(kind) = add {
            let position = (0..)
                .map(|index| {
                    let columns = ((rect.width() - 24.0) / 200.0).floor().max(1.0) as usize;
                    [
                        24.0 - self.pan.x + (index % columns) as f32 * 200.0,
                        24.0 - self.pan.y + (index / columns) as f32 * 126.0,
                    ]
                })
                .find(|[x, y]| {
                    self.document.state.positions.values().all(|[px, py]| {
                        (px - x).abs() > NODE_WIDTH + 12.0
                            || (py - y).abs() > HEADER_HEIGHT + 3.0 * PORT_HEIGHT + 10.0
                    })
                })
                .expect("free node position");
            match self.document.add(kind, position) {
                Ok(_) => self.selection = Some(self.document.state.graph.nodes.len() - 1),
                Err(error) => self.feedback = Some(error),
            }
        }
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.output = None;
            self.feedback = None;
        }
        if response.clicked() {
            self.selection = None;
            self.output = None;
            self.feedback = None;
        }

        let graph = &self.document.state.graph;
        let mut inputs = BTreeMap::new();
        let mut outputs = BTreeMap::new();
        let mut nodes = Vec::new();
        for node in &graph.nodes {
            let [x, y] = self
                .drag
                .filter(|(id, _)| *id == node.id)
                .map_or(self.document.state.positions[&node.id], |(_, position)| {
                    position
                });
            let top_left = origin + vec2(x, y);
            let rows = node
                .kind
                .inputs()
                .len()
                .max(node.kind.outputs().len())
                .max(1);
            nodes.push((
                node,
                Rect::from_min_size(
                    top_left,
                    vec2(NODE_WIDTH, HEADER_HEIGHT + rows as f32 * PORT_HEIGHT + 5.0),
                ),
            ));
            for (output, ports, map) in [
                (false, node.kind.inputs(), &mut inputs),
                (true, node.kind.outputs(), &mut outputs),
            ] {
                for (row, port) in ports.iter().enumerate() {
                    let x = top_left.x + if output { NODE_WIDTH } else { 0.0 };
                    map.insert(
                        (node.id, port.name),
                        (
                            pos2(
                                x,
                                top_left.y + HEADER_HEIGHT + (row as f32 + 0.5) * PORT_HEIGHT,
                            ),
                            port.ty,
                        ),
                    );
                }
            }
        }

        let pointer = response.hover_pos();
        let mut wire_to_remove = None;
        for (i, edge) in graph.connections.iter().enumerate() {
            if let (Some(&(from, ty)), Some(&(to, _))) = (
                outputs.get(&(edge.from.node, edge.from.port.as_str())),
                inputs.get(&(edge.to.node, edge.to.port.as_str())),
            ) {
                let mut curve = wire(from, to, port_color(ty));
                if pointer.is_some_and(|p| wire_hit(&curve, p)) {
                    curve.stroke.width = 3.5;
                    if response.secondary_clicked() {
                        wire_to_remove = Some(i);
                    }
                }
                painter.add(curve);
            }
        }
        if let Some((port, ty)) = &self.output {
            if let (Some(&(from, _)), Some(to)) = (
                outputs.get(&(port.node, port.port.as_str())),
                ui.input(|input| input.pointer.hover_pos())
                    .filter(|p| rect.contains(*p)),
            ) {
                painter.add(wire(from, to, port_color(*ty)));
            }
        }
        if nodes.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Add a node to start your graph",
                FontId::proportional(14.0),
                Color32::from_gray(160),
            );
        }
        let mut port_action = None;
        for (index, (node, bounds)) in nodes.into_iter().enumerate() {
            if !rect.intersects(bounds.expand(10.0)) {
                continue;
            }
            let header = Rect::from_min_size(bounds.min, vec2(bounds.width(), HEADER_HEIGHT));
            let id = ui.id().with(("graph_node", node.id, index));
            let header_response = ui.interact(header, id, Sense::click_and_drag());
            let drag_started = header_response.drag_started_by(egui::PointerButton::Primary);
            self.drag_focus_requested |= drag_started;
            if header_response.clicked() || drag_started {
                self.selection = Some(index);
                self.feedback = None;
            }
            if header_response.dragged_by(egui::PointerButton::Primary) {
                let [x, y] = self.document.state.positions[&node.id];
                let delta = header_response.total_drag_delta().unwrap_or_default();
                self.drag = Some((node.id, [x + delta.x, y + delta.y]));
                ui.ctx().request_repaint();
            }
            let selected = self.selection == Some(index);
            paint_node(&painter, node, bounds, header, selected);
            for (output, ports, centers) in [
                (false, node.kind.inputs(), &inputs),
                (true, node.kind.outputs(), &outputs),
            ] {
                for port in ports {
                    let (center, ty) = centers[&(node.id, port.name)];
                    let reference = PortRef {
                        node: node.id,
                        port: port.name.into(),
                    };
                    let connected = graph.connections.iter().any(|edge| {
                        if output {
                            edge.from == reference
                        } else {
                            edge.to == reference
                        }
                    });
                    let color = port_color(ty);
                    let hit = ui.interact(
                        Rect::from_center_size(center, Vec2::splat(19.0)),
                        id.with((output, port.name)),
                        Sense::click(),
                    );
                    let armed = self
                        .output
                        .as_ref()
                        .is_some_and(|(from, _)| output && *from == reference);
                    painter.circle(
                        center,
                        if hit.hovered() || armed { 6.5 } else { 4.8 },
                        if connected || armed {
                            color
                        } else {
                            Color32::from_rgb(36, 44, 57)
                        },
                        Stroke::new(1.7_f32, color),
                    );
                    paint_port_label(&painter, port, center, output);
                    if hit.secondary_clicked() || hit.clicked() {
                        port_action = Some((reference, ty, output, hit.secondary_clicked()));
                    }
                    hit.on_hover_text(format!(
                        "{:?} {} · right-click to disconnect this port",
                        ty,
                        if output { "output" } else { "input" }
                    ));
                }
            }
        }
        if let Some((port, ty, output, disconnect)) = port_action {
            self.feedback = None;
            if disconnect {
                self.document.disconnect(&port, output);
                self.output = None;
            } else if output {
                self.output = Some((port, ty));
            } else if let Some((from, _)) = self.output.clone() {
                match self.document.connect(from, port) {
                    Ok(()) => self.output = None,
                    Err(error) => self.feedback = Some(error),
                }
            }
        } else if let Some(index) = wire_to_remove {
            self.document.disconnect_wire(index);
            self.feedback = None;
        }
    }

    fn open_dialog(&mut self, dialog: GraphDialog) {
        self.feedback = None;
        self.dialog = Some(dialog);
    }

    pub(crate) fn confirm_quit(&mut self) -> bool {
        if !self.document.dirty() {
            return true;
        }
        if !matches!(self.dialog, Some(GraphDialog::Quit)) {
            self.open_dialog(GraphDialog::Quit);
        }
        false
    }

    pub(crate) fn file_dialog(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut dialog) = self.dialog.take() else {
            return false;
        };
        let modal = egui::Modal::new(Id::new("visual_script_files")).show(ctx, |ui| {
            let (title, path, action, writes) = match &mut dialog {
                GraphDialog::New => ("New Visual Script", None, "Discard and Create", false),
                GraphDialog::Open(path) => (
                    "Open Visual Script",
                    Some(path),
                    if self.document.dirty() {
                        "Discard and Open"
                    } else {
                        "Open"
                    },
                    false,
                ),
                GraphDialog::Save(path) => ("Save Visual Script", Some(path), "Save", true),
                GraphDialog::Export(path) => ("Export Compiled .rhai", Some(path), "Export", true),
                GraphDialog::Quit => ("Quit NOVA Editor?", None, "Discard Graph and Quit", false),
            };
            ui.heading(title);
            let mut valid = true;
            let mut overwrite = false;
            if let Some(path) = path {
                ui.label("File path (absolute or relative to the working directory)");
                ui.add(egui::TextEdit::singleline(path).desired_width(360.0));
                valid = !path.trim().is_empty();
                overwrite = writes && Path::new(path.trim()).exists();
            }
            if !writes && self.document.dirty() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Unsaved graph changes will be discarded.",
                );
                if matches!(dialog, GraphDialog::Quit) {
                    ui.label("Cancel to return to the Visual Script tab and save.");
                }
            }
            if let Some(error) = &self.feedback {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.horizontal(|ui| {
                let confirm = ui
                    .add_enabled(
                        valid,
                        Button::new(if overwrite { "Overwrite" } else { action }),
                    )
                    .clicked();
                (confirm, ui.button("Cancel").clicked())
            })
            .inner
        });
        if modal.inner.1 || modal.should_close() {
            self.feedback = None;
            return false;
        }
        if modal.inner.0 {
            let result = match &dialog {
                GraphDialog::New => {
                    self.replace(GraphDocument::default());
                    Ok(())
                }
                GraphDialog::Open(path) => {
                    GraphDocument::open(Path::new(path.trim())).map(|doc| self.replace(doc))
                }
                GraphDialog::Save(path) => self.document.save(Path::new(path.trim())),
                GraphDialog::Export(path) => self.document.export(Path::new(path.trim())),
                GraphDialog::Quit => return true,
            };
            match result {
                Ok(()) => {
                    self.feedback = None;
                    return false;
                }
                Err(error) => self.feedback = Some(error),
            }
        }
        self.dialog = Some(dialog);
        false
    }
}

fn paint_node(
    painter: &egui::Painter,
    node: &VisualNode,
    bounds: Rect,
    header: Rect,
    selected: bool,
) {
    painter.rect_filled(bounds, 5.0, Color32::from_rgb(36, 44, 57));
    painter.rect_filled(header, 5.0, Color32::from_rgb(49, 63, 83));
    painter.rect_stroke(
        bounds,
        5.0,
        Stroke::new(
            1.0_f32,
            if selected {
                Color32::from_rgb(128, 183, 255)
            } else {
                Color32::from_rgb(66, 79, 99)
            },
        ),
        StrokeKind::Inside,
    );
    painter.text(
        header.left_center() + vec2(9.0, 0.0),
        Align2::LEFT_CENTER,
        format!("{}  #{}", node_name(&node.kind), node.id),
        FontId::proportional(13.0),
        Color32::WHITE,
    );
}

fn paint_port_label(painter: &egui::Painter, port: &PortSpec, center: Pos2, output: bool) {
    let (offset, align) = if output {
        (-11.0, Align2::RIGHT_CENTER)
    } else {
        (11.0, Align2::LEFT_CENTER)
    };
    painter.text(
        center + vec2(offset, 0.0),
        align,
        port.name,
        FontId::monospace(11.0),
        port_color(port.ty),
    );
}

fn wire(from: Pos2, to: Pos2, color: Color32) -> CubicBezierShape {
    let offset = vec2(((to.x - from.x).abs() * 0.45).clamp(35.0, 160.0), 0.0);
    CubicBezierShape::from_points_stroke(
        [from, from + offset, to - offset, to],
        false,
        Color32::TRANSPARENT,
        Stroke::new(2.0_f32, color),
    )
}

fn wire_hit(curve: &CubicBezierShape, point: Pos2) -> bool {
    curve.flatten(Some(1.0)).windows(2).any(|segment| {
        let span = segment[1] - segment[0];
        let t =
            ((point - segment[0]).dot(span) / span.length_sq().max(f32::EPSILON)).clamp(0.0, 1.0);
        point.distance_sq(segment[0] + span * t) < 36.0
    })
}

fn port_color(ty: PortType) -> Color32 {
    match ty {
        PortType::Flow => Color32::from_rgb(226, 228, 238),
        PortType::Number => Color32::from_rgb(106, 207, 249),
        PortType::Bool => Color32::from_rgb(246, 183, 104),
    }
}

fn palette() -> [NodeKind; 14] {
    [
        NodeKind::OnStart,
        NodeKind::OnUpdate,
        NodeKind::Number(0.0),
        NodeKind::GetAxis {
            negative: "move_left".into(),
            positive: "move_right".into(),
        },
        NodeKind::IsActionPressed {
            action: "jump".into(),
        },
        NodeKind::IsActionJustPressed {
            action: "jump".into(),
        },
        NodeKind::Add,
        NodeKind::Mul,
        NodeKind::Compare(Comparison::Equal),
        NodeKind::Branch,
        NodeKind::Translate,
        NodeKind::Rotate,
        NodeKind::SetPosition,
        NodeKind::Log {
            message: "Hello from NOVA".into(),
        },
    ]
}

fn node_name(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::OnStart => "OnStart",
        NodeKind::OnUpdate => "OnUpdate",
        NodeKind::Number(_) => "Number",
        NodeKind::GetAxis { .. } => "GetAxis",
        NodeKind::IsActionPressed { .. } => "IsActionPressed",
        NodeKind::IsActionJustPressed { .. } => "IsActionJustPressed",
        NodeKind::Add => "Add",
        NodeKind::Mul => "Mul",
        NodeKind::Compare(_) => "Compare",
        NodeKind::Branch => "Branch",
        NodeKind::Translate => "Translate",
        NodeKind::Rotate => "Rotate",
        NodeKind::SetPosition => "SetPosition",
        NodeKind::Log { .. } => "Log",
        NodeKind::PlayAnimation { .. } => "PlayAnimation",
        NodeKind::StopAnimation => "StopAnimation",
        NodeKind::PlayAudio => "PlayAudio",
        NodeKind::StopAudio => "StopAudio",
        NodeKind::SetAudioVolume => "SetAudioVolume",
    }
}

fn comparison_label(comparison: Comparison) -> &'static str {
    match comparison {
        Comparison::Equal => "==",
        Comparison::NotEqual => "!=",
        Comparison::Less => "<",
        Comparison::LessOrEqual => "<=",
        Comparison::Greater => ">",
        Comparison::GreaterOrEqual => ">=",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_node_requests_dock_focus_without_a_click() {
        let mut editor = VisualScriptEditor::default();
        editor
            .document
            .add(NodeKind::OnStart, [24.0, 24.0])
            .unwrap();
        let ctx = egui::Context::default();
        let mut start = Pos2::ZERO;
        for frame in 0..4 {
            let events = match frame {
                0 => Vec::new(),
                1 => vec![egui::Event::PointerMoved(start)],
                2 => vec![egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                _ => vec![egui::Event::PointerMoved(start + vec2(36.0, 24.0))],
            };
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 400.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        start = ui.next_widget_position() + vec2(50.0, 35.0);
                        editor.canvas(ui, None);
                    });
                },
            );
            assert_eq!(editor.take_drag_focus_request(), frame == 3);
        }
    }
}
