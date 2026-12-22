# NOVA architecture

NOVA uses a six-crate Rust 2021 Cargo workspace. Arrows show the direct
dependencies between workspace crates.

```text
nova_editor    -> nova_assets, nova_core, nova_runtime (library), nova_scripting
nova_runtime   -> nova_assets, nova_core, nova_scripting
nova_export    -> nova_assets, nova_core, nova_scripting
nova_core      -> nova_assets
nova_assets    -> (none)
nova_scripting -> nova_core
```

## Boundaries

- **Editor:** owns desktop authoring UI, workspace layout, scene documents,
  and in-memory command history. The Console subscribes to Bevy's logging
  pipeline; it does not replace the terminal logger. Editor commands implement
  `nova_editor::command::Command<T>`; the stack operates on an explicit target
  and has no dependency on the dock or the runtime. The editor imports the
  runtime's shared Bevy model presentation plugin, not its binary.
  Mechanics definitions authored in the editor are scene-local; attachments
  can resolve either scene or project definitions. The 3D viewport uses an
  editor-only projection of the same camera, terrain, and prop transforms
  consumed by the runtime. The character panel uses a separate camera that
  renders the imported model and glTF animation graph to an egui texture.
  Display Preview uses the scene's initial camera and clips the authoring
  render to the selected aspect. It does not run simulation or scripts.
- **Project display:** Optional `display: Some((orientation: Portrait,
  resolution: (1080, 1920)))` in `project.ron` sets the desktop window and web
  canvas size. Android packaging maps `Landscape`, `Portrait`, or `Sensor` to
  the activity orientation. Projects without `display` keep platform defaults.
- **Runtime:** owns game execution and eventual platform entry points.
  It consumes shared game data and must not depend directly or transitively
  on `nova_editor`, `bevy_egui`, or `egui`. Build it independently
  with `cargo build -p nova_runtime --locked`.
- **Export:** validates project data and packages a prebuilt desktop runtime
  or a standalone Android or web build project. It neither links the runtime
  nor depends on Bevy or the editor.
- **Core:** owns platform-independent project, scene, and entity data and
  RON conversion. Neither core nor on-disk data refers to Bevy entity IDs.
  Imported model references are asset-root-relative. A model and its glTF
  dependencies share a project subdirectory; character action settings store
  clip indices from that model, plus loop and speed. Exports validate model
  references and package the whole asset tree.
- **Assets:** independently indexes PNG textures and WAV, Ogg, MP3, and FLAC
  audio from a project's assets directory. Import checks headers and extracts
  metadata; it does not decode image or audio payloads. Keep each versioned
  `<filename>.meta.ron` sidecar beside its asset when renaming or moving it
  to preserve its ID. Registry paths are relative to the assets directory
  and use `/` separators. The runtime indexes existing sidecars without
  importing new files or rewriting metadata.
- **Scripting:** owns the bounded Rhai host API in `nova_scripting`. The
  crate has no editor, runtime, or core dependency. `nova_runtime` loads
  entity scripts referenced by scene files and executes their lifecycle hooks
  on the main thread via a `!Send` resource; `nova_editor` does not run
  scripts.

The Linux editor uses Bevy's X11 windowing and renderer, with egui drawn
through `bevy_egui`. Bevy defaults are disabled; the runtime enables Bevy
audio and its WAV, Ogg Vorbis, MP3, and FLAC decoders. Gamepad and native
Wayland support are not enabled. On Linux, building audio requires
`libasound2-dev` and `pkg-config`, but running without an output device does
not prevent startup. CI builds and tests the workspace on Linux and Windows,
with an editor window smoke test on Linux.

Dock layout is a user preference, not project data. The editor reads a
versioned RON layout at startup and writes it on normal exit. On Linux the
file is `$XDG_CONFIG_HOME/nova-editor/layout.ron`, or
`~/.config/nova-editor/layout.ron` if no absolute XDG config path is set.
Missing or unreadable layouts fall back to defaults; **View → Reset Layout**
restores the defaults without changing project data. Existing four-panel
layouts gain an Asset Browser tab without moving their existing tabs.

The editor opens `assets/scenes/sample.ron` on startup, with an embedded
fallback when the checkout's file is unavailable. File → New starts an empty
document; Open and Save As accept a relative or absolute `.ron` path. Opening
or creating a scene resets history and selection. Save atomically replaces the
current file and keeps history. Each document tracks its last saved state.

Hierarchy actions, Inspector → Apply, viewport moves, and Asset Browser assignments use
the same bounded scene command stack. Commands swap validated snapshots rather
than rebuilding entities:
undoing deletion restores a whole subtree with its original IDs, order,
and components. The viewport uses scene-local transforms composed through
the parent tree and shares selection with the other docks. It shows sprite
PNGs or colored quads, collider outlines, and markers for other entities.
Drag the selected entity's move handle or visible shape to translate it.
The viewport converts pointer motion to parent-local coordinates and previews
the entity and its children without mutating the scene. Release commits one undo
entry; Escape cancels the preview. Snap to grid aligns the entity's world-space
origin to 32-unit steps. Pan, zoom, and snapping are editor state.

The Inspector edits scene-relative `.rhai` and `.vscript.ron` script paths,
as well as sprite animation grid dimensions, named clips, frame indices,
FPS, looping, and the initial clip.
Explicit frame rectangles authored in scene files are preserved. Adding,
editing, or removing either component is committed with Apply; the scene
loader still validates and serializes the same existing component formats.
AudioSource uses the same Apply/Revert workflow for the clip's imported Asset
ID, volume, looping, and autoplay.
The Inspector can mark colliders as triggers and add, edit, or remove Health
(current, max, and invulnerability duration) and Damage (amount and
knockback). Apply validates the edits through the scene loader and commits
them as one undoable command. Removing an existing Collider in the Inspector
also clears its trigger flag; scene serialization is unchanged.

The Asset Browser lists imported PNGs and audio files with their registry IDs.
Import Assets scans the asset root and writes sidecars using `nova_assets`;
Refresh reads the existing sidecars without importing untracked files. Both
invalidate cached viewport textures. Assign to Sprite changes the selected
Sprite's active asset ID, retaining any legacy path for undo or later use.
Assign to AudioSource changes only the selected source's clip ID. Both
assignments and viewport moves are blocked while the current selection has
unapplied Inspector edits.

Play runs the adjacent `nova_runtime` executable on the saved file when
there are no unsaved changes and the file still matches the open scene.
Otherwise it writes a temporary RON snapshot without saving over the scene
and keeps it until the child exits or is stopped. Legacy textures and
scripts resolve beside the scene, so their snapshots need a writable scene
directory. The Asset Browser, viewport and Play use the nearest
`project.ron`'s sibling `assets/` directory when available. Standalone scenes
use their scene directory, or its parent for the checkout's `assets/scenes/`
layout. A new unsaved scene uses `assets/` in the working directory if it
exists.
Relative asset paths follow the scene after Save As; assets are not copied.
Play pipes the child process's stdout and stderr. A background reader per
stream sends lines to the bounded Console buffer under `nova_runtime`;
stdout is shown at Info and stderr at Warning. Readers drain to EOF on exit
without making the editor wait on them. This includes logs from Rhai scripts
and directly attached visual graphs, which the runtime compiles to Rhai.

## Script host contract

- Create one `ScriptInstance` per entity from a host-selected UTF-8
  `.rhai` file or named source string, passing its parent-local 2D transform
  and optional health state.
  Top-level statements run once on load. The host calls `on_start()` at
  startup, `on_update(dt)` each update (`dt` is a float in seconds), and
  `on_collision(other_name)` or `on_trigger(other_name)` on contact entry.
  Missing hooks are no-ops. Each instance keeps its own scope across calls;
  hooks can read initialized top-level constants with `global::NAME`.
- Scripts read position and scale as two-element float arrays with
  `get_position()` and `get_scale()`, and counterclockwise radians with
  `get_rotation()`. They write with `set_position(x, y)`,
  `set_scale(x, y)`, and `set_rotation(radians)`; use floats, e.g. `1.0`.
  The host can replace the snapshot with `set_transform` and read it
  back with `transform`. Effects already applied by a hook are not rolled
  back if it subsequently errors.
- `log_info(message)`, `log_warn(message)` and `log_error(message)` append
  strings to an ordered, per-instance buffer. The host takes entries with
  `drain_logs`; when it holds 256 entries, new entries are dropped until
  it is drained. The engine does not expose standard output logging.
- `get_state(key)` and `set_state(key, value)` share numeric state between
  one script's hooks without sharing it between entities. Missing values read
  as `0.0`; writes require a finite float and a nonempty key of at most 64
  bytes. Each instance can store up to 32 keys.
- Only Rust host code opens files. Scripts have no host filesystem,
  network, or process bindings, module resolution, dynamic `eval`,
  or blocking `sleep`.
  Source is capped at 64 KiB; top-level initialization and each hook
  independently get 10,000 Rhai operations. Call depth and expression
  depth are capped at 32; strings at 4,096 bytes, arrays at 256 entries,
  and the numbers of variables and functions at 128 and 64, respectively.
  Persistent scope is checked again after initialization and each hook.
  If a hook leaves oversized state, that scope is discarded and later
  calls to defined hooks return the size error without running the script.
  The boundary check does not inspect transient values that Rhai discards.
  Object maps and closure captures are disabled. These are in-process
  interpreter limits, not OS isolation or a general CPU/memory quota.
- `ScriptError` reports the script name, line and column when available,
  and a diagnostic. The host can distinguish file/encoding, source size,
  syntax, runtime, and operation-budget errors by `ScriptErrorKind`.

- Scene v2 has an optional `script` field (`Some((path: "scripted.rhai"))` or
  `Some((path: "visual_scripted.vscript.ron"))`) referencing a relative `.rhai`
  or `.vscript.ron` file inside the scene directory using `/` separators (no
  absolute paths, `..`, `.`, or symlink traversal). Existing v1 and v2 scenes
  without `script` continue to load with `None`.
- At runtime startup, `nova_runtime` loads each entity's script into a
  `ScriptInstance` with its initial local 2D transform, runs `on_start()` after
  spawning entities, and runs `on_update(dt)` each `Update` tick with frame
  delta time in seconds. For `.vscript.ron` paths (on native desktop, Android,
  and `wasm32`), `nova_runtime` parses `VisualScriptGraph::from_ron`, validates
  and compiles via `compile_rhai()`, and executes the compiled Rhai inside the
  same sandboxed `ScriptInstance`. Script logs are forwarded to Bevy logging.
  Any load, visual graph parse/compile, start, update, contact-hook, or
  non-finite transform error is logged cleanly and disables only the failing
  script without panicking or halting other entities.
- After startup, contact processing, and each update, the runtime drains each
  script's bounded playback queue in call order. Commands affect only the
  script's entity. `play_animation(clip)` starts a known clip at its first
  frame; `stop_animation()` freezes the current frame. `play_audio()` starts
  the authored source from the beginning; `stop_audio()` stops it, and
  `set_audio_volume(volume)` updates its linear volume for current and future
  playback. Rhai rejects non-finite volumes and values outside `0.0..=1.0`.
  Missing components and unknown clips are ignored. Audio command state is
  maintained even when no audio output is available.
- Run `cargo run --locked -p nova_runtime -- assets/scenes/scripted.ron` to
  see the [Scripted Orbit sample](assets/scenes/scripted.ron) driven by
  [scripted.rhai](assets/scenes/scripted.rhai), or
  `cargo run --locked -p nova_runtime -- assets/scenes/visual_scripted.ron` for
  the [Visual Scripted Demo](assets/scenes/visual_scripted.ron) driven by
  [visual_scripted.vscript.ron](assets/scenes/visual_scripted.vscript.ron).

### Visual script graph v1

`nova_scripting::visual::VisualScriptGraph` stores stable `u32` node IDs,
node kinds, and directional connections between named ports:

```ron
(
    version: 1,
    nodes: [(id: 1, kind: OnStart), (id: 2, kind: Log(message: "Ready"))],
    connections: [(from: (node: 1, port: "out"), to: (node: 2, port: "in"))],
)
```

- `NodeKind::inputs` and `outputs` expose the `Flow`, `Number` (float),
  and `Bool` port types. Each data input needs one matching source; data
  outputs may feed multiple inputs. Each flow output can lead to one node,
  but multiple flow paths can merge at an input. An unconnected flow
  output ends execution; nodes outside event flow do not run.
- `OnStart` and `OnUpdate` map to the corresponding Rhai hooks, with
  at most one node per event. `OnUpdate.dt` supplies seconds and can only
  be used by update flow. Input query nodes use the same snapshot and
  neutral defaults as handwritten Rhai.
- `Number`, `Add` and `Mul` supply numeric values; `Compare` compares
  two numbers and feeds a `Branch` condition. Finite numbers use Rhai's
  strict ordering tolerance; infinities sort outside finite values, and
  NaN is unordered and unequal to every value. `Translate` adds to local
  position; `SetPosition` replaces it; `Rotate` adds local radians.
  `Log` emits its configured message at info level.
- `from_ron` and `to_ron` validate persisted graphs, including versions,
  port references, types, and cycles. `compile_rhai` emits deterministic
  source with flow cases and value bindings named by node ID. `nova_runtime`
  compiles `.vscript.ron` scene scripts on load and passes the generated source
  to `ScriptInstance::from_source_with_health`, retaining the host sandbox and
  execution limits.
- `nova_editor` edits `VisualScriptGraph` directly in the Visual Script dock
  tab. It uses the existing command stack with a separate graph history,
  including canvas positions. Editor RON files retain the v1 graph fields
  and add optional `editor_positions` keyed by stable node ID. The editor
  uses Serde to reopen unfinished graphs for repair even when validation
  fails. The panel validates and compiles the graph for its read-only Rhai
  preview; only successful compilation can be exported to `.rhai`. Scenes can
  reference either `.rhai` files or `.vscript.ron` graph files directly.

## Scene format and runtime

- Standalone scenes use RON with an explicit `version` (currently `2`).
  Use `Scene::load` and `Scene::save` for files, or `from_ron` and `to_ron`
  for strings. Loading accepts both `Scene(...)` and unnamed `(...)`;
  saving emits the unnamed form. The loader reads the version before
  decoding the schema and rejects unsupported versions. An incompatible
  revision needs a new version, a dispatch arm that converts older
  payloads to the current model, and migration fixtures. V1 scenes, including
  those embedded in project files, load in memory as v2 with existing sprite
  paths and any physics components preserved, and with no inferred asset
  IDs. The earlier unversioned, position-only **project** data still loads via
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
  file's directory. The runtime, editor preview, and exporter require
  relative paths with no parent traversal; a leading `./` is supported.
  Native legacy texture lookups reject symbolic links below the scene
  directory, and export rejects them in all packaged content.
  The runtime does not read Bevy `.meta` files; imported metadata comes
  from NOVA's `.meta.ron` sidecars.
  If neither reference is set, the sprite is a solid rectangle.
- `AudioSource` is optional; old scenes need no changes. It specifies an
  imported audio `asset_id`, a finite linear `volume` in `0.0..=1.0`
  (default `1.0`), `looping` (default `false`), and `autoplay` (default
  `true`). At startup, the runtime resolves all audio IDs under the same
  imported asset root as sprites and rejects missing or non-audio IDs even
  when autoplay is disabled. Windowed scenes play autoplay sources through
  Bevy, once or in a loop, without positional attenuation. If no output
  device is available, playback is skipped. Try the
  [Audio sample](assets/scenes/audio.ron) with
  `cargo run --locked -p nova_runtime -- --assets assets assets/scenes/audio.ron`.
- `cargo run --locked -p nova_runtime -- [--assets DIR] [--input-map FILE] [scene.ron]` renders
  a scene. The imported asset root defaults to the supplied scene's directory
  or `assets` for the built-in sample. The override does not change the root
  for legacy paths. Example:
  `cargo run --locked -p nova_runtime -- --assets assets assets/scenes/textured.ron`.
  With no path, the runtime uses the embedded
  [Orbital Relay sample](assets/scenes/sample.ron). It maps stable IDs to
  Bevy entities and attaches parent relationships after all entities are
  spawned so Bevy propagates world transforms. The first authored camera
  is used (positive zoom factors above 1 magnify); if none is present
  the runtime adds a default 2D camera. There is no authored draw order yet.
- `--headless` works with either a path or the built-in sample. It resolves
  asset IDs, instantiates the scene and runs one update without a renderer,
  asset decoding, audio output, or a window. Add `--ticks N` to enable logs
  and run exactly N additional 120 Hz fixed steps with a manual clock.

### Character templates, stages, and atmosphere

Scene v2 optionally stores `characters`, `stage`, and `environment`. These
fields default to absent or empty when loading earlier scenes. Character
Studio, Stage / Scenario, and Environment & Workspace edit these fields using
the scene command history. Stage switching opens another scene because each
scene has at most one stage. The viewport uses the same inherited sprite and
environment palette as the runtime; workspace theme is a separate local editor
preference. The equivalent scene RON is:

```ron
(
    version: 2,
    name: "Harbor",
    next_entity_id: 2,
    characters: {
        "guide": (
            name: "Guide",
            sprite: Some((
                asset_path: Some("guide.png"),
                size: (32.0, 48.0),
                color: (1.0, 1.0, 1.0, 1.0),
            )),
            stats: (max_hp: 20),
            properties: { "role": "navigator" },
            script: Some((path: "guide.rhai")),
        ),
    },
    stage: Some((
        size: (800.0, 540.0),
        background: Some(Path("harbor.png")),
        spawn_points: { "dock": (20.0, -32.0) },
    )),
    environment: Some((preset: Night, light_intensity: Some(0.8))),
    entities: [
        (id: 1, parent: None, name: "Guide", character: Some("guide"),
         transform: (translation: (20.0, -32.0), rotation: 0.0, scale: (1.0, 1.0)),
         sprite: None, camera: None),
    ],
)
```

- `Scene::spawn_character("guide", Some("dock"))` creates a root entity with
  the template's name and the spawn point's translation. Without a spawn
  point it uses the origin. Instances retain their template key so edits to
  the template affect all matching instances. Each may override its sprite,
  animation, or script; overriding the sprite suppresses the template atlas
  animation unless the instance has its own. Stats and string properties are
  template data available in core; they do not automatically configure combat
  or add script variables.
- A template may supply a static sprite or a textured sprite sheet and
  `sprite_animation`. Attach one scene-relative Rhai file or Visual Script
  graph (`.vscript.ron`) per template. Each instance runs that behavior via
  the existing entity hooks with its own script state. Rhai hooks can call
  custom functions defined in the same file.
- The stage image is drawn behind scene sprites and tile layers, centered
  at the origin and stretched to the specified size. Use `Asset("sidecar-id")`
  for a registered texture or `Path("harbor.png")` for a scene-relative image.
  Spawn points use centered world coordinates and must lie within the stage.
  Stage size does not constrain movement or set camera zoom.
- Choose `Day`, `Night`, `Fog`, `Rain`, or `Default` and optionally override
  `background_color`, `ambient_tint`, or `light_intensity`. Colors are sRGB
  triples and all values are in `0..=1`. The palette sets the clear color and
  tints the stage image, sprites and tiles without changing their opacity.
  Fog and Rain are color palettes, not particle effects. Omitting the
  environment preserves the original rendering.

## Input actions

`nova_core::InputMap` maps case-sensitive action names to physical keyboard
keys. The default bindings are:

| Action | Keys |
| --- | --- |
| `move_left` | A / Left Arrow |
| `move_right` | D / Right Arrow |
| `move_up` | W / Up Arrow |
| `move_down` | S / Down Arrow |
| `jump` | Space |
| `action` | E / Enter |

Use `--input-map FILE` to replace the default map for a runtime launch. It
reads standalone RON, for example
`(bindings: {"move_left": [KeyJ], "move_right": [KeyL]})`.
The supported names are `KeyA` through `KeyZ`, `ArrowLeft`,
`ArrowRight`, `ArrowUp`, `ArrowDown`, `Space`, and `Enter`.
Unlisted actions are unbound. Project RON can store the same map as an
optional `input_map: Some((bindings: {...}))` field. Existing projects
can omit it; the standalone scene launcher does not load project files.

The runtime samples Bevy's held keyboard state once before script updates
and advances a shared `nova_core::InputState`. Any bound key holds the
action; `just_pressed` is true only when the action changes from not held
to held between samples. Switching between bound keys without an intervening
released frame does not generate another edge. Native headless runs with
`--ticks N` can replay held keys from a RON map using `--input-replay`: after
startup, a frame's entry replaces the Bevy keyboard state before that frame's
update, so the normal action mapping and edge detection still apply. Core
callers can advance the state using explicit action names without Bevy.

During `on_update(dt)`, scripts can call `is_action_pressed(name)`,
`is_action_just_pressed(name)`, and `get_axis(negative, positive)`. An
axis is a float: `-1.0` for negative only, `1.0` for positive only, and
`0.0` for both or neither. Unknown actions are not pressed. Queries are
read-only, and without an update snapshot (such as in `on_start`) they
return false or zero.

Run `cargo run --locked -p nova_runtime -- assets/scenes/playable.ron`
to try the [playable sample](assets/scenes/playable.ron): move the cyan
player with WASD or the arrows, hold Space to enlarge it, and press E or
Enter to turn it 90 degrees on each action edge.

## Desktop export

`nova_export` builds a directory bundle on the target Linux or Windows
host. Place a versioned `project.ron` next to the project's content directories:

```ron
(
    version: 1,
    name: "Orbital Relay",
    entry_scene: "scenes/textured.ron",
)
```

- Put scene files in `scenes/`. The entry must be a project-relative path
  into that directory using forward slashes and ASCII letters, numbers,
  spaces, dots, underscores or hyphens. The exporter loads every `.ron`
  scene there except asset `.meta.ron` sidecars and `.vscript.ron` visual
  scripts.
- Put imported assets and their sidecars in `assets/`. Keep legacy sprite
  textures and scene-relative scripts at their original paths under
  `scenes/`; an optional top-level `scripts/` is copied too. The exporter
  preserves all three directory layouts. A project with no imported assets
  can omit `assets/`; the bundle then gets an empty assets directory.
- This file manifest points to external scenes; it is not the older
  `nova_core::Project` serialization that embeds scene data. Scene loading
  and ID resolution use `nova_core::Scene` and `nova_assets::AssetRegistry`.
  Missing sprite or audio IDs, IDs that point to the wrong asset kind,
  missing scene-relative sprite or script files, and malformed, invalid, or
  uncompilable `.vscript.ron` graphs are export errors. The bundle preserves
  textures, audio files, scripts, and their sidecars.
  Script paths are validated by the scene loader and resolved relative
  to the owning scene, not to the top-level `scripts/` directory.

Build the runtime for the same host OS and architecture, then supply its
path to the exporter. For example, copy `assets/scenes/textured.ron` to
`my-game/scenes/textured.ron` and the repo's `assets/textures/` directory
to `my-game/assets/textures/`, then save the manifest above as
`my-game/project.ron`:

```sh
cargo build --release --locked -p nova_runtime
cargo run --locked -p nova_export -- my-game/project.ron target/release/nova_runtime my-game-export
```

On Windows, pass `target/release/nova_runtime.exe` instead. The output's
parent directory must exist and the output itself must not exist. The
exporter writes the copied runtime, content, a launcher, and `export.ron`
with the bundle version, native platform, runtime, launcher and entry paths.
It runs the copied executable with `--headless` and the bundled paths before
reporting success, and removes an incomplete bundle if the run fails.

Launch the finished game with `./my-game-export/launch.sh` on Linux or
`my-game-export\launch.cmd` on Windows. Both launchers accept `--headless`
and resolve paths relative to their own bundle, so the directory can be
moved as a unit. Neither Cargo nor the editor is needed on the destination
machine; the runtime still needs the operating system's graphics stack for
windowed play. Cross-compilation and installers are outside this pipeline.

In the editor, open a scene from the project's `scenes/` tree and save any
changes, then choose **File → Export Desktop Bundle** and select a new output
directory. Build the workspace so that `nova_export` and `nova_runtime` are
beside `nova_editor`. The editor runs the exporter on a background worker and
reports the output or validation error to the Console. The open scene takes
precedence over the manifest's entry scene: a temporary manifest is written
beside `project.ron` when needed, without modifying the original.

## Android export

`nova_export --target android` uses the same versioned project manifest and
scene/asset validation without needing a prebuilt runtime. Its separate
`android-config.ron` leaves desktop manifests unchanged:

```ron
(
    application_id: "dev.nova.orbital_relay",
    app_name: "Orbital Relay",
    version_code: 1,
    version_name: "1.0",
    min_sdk: 24,
    target_sdk: 35,
)
```

```sh
cargo run --locked -p nova_export -- --target android my-game/project.ron my-game/android-config.ron my-game-android
```

With a saved project scene open, choose **File → Export Android Project**,
then enter the Android config path and a new output directory. The editor
uses the same background worker and temporary entry-scene override as desktop
export and logs results to the Console. It generates the Gradle project only;
it does not build an APK.

The Android application ID requires at least two ASCII segments that start
with letters and otherwise use letters, digits, or underscores. The version
code must be in 1–2,100,000,000, names must be non-blank, and
`24 <= min_sdk <= target_sdk` so the runtime can use Vulkan. Referenced
scripts must be readable UTF-8, legacy texture paths must use forward
slashes, and paths must match file name case. Export does not run scripts.
The equivalent Rust API is `nova_export::export_android` with an
`AndroidExportConfig`.

The generated Gradle project contains `src/main/AndroidManifest.xml`,
`src/main/assets/` with the validated content and Android `export.ron`, and
a standalone Cargo workspace with runtime sources and an Android NativeActivity
bootstrap. The runtime extracts the APK's project files into app-private
storage and uses filesystem asset
readers so scene, asset ID, and script lookups retain their desktop semantics.
The exporter itself does not link the runtime, Bevy, or the editor.
See the generated README for installing the SDK/NDK and building a debug
APK via Gradle and `cargo-ndk` (ARM64 device or x86_64 emulator).
APK assembly and execution on a device or emulator remain unverified.

## WebAssembly export

`nova_export --target wasm <project.ron> <output-directory>` (or
`nova_export::export_wasm`) validates every project scene and its referenced
assets and scripts before writing a relocatable web build. Like Android,
web export checks packaged paths for exact case and referenced scripts for UTF-8.
It does not need a Wasm toolchain at export time.

With a saved project scene open, choose **File → Export WebAssembly Bundle**
and specify a new output directory. The editor invokes the adjacent
`nova_export` binary on the same background worker path as Desktop and
Android exports, with results and errors shown in the Console.

The generated bundle contains `index.html`, a JS bootstrap, `build.sh`,
`export.ron`, a README, and the project content. The standalone Cargo workspace
under `build/` snapshots the same runtime sources used by the engine. Build
with `sh build.sh` to produce the browser JS/Wasm pair in `pkg/`.

On `wasm32-unknown-unknown` the runtime starts on the page's canvas instead
of parsing a native command line. The entry scene, its referenced `.rhai` and
`.vscript.ron` script sources, and an imported-asset ID table are compiled into
the module; Bevy fetches texture and audio payloads over HTTP. The web build
uses WebGL2, does not read a local filesystem, and uses the default keyboard
input map.

## Sprite animation

- The optional `sprite_animation` component is additive to scene v2.
  Omitted fields in v1 and v2 scenes load as no animation. Playback applies
  only to textured sprites and works with either sprite texture reference.
- `frames` describes the sheet as a `Grid(frame_size: (width, height),
  columns: ..., rows: ...)` of tightly packed cells, or as `Rects([...])`
  listing explicit `(origin: (x, y), size: (width, height))` regions.
  Coordinates are pixels from the texture's top-left corner. Grid indices
  are zero-based and row-major. Frame regions should fit inside the PNG;
  scene loading validates the referenced rectangles without decoding images.
- Each named clip has an ordered list of frame indices (`frames`), a
  positive integer `fps`, and a `looping` flag. Scene loading rejects
  empty clips, invalid frame references, and an undefined `initial_clip`.
  The runtime displays the initial clip's first frame on spawn and updates
  the Bevy sprite's source rectangle at the same 120 Hz fixed rate as
  physics. It advances from fixed-step elapsed time, preserves fractional
  progress across wraps, and holds the last frame of a non-looping clip.
  Clip selection is authored by `initial_clip`; no editor or scripting
  control is exposed yet.
- Run `cargo run --locked -p nova_runtime -- assets/scenes/animated.ron`
  for the [sprite animation sample](assets/scenes/animated.ron): the left
  sprite loops a grid clip, and the right sprite plays an explicit-rect
  clip once.

## 2D physics

NOVA uses a small in-house, translation-only solver rather than adding a
pinned Bevy 0.17 physics dependency. The current scope is static geometry and
simple moving bodies; it does not need a third-party engine's joints, rotation,
or plugin integration. The solver operates on an ordered slice independently
of ECS scheduling and uses Bevy's existing vector math. The runtime owns the
simulation; the core scene format only stores the initial authored data.

- Scene v2 has optional `rigid_body` and `collider` fields. Older scenes can
  omit them and still load. Use `Some(Static)` or
  `Some(Dynamic(velocity: (vx, vy)))`; omitting velocity starts the body
  at rest. A collider alone is static, while a dynamic body without a
  collider falls freely and does not interact with other bodies.
- `SceneEntity::is_trigger` is a default-false flag serialized alongside
  `collider`. This keeps the `Collider` enum API compatible with the editor's
  constructors and exhaustive shape matches. The flag could move into
  `Collider` later with a coordinated editor and scene-format migration.
  It has no effect without a collider. If either collider is a trigger,
  the solver detects overlaps but neither separates the pair nor applies a
  collision impulse.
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

## Contact events and combat

- Each fixed tick records the first overlap and normal found for each pair
  across the solver passes, including static-static pairs. It also checks
  trigger overlaps before the first pass so separation cannot mask them.
  Triggers still overlapping after separation use the final contact normal
  for knockback; otherwise they keep the normal from their first overlap.
  The runtime processes pairs in ascending body-index order (bodies are
  attached in breadth-first scene hierarchy order, preserving sibling order). Both scripts
  receive the other entity's scene name, lower body index first. Callbacks
  fire once on entry and re-arm after a tick without contact; no exit hook
  is emitted.
- Optional scene `health` (`current`, `max`, `invulnerable_secs`) and
  `damage` (`amount`, `knockback`) default to absent, including in v1
  scenes. Runtime health is initialized from the scene and is not written
  back to RON. Damage is attempted in both directions on each tick of either
  solid or trigger contact; health and damage can coexist. The first accepted
  hit starts the target's invulnerability (seconds rounded up to fixed ticks)
  and floors health at zero. Zero health does not despawn or disable the body.
- Accepted contact hits add a velocity change of magnitude `knockback` along
  the contact normal away from the attacker, only for dynamic targets.
  The runtime resolves all contact damage before dispatching the callbacks.
  Scripts read their own current/max health and apply self-damage through the
  same cooldown rules, without knockback.
- Run the [Combat Lab](assets/scenes/combat.ron) with
  `cargo run --locked -p nova_runtime -- --headless --ticks 4 assets/scenes/combat.ron`
  to see both hooks and a health reduction without a window.
