use std::{collections::BTreeMap, path::Path};

use egui::{
    epaint::CubicBezierShape, pos2, vec2, Align2, Button, Color32, FontId, Id, Pos2, Rect, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use nova_editor::i18n::{tr, Locale, TextKey, UiMessage};
use nova_scripting::visual::{
    Comparison, NodeId, NodeKind, PortRef, PortSpec, PortType, RpgNodeKind, RpgVisualScriptGraph,
};

use crate::{
    handle_shortcuts, history_menu,
    path_picker::{PathField, Pick},
    visual_script_document::{
        graph_compilation_message, graph_validation_message, port_type_key, GraphDocument,
    },
};

const NODE_WIDTH: f32 = 165.0;
const HEADER_HEIGHT: f32 = 26.0;
const PORT_HEIGHT: f32 = 21.0;

#[derive(Default)]
pub(crate) struct VisualScriptEditor {
    document: GraphDocument,
    selection: Option<usize>,
    parameters: Option<(usize, RpgNodeKind)>,
    output: Option<(PortRef, PortType)>,
    drag: Option<(NodeId, [f32; 2])>,
    drag_focus_requested: bool,
    pan: Vec2,
    feedback: Option<UiMessage>,
    dialog: Option<GraphDialog>,
    preview: Option<(RpgVisualScriptGraph, Result<String, UiMessage>)>,
}

enum GraphDialog {
    New,
    Open(PathField),
    Save(PathField),
    Export(PathField),
    Quit,
}

impl VisualScriptEditor {
    pub(crate) fn open_attached(&mut self, path: &Path) -> Result<(), UiMessage> {
        if self.document.path.as_deref() == Some(path) {
            return Ok(());
        }
        if self.document.dirty() {
            self.open_dialog(GraphDialog::Open(path.to_path_buf().into()));
        } else {
            self.replace(GraphDocument::open(path)?);
        }
        Ok(())
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, scene_dir: &Path, locale: Locale) {
        let t = |key| tr(locale, key);
        let mut add = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button(t(TextKey::New)).clicked() {
                if self.document.dirty() {
                    self.open_dialog(GraphDialog::New);
                } else {
                    self.replace(GraphDocument::default());
                }
            }
            let graph_path = || scene_dir.join("untitled.vscript.ron").into();
            if ui.button(t(TextKey::OpenDialog)).clicked() {
                self.open_dialog(GraphDialog::Open(graph_path()));
            }
            if ui.button(t(TextKey::Save)).clicked() {
                if let Some(path) = self.document.path.clone() {
                    self.feedback = self.document.save(&path).err();
                } else {
                    self.open_dialog(GraphDialog::Save(graph_path()));
                }
            }
            if ui.button(t(TextKey::SaveAs)).clicked() {
                let path = self
                    .document
                    .path
                    .clone()
                    .map_or_else(graph_path, PathField::from);
                self.open_dialog(GraphDialog::Save(path));
            }
            ui.separator();
            if ui
                .add_enabled(
                    self.document.history.can_undo(),
                    Button::new(t(TextKey::Undo)),
                )
                .clicked()
            {
                self.navigate(false);
            }
            if ui
                .add_enabled(
                    self.document.history.can_redo(),
                    Button::new(t(TextKey::Redo)),
                )
                .clicked()
            {
                self.navigate(true);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.menu_button(t(TextKey::AddNode), |ui| {
                for kind in palette(locale) {
                    if ui.button(node_name(&kind, locale)).clicked() {
                        add = Some(kind);
                        ui.close();
                    }
                }
            });
            if ui
                .add_enabled(
                    self.selection.is_some(),
                    Button::new(t(TextKey::RemoveNode)),
                )
                .clicked()
            {
                if let Some(index) = self.selection.take() {
                    self.document.remove(index);
                    self.reset_interaction();
                }
            }
            if ui.button(t(TextKey::ResetView)).clicked() {
                self.pan = Vec2::ZERO;
            }
            let name = self
                .document
                .path
                .as_deref()
                .and_then(Path::file_name)
                .map_or_else(
                    || t(TextKey::UntitledGraph).into(),
                    |name| name.to_string_lossy(),
                );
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
                self.parameter_ui(ui, locale);
                ui.separator();
                self.preview_ui(ui, scene_dir, locale);
            });
        let instructions = if self.output.is_some() {
            t(TextKey::ConnectInputHelp)
        } else {
            t(TextKey::GraphControls)
        };
        ui.label(instructions);
        if self.dialog.is_none() {
            if let Some(feedback) = &self.feedback {
                ui.colored_label(ui.visuals().error_fg_color, feedback.render(locale));
            }
        }
        self.canvas(ui, add, locale);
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

    pub(crate) fn trigger_save(&mut self, scene_dir: &Path) {
        if let Some(path) = self.document.path.clone() {
            self.feedback = self.document.save(&path).err();
        } else {
            let default_path = scene_dir.join("untitled.vscript.ron").into();
            self.open_dialog(GraphDialog::Save(default_path));
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        self.document.history.can_undo()
    }

    pub(crate) fn can_redo(&self) -> bool {
        self.document.history.can_redo()
    }

    pub(crate) fn edit_menu(&mut self, ui: &mut Ui, locale: Locale) {
        if let Some(redo) = history_menu(ui, &self.document.history, locale) {
            self.navigate(redo);
        }
    }

    pub(crate) fn navigate(&mut self, redo: bool) {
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

    fn parameter_ui(&mut self, ui: &mut Ui, locale: Locale) {
        let t = |key| tr(locale, key);
        let Some(index) = self.selection else {
            ui.label(t(TextKey::SelectNode));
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
            ui.strong(format!("{} #{id}", node_name(&original, locale)));
            match draft {
                RpgNodeKind::Base(NodeKind::Number(value)) => {
                    ui.label(t(TextKey::Value));
                    ui.add(egui::DragValue::new(value).speed(0.1));
                }
                RpgNodeKind::Base(NodeKind::GetAxis { negative, positive }) => {
                    ui.label(t(TextKey::Negative));
                    ui.add(egui::TextEdit::singleline(negative).desired_width(75.0));
                    ui.label(t(TextKey::Positive));
                    ui.add(egui::TextEdit::singleline(positive).desired_width(75.0));
                }
                RpgNodeKind::Base(
                    NodeKind::IsActionPressed { action } | NodeKind::IsActionJustPressed { action },
                ) => {
                    ui.label(t(TextKey::Action));
                    ui.add(egui::TextEdit::singleline(action).desired_width(130.0));
                }
                RpgNodeKind::Base(NodeKind::Compare(value)) => {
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
                RpgNodeKind::Base(NodeKind::Log { message }) => {
                    ui.label(t(TextKey::Message));
                    ui.add(egui::TextEdit::singleline(message).desired_width(170.0));
                }
                RpgNodeKind::Base(NodeKind::TriggerAnimationEvent { event }) => {
                    ui.label(t(TextKey::AnimCustomEventName));
                    ui.add(egui::TextEdit::singleline(event).desired_width(150.0));
                }
                RpgNodeKind::Bool(value) => {
                    ui.checkbox(value, t(TextKey::Value));
                }
                RpgNodeKind::ShowDialogue { speaker, text } => {
                    ui.label(t(TextKey::DbSpeaker));
                    ui.text_edit_singleline(speaker);
                    ui.label(t(TextKey::Message));
                    ui.text_edit_singleline(text);
                }
                RpgNodeKind::ShowChoices { prompt, choices } => {
                    ui.label(t(TextKey::Message));
                    ui.text_edit_singleline(prompt);
                    for choice in choices.iter_mut() {
                        ui.label(t(TextKey::DbChoiceText));
                        ui.text_edit_singleline(choice);
                    }
                    if ui.button(t(TextKey::DbAddChoice)).clicked() {
                        choices.push(String::new());
                    }
                    if choices.len() > 1 && ui.button(t(TextKey::Remove)).clicked() {
                        choices.pop();
                    }
                }
                RpgNodeKind::SetSwitch { name }
                | RpgNodeKind::GetSwitch { name }
                | RpgNodeKind::SetVar { name }
                | RpgNodeKind::GetVar { name }
                | RpgNodeKind::GiveItem { item_id: name }
                | RpgNodeKind::RemoveItem { item_id: name }
                | RpgNodeKind::TransferMap { scene_path: name }
                | RpgNodeKind::StartBattle { troop_id: name } => {
                    ui.label(t(TextKey::Value));
                    ui.text_edit_singleline(name);
                }
                _ => return,
            }
            let changed = *draft != original;
            let valid = !matches!(
                draft,
                RpgNodeKind::Base(NodeKind::TriggerAnimationEvent { event })
                    if event.trim().is_empty() || event.len() > 4096
            );
            if ui
                .add_enabled(changed && valid, Button::new(t(TextKey::Apply)))
                .clicked()
            {
                self.document.set_parameters(index, draft.clone());
            } else if ui
                .add_enabled(changed, Button::new(t(TextKey::Revert)))
                .clicked()
            {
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
            .map_err(|error| graph_validation_message(error).with_context(TextKey::Validation))
            .and_then(|()| {
                graph.compile_rhai().map_err(|error| {
                    graph_compilation_message(error).with_context(TextKey::Compilation)
                })
            });
        self.preview = Some((graph.clone(), result));
    }

    fn preview_ui(&mut self, ui: &mut Ui, scene_dir: &Path, locale: Locale) {
        let t = |key| tr(locale, key);
        let result = &self.preview.as_ref().expect("preview refreshed").1;
        let mut export = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong(t(TextKey::RhaiPreview));
            export = ui
                .add_enabled(result.is_ok(), Button::new(t(TextKey::ExportRhai)))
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
                ui.colored_label(ui.visuals().error_fg_color, error.render(locale));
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
                scene_dir.join(format!("{name}.rhai")).into(),
            ));
        }
    }

    fn canvas(&mut self, ui: &mut Ui, add: Option<RpgNodeKind>, locale: Locale) {
        let t = |key| tr(locale, key);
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
                t(TextKey::GraphEmpty),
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
            let title = format!("{}  #{}", node_name(&node.kind, locale), node.id);
            paint_node(&painter, &title, bounds, header, selected);
            header_response.on_hover_text(title);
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
                    paint_port_label(&painter, port, center, output, locale);
                    if hit.secondary_clicked() || hit.clicked() {
                        port_action = Some((reference, ty, output, hit.secondary_clicked()));
                    }
                    hit.on_hover_text(format!(
                        "{} · {} · {}",
                        t(port_type_key(ty)),
                        t(if output {
                            TextKey::PortOutput
                        } else {
                            TextKey::PortInput
                        }),
                        t(TextKey::DisconnectPort)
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

    pub(crate) fn file_dialog(&mut self, ctx: &egui::Context, locale: Locale) -> bool {
        let t = |key| tr(locale, key);
        let Some(mut dialog) = self.dialog.take() else {
            return false;
        };
        let modal = egui::Modal::new(Id::new("visual_script_files")).show(ctx, |ui| {
            let (title, path, action, writes) = match &mut dialog {
                GraphDialog::New => (
                    TextKey::NewVisualScript,
                    None,
                    t(TextKey::DiscardAndCreate),
                    false,
                ),
                GraphDialog::Open(path) => (
                    TextKey::OpenVisualScript,
                    Some((path, Pick::Open(&["ron"]))),
                    if self.document.dirty() {
                        t(TextKey::DiscardAndOpen)
                    } else {
                        t(TextKey::Open)
                    },
                    false,
                ),
                GraphDialog::Save(path) => (
                    TextKey::SaveVisualScript,
                    Some((path, Pick::Save(&["vscript.ron"]))),
                    t(TextKey::Save),
                    true,
                ),
                GraphDialog::Export(path) => (
                    TextKey::ExportRhai,
                    Some((path, Pick::Save(&["rhai"]))),
                    t(TextKey::Export),
                    true,
                ),
                GraphDialog::Quit => (
                    TextKey::QuitEditor,
                    None,
                    t(TextKey::DiscardGraphAndQuit),
                    false,
                ),
            };
            ui.heading(t(title));
            let mut valid = true;
            let mut overwrite = false;
            if let Some((path, kind)) = path {
                ui.label(t(TextKey::FilePath));
                path.show(ui, kind, title, Path::new("."), locale);
                valid = !path.path().as_os_str().is_empty();
                overwrite = writes && path.path().exists();
            }
            if !writes && self.document.dirty() {
                ui.colored_label(ui.visuals().warn_fg_color, t(TextKey::DiscardGraphWarning));
                if matches!(dialog, GraphDialog::Quit) {
                    ui.label(t(TextKey::CancelToSaveGraph));
                }
            }
            if let Some(error) = &self.feedback {
                ui.colored_label(ui.visuals().error_fg_color, error.render(locale));
            }
            ui.horizontal(|ui| {
                let confirm = ui
                    .add_enabled(
                        valid,
                        Button::new(if overwrite {
                            t(TextKey::Overwrite)
                        } else {
                            action
                        }),
                    )
                    .clicked();
                (confirm, ui.button(t(TextKey::Cancel)).clicked())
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
                    GraphDocument::open(path.path()).map(|doc| self.replace(doc))
                }
                GraphDialog::Save(path) => self.document.save(path.path()),
                GraphDialog::Export(path) => self.document.export(path.path()),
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

fn paint_node(painter: &egui::Painter, title: &str, bounds: Rect, header: Rect, selected: bool) {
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
    let mut job = egui::text::LayoutJob::simple(
        title.to_owned(),
        FontId::proportional(13.0),
        Color32::WHITE,
        header.width() - 18.0,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(header.width() - 18.0);
    let galley = painter.layout_job(job);
    let position = header.left_center() + vec2(9.0, -galley.size().y / 2.0);
    painter.galley(position, galley, Color32::WHITE);
}

fn paint_port_label(
    painter: &egui::Painter,
    port: &PortSpec,
    center: Pos2,
    output: bool,
    locale: Locale,
) {
    let (offset, align) = if output {
        (-11.0, Align2::RIGHT_CENTER)
    } else {
        (11.0, Align2::LEFT_CENTER)
    };
    painter.text(
        center + vec2(offset, 0.0),
        align,
        port_name(port.name, locale),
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

fn palette(locale: Locale) -> impl Iterator<Item = RpgNodeKind> {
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
            message: tr(locale, TextKey::DefaultLogMessage).into(),
        },
        NodeKind::TriggerAnimationEvent {
            event: "custom".into(),
        },
    ]
    .into_iter()
    .map(RpgNodeKind::from)
    .chain([
        RpgNodeKind::Bool(false),
        RpgNodeKind::ShowDialogue {
            speaker: String::new(),
            text: tr(locale, TextKey::DefaultDialogueText).into(),
        },
        RpgNodeKind::ShowChoices {
            prompt: String::new(),
            choices: vec![tr(locale, TextKey::DefaultChoiceText).into()],
        },
        RpgNodeKind::SetSwitch {
            name: "switch".into(),
        },
        RpgNodeKind::GetSwitch {
            name: "switch".into(),
        },
        RpgNodeKind::SetVar {
            name: "variable".into(),
        },
        RpgNodeKind::GetVar {
            name: "variable".into(),
        },
        RpgNodeKind::GiveItem {
            item_id: "1".into(),
        },
        RpgNodeKind::RemoveItem {
            item_id: "1".into(),
        },
        RpgNodeKind::HealParty,
        RpgNodeKind::TransferMap {
            scene_path: "map.ron".into(),
        },
        RpgNodeKind::StartBattle {
            troop_id: "1".into(),
        },
        RpgNodeKind::SaveGame,
        RpgNodeKind::LoadGame,
    ])
}

fn node_name(kind: &RpgNodeKind, locale: Locale) -> &'static str {
    use RpgNodeKind::*;
    let key = match kind {
        Base(kind) => return base_node_name(kind, locale),
        Bool(_) => TextKey::NodeBool,
        ShowDialogue { .. } => TextKey::NodeShowDialogue,
        ShowChoices { .. } => TextKey::NodeShowChoices,
        SetSwitch { .. } => TextKey::NodeSetSwitch,
        GetSwitch { .. } => TextKey::NodeGetSwitch,
        SetVar { .. } => TextKey::NodeSetVar,
        GetVar { .. } => TextKey::NodeGetVar,
        GiveItem { .. } => TextKey::NodeGiveItem,
        RemoveItem { .. } => TextKey::NodeRemoveItem,
        HealParty => TextKey::NodeHealParty,
        TransferMap { .. } => TextKey::NodeTransferMap,
        StartBattle { .. } => TextKey::NodeStartBattle,
        SaveGame => TextKey::NodeSaveGame,
        LoadGame => TextKey::NodeLoadGame,
    };
    tr(locale, key)
}

fn base_node_name(kind: &NodeKind, locale: Locale) -> &'static str {
    tr(
        locale,
        match kind {
            NodeKind::OnStart => TextKey::NodeOnStart,
            NodeKind::OnUpdate => TextKey::NodeOnUpdate,
            NodeKind::Number(_) => TextKey::NodeNumber,
            NodeKind::GetAxis { .. } => TextKey::NodeGetAxis,
            NodeKind::IsActionPressed { .. } => TextKey::NodeIsActionPressed,
            NodeKind::IsActionJustPressed { .. } => TextKey::NodeIsActionJustPressed,
            NodeKind::Add => TextKey::NodeAdd,
            NodeKind::Mul => TextKey::NodeMul,
            NodeKind::Compare(_) => TextKey::NodeCompare,
            NodeKind::Branch => TextKey::NodeBranch,
            NodeKind::Translate => TextKey::NodeTranslate,
            NodeKind::Rotate => TextKey::NodeRotate,
            NodeKind::SetPosition => TextKey::NodeSetPosition,
            NodeKind::Log { .. } => TextKey::NodeLog,
            NodeKind::PlayAnimation { .. } => TextKey::NodePlayAnimation,
            NodeKind::StopAnimation => TextKey::NodeStopAnimation,
            NodeKind::TriggerAnimationEvent { .. } => TextKey::NodeTriggerAnimationEvent,
            NodeKind::PlayAudio => TextKey::NodePlayAudio,
            NodeKind::StopAudio => TextKey::NodeStopAudio,
            NodeKind::SetAudioVolume => TextKey::NodeSetAudioVolume,
        },
    )
}

fn port_name(name: &'static str, locale: Locale) -> &'static str {
    let key = match name {
        "out" => TextKey::PortOutputShort,
        "in" => TextKey::PortInputShort,
        "condition" => TextKey::PortCondition,
        "radians" => TextKey::PortRadians,
        "volume" => TextKey::PortVolume,
        "true" => TextKey::PortTrue,
        "false" => TextKey::PortFalse,
        "value" => TextKey::PortValue,
        "qty" => TextKey::PortQuantity,
        "amount" => TextKey::PortAmount,
        "slot" => TextKey::PortSlot,
        _ => return name,
    };
    tr(locale, key)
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
    fn canvas_renders_translated_empty_state_and_node_labels() {
        let mut editor = VisualScriptEditor::default();
        let ctx = egui::Context::default();
        let render = |editor: &mut VisualScriptEditor, locale| {
            ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    editor.canvas(ui, None, locale);
                });
            })
            .shapes
            .into_iter()
            .filter_map(|clipped| match clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
        };
        assert!(
            render(&mut editor, Locale::Es).contains(&tr(Locale::Es, TextKey::GraphEmpty).into())
        );
        for locale in [Locale::Zh, Locale::Ja] {
            assert!(render(&mut editor, locale).contains(&tr(locale, TextKey::GraphEmpty).into()));
        }
        let id = editor
            .document
            .add(NodeKind::OnStart, [24.0, 24.0])
            .unwrap();
        let labels = render(&mut editor, Locale::Es);
        assert!(labels.contains(&format!("Al iniciar  #{id}")));
        assert!(labels.contains(&"salida".into()));
        assert!(render(&mut editor, Locale::En).contains(&"out".into()));
        for (locale, node, port) in [
            (Locale::Zh, "开始时", "输出"),
            (Locale::Ja, "開始時", "出力"),
        ] {
            let labels = render(&mut editor, locale);
            assert!(labels.contains(&format!("{node}  #{id}")));
            assert!(labels.contains(&port.into()));
        }
        assert_eq!(
            editor.document.state.graph.nodes[0].kind.outputs()[0].name,
            "out"
        );
    }

    #[test]
    fn cached_preview_errors_use_the_current_locale() {
        let mut editor = VisualScriptEditor::default();
        let add = editor.document.add(NodeKind::Add, [24.0, 24.0]).unwrap();
        editor.update_preview();
        let error = editor.preview.as_ref().unwrap().1.as_ref().unwrap_err();
        for (locale, expected) in [
            (
                Locale::En,
                format!("Validation: unconnected data input {add}.a"),
            ),
            (
                Locale::Es,
                format!("Validación: entrada de datos sin conectar {add}.a"),
            ),
            (
                Locale::Pt,
                format!("Validação: entrada de dados não conectada {add}.a"),
            ),
            (
                Locale::Fr,
                format!("Validation: entrée de données non connectée {add}.a"),
            ),
            (
                Locale::De,
                format!("Validierung: nicht verbundener Dateneingang {add}.a"),
            ),
            (Locale::Zh, format!("验证: 数据输入 {add}.a 未连接")),
            (Locale::Ja, format!("検証: データ入力 {add}.a が未接続です")),
        ] {
            assert_eq!(error.render(locale), expected);
        }
    }

    #[test]
    fn graph_dialog_renders_feedback_in_the_current_locale() {
        let ctx = egui::Context::default();
        let mut editor = VisualScriptEditor {
            dialog: Some(GraphDialog::Open("bad.ron".into())),
            feedback: GraphDocument::open(Path::new("bad.ron")).err(),
            ..Default::default()
        };
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            editor.file_dialog(ctx, Locale::En);
        });
        for (locale, expected) in [
            (
                Locale::Es,
                "Se esperaba un nombre de archivo que terminara en .vscript.ron",
            ),
            (
                Locale::Fr,
                "Le nom du fichier doit se terminer par .vscript.ron",
            ),
            (Locale::Zh, "文件名必须以 .vscript.ron 结尾"),
            (Locale::Ja, "ファイル名の末尾は .vscript.ron にしてください"),
        ] {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                editor.file_dialog(ctx, locale);
            });
            assert!(output.shapes.iter().any(|clipped| matches!(
                &clipped.shape, egui::Shape::Text(text) if text.galley.text() == expected
            )));
        }
    }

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
                        editor.canvas(ui, None, Locale::En);
                    });
                },
            );
            assert_eq!(editor.take_drag_focus_request(), frame == 3);
        }
    }
}
