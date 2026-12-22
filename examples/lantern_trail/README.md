# Lantern Trail · La senda del farol

## Español

Un mini-RPG 2D en dos mapas. Acércate a Alba en la **Aldea del Valle** para
recibir el farol y cruza la puerta al este. En las **Ruinas del Faro**,
cruza el río por el puente, recoge una chispa de cada orilla y enciende el
faro.

- **Abrir en NOVA:** elige **Archivo → Abrir proyecto**, indica
  `examples/lantern_trail/project.ron` y pulsa **Reproducir** en la vista de escena.
- **Controles:** WASD o flechas para moverte; acércate a los personajes y
  objetos para interactuar con ellos. **E** o **Intro** cierra el diálogo.
  Reinicia la partida para volver a empezar.
- **Exportar:** en la vista de escena, usa **Exportar → Exportar paquete de
  escritorio** para tu sistema (Linux o Windows). Abre `launch.sh` en Linux o
  `launch.cmd` en Windows. Los comandos equivalentes están más abajo.
- **Android:** también se puede generar un proyecto Gradle usando
  `android-config.ron`; sigue su README para compilar el APK. Este ejemplo
  requiere teclado y no tiene controles táctiles. No se verificó en un
  dispositivo. **WebAssembly:** el motor genera un paquete web, pero su
  runtime no admite el cambio de mapa, así que no se puede terminar allí.

## English

A two-map 2D RPG. In **Aldea del Valle**, approach Alba to get the lantern,
then go through the east gate. In **Ruinas del Faro**, cross the river at
the bridge, collect one spark from each bank, and light the beacon.

- **Open in NOVA:** choose **File → Open Project**, enter
  `examples/lantern_trail/project.ron`, and click **Play** in the scene viewport.
- **Controls:** WASD or arrow keys to move; walk up to characters and objects
  to interact. **E** or **Enter** dismisses dialogue. Relaunch to play again.
- **Export:** in the scene viewport, use **Export → Export Desktop Bundle**
  on Linux or Windows. Run `launch.sh` on Linux or `launch.cmd` on Windows.
- **Android:** NOVA generates a Gradle project, not a ready-to-install APK.
  See the generated README for build instructions. The game requires a
  keyboard; it has no touch controls and was not tested on a device.
  **WebAssembly:** NOVA generates a web bundle, but its browser runtime does
  not support map transfers, so this game cannot be completed in the browser.

## Terminal · CLI

From the repository root / Desde la raíz del repositorio:

```sh
cargo run --locked -p nova_runtime -- --project examples/lantern_trail
cargo run --locked -p nova_runtime -- --project examples/lantern_trail --headless --ticks 840 --input-replay examples/lantern_trail/replays/lantern.ron
```

Export to a new directory / Exporta a una carpeta nueva:

```sh
cargo build --locked -p nova_runtime
cargo run --locked -p nova_export -- examples/lantern_trail/project.ron target/debug/nova_runtime target/lantern-trail-desktop
cargo run --locked -p nova_export -- --target android examples/lantern_trail/project.ron examples/lantern_trail/android-config.ron target/lantern-trail-android
```

On Windows use `target/debug/nova_runtime.exe` / En Windows, usa
`target/debug/nova_runtime.exe`. See also / Consulta también:
[NOVA export documentation](../../docs/EXPORTING.md).
