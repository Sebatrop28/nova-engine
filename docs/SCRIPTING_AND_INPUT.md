# Scripting and Input

NOVA uses an embedded, sandboxed [Rhai](https://rhai.rs/) runtime (`nova_scripting`) for per-entity gameplay scripts, paired with an action-based keyboard input system (`nova_core::InputMap` and `nova_core::InputState`).

## Visual Script Editor

1. Open **View → Visual Script** in NOVA Editor. Use **New**, **Open…**,
   **Save**, and **Save As…** for `.vscript.ron` graphs. Saved graphs keep
   node positions and can be reopened even with unfinished connections.
2. Use **Add Node** to insert events, input queries, numbers, arithmetic,
   comparisons, branches, transforms, and logs. Drag a node header to move
   it. Click a header to select the node, edit its parameters and click
   **Apply**, or click **Remove Node**. Middle-drag on the canvas to pan.
3. Click an output port, then an input of the same type: white for flow,
   blue for numbers, orange for booleans. Right-click a wire to remove
   that connection, or right-click a port to disconnect all its wires.
   Use the graph's **Undo** and **Redo** buttons independently of scene edits.
4. Check validation feedback and the read-only **Rhai Preview**. For a quick
   first graph, connect `OnStart.out` to `Log.in`, then apply a log message.
   Click **Export Compiled .rhai** when the graph compiles. Save the generated
   script next to the scene or in a subdirectory of the scene directory.
5. Select an entity and add **Script** in the Inspector. Enter the exported
   file's scene-relative path (for example, `compiled.rhai`) and apply the
   Inspector edit. Launch **Play** in the Scene Viewport. Re-export after
   graph changes: Play runs the exported Rhai, not the `.vscript.ron` file.

## Attaching a Script to an Entity

Add a `script` component to an entity in your scene `.ron` file:

```ron
(
    id: 3,
    name: "Player",
    parent: None,
    transform: (translation: (0.0, 0.0), rotation: 0.0, scale: (1.0, 1.0)),
    sprite: Some((asset_path: None, color: (0.29, 0.89, 0.90, 1.0), size: (42.0, 22.0))),
    camera: None,
    script: Some((path: "playable.rhai")),
)
```

Script paths are resolved relative to the scene file's directory and must satisfy `Script::is_valid_path`:

- Relative forward-slash path ending in `.rhai` or `.vscript.ron` (non-empty file stem).
- No empty segments, `.` or `..` segments, `\`, `:`, or NUL bytes.
- Must refer to a regular file and cannot traverse symbolic links.

## Visual Scripts (`.vscript.ron`)

Entities can attach a versioned RON visual script graph (`VisualScriptGraph`) directly via `Script.path`:

```ron
script: Some((path: "visual_scripted.vscript.ron")),
```

At startup (on desktop, Android, and WebAssembly), `nova_runtime` parses the `.vscript.ron` file with `VisualScriptGraph::from_ron`, validates and compiles it to Rhai via `compile_rhai()`, and executes the generated script inside `ScriptInstance` under the same sandbox limits and error isolation as handwritten `.rhai` scripts.

Run the checked-in visual script sample headlessly or windowed:

```sh
cargo run --locked -p nova_runtime -- --headless --ticks 3 assets/scenes/visual_scripted.ron
cargo run --locked -p nova_runtime -- assets/scenes/visual_scripted.ron
```

## Sandbox Limits

Every scripted entity runs in its own isolated `ScriptInstance` with strict resource budgets enforced by `nova_scripting`:

| Limit | Value |
| --- | --- |
| Max source file size | `64 KiB` (`65,536` bytes, UTF-8) |
| Max operations per evaluation / hook call | `10,000` |
| Max call stack depth | `32` |
| Max expression depth (global / function) | `32` / `32` |
| Max variables in scope | `128` |
| Max functions | `64` |
| Max string length | `4,096` bytes |
| Max array length | `256` elements |
| Max buffered log entries per hook call | `256` (excess entries are dropped until drained) |
| Max persistent numeric state | `32` keys per script instance, `64` bytes per key |

**Enabled Rhai packages**: `ArithmeticPackage`, `BasicArrayPackage`, `BasicIteratorPackage`, `BasicMathPackage`, `BasicStringPackage`, `LogicPackage`.

**Disabled features**: `import`, `export`, `eval`, `Fn`, module resolution (`DummyModuleResolver`), and AST optimization (`OptimizationLevel::None`). Scripts have no filesystem, network, or OS access.

## Script Lifecycle

1. **Load & top-level initialization**: When the scene spawns, `nova_runtime` compiles each `.rhai` file (or parses and compiles each `.vscript.ron` graph via `compile_rhai()`) and executes its top-level statements once. Top-level `let` variables persist in the script's scope across frames; top-level `const` bindings are exposed inside functions via the `global::` module (for example, `global::SPEED`).
2. **`fn on_start()`** *(optional, 0 parameters)*: Called once during Bevy `Startup` right after the scene spawns.
3. **`fn on_update(dt)`** *(optional, 1 parameter)*: Called every `Update` frame with `dt` as the elapsed frame time in seconds (`f64`), alongside a read-only snapshot of the current frame's input actions.
4. **`fn on_collision(other_name)` / `fn on_trigger(other_name)`** *(optional, 1 parameter each)*: Called for both entities on the first fixed tick of a contact, with the other entity's scene name as a string. If either collider is a trigger, only `on_trigger` runs; otherwise only `on_collision` runs. The callback can fire again after a tick with no contact. Contact damage for the tick is applied before either callback.

### Error Isolation

Script errors never panic `nova_runtime`. If a script fails during load or a lifecycle hook (including syntax errors, operation limit exhaustion, or setting a non-finite `NaN`/`inf` transform value), the runtime logs a structured error naming the script path, entity ID, entity name, and phase, and marks that entity's script as failed so the rest of the scene continues running.

## Host API Reference

All host functions operate on the script's own entity.

### Persistent Numeric State

Use `get_state(key)` and `set_state(key, value)` to pass data between hooks
of the same script instance. For example, `set_state("cargo", get_state("cargo") + 1.0)`
increments a counter. Missing keys return `0.0`. Writes require a finite
float and a nonempty key within the limits above; invalid writes raise a
script error. No other entity can access these values.

### Transform 2D

| Function | Signature / Return | Description |
| --- | --- | --- |
| `get_position()` | `Array` `[x, y]` (`f64`) | Returns the entity's current local 2D translation. |
| `set_position(x, y)` | `x: f64, y: f64` | Sets the entity's local 2D translation. |
| `get_rotation()` | `f64` | Returns the entity's local Z rotation in radians. |
| `set_rotation(radians)` | `radians: f64` | Sets the entity's local Z rotation in radians. |
| `get_scale()` | `Array` `[sx, sy]` (`f64`) | Returns the entity's local X/Y scale. |
| `set_scale(x, y)` | `x: f64, y: f64` | Sets the entity's local X/Y scale. |

### Combat

| Function | Signature / Return | Description |
| --- | --- | --- |
| `get_health()` | `f64` | Current health, or `0.0` without a Health component. |
| `get_max_health()` | `f64` | Maximum health, or `0.0` without a Health component. |
| `apply_damage(amount)` | Accepts an integer or float; returns `bool` | Damages this entity, not the entity named by the callback. Returns `true` only if health decreased. Nonpositive or nonfinite amounts, invulnerability, missing health, and zero remaining health prevent damage. Accepted damage starts the same cooldown as contact damage but imparts no knockback. |

Run `cargo run --locked -p nova_runtime -- --headless --ticks 4 assets/scenes/combat.ron`
to see `combat.rhai` log the hazard trigger, floor collision, and health
falling from 10 to 7.

### Logging

Buffered log entries are flushed to Bevy's logger (`info!`, `warn!`, `error!`) after each hook call, tagged with `[script <entity name> (<script path>)]`:

- `log_info(message)`
- `log_warn(message)`
- `log_error(message)`

### Input Actions

Available during `on_update(dt)` (outside `on_update`, queries return `false` or `0.0`):

| Function | Signature / Return | Description |
| --- | --- | --- |
| `is_action_pressed(action)` | `bool` | `true` while any key bound to `action` is held down. |
| `is_action_just_pressed(action)` | `bool` | `true` only on the frame `action` transitions from not held to held. Holding a second alternate key bound to the same action does not fire a second edge. |
| `get_axis(negative, positive)` | `f64` | Returns `-1.0` if only `negative` is pressed, `1.0` if only `positive` is pressed, or `0.0` if neither or both are pressed. |

## Example Script

From `assets/scenes/playable.rhai`:

```rhai
const SPEED = 160.0;

fn on_update(dt) {
    let p = get_position();
    let x = p[0] + get_axis("move_left", "move_right") * global::SPEED * dt;
    let y = p[1] + get_axis("move_down", "move_up") * global::SPEED * dt;
    set_position(max(-315.0, min(x, 315.0)), max(-185.0, min(y, 185.0)));

    if is_action_pressed("jump") {
        set_scale(1.4, 1.4);
    } else {
        set_scale(1.0, 1.0);
    }
    if is_action_just_pressed("action") {
        set_rotation(get_rotation() + 1.5707963267948966);
    }
}
```

Run it with:

```sh
cargo run --locked -p nova_runtime -- assets/scenes/playable.ron
```

## Input Actions and `--input-map` Customization

### Default Bindings

When `--input-map` is omitted, `nova_runtime` uses `InputMap::default()`:

| Action | Bound keys |
| --- | --- |
| `move_left` | `ArrowLeft`, `KeyA` |
| `move_right` | `ArrowRight`, `KeyD` |
| `move_up` | `ArrowUp`, `KeyW` |
| `move_down` | `ArrowDown`, `KeyS` |
| `jump` | `Space` |
| `action` | `KeyE`, `Enter` |

### Supported `InputKey` Values

`ArrowDown`, `ArrowLeft`, `ArrowRight`, `ArrowUp`, `Space`, `Enter`, and `KeyA` through `KeyZ`.

### Customizing with `--input-map`

Create a RON file defining `bindings` as a map from action names to lists of `InputKey` variants:

```ron
(
    bindings: {
        "move_left": [KeyJ, ArrowLeft],
        "move_right": [KeyL, ArrowRight],
        "move_up": [KeyI, ArrowUp],
        "move_down": [KeyK, ArrowDown],
        "jump": [Space],
        "action": [KeyF, Enter],
    },
)
```

Pass the file to `nova_runtime`:

```sh
cargo run --locked -p nova_runtime -- --input-map custom_input.ron assets/scenes/playable.ron
```

> **Note**: Passing `--input-map` **replaces** the default bindings entirely (it does not merge with `InputMap::default()`). Unknown fields and unknown key names are rejected at startup.
