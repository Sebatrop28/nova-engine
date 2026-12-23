# Guía completa de NOVA

Aprende a crear, probar y exportar un juego con **NOVA Editor**. Esta guía usa los nombres de la interfaz en español. Las capturas proceden de `nova_editor` en Linux, con Xvfb y el backend Vulkan. NOVA está en fase alfa: consulta las [limitaciones](#12-limitaciones-actuales) antes de elegir plataformas o diseñar tu juego.

## Contenido

1. [Editor y proyectos](#1-editor-y-proyectos)
2. [Edición de escenas y recursos](#2-edición-de-escenas-y-recursos)
3. [Mapas 2D y cámara con desplazamiento](#3-mapas-2d-y-cámara-con-desplazamiento)
4. [Base de datos y juegos RPG](#4-base-de-datos-y-juegos-rpg)
5. [Personajes 2D, escenario y entorno](#5-personajes-2d-escenario-y-entorno)
6. [Estudio de animación](#6-estudio-de-animación)
7. [Script visual y Rhai](#7-script-visual-y-rhai)
8. [Mecánicas programables](#8-mecánicas-programables)
9. [Niveles y personajes 3D](#9-niveles-y-personajes-3d)
10. [Visualización horizontal y vertical](#10-visualización-horizontal-y-vertical)
11. [Exportación](#11-exportación)
12. [Limitaciones actuales](#12-limitaciones-actuales)

## 1. Editor y proyectos

1. Descarga y extrae el paquete para Windows o Linux desde [Releases](https://github.com/Sebatrop28/nova-engine/releases), o compila desde la raíz con `cargo build --workspace --locked`. Abre `nova_editor.exe` o `./nova_editor`. Si compilaste, encontrarás los ejecutables en `target/debug/`. Mantén `nova_runtime` y `nova_export` al lado del editor: se usan para reproducir y exportar.
2. En **Vista → Idioma**, elige English (EN), Español (ES), Português (PT), Français (FR), Deutsch (DE), 简体中文 (chino simplificado) o 日本語 (japonés). El editor recuerda tu elección. Esto no traduce el contenido del juego.
3. En **Archivo → Gestor de proyectos…**, crea un proyecto indicando nombre y carpeta de destino, o abre el `project.ron` de uno existente. También puedes volver a abrir uno de los proyectos recientes. Guarda tus cambios antes de cambiar de proyecto.
4. Usa **Examinar…** para abrir el selector nativo de archivos o carpetas. Si ya tienes la ruta, haz clic en el campo y pégala con **Ctrl+V**; esta opción también es útil si tu escritorio Linux no dispone de un selector compatible.
5. Arrastra las pestañas para reorganizar o separar paneles y sus divisores para cambiar su tamaño. **Vista** abre las herramientas especializadas y permite restablecer la distribución. El editor guarda la distribución al salir. En **Vista → Entorno y espacio de trabajo**, cambia el **Tema del editor** entre **Oscuro**, **Claro** y **Sistema**; no modifica tu juego.
6. Usa los modos **Mapa**, **Entidad** y **Evento** de la barra superior para volver al editor de mapas, la vista de escena o el grafo de script, respectivamente. Los controles de capa, pincel y cuadrícula están en esa misma barra.

![Espacio de trabajo de NOVA en español](images/manual/01-editor.png)

![Gestor de proyectos con Lantern Trail abierto y campos para crear o abrir un proyecto](images/manual/02-proyectos.png)

**Qué se guarda dónde.** `project.ron` indica la escena inicial, la raíz de recursos y los ajustes del proyecto, como las entradas y la visualización. Las escenas `.ron` guardan la jerarquía y los componentes; coloca los scripts en la carpeta de la escena o en una subcarpeta. Conserva los archivos `.meta.ron` junto a sus recursos: contienen los identificadores que usa el motor. Una escena suelta se abre desde **Archivo**, pero no sustituye un proyecto al configurar o empaquetar el juego.

Para añadir otra escena a un proyecto, usa **Archivo → Nuevo** y **Guardar como…**, y guárdala bajo `scenes/` dentro del proyecto. Para volver a una existente, usa **Archivo → Abrir…**. El asterisco indica que hay cambios sin guardar.

## 2. Edición de escenas y recursos

![Vista de escena, jerarquía, inspector, navegador de recursos y consola](images/manual/03-escena.png)

1. **Jerarquía:** crea una raíz o un hijo de la entidad seleccionada. Despliega o contrae ramas, cambia el padre desde la lista, renombra y confirma con **Aplicar** o **Intro**. Eliminar un padre elimina sus descendientes. La transformación de un hijo es relativa a su padre.
2. **Vista de escena:** haz clic en una entidad para seleccionarla. Desplaza la vista arrastrando con el botón central o derecho, o con **Espacio + botón izquierdo**. Usa la rueda para acercar y restablece la vista desde la barra. Arrastra la selección para cambiar su posición. Activa **Ajustar a la cuadrícula** si necesitas alinear objetos. La cuadrícula del editor no es el mapa de teselas.
3. **Inspector:** ajusta nombre, posición, rotación (radianes) y escala. Los cambios del borrador no se aplican hasta que pulsas **Aplicar**; usa **Revertir** para descartarlos. Activa únicamente los componentes que necesites:

   | Componente | Cómo usarlo |
   | --- | --- |
   | Sprite | Elige tamaño, color y opacidad; asigna el ID de una textura importada. La ruta relativa antigua se mantiene para escenas previas. |
   | Cámara 2D | Ajusta el zoom y, para seguimiento, el objetivo, la suavidad, la zona muerta y el límite del mapa. |
   | Cuerpo rígido y colisionador | Para suelo y paredes usa cuerpos estáticos; para objetos móviles, dinámicos. Dale al colisionador forma de caja o círculo. Activa el disparador si quieres detectar contacto sin bloquear el movimiento. |
   | Salud y daño | Configura vida actual y máxima y el tiempo de invulnerabilidad tras un golpe. Para un peligro de contacto, añade daño y, si lo necesitas, retroceso; pruébalo contra una entidad con salud. |
   | Audio | Asigna un recurso de audio, ajusta volumen y activa repetición o reproducción automática según el caso. |
   | Script, animación y mecánicas | Asigna un archivo de script, edita los clips del sprite o adjunta una mecánica con parámetros. Consulta las secciones 6 a 8. |

4. **Explorador de recursos:** usa **Importar archivo de recurso…** para copiar e indexar un PNG o audio compatible, o **Importar recursos** para indexar los archivos que ya están en la raíz. Selecciona una entidad y usa el botón del recurso para asignarlo al sprite o a la fuente de audio, o introduce el ID en el Inspector. **Actualizar** vuelve a leer el índice. Si mueves un recurso, mueve también su metadato. Consulta [formatos y resolución de rutas](SCENES_AND_ASSETS.md#asset-sidecar-workflow-nova_assets).
5. Usa **Edición → Deshacer** (**Ctrl+Z**) y **Rehacer** (**Ctrl+Y** o **Ctrl+Mayús+Z**). La escena conserva hasta 128 operaciones; el mapa y el grafo tienen historiales propios cuando sus paneles están enfocados. Las operaciones del sistema de archivos, como copiar un PNG, no se deshacen como un cambio de la escena.
6. **Consola:** filtra por nivel para localizar advertencias y errores, o limpia los registros antes de reproducir un problema. **Reproducir**, en la vista de escena, abre el juego en una ventana aparte. Para cambios sin guardar, el editor puede ejecutar una instantánea temporal. Pulsa **Detener** o cierra el juego para continuar editando. Guarda la escena antes de exportar.

## 3. Mapas 2D y cámara con desplazamiento

![Editor de mapas con capas, minimapa y encuadre de juego](images/manual/04-mapa.png)

1. Abre **Vista → Editor de mapas**. Elige un preajuste: **20 × 15**, **60 × 15**, **20 × 45**, **60 × 40** o **100 × 60** teselas. Para un tamaño mayor escribe el ancho y el alto: el máximo manual es **512 × 512**, no un preajuste. Reducir el tamaño deja fuera las celdas recortadas.
2. Selecciona una tesela de la paleta y pinta con el botón izquierdo. Usa lápiz para detalles, rectángulo para áreas, relleno para zonas conectadas y goma para borrar. Cambia de capa con su nombre; la casilla del lado controla su visibilidad:

   | Capa | Úsala para |
   | --- | --- |
   | Suelo | La superficie base del mapa. |
   | Decoración | Detalles visibles debajo de las entidades. |
   | Colisión | Marcar casillas bloqueadas, aunque no necesiten un dibujo visible. |
   | Superior | Elementos que pasan por delante de las entidades, como ramas o techos. |

3. Usa la rueda para acercar y arrastra con botón central, derecho o **Espacio + botón izquierdo** para desplazarte. Pulsa **Encuadrar mapa** para verlo entero. Haz clic o arrastra en el minimapa para saltar a otra zona sin pintar.
4. Abre **Cámara 2D** dentro del editor de mapas, activa **Mostrar encuadre de juego** y compara el rectángulo con el tamaño del mapa. Para un seguimiento tipo Undertale, activa **Seguir al jugador**, define las dimensiones de la ventana, la zona muerta y la suavidad, y limita la cámara a los bordes si no quieres mostrar el exterior. Sin objetivo explícito el modo de seguimiento del mapa busca una entidad llamada `Player`. Dale movimiento con un script y comprueba el efecto en **Reproducir**; el encuadre es una ayuda de edición, no la ejecución de la cámara.
5. Guarda la escena si el mapa está incrustado en ella. Si el mapa es externo, usa **Guardar mapa** en el panel; **Recargar mapa** recupera la copia del disco. Prueba las colisiones y las zonas de transición en el runtime.

## 4. Base de datos y juegos RPG

![Base de datos RPG de Lantern Trail y sus categorías](images/manual/05-rpg.png)

Abre **Vista → Base de datos RPG**. Elige una categoría y pulsa **+ Añadir**, o selecciona un registro para editarlo, duplicarlo o eliminarlo. Pulsa **Guardar base de datos** para escribir `database.ron` en el proyecto; **Recargar** vuelve a leer el archivo. Crea los registros que otros necesitan antes de referenciarlos. Los nombres ayudan a encontrarlos, pero los comandos RPG usan sus **ID**.

| Pestaña | Flujo de trabajo |
| --- | --- |
| Personajes (actores) | Añade un miembro del grupo, indica el ID de su clase y define estadísticas y nivel inicial. |
| Clases | Define el crecimiento de las estadísticas. Asigna después el ID de la clase al actor. |
| Habilidades | Especifica objetivo, coste en puntos de magia y fórmula. |
| Objetos | Define descripción y efecto: por ejemplo, curación o un objeto clave para un evento. |
| Enemigos | Define estadísticas y recompensas. Un enemigo individual no es un grupo de batalla. |
| Misiones | Escribe la descripción y las recompensas. La interfaz muestra y elimina los objetivos de interruptor existentes; para añadir objetivos edita `database.ron`. |
| Interruptores y variables | Crea estados de sí/no y valores numéricos con sus valores iniciales para puertas, contadores y misiones. |
| Diálogos | Crea nodos con interlocutor y texto. Asigna el nodo inicial y añade enlaces o elecciones; comprueba los destinos antes de guardar. |

1. Usa **Script visual** o Rhai para crear eventos: mostrar diálogos u opciones, cambiar interruptores y variables, dar o retirar objetos, curar al grupo o transferir a otra escena. Ejemplo: al entrar en un disparador, comprueba el interruptor de la misión antes de abrir un diálogo; actívalo cuando se entregue el objeto para no repetir la recompensa.
2. Para un combate por turnos, crea los enemigos en el panel y define el grupo `enemy_troops` en `database.ron` (el editor no tiene pestaña para grupos). Lanza el encuentro con **Iniciar batalla** o `start_battle("1")`, usando el ID real del grupo. Durante la batalla, la acción `action` ataca al primer enemigo vivo, `move_down` defiende y `move_up` intenta huir.
3. Para persistir el progreso, conecta los nodos de guardar y cargar a un número de ranura, o llama `save_game(0)` y `load_game(0)` desde eventos distintos. En el runtime nativo la ranura 0 se escribe en `saves/slot_0.ron`. Prueba que cargar recupera la ranura esperada. Guardar el proyecto en el editor no guarda una partida.
4. Prueba [Lantern Trail](../examples/lantern_trail/): abre su `project.ron` y pulsa **Reproducir**. Usa WASD o flechas, acércate a Alba para recibir el farol y sal por la puerta oriental. En las ruinas, cruza por el puente, recoge una chispa de cada orilla y enciende el faro. **E** o **Intro** cierra el diálogo. Para revisar cómo está hecho, abre ambas escenas y compara sus mapas, `database.ron` y los scripts del proyecto.

![Lantern Trail en ejecución con el diálogo de Alba](images/manual/06-lantern-trail.png)

## 5. Personajes 2D, escenario y entorno

### Estudio de personajes

1. Guarda primero la escena. En **Vista → Estudio de personajes**, crea y nombra una plantilla. Selecciona un PNG y aplícalo como sprite; comprueba la previsualización y el tamaño.
2. Asocia un `.rhai` o `.vscript.ron` mediante su ruta relativa a la escena, o crea un script Rhai nuevo. Abre **Editar script** para añadir funciones de comportamiento en Rhai o editar el grafo. Una función personalizada no se ejecuta por su nombre: llámala desde un evento como `on_update(dt)`.
3. Elige el origen de la escena o un punto de aparición y pulsa **Colocar personaje**. Las entidades colocadas conservan el vínculo a la plantilla. Usa el Inspector para editar componentes que pertenezcan solo a esa entidad.

![Estudio de personajes con plantilla y sprite 2D](images/manual/07-personajes.png)

### Escenario

1. En **Vista → Escenario**, crea un escenario vacío o selecciona un PNG como fondo. Ajusta sus dimensiones y encuádralo en la vista de escena.
2. Añade puntos de aparición con nombre y coordenadas respecto al centro del escenario; úsalos como destinos al colocar personajes. Cada escena contiene un escenario; usa **Abrir otro escenario…** para cargar otro archivo de escena.

![Escenario con fondo y punto de aparición](images/manual/08-escenario.png)

### Entorno y espacio de trabajo

1. En **Vista → Entorno y espacio de trabajo**, aplica un preajuste de atmósfera y ajusta el fondo, el tinte ambiental y la intensidad de luz. Compara el resultado en la vista de escena y guarda: estos valores son de la escena.
2. Cambia el tema o reorganiza los paneles sin afectar al juego: esos ajustes pertenecen al editor.

![Ajustes de atmósfera, iluminación y tema](images/manual/09-entorno.png)

## 6. Estudio de animación

![Estudio de animación y lienzo de dibujo por fotogramas](images/manual/10-animacion.png)

1. Abre **Vista → Estudio de animación**. Selecciona la entidad o plantilla de personaje que recibirá la animación. Guarda la escena para que las imágenes generadas tengan una ubicación en el proyecto.
2. **Dibujo en píxeles:** elige tamaño y color, dibuja con las herramientas del lienzo y añade o duplica fotogramas. Alterna entre ellos para dibujar cada pose; usa la previsualización antes de guardar el resultado en el objetivo.
3. **Importación:** selecciona uno o varios PNG individuales, una hoja PNG para dividirla según las columnas y filas indicadas, o un GIF para traer varios fotogramas. En una hoja comprueba que la cuadrícula coincide con el dibujo; una división incorrecta recorta mal los sprites.
4. **Clips:** agrupa los fotogramas por acción (por ejemplo, reposo, caminar y salto), ponlos en orden, ajusta la velocidad y activa bucle solo si debe repetirse. Elige un clip inicial y prueba las animaciones sobre el objetivo.
5. **Disparadores:** añade una condición, por ejemplo una acción del mapa de entradas, el inicio de la escena o la entrada en un disparador. Selecciona el clip de destino, un clip de retorno si procede y su prioridad cuando coincidan varias condiciones. Guarda y prueba pulsaciones, contactos y retorno al reposo en el juego.

![Clips y disparadores de una animación asignada](images/manual/11-clips.png)

## 7. Script visual y Rhai

![Grafo de script visual con nodos, conexiones y vista de Rhai](images/manual/12-script-visual.png)

1. Abre **Vista → Script visual**. Crea o abre un grafo `.vscript.ron`. En **Añadir nodo**, coloca un evento de inicio y un nodo de registro. Arrastra sus cabeceras para ordenarlos y desplaza el lienzo con el botón central.
2. Haz clic en el puerto de salida y después en una entrada del mismo tipo. El flujo es blanco, los números azules y los booleanos naranjas. Quita una conexión con clic derecho. Selecciona el nodo, escribe el mensaje y aplica. Comprueba la validación y la vista de Rhai antes de guardar.
3. Guarda el grafo junto a la escena. En una entidad activa **Script**, introduce la ruta relativa y aplica. El runtime compila el grafo directamente al iniciarse. También puedes **exportar el Rhai compilado** y asignar ese archivo en su lugar; si eliges ese método, exporta de nuevo cada vez que cambies el grafo.
4. Usa la paleta para consultar acciones de entrada, condiciones, aritmética, transformaciones, animación o audio, aplicar daño y reaccionar a contactos. Los cuerpos y colisionadores se configuran en la escena; el grafo o Rhai decide cómo responder a ellos. Para progreso RPG, usa la categoría RPG y los ID de la base de datos.
5. Para escribir el comportamiento a mano, guarda un archivo `.rhai`, asígnalo de la misma manera y prueba en **Reproducir**. Ejemplo mínimo, con una acción del mapa de entradas:

   ```rhai
   fn on_start() {
       log_info("Jugador listo");
   }

   fn on_update(dt) {
       if is_action_pressed("move_right") {
           let p = get_position();
           set_position(p[0] + 80.0 * dt, p[1]);
       }
   }
   ```

Los nombres de acción son independientes de las teclas. Configura `input_map` en el proyecto (o usa `--input-map` para una prueba nativa) y revisa la [referencia de eventos, APIs y límites de Rhai](SCRIPTING_AND_INPUT.md#host-api-reference). Por ejemplo, usa el sonido del componente de audio de la entidad y los eventos de contacto para un interruptor, en lugar de consultar manualmente todas las entidades cada fotograma.

## 8. Mecánicas programables

![Editor de mecánicas con plantilla Rhai, parámetros y validación](images/manual/13-mecanicas.png)

1. Abre **Vista → Mecánicas**. Guarda la definición en la **Escena** si solo se usa allí, o en el **Proyecto** para reutilizarla en sus escenas. Dale un ID único.
2. Elige el ámbito **Personaje / Jugador**, **PNJ / IA** o **Escena / Mundo**. Parte de una plantilla de impulso, patrulla, persecución, guardia, regla global, clima o evento del mundo. Estas plantillas son puntos de partida de Rhai, no sistemas de juego completos. Puedes escribir código en línea o referenciar un archivo.
3. Añade parámetros con nombre y valor inicial. Usa tipo decimal para distancias o tiempo, entero para contadores, booleano para un modo sí/no y texto para nombres. Conserva los nombres que espera el script y corrige los errores que muestra la validación en vivo antes de guardar la definición.
4. En **Asignaciones**, adjunta una mecánica de **Mundo** a la escena. Para **Personaje** o **NPC**, selecciona una entidad y abre **Mecánicas** en el Inspector. Cambia solo los valores que deban ser distintos en esa asignación y aplica el borrador. Pulsa **Reproducir** para verificar el comportamiento: una validación correcta no garantiza el resultado en el juego.

## 9. Niveles y personajes 3D

![Nivel 3D con terreno, iluminación y objetos en la vista previa](images/manual/14-nivel-3d.png)

1. En **Vista → Niveles 3D**, crea el nivel de la escena. NOVA conserva las entidades 2D cuando cambias el nivel 3D. Ajusta dimensiones, elevación, cuadrícula y material del terreno. Pulsa **Aplicar** para confirmar los cambios del nivel y guarda la escena.
2. En **Cielo e iluminación**, cambia el cielo, la luz ambiental, los ajustes del sol y la niebla. Arrastra para orbitar, arrastra con el botón derecho para desplazar la vista y usa la rueda para acercar. La sección **Cámara 3D** controla el encuadre del juego, no la órbita del editor.
3. Añade un objeto primitivo y ajusta posición, rotación y escala. En los materiales PBR, ajusta color base, rugosidad y metalizado según la superficie. Para usar un modelo, importa `.glb`, `.gltf` u `.obj`; mantén disponibles los archivos asociados que referencie el modelo. Elige `.glb` o `.gltf` para personajes con clips.
4. En **Biblioteca de personajes 3D**, crea una plantilla nueva o guarda un personaje colocado como plantilla. Edita modelo, transformación, rol (**Jugador** o **NPC**) y parámetros de movimiento; luego coloca una instancia en el nivel. Prueba el jugador y los NPC en el runtime, no solo en el visor.
5. En las animaciones del personaje, asigna uno de los siete preajustes: reposo, caminar, correr, saltar, atacar, interactuar y saludar. Para un clip propio, importa un GLB/glTF animado, selecciona el clip y asígnalo a una acción; comprueba que sea compatible con el modelo. La animación de interacción del jugador responde a la entrada correspondiente: no implica por sí sola detección de objetos ni una conversación.

![Biblioteca de personajes 3D y preajustes de animación](images/manual/15-biblioteca-3d.png)

## 10. Visualización horizontal y vertical

1. Abre **Vista → Visualización**. Elige un marco de escritorio, teléfono o tableta y alterna entre **Horizontal** y **Vertical**. La pestaña encuadra la escena activa 2D o 3D.
2. Activa las guías de **área segura** y comprueba si el contenido cae cerca de los bordes o los recortes. Las guías son de previsualización; no recolocan elementos ni emulan un teléfono.
3. Con un proyecto abierto, aplica la configuración al proyecto para guardar orientación y resolución en `project.ron`. Confirma el tamaño al reproducir y vuelve a exportar para incluir el cambio. Un marco móvil tampoco añade controles táctiles.

![Visualización horizontal de escritorio con guías de área segura](images/manual/16-horizontal.png)

![Visualización horizontal en marco de celular](images/manual/19-horizontal-movil.png)

![Visualización vertical en marco de teléfono](images/manual/17-vertical.png)

## 11. Exportación

1. Guarda las escenas y los recursos. Abre el proyecto que vas a distribuir y selecciona la escena que debe iniciar el juego: el exportador del editor usa la escena abierta, aunque difiera de la predeterminada en `project.ron`. En **Vista de escena → Exportar**, selecciona el destino y una carpeta de salida **que aún no exista**; puedes elegir su carpeta padre con el selector.
2. Corrige los errores del exportador antes de distribuir nada. Comprueba referencias a texturas y audio, rutas relativas de scripts y la coincidencia exacta de nombres. Generar un paquete no equivale a haberlo ejecutado en ese destino.

![Menú de exportación con los destinos escritorio, Android y WebAssembly](images/manual/18-exportar.png)

| Destino | Qué hacer tras exportar |
| --- | --- |
| **Windows** | Desde Windows elige **Exportar paquete de escritorio**. Conserva la carpeta completa y ejecuta `launch.cmd` en Windows. El empaquetador usa el runtime de la plataforma anfitriona; no convierte un binario Linux en uno Windows. |
| **Linux** | Desde Linux elige **Exportar paquete de escritorio**. Ejecuta `./launch.sh` desde la carpeta exportada. El exportador también ejecuta una prueba sin ventana con el runtime incluido; prueba aparte la versión con ventana y sonido. |
| **WebAssembly** | Elige **Exportar paquete WebAssembly**. Sigue el README generado para instalar el destino Rust y la versión compatible de `wasm-bindgen-cli`. Ejecuta `sh build.sh`, sirve la carpeta por HTTP (por ejemplo, `python3 -m http.server 8000 --bind 127.0.0.1`) y abre `http://127.0.0.1:8000/` en un navegador con WebGL2. Haz clic en el lienzo antes de probar el teclado. No abras `index.html` con `file://`. |
| **Android** | Elige **Exportar proyecto de Android** y selecciona un archivo de configuración RON con el identificador, el nombre y las versiones. El resultado es un proyecto Gradle, no un APK. Sigue su README para instalar JDK, SDK/NDK, Gradle, destinos Rust y `cargo-ndk`; ejecuta `gradle assembleDebug` y prueba el APK en el destino real. |

Para automatizar el empaquetado, consulta [la referencia del exportador por CLI](EXPORTING.md). Para Android hay un [archivo de configuración de ejemplo](../examples/lantern_trail/android-config.ron). Antes de publicar, prueba la escena inicial, controles, cambios de mapa, sonido, guardado y orientación en cada destino que ofrezcas.

## 12. Limitaciones actuales

- **WebAssembly:** el runtime web no admite guardado/carga RPG en ranuras ni cambios de mapa; por eso no se puede completar Lantern Trail en el navegador. Una exportación web correcta no comprueba que el juego funcione en un navegador.
- **Android:** generar el proyecto Gradle no certifica que el APK se compile, se instale o funcione en un dispositivo físico. Los ejemplos con teclado necesitan controles adecuados al dispositivo.
- **3D:** las capturas muestran el editor bajo Xvfb y Vulkan de software; no verifican el renderizado, el rendimiento ni la compatibilidad en una GPU física.
- **OBJ:** sirve para geometría estática, no para importar esqueletos ni clips animados. Para clips personalizados usa GLB/glTF.
- **Interacción 3D:** el disparo de la animación de interacción del jugador depende de la entrada. No es un sistema automático de proximidad o interacción con NPC u objetos.

Consulta el [informe de pruebas](../TEST_REPORT.md) para distinguir lo comprobado de lo pendiente en cada plataforma.
