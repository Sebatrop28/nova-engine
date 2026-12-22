# Scenes and Assets

NOVA stores scenes as versioned [RON](https://github.com/ron-rs/ron) files (`nova_core::Scene`) and tracks imported textures and audio files with stable IDs in `.meta.ron` sidecars (`nova_assets::AssetRegistry`).

## v2 RON Scene Format

The current scene schema version is `2` (`nova_core::SCENE_VERSION`). Version `1` scenes still load automatically and are written as version `2` when saved.

A scene file contains four top-level fields:

```ron
(
    version: 2,
    name: "My Level",
    next_entity_id: 3,
    entities: [
        (
            id: 1,
            name: "Camera",
            parent: None,
            transform: (translation: (0.0, 0.0), rotation: 0.0, scale: (1.0, 1.0)),
            sprite: None,
            camera: Some((zoom: 1.0)),
        ),
        (
            id: 2,
            name: "Player",
            parent: None,
            transform: (translation: (0.0, 0.0), rotation: 0.0, scale: (1.0, 1.0)),
            sprite: Some((
                asset_id: Some("orbital-relay-patch"),
                asset_path: None,
                color: (1.0, 1.0, 1.0, 1.0),
                size: (128.0, 96.0),
            )),
            camera: None,
        ),
    ],
)
```

### Entity Hierarchy and Validation Rules

Every entry in `entities` is a `SceneEntity` with:

- `id`: Stable positive integer (`EntityId(u64)`). Must satisfy `1 <= id < next_entity_id`, and IDs must be unique within the scene.
- `name`: Display name (`String`).
- `parent`: `None` for a root entity, or `Some(parent_id)` for a child entity. Transforms compose from parent to child, and deleting an entity removes its entire subtree.
- `next_entity_id`: Monotonically increasing counter (`>= 1`) used when spawning new entities so deleted IDs are never reused.

Loading a scene validates all of the following and returns a `SceneError` on failure:

- Supported `version` (`1` or `2`).
- Valid, unique entity IDs below `next_entity_id`.
- Every `parent` references an existing entity and the hierarchy has no cycles.
- Component-specific invariants listed below.

## Authoring characters, stages, and atmosphere

Open these dockable panels from the editor's **View** menu. Keep the
**Viewport** visible to see scene edits as you make them.

- **Character Studio:** Choose **New Character**, name the template, and
  browse for a PNG. **Set Sprite PNG** imports or selects the image and
  displays its preview. Attach a scene-relative `.rhai` or `.vscript.ron`
  file, or create a script with **New Rhai script**. **Edit script** opens
  Rhai source in the studio or the graph in the Visual Script editor.
  Select the scene origin or a named spawn point and choose **Place
  Character**. Placed entities link to the template rather than copying it.
- **Stage / Scenario:** Create an empty stage or set a background PNG to
  create one from an image. Set the stage dimensions and add named spawn
  points using coordinates relative to the stage's center. Use **Fit Stage
  in View** to see the whole stage, or **Open Another Stage…** to open
  another scene file. Each scene stores one stage.
- **Environment & Workspace:** Pick an atmosphere preset, then optionally
  change the background, ambient tint, or light level. These settings are
  saved to the scene. The editor theme and dock layout are local preferences
  and do not affect the exported game.

Save the scene in its project or intended directory before adding local assets
or scripts so the saved scene can resolve their paths.

## Component Reference

`transform` is required on every entity. All other components are optional (`Option<T>`). Optional fields added in v2 (`rigid_body`, `collider`, `script`, `sprite_animation`, `audio_source`) default to `None` when omitted and are skipped during serialization when `None`.

### Transform2D (`transform`)

```ron
transform: (
    translation: (10.0, -5.0),
    rotation: 0.32,
    scale: (1.25, 1.25),
)
```

| Field | Type | Default | Notes |
| --- | --- | --- | --- |
| `translation` | `(f32, f32)` | `(0.0, 0.0)` | Local 2D position in world units. |
| `rotation` | `f32` | `0.0` | Counter-clockwise Z-axis rotation in radians. |
| `scale` | `(f32, f32)` | `(1.0, 1.0)` | Local X/Y scale multiplier. |

### Sprite (`sprite`)

```ron
sprite: Some((
    asset_id: Some("orbital-relay-patch"),
    asset_path: None,
    color: (1.0, 1.0, 1.0, 1.0),
    size: (430.0, 322.5),
))
```

| Field | Type | Notes |
| --- | --- | --- |
| `asset_id` | `Option<AssetId>` | Optional (omitted when `None`). Stable ID of an imported `Texture2d` asset resolved through the asset root (`--assets DIR`). Takes precedence over `asset_path`. |
| `asset_path` | `Option<String>` | Legacy texture path relative to the scene directory (must stay inside the scene directory; no `..` or absolute paths). If both `asset_id` and `asset_path` are `None`, renders a solid-color quad. |
| `color` | `(f32, f32, f32, f32)` | sRGBA tint / fill color (`0.0`–`1.0` per channel). |
| `size` | `(f32, f32)` | Rendered width and height in world units. |

### Camera2D (`camera`)

```ron
camera: Some((zoom: 1.0))
```

| Field | Type | Default | Notes |
| --- | --- | --- | --- |
| `zoom` | `f32` | `1.0` | Must be positive, finite, and have a finite reciprocal (`scale = 1.0 / zoom` in Bevy's orthographic projection). |

`nova_runtime` uses the first entity with a `Camera2D` component. If no entity has a camera, the runtime spawns a default 2D camera automatically.

### RigidBody (`rigid_body`)

```ron
// Static body
rigid_body: Some(Static)

// Dynamic body (velocity defaults to (0.0, 0.0) if omitted)
rigid_body: Some(Dynamic())
rigid_body: Some(Dynamic(velocity: (40.0, 0.0)))
```

| Variant | Fields | Notes |
| --- | --- | --- |
| `Static` | — | Immovable body. |
| `Dynamic` | `velocity: (f32, f32)` (default `(0.0, 0.0)`) | Velocity components must be finite. Simulated at a fixed `120 Hz` timestep with downward gravity (`-720.0` units/s²) and 6 solver passes per tick. |

### Collider (`collider`)

```ron
collider: Some(Box(size: (94.0, 52.0)))
collider: Some(Circle(radius: 24.0))
```

| Variant | Fields | Notes |
| --- | --- | --- |
| `Box` | `size: (f32, f32)` | Axis-aligned rectangle; width and height must be positive and finite. |
| `Circle` | `radius: f32` | Radius must be positive and finite. |

An entity with a `collider` and no `rigid_body` acts as a static collider (see the platforms in `assets/scenes/physics.ron`).

Set `is_trigger: true` on the entity to detect overlaps without separating
the colliders or applying collision impulses. The flag defaults to `false`
and has no effect without a collider.

```ron
collider: Some(Box(size: (20.0, 40.0))),
is_trigger: true,
damage: Some((amount: 3.0)),
```

`is_trigger` sits beside `collider` so the editor can continue using the
existing `Collider` shape enum unchanged. It could move into `Collider`
later with a coordinated editor and scene-format migration.

### Health and Damage (`health`, `damage`)

```ron
health: Some((current: 10.0, max: 10.0, invulnerable_secs: 0.25)),
damage: Some((amount: 3.0, knockback: 40.0)),
```

Both components are optional in v1 and v2 scenes. `max` must be positive,
`current` must be between zero and `max`, and all values must be finite.
`invulnerable_secs`, `amount`, and `knockback` must be nonnegative.
Omitting the cooldown or knockback sets it to zero.

A `damage` collider hits overlapping `health` entities, including through
triggers. An accepted hit reduces health to no less than zero and starts the
target's invulnerability. While contact continues, damage can apply again
after the cooldown expires. `knockback` is a speed change away from the
attacker for dynamic targets. Zero health does not remove the entity.
See [Scripting and Input](SCRIPTING_AND_INPUT.md#combat) for the callbacks and
health API, and `assets/scenes/combat.ron` for a runnable example.

### SpriteAnimation (`sprite_animation`)

Defines frame regions on a sprite sheet and named playback clips. Requires a textured `sprite` (`asset_id` or `asset_path`) on the same entity; advances deterministically on `FixedUpdate`.

Using a uniform `Grid`:

```ron
sprite_animation: Some((
    frames: Grid(frame_size: (64, 64), columns: 2, rows: 2),
    clips: {
        "pulse": (frames: [0, 1, 2, 3], fps: 8, looping: true),
    },
    initial_clip: "pulse",
))
```

Or explicit pixel `Rects` (measured from the image's top-left corner):

```ron
sprite_animation: Some((
    frames: Rects([
        (origin: (0, 0), size: (64, 64)),
        (origin: (64, 0), size: (64, 64)),
        (origin: (0, 64), size: (64, 64)),
        (origin: (64, 64), size: (64, 64)),
    ]),
    clips: {
        "power_up": (frames: [0, 1, 2, 3], fps: 2, looping: false),
    },
    initial_clip: "power_up",
))
```

Validation rules:

- `initial_clip` must name a key present in `clips`.
- Every clip name must be non-empty, `fps > 0`, and `frames` non-empty.
- Every frame index must resolve to a valid non-zero rectangle without integer overflow.

### AudioSource (`audio_source`)

```ron
audio_source: Some((
    asset_id: "nova-chime",
    volume: 0.65,
    looping: false,
    autoplay: true,
))
```

| Field | Type | Default | Notes |
| --- | --- | --- | --- |
| `asset_id` | `AssetId` | *(required)* | Stable ID of an imported `Audio` asset (WAV, Ogg Vorbis, MP3, or FLAC). |
| `volume` | `f32` | `1.0` | Linear volume in `0.0..=1.0`. |
| `looping` | `bool` | `false` | `true` loops continuously; `false` plays once. |
| `autoplay` | `bool` | `true` | Starts playback when the scene spawns in windowed mode. |

`nova_runtime` validates that every `audio_source` references an existing `Audio` asset even in `--headless` mode, while never opening an audio device headlessly.

### Script (`script`)

```ron
script: Some((path: "scripted.rhai"))
```

Attaches a Rhai script located at a relative `.rhai` path inside the scene directory. See [Scripting and Input](SCRIPTING_AND_INPUT.md) for the full scripting API and sandbox rules.

## Asset Sidecar Workflow (`nova_assets`)

Rather than referencing textures and audio by fragile file paths, NOVA assigns each imported asset a stable `AssetId` stored in a sibling `<file>.meta.ron` sidecar.

### Supported Formats

`nova_assets` checks both file extension and binary magic headers:

| Asset kind | Extensions | Header validation |
| --- | --- | --- |
| `Texture2d` | `.png` | Valid PNG signature + `IHDR` chunk (non-zero width/height, valid PNG color type). |
| `Audio` | `.wav`, `.ogg`, `.mp3`, `.flac` | `RIFF`/`WAVE` (WAV), `OggS` (Ogg), `fLaC` (FLAC), or `ID3` / MPEG frame sync (MP3). |

### Sidecar Schema

Each imported file has a companion `<filename>.meta.ron` with `schema_version: 1`.

Example texture sidecar (`assets/textures/orbital-relay.png.meta.ron`):

```ron
(
    schema_version: 1,
    id: "orbital-relay-patch",
    kind: Texture2d,
    metadata: Texture2d(
        width: 480,
        height: 360,
        bit_depth: 8,
        color_type: 6,
    ),
)
```

Example audio sidecar (`assets/audio/chime.wav.meta.ron`):

```ron
(
    schema_version: 1,
    id: "nova-chime",
    kind: Audio,
    metadata: Audio(format: Wav, byte_len: 11068),
)
```

### Importing and Moving Assets

The `nova_assets::AssetRegistry` Rust API manages sidecars and indexing:

- `AssetRegistry::import_dir(assets_root)`: Scans `assets_root` recursively, validates supported files, generates a unique `AssetId` (`asset-<32 hex chars>`) for any file without a sidecar, refreshes stale metadata, and writes sidecars atomically.
- `AssetRegistry::import_file(assets_root, relative_path)`: Imports or refreshes a single file relative to `assets_root`.
- `AssetRegistry::load_imported_dir(assets_root)`: Read-only index of already-imported assets (used by `nova_runtime`, `nova_editor`, and `nova_export`). Files without a `.meta.ron` sidecar are ignored.
- `registry.move_asset(assets_root, from_rel, to_rel)`: Moves both the asset file and its `.meta.ron` sidecar together, preserving the stable `AssetId` so existing scenes continue to resolve without edits.

Safety guarantees enforced by `nova_assets`:

- Duplicate `AssetId` values across different files fail with `AssetError::DuplicateId`.
- Symlinks, `..` traversal, backslashes, and colons in relative paths are rejected.
- Sidecars are written via a sibling temporary file with `sync_all` + atomic rename.

### How Asset Roots Are Resolved

- **`nova_runtime`**: Pass `--assets <DIR>` to point at the directory containing imported assets and `.meta.ron` sidecars (for example, `--assets assets` when running `assets/scenes/textured.ron` or `assets/scenes/audio.ron`). Without `--assets`, the runtime uses `assets` when running the bundled default scene, or the scene file's parent directory when a scene path is provided.
- **`nova_editor`**: When a scene is opened from `<project>/assets/scenes/<file>.ron`, the editor automatically treats `<project>/assets` as the asset root; otherwise it uses the scene's parent directory.
