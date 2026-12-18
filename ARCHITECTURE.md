# NOVA architecture

NOVA uses a Rust 2021 Cargo workspace. Arrows point from a crate to its
direct dependencies.

```text
nova_editor    -> nova_core, Bevy, bevy_egui, egui, egui_dock, Serde, RON,
                  tempfile, tracing, tracing-subscriber
nova_runtime   -> nova_core, nova_assets, Bevy
nova_core      -> nova_assets, Serde, RON
nova_assets    -> Serde, RON
nova_scripting -> Rhai
```

## Boundaries

- **Editor:** owns desktop authoring UI, workspace layout, and in-memory
  command history. The hierarchy, inspector, and viewport remain placeholders
  with no scene-model integration. The Console subscribes to Bevy's logging
  pipeline; it does not replace the terminal logger. Editor commands implement
  `nova_editor::command::Command<T>`; the stack operates on an explicit target
  and has no dependency on the dock or the runtime. Neither binary imports the
  other.
- **Runtime:** owns game execution and eventual platform entry points.
  It consumes shared game data and must not depend directly or transitively
  on `nova_editor`, `bevy_egui`, or `egui`. Build it independently
  with `cargo build -p nova_runtime --locked`.
- **Core:** owns platform-independent project, scene, and entity data and
  RON conversion. Neither core nor on-disk data refers to Bevy entity IDs.
- **Assets:** independently indexes PNG textures and WAV, Ogg, MP3, and FLAC
  audio from a project's assets directory. Import checks headers and extracts
  metadata; it does not decode image or audio payloads. Keep each versioned
  `<filename>.meta.ron` sidecar beside its asset when renaming or moving it
  to preserve its ID. Registry paths are relative to the assets directory
  and use `/` separators. The runtime indexes existing sidecars without
  importing new files or rewriting metadata.
- **Scripting:** owns Rhai integration. The current crate evaluates integer
  expressions with an operation budget; it has no NOVA host bindings and
  neither binary runs scripts. The budget is not a general-purpose security
  sandbox.

The Linux editor uses Bevy's X11 windowing and renderer, with egui drawn
through `bevy_egui`. Bevy defaults are disabled; audio, gamepad, and native
Wayland support are deliberately not enabled. CI builds and tests the workspace
on Linux and Windows, with an editor window smoke test on Linux.

Dock layout is a user preference, not project data. The editor reads a
versioned RON layout at startup and writes it on normal exit. On Linux the
file is `$XDG_CONFIG_HOME/nova-editor/layout.ron`, or
`~/.config/nova-editor/layout.ron` if no absolute XDG config path is set.
Missing or unreadable layouts fall back to defaults; **View → Reset Layout**
restores the defaults without changing project data.

## Scene format and runtime

- Standalone scenes use RON with an explicit `version` (currently `2`).
  Use `Scene::load` and `Scene::save` for files, or `from_ron` and `to_ron`
  for strings. Loading accepts both `Scene(...)` and unnamed `(...)`;
  saving emits the unnamed form. The loader reads the version before
  decoding the schema and rejects unsupported versions. An incompatible
  revision needs a new version, a dispatch arm that converts older
  payloads to the current model, and migration fixtures. V1 scenes, including
  those embedded in project files, load in memory as v2 with existing sprite
  paths preserved and no inferred asset IDs. The earlier
  unversioned, position-only **project** data still loads via
  `Project::from_ron`; that conversion assigns IDs in entity order and
  preserves positions as local translations.
- IDs are stable within each scene. The next ID is saved even if the
  highest-ID entity was deleted. Each entity stores at most one parent
  ID; children are derived from those links. Loading rejects duplicate IDs,
  dangling parents and cycles. Reparenting keeps the local transform;
  removing an entity also removes its descendants.
- Transforms are parent-local, with XY translation and scale, and
  counterclockwise rotation in radians. A sprite has an sRGBA tint, a
  size in world units and an optional `asset_id` from a PNG's sidecar
  (for example, `Some("orbital-relay-patch")`). The runtime resolves IDs
  through `nova_assets` and passes the registered PNG path to Bevy for
  decoding. A missing ID or non-texture reference is a scene startup error.
  If no ID is set, a legacy `asset_path` is resolved relative to the scene
  file's directory and may not be absolute or escape that directory.
  If neither reference is set, the sprite is a solid rectangle.
- `cargo run --locked -p nova_runtime -- [--assets DIR] [scene.ron]` renders
  a scene. The imported asset root defaults to the supplied scene's directory
  or `assets` for the built-in sample. The override does not change the root
  for legacy paths. Example:
  `cargo run --locked -p nova_runtime -- --assets assets assets/scenes/textured.ron`.
  With no path, the runtime uses the embedded
  [Orbital Relay sample](assets/scenes/sample.ron). It maps stable IDs to
  Bevy entities and attaches parent relationships after all entities are
  spawned so Bevy propagates world transforms. The first authored camera
  is used (positive zoom factors above 1 magnify); if none is present
  the runtime adds a default 2D camera. There is no authored draw order,
  gameplay, scripting, or editor viewport integration yet.
- `--headless` works with either a path or the built-in sample. It resolves
  asset IDs, instantiates the scene and runs one update without a renderer,
  PNG decoding, or a window.
