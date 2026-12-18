# NOVA test report

Local bootstrap verification on 2026-12-18: Ubuntu 22.04.5 LTS, x86-64,
Rust 1.100.0. Hosted CI runs on Linux and Windows; consult the pull request
checks for the result on each platform.

| Local check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0; built editor, runtime, and libraries. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 5 passed, 0 failed: RON round-trip and invalid input, headless runtime update, and Rhai execution and operation limit. |
| `env -u DISPLAY -u WAYLAND_DISPLAY cargo run --locked -p nova_runtime -- --headless` | Exit 0 without a display. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

## Automated smoke checks

- **Linux and Windows:** Launch the built runtime with `--headless` and
  display environment variables removed, and require a clean exit.
- **Linux:** Launch the built editor under Xvfb and Openbox, wait for its
  window to appear, send a window close request, and require a clean exit.
  This checks the application lifecycle, not the visual layout or File menu.

To reproduce from the workspace root on Linux with the CI dependencies
installed:

```sh
cargo build --workspace --locked
xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py
```

On Windows, after the workspace build, run `python .github/smoke_test.py`
for the runtime-only check.

Local rerun on Ubuntu 22.04.5 LTS with Rust 1.100.0: formatting, build, and
Clippy passed; all five workspace tests passed. Both Linux smoke launches
exited with code 0; the editor used Mesa llvmpipe.

## Manual Linux editor smoke check

Launched the editor on X11 using Mesa llvmpipe through Vulkan. Visually
verified the window title, menu bar, hierarchy, inspector, console, and
viewport; File → Quit closed the window and exited with code 0.

![NOVA Editor running on Linux](docs/evidence/linux-editor.png)

The runtime desktop window and the editor on other operating systems are not
covered. The editor does not yet implement asset import, scene editing,
gameplay, or exports.
