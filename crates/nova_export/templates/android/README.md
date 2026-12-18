# Build the NOVA Android APK

This directory contains the NOVA project content and Rust runtime sources.
It does not depend on the original game directory, a NOVA checkout, or the
editor. Android tooling and the first build's registry downloads are not
included.

1. Install JDK 17, Gradle 8.11.1, the Android SDK (platform `android-{compile_sdk}`
   and build-tools 35.0.0), and an Android NDK (r28 or newer). Set
   `ANDROID_HOME` to the SDK and `ANDROID_NDK_HOME` to the installed NDK.
2. Install rustup and put Cargo on your PATH. From this directory run:

   ```sh
   rustup target add aarch64-linux-android x86_64-linux-android
   cargo install cargo-ndk --version 4.1.2 --locked
   gradle assembleDebug
   ```

   Gradle calls `cargo ndk` to build the Android libraries and packages them
   and `src/main/assets` into the debug APK under `build/outputs/apk/debug/`.
   Run the same commands in PowerShell on Windows.
3. Install that APK on an ARM64 device or x86_64 emulator using
   `adb install -r <path-to-debug-apk>`. For distribution, configure your
   own release signing instead of using the debug APK.

The native activity extracts its packaged NOVA content into app-private
storage, then opens the exported entry scene. A device with graphics support
compatible with the Bevy runtime is required. The current runtime uses keyboard
actions; Android touch controls are not generated.
