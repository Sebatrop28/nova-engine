# NOVA Engine

NOVA is a 2D game engine and visual editor in Rust (Bevy, egui, Rhai).
This bootstrap is an editor shell, not a playable engine.

## Run on Linux

Use Rustup and an X11 session with a working graphics driver. On Ubuntu:

```sh
sudo apt-get install libx11-dev libxi-dev libxcursor-dev libxrandr-dev \
  libxkbcommon-dev libxkbcommon-x11-0 libgl1-mesa-dri libvulkan1
cargo run --locked -p nova_editor
```

Rustup uses the pinned toolchain from `rust-toolchain.toml`. To run the
standalone runtime on Ubuntu, install `libasound2-dev` and `pkg-config`
before building it, then use `cargo run --locked -p nova_runtime`.
Append `-- --headless` to run one update with no window or audio device.

See the [Roadmap](ROADMAP.md), [Architecture](ARCHITECTURE.md),
[Task Board](TASK_BOARD.md), and [Test Report](TEST_REPORT.md).
