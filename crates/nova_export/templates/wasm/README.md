# Build the NOVA web game

This directory contains the project content and the runtime sources. It does not
need the original game directory, a NOVA checkout, or the editor. The web build
requires Rust, a matching wasm-bindgen CLI, and registry access on the first build.

1. Install Rust through rustup, then run from this directory:

   ```sh
   rustup target add --toolchain 1.100.0 wasm32-unknown-unknown
   cargo install wasm-bindgen-cli --version 0.2.130 --locked
   sh build.sh
   ```

   Use a POSIX shell such as Git Bash on Windows. The script builds for
   `wasm32-unknown-unknown` and writes the JavaScript and Wasm to `pkg/`.
2. Serve the bundle over HTTP (not `file://`), for example with
   `python3 -m http.server 8000 --bind 127.0.0.1`. Open
   <http://127.0.0.1:8000/> in a WebGL2-capable browser. Click the canvas
   before using keyboard controls. The browser may require interaction before
   audio playback.

To publish, serve `index.html`, `bootstrap.js`, `pkg/`, `scenes/`, and
`assets/` together, with `application/wasm` for `.wasm` files. The build-time
sources need not be published. The export builds the entry scene and its
referenced scripts into the Wasm module; rebuild after changing those files.
The browser version uses the default input map and has no native CLI or
filesystem watch support.
