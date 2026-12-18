# Exporting Games

`nova_export` packages a NOVA project and a prebuilt `nova_runtime` binary into a self-contained, editor-free desktop game bundle for the current host platform (**Linux** or **Windows**) and verifies the exported bundle headlessly before succeeding.

## Project Layout

`nova_export` expects a project directory containing a `project.ron` manifest and a `scenes/` directory, with optional `assets/` and `scripts/` directories:

```text
my-game/
├── project.ron
├── scenes/
│   ├── entry.ron
│   ├── entry.rhai          # relative Rhai scripts next to the scene
│   └── entry.vscript.ron   # relative visual script graphs next to the scene
├── assets/                 # optional; imported assets + .meta.ron sidecars
│   ├── textures/
│   │   ├── hero.png
│   │   └── hero.png.meta.ron
│   └── audio/
│       ├── chime.wav
│       └── chime.wav.meta.ron
└── scripts/                # optional shared scripts copied into the bundle
```

### `project.ron` Manifest

`project.ron` is a `ProjectManifest` RON file (`#[serde(deny_unknown_fields)]`):

```ron
(
    version: 1,
    name: "Orbital Relay Export",
    entry_scene: "scenes/entry.ron",
)
```

| Field | Rules |
| --- | --- |
| `version` | Must be `1`. |
| `name` | Non-blank display name. |
| `entry_scene` | Relative portable ASCII path under `scenes/` ending in `.ron` (not `.meta.ron` or `.vscript.ron`). No `..`, `\`, `:`, or leading `/`. |

## CLI Usage

```text
nova_export <project.ron> <nova_runtime[.exe]> <output-directory>
```

Pass `-h` or `--help` to print the usage line.

- Desktop export is for the **current host OS** (`linux` or `windows`) and takes a prebuilt runtime. For browser builds use `--target wasm` below.
- `<output-directory>` must **not** already exist, and cannot be placed inside the project's `scenes/`, `assets/`, or `scripts/` directories.

### Exporting on Linux

1. Build `nova_runtime` (use `--release` for distributable builds):

```sh
cargo build --locked --release -p nova_runtime
```

2. Run `nova_export`:

```sh
cargo run --locked -p nova_export -- \
  path/to/my-game/project.ron \
  target/release/nova_runtime \
  dist/my-game-linux
```

3. Launch the exported bundle (from any working directory, or after moving the folder):

```sh
./dist/my-game-linux/launch.sh
```

Extra arguments passed to `launch.sh` are forwarded to `nova_runtime` (for example, `./dist/my-game-linux/launch.sh --headless` or `--input-map custom.ron`).

### Exporting on Windows

1. Build `nova_runtime.exe`:

```powershell
cargo build --locked --release -p nova_runtime
```

2. Run `nova_export`:

```powershell
cargo run --locked -p nova_export -- `
  path\to\my-game\project.ron `
  target\release\nova_runtime.exe `
  dist\my-game-windows
```

3. Launch the exported bundle:

```powershell
.\dist\my-game-windows\launch.cmd
```

## Exported Bundle Layout

A successful export creates a relocatable directory:

```text
dist/my-game-linux/          # (or dist/my-game-windows/)
├── export.ron               # ExportManifest metadata
├── launch.sh                # executable (0755) on Linux; launch.cmd on Windows
├── nova_runtime             # copied binary (nova_runtime.exe on Windows)
├── scenes/                  # copied scenes and co-located scripts/legacy textures
├── assets/                  # copied assets and .meta.ron sidecars (created empty if absent)
└── scripts/                 # copied if present in the project
```

Example `export.ron`:

```ron
(
    version: 1,
    name: "Orbital Relay Export",
    platform: "linux",
    architecture: "x86_64",
    runtime: "nova_runtime",
    launcher: "launch.sh",
    entry_scene: "scenes/entry.ron",
    assets_dir: "assets",
)
```

## Validation and Verification

Before copying any files, `nova_export` validates:

1. `project.ron` syntax, schema version (`1`), non-blank name, and `entry_scene` path and existence.
2. Every directory tree under `scenes/`, `assets/`, and `scripts/` contains only regular files and directories (symlinks and special files are rejected).
3. `assets/` sidecars load cleanly via `AssetRegistry::load_imported_dir`.
4. Every `.ron` scene under `scenes/` (excluding `.meta.ron` sidecars and `.vscript.ron` visual scripts) loads via `nova_core::Scene::load`, and every referenced script file (`.rhai` or `.vscript.ron`), sprite `asset_id` (verified to exist and have kind `Texture2d`), audio `asset_id` (verified to exist and have kind `Audio`), and legacy sprite `asset_path` (relative to and inside the scene directory) exists. Referenced `.vscript.ron` graphs are additionally parsed via `VisualScriptGraph::from_ron` and compiled via `compile_rhai()`, rejecting malformed, invalid, or uncompilable graphs before packaging across desktop, Android, and WebAssembly targets.

After writing the bundle and launcher script, `nova_export` automatically runs a headless smoke check on the **copied** runtime binary:

```sh
./nova_runtime --headless --assets assets <entry_scene>
```

with `DISPLAY` and `WAYLAND_DISPLAY` cleared from the environment. If verification fails, `nova_export` removes the incomplete output directory and exits with a non-zero status.

## WebAssembly export

```sh
cargo run --locked -p nova_export -- --target wasm my-game/project.ron my-game-web
```

The web target validates the same project, scenes, scripts, textures, and audio
references. Packaged paths must match the actual filenames exactly (including
case), and referenced scripts must be readable UTF-8. The output directory
must not exist. No Rust Wasm target or binding generator is needed to export.

```text
my-game-web/
├── index.html, bootstrap.js   # browser launcher
├── build.sh, README.md        # build and serve instructions
├── build/                     # standalone Cargo workspace and runtime sources
├── export.ron                 # WasmExportManifest
├── scenes/
├── assets/
└── scripts/                   # if present in the project
```

Follow the generated README to install the pinned Rust target and matching
`wasm-bindgen-cli`, then run `sh build.sh` (use Git Bash or another POSIX shell
on Windows). The build writes JS bindings and the Wasm module to `pkg/`.
Serve the built bundle over HTTP, not `file://`, in a WebGL2-capable browser.
For example, run `python3 -m http.server 8000 --bind 127.0.0.1` from the
bundle root, then open <http://127.0.0.1:8000/>.

Click the canvas before using the default keyboard controls. Browsers may
require user interaction before playing audio. Web exports do not have a
native headless mode or custom CLI input map; a successful export alone
does not verify browser execution. Changes to the entry scene or its
referenced scripts require rebuilding.
