use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use egui_dock::{DockState, NodeIndex, Surface, TabDestination};
pub(crate) use nova_editor::i18n::config_dir;
use serde::{Deserialize, Serialize};

use crate::console::LogBuffer;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) enum Panel {
    Hierarchy,
    Inspector,
    Viewport,
    Console,
    AssetBrowser,
    VisualScript,
    Tilemap,
    RpgDatabase,
    CharacterStudio,
    StageStudio,
    EnvironmentWorkspace,
    AnimationStudio,
    Mechanics,
    Level3d,
    DisplayPreview,
}

impl Panel {
    const ALL: [Self; 15] = [
        Self::Hierarchy,
        Self::Inspector,
        Self::Viewport,
        Self::Console,
        Self::AssetBrowser,
        Self::VisualScript,
        Self::Tilemap,
        Self::RpgDatabase,
        Self::CharacterStudio,
        Self::StageStudio,
        Self::EnvironmentWorkspace,
        Self::AnimationStudio,
        Self::Mechanics,
        Self::Level3d,
        Self::DisplayPreview,
    ];
}

#[derive(Deserialize, Serialize)]
enum SavedLayout {
    V1(DockState<Panel>),
}

#[derive(Resource)]
pub(crate) struct EditorLayout {
    pub(crate) dock: DockState<Panel>,
    path: Option<PathBuf>,
}

impl EditorLayout {
    pub(crate) fn load(logs: &LogBuffer) -> Self {
        let path = layout_path();
        let dock = path
            .as_deref()
            .and_then(
                |path| match fs::read_to_string(path).and_then(|text| decode(&text)) {
                    Ok(dock) => Some(dock),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                    Err(error) => {
                        logs.warn(message!(LoadLayoutFailed, path.display(), error));
                        None
                    }
                },
            )
            .unwrap_or_else(default_dock);
        Self { dock, path }
    }

    pub(crate) fn reset(&mut self) {
        self.dock = default_dock();
    }

    pub(crate) fn panel_focused(&self, panel: Panel) -> bool {
        self.dock
            .find_tab(&panel)
            .is_some_and(|(surface, node, tab)| {
                self.dock.focused_leaf() == Some((surface, node))
                    && self.dock[surface][node]
                        .get_leaf()
                        .is_some_and(|leaf| !leaf.collapsed && leaf.active == tab)
            })
    }

    pub(crate) fn visual_script_focused(&self) -> bool {
        self.panel_focused(Panel::VisualScript)
    }

    pub(crate) fn focus_panel(&mut self, panel: Panel) {
        if let Some((surface, node, _)) = self.dock.find_tab(&panel) {
            self.dock.set_focused_node_and_surface((surface, node));
        }
    }

    pub(crate) fn focus_visual_script(&mut self) {
        self.focus_panel(Panel::VisualScript);
    }

    pub(crate) fn show_panel(&mut self, panel: Panel) {
        let Some((surface, node, tab)) = self.dock.find_tab(&panel) else {
            return;
        };
        let tree = &mut self.dock[surface];
        if !surface.is_main() && tree[NodeIndex::root()].is_collapsed() {
            // egui_dock privately caches fully collapsed floating window sizes.
            let rect = self
                .dock
                .get_window_state_mut(surface)
                .expect("floating window")
                .rect();
            let position = if rect.is_finite() {
                rect.min
            } else {
                egui::pos2(100.0, 100.0)
            };
            let expanded =
                egui::Rect::from_min_size(position, egui::vec2(rect.width().max(420.0), 380.0));
            self.dock
                .move_tab((surface, node, tab), TabDestination::Window(expanded));
        } else {
            tree[node].set_collapsed(false);
            let mut parent = node.parent();
            while let Some(index) = parent {
                let left = tree[index.left()].collapsed_leaf_count();
                let right = tree[index.right()].collapsed_leaf_count();
                let count = if tree[index].is_horizontal() {
                    left.max(right)
                } else {
                    left + right
                };
                tree[index].set_collapsed(false);
                tree[index].set_collapsed_leaf_count(count);
                parent = index.parent();
            }
        }
        if let Some(tab) = self.dock.find_tab(&panel) {
            self.dock.set_active_tab(tab);
            self.focus_panel(panel);
        }
    }

    pub(crate) fn show_visual_script(&mut self) {
        self.show_panel(Panel::VisualScript);
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let text =
            ron::ser::to_string(&SavedLayout::V1(self.dock.clone())).map_err(io::Error::other)?;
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
}

pub(crate) fn save_on_exit(
    mut exit: MessageReader<AppExit>,
    layout: Res<EditorLayout>,
    logs: Res<LogBuffer>,
) {
    let (Some(_), Some(path)) = (exit.read().next(), layout.path.as_deref()) else {
        return;
    };
    if let Err(error) = layout.save(path) {
        logs.warn(message!(SaveLayoutFailed, path.display(), error));
    }
}

fn layout_path() -> Option<PathBuf> {
    Some(config_dir()?.join("layout.ron"))
}

fn default_dock() -> DockState<Panel> {
    let mut dock = DockState::new(vec![
        Panel::Viewport,
        Panel::DisplayPreview,
        Panel::Tilemap,
        Panel::RpgDatabase,
        Panel::VisualScript,
    ]);
    let tree = dock.main_surface_mut();
    let [viewport, hierarchy] = tree.split_left(NodeIndex::root(), 0.22, vec![Panel::Hierarchy]);
    let [viewport, _] = tree.split_right(
        viewport,
        0.62,
        vec![
            Panel::Inspector,
            Panel::AnimationStudio,
            Panel::Mechanics,
            Panel::Level3d,
            Panel::CharacterStudio,
            Panel::StageStudio,
            Panel::EnvironmentWorkspace,
        ],
    );
    tree.split_below(viewport, 0.68, vec![Panel::Console]);
    tree.split_below(hierarchy, 0.45, vec![Panel::AssetBrowser]);
    dock
}

fn decode(text: &str) -> io::Result<DockState<Panel>> {
    let SavedLayout::V1(mut dock) = ron::from_str(text).map_err(io::Error::other)?;
    let tabs: Vec<_> = dock.iter_all_tabs().map(|(_, tab)| *tab).collect();
    if !matches!(dock.iter_surfaces().next(), Some(Surface::Main(_)))
        || !Panel::ALL[..4].iter().all(|panel| tabs.contains(panel))
        || Panel::ALL
            .iter()
            .any(|panel| tabs.iter().filter(|tab| *tab == panel).count() > 1)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid dock layout",
        ));
    }
    if !tabs.contains(&Panel::AssetBrowser) {
        dock.main_surface_mut()
            .push_to_first_leaf(Panel::AssetBrowser);
    }
    for (panel, next_to) in [
        (Panel::DisplayPreview, Panel::Viewport),
        (Panel::VisualScript, Panel::Viewport),
        (Panel::Tilemap, Panel::Viewport),
        (Panel::RpgDatabase, Panel::Viewport),
        (Panel::CharacterStudio, Panel::Inspector),
        (Panel::StageStudio, Panel::Inspector),
        (Panel::EnvironmentWorkspace, Panel::Inspector),
        (Panel::AnimationStudio, Panel::Inspector),
        (Panel::Mechanics, Panel::Inspector),
        (Panel::Level3d, Panel::Inspector),
    ] {
        if !tabs.contains(&panel) {
            let (surface, node, _) = dock.find_tab(&next_to).expect("required panel checked");
            let leaf = dock[surface][node]
                .get_leaf_mut()
                .expect("required panel leaf");
            let active = leaf.active;
            leaf.append_tab(panel);
            leaf.set_active_tab(active);
        }
    }
    Ok(dock)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;
    use egui_dock::SurfaceIndex;

    #[test]
    fn showing_visual_script_expands_a_collapsed_leaf() {
        let mut layout = EditorLayout {
            dock: default_dock(),
            path: None,
        };
        let (surface, node, _) = layout.dock.find_tab(&Panel::VisualScript).unwrap();
        layout.dock[surface][node].set_collapsed(true);
        let parent = node.parent().unwrap();
        layout.dock[surface][parent].set_collapsed(true);

        layout.show_visual_script();

        assert!(layout.visual_script_focused());
        assert!(!layout.dock[surface][node].is_collapsed());
        assert!(!layout.dock[surface][parent].is_collapsed());
    }

    #[test]
    fn showing_visual_script_reopens_a_fully_collapsed_floating_window() {
        let mut layout = EditorLayout {
            dock: default_dock(),
            path: None,
        };
        let graph_tab = layout.dock.find_tab(&Panel::VisualScript).unwrap();
        layout.dock.move_tab(
            graph_tab,
            TabDestination::Window(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(500.0, 400.0),
            )),
        );
        let (surface, node, _) = layout.dock.find_tab(&Panel::VisualScript).unwrap();
        layout.dock[surface][node].set_collapsed(true);

        layout.show_visual_script();

        assert!(layout.visual_script_focused());
        let (new_surface, new_node, _) = layout.dock.find_tab(&Panel::VisualScript).unwrap();
        assert!(!new_surface.is_main());
        assert!(!layout.dock[new_surface][new_node].is_collapsed());
    }

    #[test]
    fn layout_round_trip_keeps_rearranged_tabs() {
        let mut dock = default_dock();
        let (surface, node, tab) = dock.find_tab(&Panel::Console).unwrap();
        dock.move_tab(
            (surface, node, tab),
            TabDestination::Window(egui::Rect::from_min_max(
                Pos2::ZERO,
                Pos2::new(300.0, 200.0),
            )),
        );
        let console_position = dock.find_tab(&Panel::Console).unwrap();
        assert_ne!(console_position.0, SurfaceIndex::main());
        let text = ron::ser::to_string(&SavedLayout::V1(dock)).unwrap();
        let restored = decode(&text).unwrap();
        assert_eq!(restored.find_tab(&Panel::Console), Some(console_position));
    }

    #[test]
    fn invalid_or_incomplete_layout_is_rejected() {
        assert!(decode("not valid RON").is_err());
        let incomplete = SavedLayout::V1(DockState::new(vec![Panel::Inspector]));
        assert!(decode(&ron::ser::to_string(&incomplete).unwrap()).is_err());
    }

    #[test]
    fn old_layouts_gain_the_asset_browser_without_moving_existing_tabs() {
        let mut old = DockState::new(vec![Panel::Viewport]);
        let tree = old.main_surface_mut();
        let [viewport, _] = tree.split_left(NodeIndex::root(), 0.20, vec![Panel::Hierarchy]);
        let [viewport, _] = tree.split_right(viewport, 0.75, vec![Panel::Inspector]);
        tree.split_below(viewport, 0.68, vec![Panel::Console]);
        let text = ron::ser::to_string(&SavedLayout::V1(old.clone())).unwrap();
        let migrated = decode(&text).unwrap();
        for panel in &Panel::ALL[..4] {
            assert_eq!(migrated.find_tab(panel), old.find_tab(panel));
        }
        assert!(migrated.find_tab(&Panel::AssetBrowser).is_some());
        let (surface, node, _) = old.find_tab(&Panel::Viewport).unwrap();
        assert!(
            matches!(migrated.find_tab(&Panel::DisplayPreview), Some((s, n, _)) if (s, n) == (surface, node))
        );
        assert!(
            matches!(migrated.find_tab(&Panel::VisualScript), Some((s, n, _)) if (s, n) == (surface, node))
        );
    }

    #[test]
    fn previous_layouts_gain_visual_script_next_to_viewport() {
        let old = DockState::new(Panel::ALL[..5].to_vec());
        let text = ron::ser::to_string(&SavedLayout::V1(old.clone())).unwrap();
        let migrated = decode(&text).unwrap();
        for panel in &Panel::ALL[..5] {
            assert_eq!(migrated.find_tab(panel), old.find_tab(panel));
        }
        let (surface, node, _) = migrated.find_tab(&Panel::VisualScript).unwrap();
        assert_eq!(
            migrated[surface][node].get_leaf().unwrap().active,
            old[surface][node].get_leaf().unwrap().active
        );
        assert!(migrated.find_tab(&Panel::Tilemap).is_some());
        assert!(migrated.find_tab(&Panel::RpgDatabase).is_some());
        let (surface, node, _) = old.find_tab(&Panel::Inspector).unwrap();
        for panel in [
            Panel::CharacterStudio,
            Panel::StageStudio,
            Panel::EnvironmentWorkspace,
            Panel::Mechanics,
            Panel::Level3d,
        ] {
            assert!(
                matches!(migrated.find_tab(&panel), Some((s, n, _)) if (s, n) == (surface, node))
            );
        }
    }

    #[test]
    fn save_replaces_existing_layout_without_leaving_a_temp_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("layout.ron");
        fs::write(&path, "old layout").unwrap();
        let layout = EditorLayout {
            dock: default_dock(),
            path: None,
        };

        layout.save(&path).unwrap();

        assert!(decode(&fs::read_to_string(&path).unwrap()).is_ok());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_replace_cleans_up_temp_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("layout.ron");
        fs::create_dir(&path).unwrap();
        let layout = EditorLayout {
            dock: default_dock(),
            path: None,
        };

        assert!(layout.save(&path).is_err());
        assert!(path.is_dir());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}
