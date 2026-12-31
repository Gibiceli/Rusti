# Controles y Guía de Uso de Rusti Native (`v0.4.10`)

Guía actualizada del editor visual nativo (`rusti-editor`), el motor en tiempo de ejecución (`rusti-player`) y el exportador standalone para **Windows** y **Linux**.

---

## 1. Atajos globales del Editor y Player

| Atajo / Botón | Acción |
| --- | --- |
| **`Ctrl+S`** | Guardar cambios del proyecto (`Guardar *` cuando hay cambios sin guardar; en sesión temporal abre `Guardar como...`). |
| **`Ctrl+Shift+S`** | `Guardar como...` en una carpeta nueva (actualiza la ruta guardada sin tocar la anterior). |
| **`Ctrl+Z`** | Deshacer en el contexto activo (`Script`, `Sprite`, `Dibujo`, `Hitbox`, `Escena`, `Tilemap` o `Inspector`, hasta 80 pasos independientes). |
| **`Ctrl+Y`** / **`Ctrl+Shift+Z`** | Rehacer en el contexto activo. |
| **`Ctrl+D`** / **`Supr` (`Delete`)** | En un `Script`: duplicar o eliminar el bloque/pila seleccionada. |
| **`Ctrl+K`** | Enfocar el buscador superior de objetos, carpetas y nodos/scripts (`Enter` abre, `Esc` limpia). |
| **`F5`** | Lanzar **`Play Externo`** en `Rusti Player` (usa el binario hermano `rusti-player` / `rusti-player.exe` al instante y lo compila en segundo plano si falta). |
| **`Tab`** / **`Ctrl+Espacio`** | En un `Script` (sin foco en texto): abrir **Quick Add** con vistas previas reales de bloques (`↑`/`↓`, `Enter`, `Esc`). |
| **`F11`** (en Player) | Alternar pantalla completa (`Fullscreen`) sin bloquear la lectura de `f11` en bloques. |
| **`F3`** (en Player) | Mostrar u ocultar el panel flotante minimalista (solo activo si `debugMode == true` o `engine_set_debug_keys(true)`). |
| **`H`** (en Player) | Activar/desactivar el overlay de hitboxes 1:1 (solo activo si `debugMode == true` o `engine_set_debug_keys(true)`). |
| **`R`** / **`1`–`4`** (en Player) | Reiniciar o cambiar FPS `30/60/120/Libre` (solo activos cuando `debugMode == true` en `project.rusti.json`). |
| **Cerrar Player** | Botón `X` del sistema o `Alt+F4` (`Esc` ya **no** cierra el juego; queda libre para menús de pausa). |
| **`Panel izq.`** | Mostrar u ocultar el panel lateral izquierdo (`Objetos` / `Escenas` + `Sonidos` / `Fuentes`). |
| **`Vista previa`** / **`Escena`** | Mostrar u ocultar el panel derecho global (`StageViewport` + Inspector), **oculto por defecto** para maximizar el área de trabajo. |

> Mientras un campo de texto o el buscador `Ctrl+K` tiene foco, los atajos globales quedan protegidos para editar texto con normalidad.

---

## 2. Lienzo de Bloques Visuales (`rusti-blocks`)

- **Reporteros, booleanos y slotting permisivo:** arrastra óvalos o hexágonos anclando el encaje a su **borde izquierdo** (priorizando el slot más interno; si ya estaba ocupado expulsa el bloque anterior). Los booleanos encajan en slots ovalados (`true → 1`, `false → 0`) y los reporteros/variables encajan dentro de desplegables (`¿tecla (var) presionada?`, `¿tocando (objetivo)?`, etc.).
- **Selector de teclas con captura física (`KEY_OPTION`):** abre el desplegable de tecla (nombres canónicos en inglés: `any`, `space`, `up`, `down`, `left`, `right`, `a`–`z`, `0`–`9`, `enter`, `shift`, `ctrl`, `alt`, `tab`, `escape`, `backspace`, `F1`–`F12`; los alias en español siguen funcionando) y pulsa una tecla física mientras está abierto para asignarla al instante.
- **Variables (globales y locales):** desde la categoría `Variables`, usa `+ Crear variable` (global en `Stage` o local al objeto), arrastra sus píldoras al lienzo o a cualquier slot y renómbralas/bórralas con clic derecho.
- **Colores en `Mis Bloques`:** al crear o editar un bloque propio en `Mis Bloques`, puedes elegir su color (`#RRGGBB` o paleta rápida) y guardarlo en `fields["COLOR"]` tanto en la definición como en sus llamadas.
- **Selector visual de color en slots:** los inputs de color (por ejemplo en `operator_merge_color`) muestran una pastilla real de color; al pulsarla se abre un selector HSV 2D opaco con paleta de 16 colores y campo `#RRGGBB` editable en un paso atómico de Undo/Redo.
- **Desplegables buscables:** listas dinámicas con campo `Buscar...` conectadas a objetos reales, categorías/animaciones `.rml`, zonas sensor, sonidos, escenas y fuentes del proyecto.
- **Ordenar bloques:** clic derecho en el fondo vacío del lienzo → **`Ordenar bloques`** para reorganizar pilas manualmente (nunca auto-ordena al cargar).
- **Comentarios `//` (notas visuales, `v0.4.9a`):** clic derecho sobre un bloque → **`Añadir comentario (//)`** (o **`Ir al comentario`** / **`Eliminar comentario`** si ya tiene uno vinculado con línea conectora Bézier); clic derecho en el fondo vacío → **`Añadir nota (//)`** para una nota flotante libre. Incluye cabecera arrastrable en 5 colores rápidos (Ámbar/Azul/Verde/Rosa/Gris), plegar/desplegar (`−`/`+`), edición multilínea, esquina inferior derecha redimensionable, seguimiento automático al mover el bloque padre e integración con `dirty` y `Ctrl+Z`/`Ctrl+Y`.
- **Escritura por teclado (`sensing_text_input_*`, `v0.4.9b`):** soporta texto UTF-8 real (tildes/ñ), pegado **`Ctrl+V`**, `Backspace`/`Ctrl+Backspace`, `Enter` (1 frame) y `Esc`. Bloquea por defecto las teclas de juego (`w`/`a`/`s`/`d`, `space`, flechas, etc.) mientras mantiene siempre operativas `F1`–`F12` (incl. `F3` perfilador y `F11` pantalla completa), `Escape`, `Enter`, `Tab` y atajos con `Ctrl`/`Alt`; activable/desactivable con `bloquear teclas de juego al escribir [sí/no]`.
- **Catálogo de Extensiones (`+`):** pulsa el botón **`+`** junto a las categorías para activar/desactivar módulos (`pen_canvas`, `sys_files` con 11 bloques incl. audio externo, `debug_engine`, `loading_screen`, `json_data` con 8 bloques y `atlas_xml` con 9 bloques) en `project.rusti.json["extensions"]`.
- **Zoom, pan, plegado e inspección en vivo:**
  - **Rueda del ratón:** zoom al cursor (`45%`–`220%`).
  - **Pan:** botón central, **`Espacio + arrastrar`** (sin foco en texto) o arrastrar en el fondo vacío. Usa caché de layout y *viewport culling*.
  - **Plegado (*Collapse*):** pulsa el triángulo vectorial junto al encabezado de un bloque `Hat`/`C` (o clic derecho → `Plegar`).
  - **Globo de inspección:** clic simple (sin arrastrar) sobre un reportero o booleano para ver su valor evaluado en vivo durante ~3 segundos.
  - **Drag-to-Slot desde el árbol:** arrastra un objeto desde el panel izquierdo sobre un slot de objetivo compatible para asignarlo sin moverlo de carpeta.

---

## 3. Árbol de Objetos, Carpetas y Nodos

- `Stage` permanece fijo arriba; los objetos se agrupan en carpetas anidadas por rutas `/` (`foldersOrder` y `objectsOrder`).
- Arrastra **objetos** entre carpetas o para reordenar; arrastra **carpetas** al centro de otra para anidarlas o a sus bordes para reordenarlas.
- Los objetos nuevos nacen vacíos y usan `+ Nodo` / clic derecho para añadir **`Script`** (múltiples `scripts/*.blocks.json`), **`Sprite`** (único nodo `.rml` por objeto), **`Hitbox`** (para objetos invisibles/legacy) o **`Sonido`**.

---

## 4. Sprite Studio (`.rml`) — 4 Vistas

Al seleccionar el nodo **`Sprite`** de un objeto se abre el Sprite Studio sobre `objects/<Nombre>/sprite.rml` y `frames/`:

1. **`Principal` (Vista previa):** reproducción Delta Time de categorías/animaciones, selector de zoom y navegación rápida.
2. **`Editar`:** gestión de categorías (`fps`, modo `Loop`/`Once`/`PingPong`, renombrado inline y confirmación modal al eliminar), tira de frames (`frames/`), pivote unificado y override de renderizado (`Auto` / `Pixel` / `Suave`).
3. **`Hitbox`:** edición visual de la hitbox principal (`Ninguna`, `Rectángulo`, `Círculo`, con opción `Sensor / Trigger` y `Mostrar en debug`) y **zonas sensor** nombradas (incluyendo **duplicar zona**).
   - **Zoom:** rueda o `[-]`/`[+]`/`Encajar` (**`10%`–`3200%`**).
   - **Imán (`S`) y Rejilla (`G`):** arrastra interior (imán a ejes, `Alt` libre) o asas de borde/radio.
   - **Ajuste rápido:** presets (**Pies**, **Cuerpo**, etc.), **`Ajustar a píxeles visibles`** (alpha-fit), **`Aplicar a todas las categorías`** y **flechas del teclado** (`1 px`, `Shift` = `4 px`, `Alt` = `0.5 px`).
   - La hitbox y las zonas sensor se escalan y voltean 1:1 junto al sprite desde el pivote.
4. **`Dibujar` (Editor de Imagen integrado):**
   - **Modo Píxeles (PNG):** Lápiz, Goma, Línea, Rectángulo, Bote de relleno, Gotero, paleta de 16 colores, `Espejo X`, opacidad RGBA *straight* (Source-Over), grosor exacto desde `1 px`, rejilla automática ≥ `400%` y redimensionado (`1..=1024 px`).
   - **Modo Vectorial (SVG):** Seleccionar, Rectángulo, Elipse, Línea, Trazo libre, asas de escala, propiedades de estilo y capas.
   - **Zoom `10%`–`1600%`**, Undo/Redo local aislado (`Ctrl+Z`/`Ctrl+Y`), auto-guardado en sesión `work_dir` con botón **`Revertir`** y **`Abrir fuera`** (abre el archivo en tu app externa del SO con `cmd /C start` / `open` / `xdg-open` y recarga automáticamente al detectar cambios de `mtime`).
5. **Herramientas Atlas / XML / RML (`v0.4.9d`, en `Editar` y `Ajustes`):**
   - **`Unir en 1 imagen (Atlas)`:** empaqueta los frames actuales en `frames/atlas_packed.png` (shelf packing, padding 2 px, `<= 4096×4096`) usando `rect x y w h` dentro de `sprite.rml` (1 Draw Call, reversible con `Ctrl+Z`).
   - **`Importar XML...`:** carga un `.xml` Sparrow + su 1 sola imagen `.png` como categorías `.rml` con `rect`/`trim`/`rotated`.
   - **`Importar .rml...`:** importa un `sprite.rml` externo copiando únicamente las imágenes referenciadas a `frames/`.
   - **`Exportar XML...`:** exporta opcionalmente `<nombre>.png` + `<nombre>.xml` en formato Sparrow estándar.

---

## 5. Escenas (`Rooms` hasta `32768×32768 px`) y Editor de Tilemap

Abre la pestaña **`Escenas`** del panel izquierdo para editar `rooms/*.room.json` con 4 capas por `depth` (`Background`, `Tilemap`, `Assets`, `Instances`):

### Escenas (`Rooms`)
- **Tamaño máximo:** hasta **`32768 × 32768 px`** (zoom mínimo `0.02`), con marco guía punteado de cámara (`Cámara W×H`) y checkbox **`Limitar cámara a escena`** en el Inspector.
- **Atajos:**
  - **`V`**: Seleccionar / mover.
  - **`B`**: Colocar (con buscador y filtro de carpeta en la paleta).
  - **`E`**: Borrar.
  - **`G`**: Mostrar/ocultar rejilla.
  - **`S`**: Imán a la rejilla.
  - **`F`** o **`0`**: Encajar vista.
- **Pintado rápido:** mantén **`Shift + arrastrar`** con **`B`** o **`E`** para colocar o borrar en ráfaga (1 paso atómico de Undo).
- **Bloqueo de superposición:** por defecto evita apilar dos objetos en la misma celda/posición (`Ocupado`); activa **`Superponer`** si quieres permitir apilado.
- **Pan y zoom:** botón central o `Espacio + arrastrar`; rueda del ratón para zoom al cursor.

### Editor de Tilemap (integrado al seleccionar una capa `Tilemap`)
- **Atajos:** **`B`** Brocha · **`E`** Goma · **`F`** Relleno iterativo · **`U`** Rectángulo · **`I`** Gotero · **`H`** Voltear X (`Flip X`) · **`V`** Voltear Y (`Flip Y`) · **`R`** Rotar 90° · **`G`** Rejilla.
- **Clic derecho:** borra directamente el tile bajo el cursor.
- **Paleta:** escala `1x`/`2x`/`3x`, selección multi-tile y marca/overlay rojo para tiles **sólidos** (`solidTiles`).

---

## 6. Sonidos, Fuentes y Configuración de Proyecto

- **Sonidos** (panel inferior izq. → pestaña **`Sonidos`**): importa `.wav`, `.ogg` o `.mp3` (conversión `.mp3 → .wav` en Rust puro y opción `ffmpeg → .ogg`), vista previa asíncrona con forma de onda, controles de volumen/pitch/loop y bloques globales de volumen master (`sound_set_master_volume`, `sound_get_master_volume`, `sound_set_muted`, `sound_is_muted`).
- **Teclas `=` / `+` / `-` en `Sensores` (`v0.4.10b`):** disponibles como entrada normal (`equal`, `plus`, `minus`) con captura directa al presionar en el selector de teclas (compatible con layouts ES/US y `Shift + =`); `rusti-player` no modifica el volumen por su cuenta.
- **Shaders e iluminación (`v0.4.10c`–`v0.4.10f`):** modos de mezcla `multiply` y `screen` en `looks_set_blend_mode`, más 3 extensiones activables desde **`+`**: **`sprite_fx`** (12 bloques por sprite: `AdjustColor`, `RimLight/DropShadow` con `uFrameBounds` para atlas, `Outline`, `HSV`, `Grayscale`, `Mosaic`, `Wiggle`, `Mask`, GLSL custom), **`screen_fx`** (15 bloques Post-FX en FBO: color, grayscale, blur, viñeta, mosaic, aberración cromática, tint, lluvia refractiva FNF de 3 capas `screenfx_set_rain_ex`, máscara `uMask` `screenfx_set_rain_mask`, pantalla mojada/humedad `screenfx_set_wet_lens` y wipe) y **`lighting_2d`** (7 bloques: luz ambiental, luces puntuales y conos en pase `Multiply` sin oscurecer `Draw GUI`).
- **Fuentes (`.ttf`/`.otf`)** (pestaña **`Fuentes`**): importador modal con horneado proporcional (ASCII + español), tamaño, suavizado y vista previa en vivo, disponible automáticamente en `looks_set_font`.
- **Modal `Proyecto`:** edita resolución lógica (`stageWidth × stageHeight`, presets Horizontal `1280×720 (HD 16:9)`, `1920×1080 (Full HD)`, `1366×768`, `960×540`, `640×360`, `640×480` / Vertical / Cuadrado / Personalizada), **FPS objetivo** (`0` = ilimitado o `10..=240`), **VSync**, **`renderScale`** (`25%`–`100%`), modo **`Pixel Perfect (Nítido)` vs `Suavizado / Antialiasing`** (+ fuerza de AA), arranque en **pantalla completa**, **`Modo Debug en Player`** (`debugMode`, panel flotante `F3` + controles compactos `H`/`R`/`FPS`/`VSync`) y estado de extensiones.
- **Player 100% pantalla de juego (`v0.4.10`):** sin barra superior ni inferior ni márgenes internos (`Frame::none()`), ventana inicial ajustada al aspecto de la escena y zoom de capa GUI con `camera_set_gui_zoom` / `camera_get_gui_zoom`.

---

## 7. Sync MCP por archivo y Exportador standalone

- **Sync MCP por archivo:** el editor vigila la carpeta `saved_path` por archivo individual. Cuando `rusti-mcp` modifica archivos sin conflicto con tus borradores locales, los recarga automáticamente; si hay conflicto (por ejemplo sobre una escena en `dirty_rooms` o script editado), muestra una **barra de conflicto** superior y marca `*` en el título sin sobrescribir tu trabajo.
- **Exportador standalone cruzado por plantillas (`Exportar` en la barra superior, `v0.4.7m`):**
  - Selector de plataforma destino: **`Windows (.exe)`**, **`Linux (x64)`** y **`HTML5 / WASM (próximamente)`** (preselecciona tu SO actual).
  - Muestra el estado en vivo de la plantilla (**Lista** con ruta y versión / advertencia si `version.txt` difiere, o **Falta plantilla**) y botón **`Importar plantilla...`** para instalar `rusti-player.exe` o `rusti-player` en `export_templates/<target>/` validando cabecera binaria (`MZ` / `\x7FELF`) sin ejecutar nunca binarios de otro SO.
  - Si falta la plantilla del SO externo, deshabilita **`Exportar juego`** con un aviso claro.
  - Permite elegir nombre, carpeta de destino (excluyendo `exports/`, `.git/`, `target/`, `node_modules/`, `projects/` y `export_templates/`), perfil local (`Release` / `Debug`), **`Forzar recompilación del motor`** (solo para SO actual) y empaquetado opcional (`<Nombre>_windows.zip` / `<Nombre>_linux.zip`, o `.tar.gz` si falta `zip` en Linux).
    - En **Windows (`WindowsX64`)**: genera `<Nombre>.exe` + `game/`.
    - En **Linux (`LinuxX64`)**: genera `<Nombre>` (sin `.exe`, con permisos **`0o755`** en Unix) + `game/`; cuando se exporta desde Windows agrega `INSTRUCCIONES_LINUX.txt`.
  - Al ejecutar el binario exportado sin argumentos CLI, detecta automáticamente `./game/project.rusti.json` y arranca en modo limpio (usa **`F3`** para métricas y **`H`** para hitboxes).
