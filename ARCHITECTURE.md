# NOVA architecture

NOVA uses a Rust 2021 Cargo workspace. Arrows point from a crate to its
direct dependencies.

```text
nova_editor    -> nova_core, Bevy, bevy_egui, egui, egui_dock, Serde, RON,
                  tracing, tracing-subscriber
nova_runtime   -> nova_core, Bevy
nova_core      -> Serde, RON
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
  on `nova_editor`, `bevy_egui`, or `egui`. Its `--headless` flag drives one
  update without window or renderer plugins for smoke checks. Build it
  independently with `cargo build -p nova_runtime --locked`.
- **Core:** owns platform-independent project, scene, and entity data and
  RON conversion. The schema is provisional; do not introduce incompatible
  persisted formats without versioning and a documented migration strategy.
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

Dock layout is a user preference, not project data. The editor reads a
versioned RON layout at startup and writes it on normal exit. On Linux the
file is `$XDG_CONFIG_HOME/nova-editor/layout.ron`, or
`~/.config/nova-editor/layout.ron` if no absolute XDG config path is set.
Missing or unreadable layouts fall back to defaults; **View → Reset Layout**
restores the defaults without changing project data.
