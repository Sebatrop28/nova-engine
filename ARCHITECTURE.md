# NOVA architecture

NOVA uses a Rust 2021 Cargo workspace. Arrows point from a crate to its
direct dependencies.

```text
nova_editor    -> nova_core, Bevy, bevy_egui, egui
nova_runtime   -> nova_core, Bevy
nova_core      -> Serde, RON
nova_assets    -> Serde, RON
nova_scripting -> Rhai
```

## Boundaries

- **Editor:** owns desktop authoring UI and its in-memory editing state.
  It uses a shared `Project` and displays placeholder panels, not a game
  viewport. Neither binary imports the other.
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
  and use `/` separators. No editor or runtime integration is required.
- **Scripting:** owns Rhai integration. The current crate evaluates integer
  expressions with an operation budget; it has no NOVA host bindings and
  neither binary runs scripts. The budget is not a general-purpose security
  sandbox.

The Linux editor uses Bevy's X11 windowing and renderer, with egui drawn
through `bevy_egui`. Bevy defaults are disabled; audio, gamepad, and native
Wayland support are deliberately not enabled. Linux is the only platform
in bootstrap CI.

## Scene format and runtime

- Standalone scenes use RON with an explicit `version` (currently `1`).
  Use `Scene::load` and `Scene::save` for files, or `from_ron` and `to_ron`
  for strings. Loading accepts both `Scene(...)` and unnamed `(...)`;
  saving emits the unnamed form. The loader reads the version before
  decoding the schema and rejects unsupported versions. An incompatible
  revision needs a new version, a dispatch arm that converts older
  payloads to the current model, and migration fixtures. The earlier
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
  size in world units and an optional image path. For a scene passed to
  the runtime, PNG paths are relative to that scene file's directory.
  The runtime rejects absolute paths or relative paths that escape that
  directory before creating a window. Without an image the sprite is a
  solid rectangle. Runtime scene loading does not use the `nova_assets`
  registry or import assets.
- `cargo run --locked -p nova_runtime -- [scene.ron]` renders a scene.
  With no path, the runtime uses the embedded
  [Orbital Relay sample](assets/scenes/sample.ron). It maps stable IDs to
  Bevy entities and attaches parent relationships after all entities are
  spawned so Bevy propagates world transforms. The first authored camera
  is used (positive zoom factors above 1 magnify); if none is present
  the runtime adds a default 2D camera. There is no authored draw order,
  scripting, or editor viewport integration yet.
- `--headless` works with either a path or the built-in sample. It loads
  and instantiates the scene and runs one update without a renderer,
  texture loading, or a window.

## 2D physics

NOVA uses a small in-house, translation-only solver rather than adding a
pinned Bevy 0.17 physics dependency. The current scope is static geometry and
simple moving bodies; it does not need a third-party engine's joints, rotation,
or plugin integration. The solver operates on an ordered slice independently
of ECS scheduling and uses Bevy's existing vector math. The runtime owns the
simulation; the core scene format only stores the initial authored data.

- V1 entities can have optional `rigid_body` and `collider` fields. Old
  scenes omit them and still load as before. Use `Some(Static)` or
  `Some(Dynamic(velocity: (vx, vy)))`; omitting velocity starts the body
  at rest. A collider alone is static, while a dynamic body without a
  collider falls freely and does not interact with other bodies.
- Colliders are centered at the entity's world position. Use
  `Some(Box(size: (width, height)))` for an axis-aligned box or
  `Some(Circle(radius: r))` for a circle. Dimensions are positive world
  units, independent of the visual transform's rotation and scale.
  Positions are integrated in world space and mapped back to local
  translations; a body's world motion is independent of its ancestors'
  motion. Physics requires a finite world transform and an invertible
  parent transform.
- Bevy schedules physics at 120 Hz with downward gravity of 720 units/s².
  Each step integrates velocity before position and then corrects overlap
  and applies inelastic normal impulses. Dynamic bodies have equal mass.
  Pair order is stable for the same scene, and changing frame cadence does
  not change the result after the same number of ticks. There is no
  cross-platform bitwise determinism guarantee or write-back to RON.
- Run `cargo run --locked -p nova_runtime -- assets/scenes/physics.ron`
  to see bodies fall onto platforms and land on each other in the
  [Physics Lab](assets/scenes/physics.ron).
