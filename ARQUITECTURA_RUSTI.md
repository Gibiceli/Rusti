# Arquitectura de Rusti — Documentación Técnica Completa

Este documento resume **todo lo que se ha creado, modificado y migrado a Rust** en el proyecto **Rusti** hasta la fecha, cómo se conectan el editor, el shell nativo de escritorio, el motor de ejecución en Rust (OpenGL GPU) y el servidor MCP, y por qué ciertas partes siguen temporalmente en JavaScript mientras se migran paso a paso.

---

## 1. Filosofía del Proyecto y Por Qué el Editor Sigue en JavaScript

El objetivo de **Rusti** es construir un motor de juegos y apps 2D rápido, limpio, con **Delta Time**, **GPU real**, **hitboxes opcionales**, **formato de carpetas legible** y **MCP nativo**, tomando **PenguinMod** como molde inicial.

### ¿Por qué el editor visual todavía corre en JavaScript (React + Blockly)?
Reescribir desde cero un editor de bloques tipo Scratch/Blockly + editor vectorial/bitmap + UI completa en Rust toma meses antes de tener algo usable. Por eso se adoptó una **migración gradual por capas**:

```
┌──────────────────────────────────────────────────────────────────────┐
│  1. SHELL DE ESCRITORIO — 100% RUST (crates/rusti-desktop)          │
│     Ventana Win32 nativa (tao) + WebView2 (wry) + Servidor HTTP     │
│     local + E/S de carpetas .rusti + MD5/Base64 + Selector Win32    │
│     (Cero Electron, cero Node.js en tiempo de ejecución)            │
├──────────────────────────────────────────────────────────────────────┤
│  2. INTERFAZ DEL EDITOR — Molde PenguinMod (React + Blockly + VM)   │
│     F:\Rusti-mod\penguinmod-gui (compilado estáticamente con Webpack)│
│     Sirve como editor visual de bloques, sprites y escenario de     │
│     referencia mientras las piezas se van reemplazando por Rust.    │
├──────────────────────────────────────────────────────────────────────┤
│  3. MOTOR DE JUEGO NATIVO — 100% RUST + GPU (crates/rusti-player)   │
│     Al pulsar "▶ Play Rust" (F5), se abre una ventana nativa aparte │
│     (estilo GameMaker / Godot) con renderizado OpenGL (glow),       │
│     Delta Time real, hitboxes y cámara ejecutándose en Rust.        │
├──────────────────────────────────────────────────────────────────────┤
│  4. SERVIDOR MCP NATIVO — 100% RUST (crates/rusti-mcp)              │
│     Permite que una IA lea, cree, busque, valide y simule proyectos │
│     .rusti directamente en disco, con sincronización en vivo en el  │
│     editor.                                                         │
└──────────────────────────────────────────────────────────────────────┘
```

### Separación limpia en disco (`C:` vs `F:`)
Para proteger el espacio libre del disco `C:`, todos los artefactos pesados, cachés y el código del mod viven en `F:`:
- **Workspace Rust:** `C:\Users\Usuario\Rusti` (compilación redirigida a `F:\Rusti-target` en `.cargo/config.toml`).
- **Mod del Editor:** `F:\Rusti-mod\penguinmod-gui` (enlazado por junction en `C:\Users\Usuario\Rusti\rusti-mod`).
- **PenguinMod Vanilla intacto:** `F:\PenguinMod-vanilla\penguinmod.github.io` (enlazado en `C:\Users\Usuario\Rusti\penguinmod-vanilla`, nunca modificado).
- **Herramientas y datos temporales:** `F:\Tools\` (`node`, `pnpm-store`, `rust-dlltool`, `rusti-webview2-data`, `tmp`).

---

## 2. Formato Limpio de Proyectos `.rusti`

En lugar de los `.sb3` / `.pmp` (archivos `.zip` con un único `project.json` gigante y archivos nombrados con hashes MD5 aleatorios), Rusti guarda cada proyecto como una **carpeta limpia y legible** ideal para Git y para el MCP:

```text
mi_proyecto/
├── project.rusti.json              # Manifiesto: nombre, settings (Delta Time / targetFps), objectsOrder, extensions
├── tilemaps/                       # Reservado para el futuro editor de Tilemaps estilo GameMaker
└── objects/
    ├── Stage/
    │   ├── object.json             # Variables globales, broadcasts, fondos (costumes[])
    │   ├── blocks.json             # Bloques del escenario
    │   └── costumes/backdrop1.svg
    └── Dango/
        ├── object.json             # Propiedades (x, y, size, direction), folder, tags, hitbox
        ├── blocks.json             # Bloques del objeto (esquema Scratch 3.0 / Blockly)
        ├── costumes/dango.svg      # Nombre real del archivo, sin hashes MD5
        └── sounds/
```

---

## 3. Crates de Rust (Motor, Shell Nativo y MCP)

### 3.1. `crates/rusti-desktop` — Shell de Escritorio Nativo (Reemplazo de Electron)
Sustituyó por completo a Electron (`F:\Tools\pm-desktop`) para ejecutar Rusti con ~20 MB de RAM para el shell y sin `node.exe` ni `electron.exe`.

| Archivo | Responsabilidad |
|---|---|
| `crates/rusti-desktop/src/main.rs` | Crea la ventana Win32 maximizada (`tao`), inicializa `WebView2` (`wry`) guardando caché en `F:\Tools\rusti-webview2-data`, soporta `--project <carpeta>` y `--windowed`, registra un hook de pánicos en `F:\Tools\tmp\rusti-desktop.log` e inyecta `window.rustiDesktop` en el WebView. Al cerrarse, cierra también cualquier `rusti-player.exe` hijo. |
| `crates/rusti-desktop/src/server.rs` | Servidor HTTP local en `127.0.0.1:0` (usando solo `std::net::TcpListener`, sin dependencias HTTP externas) que sirve `F:\Rusti-mod\penguinmod-gui\build` y expone la API protegida por token `X-Rusti-Token` en `/__rusti_api/*`: `info`, `initial-project`, `project-signature`, `pick-folder` (diálogo nativo Win32 vía `rfd`), `save-project-folder`, `load-project-folder`, `search-project`, `validate-project` y `launch-rust-player`. |
| `crates/rusti-desktop/src/fs_project.rs` | Implementación 100% Rust de lectura/escritura de carpetas `.rusti`, **Base64 puro**, **MD5 RFC 1321 puro** (para compatibilidad de `assetId` con Scratch VM), sanitizado de nombres reservados de Windows, búsqueda, validación y firma rápida `project_folder_signature` para la recarga en vivo. |
| `crates/rusti-desktop/build.rs` | Búsqueda de `WebView2Loader.dll` (x64) para el target `x86_64-pc-windows-gnu` (copiada junto a `F:\Rusti-target\debug\rusti-desktop.exe`). |

### 3.2. `crates/rusti-player` — Motor de Juego 2D Nativo en Rust (OpenGL GPU)
Es la ventana nativa independiente que se abre al pulsar **`▶ Play Rust`** (`F5`), pensada como el runner nativo tipo GameMaker / Godot.

- **Backend gráfico:** OpenGL GPU mediante `eframe::Renderer::Glow` (`glow` / `egui_glow`), elegido porque `wgpu` fallaba con el driver gráfico de este equipo (`Device(Lost)`).
- **Ventana maximizada por defecto** (`--windowed` opcional).
- **Dual (binario + librería headless):** con `default-features = false` se compila sin GUI para que `rusti-mcp` pueda ejecutar simulaciones reales (`simulate_steps`).

| Archivo | Responsabilidad |
|---|---|
| `crates/rusti-player/src/project.rs` | Cargador de carpetas `.rusti` (`project.rusti.json`, `objects/*`, `tilemaps/*`), parseando propiedades, variables, disfraces, bloques e hitboxes opcionales. |
| `crates/rusti-player/src/physics.rs` | Física 2D exacta sincronizada con el editor: `get_hitbox_world` (`None` si `shape == "none"`), intersecciones `box`, `circle`, `capsule`, `pixel_perfect`, rebote en bordes por hitbox (`bounce_off_edge`) y consultas de tilemap $O(1)$. |
| `crates/rusti-player/src/vm.rs` | Intérprete nativo de bloques Scratch/PenguinMod + extensiones Rusti con hilos cooperativos por frame (`event_whenflagclicked`, `event_whenbroadcastreceived`, `control_forever`, `control_repeat`, `control_repeat_until`, `control_if`/`if_else`, `control_wait`, `control_stop`, `motion_*`, `looks_*`, `data_*`, `sensing_*`, `operator_*`, **`pmCamera_*`**, **`rustiTime_*`** y `rustiTilemap_*`). Incluye Delta Time real acotado a `[0.0001, 0.1] s`. |
| `crates/rusti-player/src/costume.rs` | Carga PNG/JPEG vía `image` y **rasterizador SVG propio en Rust puro** con supersampling 2× (soporta `<path>` con curvas Bézier, `<circle>`, `<ellipse>`, `<rect>`, `<g transform="translate(...)">` y `viewBox`) para subir disfraces vectoriales como texturas GPU OpenGL. |
| `crates/rusti-player/src/renderer.rs` | Renderizador GPU OpenGL: quads texturizados con rotación, escala y pivote transformados por Cámara; overlay de hitboxes en rojo translúcido (`0.30`); barra superior lofi con **FPS en vivo**, **`dt` en ms**, selector de FPS objetivo (`30 / 60 / 120 / Libre` o teclas `1-4`), toggle de **Hitboxes (`H`)** y **Reiniciar (`R`)**; barra inferior con variables globales del `Stage`, posición de cámara y jugador. |
| `crates/rusti-player/src/main.rs` | CLI (`rusti-player.exe <carpeta> [--fps N] [--show-hitboxes] [--windowed]`) y arranque de `eframe::run_native` con `Renderer::Glow` maximizado. |

### 3.3. `crates/rusti-mcp` — Servidor MCP Nativo en Rust
Servidor JSON-RPC 2.0 sobre `stdin`/`stdout` que detecta automáticamente proyectos `.rusti` (`project.rusti.json`) y expone **15 herramientas**:

- **Lectura y búsqueda:** `project_info`, `list_scenes`, `list_objects`, `search_project`, `read_object`, `read_script`, `list_tilemaps`, `read_tilemap`.
- **Edición:** `upsert_object`, `delete_object`, `upsert_script`, `update_hitbox` (con advertencia automática al usar `pixel_perfect`), `upsert_tilemap`.
- **Verificación y simulación:**
  - `validate_project`: revisa archivos faltantes (disfraces/sonidos), JSON inválidos, hitboxes desconocidas, advertencia de rendimiento en `pixel_perfect` y error `STAGE_NO_BACKDROP` si `Stage` no tiene fondo.
  - `simulate_steps`: carga el proyecto en `rusti_player::RustiEngine`, dispara la bandera verde, ejecuta `N` ticks con `dt` determinista y devuelve posiciones, variables, cámara e hilos activos.

### 3.4. Crates archivados (prototipo standalone inicial)
- `crates/rusti-core`, `crates/rusti-runtime`, `crates/rusti-editor`: corresponden al primer prototipo independiente en Rust guardado como referencia para cuando todo el editor migre a Rust. Siguen compilando y pasando sus pruebas en el workspace.

---

## 4. Modificaciones y Extensiones en el Editor (`F:\Rusti-mod\penguinmod-gui`)

### 4.1. Identidad Visual, Temas y Sprite Inicial
- **Paleta verde lofi/salvia** con alto contraste para texto e iconos blancos (`src/css/colors.css`).
- **Tema Oscuro por defecto (`#141917`)** + ciclo de 3 temas en el botón de luna de la barra superior: **Oscuro → Negro Puro OLED (`#000000`) → Claro** (`src/lib/tw-theme-dark.css`, `src/lib/tw-theme-hoc.jsx`, `src/components/menu-bar/menu-bar.jsx`).
- **Marca Rusti:** título de ventana `"Rusti - Editor"` y splash actualizado (`src/playground/index.ejs`, `webpack.config.js`, `src/playground/playground-interface.jsx`, `src/playground/render-interface.jsx`).
- **Sprite por defecto cambiado a Dango (`dango.svg`):** eliminado el override de `default-project.sb3` en `src/lib/default-project/index.js` y actualizado `src/lib/default-project/project-data.js`.

### 4.2. Sistema de Hitboxes Opcionales (UI + Vista Previa + Física Real)
Por defecto, ningún objeto tiene colisión (`shape: "none"`), evitando el coste y errores de colisión automática de Scratch.

- **`src/lib/rusti-project-meta.js`:** almacén de metadatos por objeto (`hitbox`, `folder`, `currentFolderPath`, `projectSettings`).
- **`src/components/rusti-overlays/rusti-overlays.jsx`:** modal de **Hitbox y Organización** accesible desde el botón `Hitbox` en `sprite-info.jsx`:
  - Formas soportadas: `none`, `box`, `circle`, `capsule` y `pixel_perfect` (con aviso visible de impacto en rendimiento).
  - Controles de `width`, `height`, `radius`, `offsetX`, `offsetY`, `isTrigger` y checkbox **Mostrar hitbox en rojo (0.3)** (`debugVisible`).
  - Vista previa real del disfraz del sprite a escala 1:1 (`extractSpritePreview` + `fitScale`).
- **`src/components/rusti-overlays/rusti-stage-hitbox.jsx`:** overlay SVG en vivo sobre el Stage del editor (montado en `src/components/stage/stage.jsx`) sincronizado con posición, tamaño y cámara.
- **`src/lib/rusti-hitbox-runtime.js`:** parche real en `scratch-vm` (`RenderedTarget.prototype` y `ext_scratch3_motion`):
  - Reemplaza `getBounds`, `isTouchingEdge`, `isTouchingObject`, `isTouchingSprite`, `isTouchingSpriteUnoriginals`, `isTouchingTarget`, `_ifOnEdgeBounce` y `ifOnSpriteBounce`.
  - Si `shape === "none"`, nunca colisiona ni rebota en bordes.
  - Si es `box`/`circle`/`capsule`, usa geometría exacta (por ejemplo, el palo de Dango fuera de la hitbox circular no dispara rebote).
  - Si es `pixel_perfect`, delega al renderer original.

### 4.3. Extensión Permanente: Cámara en Español (`pmCamera`)
- **Archivo:** `src/lib/rusti-camera-extension.js` (cargada automáticamente al iniciar y al cargar proyectos).
- **6 bugs del `pmCamera` original corregidos:**
  1. Vincula el ratón a `'default'` (string) y no a `0`.
  2. `safeNum()` evita concatenación de strings y `NaN`.
  3. Zoom acotado a `[1%, 10000%]` (evita división entre cero).
  4. Sin `throw` no capturados cuando falta un target o nombre de cámara.
  5. Corrige `getBindableTargets` (error con ID del `editingTarget`).
  6. Corrige trigonometría de `pointTowardsPoint` (`atan2(dy, dx)`).
- **Bloques nuevos añadidos:** `seguir a [TARGET] con suavidad [SMOOTH]` (`followTargetSmooth`) y `reiniciar cámara` (`resetCamera`).

### 4.4. Extensión Permanente: Tiempo / Delta Time (`rustiTime`)
- **Archivo:** `src/lib/rusti-deltatime-extension.js` (cargada automáticamente).
- Mide `dt` real en cada tick `BEFORE_EXECUTE` acotado a `[0.0001, 0.1] s` (evita túneles por pausas o alt-tab).
- Bloques en español: `delta time (seg)`, `FPS actuales`, `fijar FPS objetivo a [FPS]` (`[10..240]`), `[PX_SEG] px/seg con dt`, `mover [PX_SEG] px/seg (con dt)`, `sumar a x [VX] y [VY] px/seg (con dt)`, `reloj dt (seg)` y `reiniciar reloj dt`.
- Garantiza que mover un objeto a `30`, `60` o `120 FPS` recorra exactamente la misma distancia por segundo.

### 4.5. Buscador Global, Botón `▶ Play Rust` y Sincronización en Vivo MCP
- **Buscador global (`Ctrl+K` / `Ctrl+Shift+F`):** busca objetos, carpetas, variables, mensajes, bloques custom y bloques en todo el proyecto, saltando al objeto y centrando el bloque en Blockly.
- **Botón `▶ Play Rust` (`F5`)** en `src/components/menu-bar/menu-bar.jsx` + `launchRustPlayerFromVm` en `src/lib/rusti-folder-io.js`: exporta el estado actual (incluso cambios sin guardar) y abre `rusti-player.exe` en ventana nativa OpenGL GPU.
- **Sincronización en vivo MCP (`installRustiLiveMcpSync` en `src/lib/rusti-folder-io.js`):**
  - Auto-carga proyectos pasados con `--project <carpeta>`.
  - Polling de firma con **debounce de `500 ms`** para agrupar ráfagas de llamadas MCP.
  - **Ruta rápida incremental (`<1 ms`, sin parpadeo):** si solo cambiaron hitboxes, metadatos o transformaciones (`x, y, size, direction, visible`), actualiza los targets vivos sin llamar a `vm.loadProject()`.
  - **`JSZip` con `compression: 'STORE'`** (sin compresión CPU) + preservación del sprite seleccionado al recargar bloques.
  - Píldora discreta de estado en la esquina inferior derecha (`Sincronizando con MCP...` → `✓ Sincronizado con MCP`).

### 4.6. Qué se quitó intencionalmente
- **Electron para Rusti:** reemplazado por `crates/rusti-desktop` (`start-rusti-desktop.bat` lanza directamente `rusti-desktop.exe`).
- **Extensión temporal de Tilemap:** eliminada del editor para diseñarla más adelante como un sistema estructurado de **Escenas (Rooms) + Capas + Tilemap tipo GameMaker**.

---

## 5. Scripts de Lanzamiento y Proyectos de Ejemplo

### Lanzadores en `C:\Users\Usuario\Rusti\`
- `start-rusti-desktop.bat` — abre el editor nativo **Rusti Desktop** (`rusti-desktop.exe`, 100% Rust + WebView2, sin Electron).
- `build-rusti-mod.bat` — compila el frontend del mod en `F:\Rusti-mod\penguinmod-gui`.
- `start-penguinmod-desktop.bat` / `start-penguinmod.bat` / `build-penguinmod.bat` — lanzadores del PenguinMod vanilla intacto (solo para referencia/comparación).

### Proyectos de ejemplo en `C:\Users\Usuario\Rusti\examples\`
- `demo_rusti_folder/` — demo base en formato `.rusti` (`Stage`, `Dango`, `Orbe`).
- `mcp_test_game/` y `mcp_live_test/` — mini-juego completo (*Dango Collector*) generado 100% vía `rusti-mcp.exe` probando los 4 modos de hitbox (`circle`, `box` trigger, `capsule`, `none`), Delta Time, Cámara suave con zoom, variables globales, broadcasts y `control_wait`.
- `demo_2d/` — ejemplo del prototipo standalone `rusti-core`.

---

## 6. Pruebas Automatizadas Existentes

- **Rust (`cargo test --workspace` — 11 tests):**
  - `rusti-desktop` (3): vectores MD5 RFC 1321, round-trip Base64, guardar/cargar/buscar/validar carpetas `.rusti`.
  - `rusti-player` (5): invarianza Delta Time (`30/60/120 FPS`), hitboxes opcionales (`none` vs `circle`), colisión Tilemap + cámara suave, rasterización SVG de `dango.svg` con colores reales, carga de `demo_rusti_folder`.
  - `rusti-mcp` (1): flujo completo de herramientas sobre carpetas `.rusti` incluyendo `simulate_steps`.
  - `rusti-core` (1) y `rusti-runtime` (1).
- **Editor JS (`F:\Rusti-mod\penguinmod-gui\test\` — 15 tests):**
  - `rusti-camera.test.js` (7 tests)
  - `rusti-hitbox-runtime.test.js` (5 tests)
  - `rusti-deltatime.test.js` (3 tests)

---

## 7. Próxima Hoja de Ruta (Basada en el Análisis de `pink-fight`)

1. **Bloque A — Núcleo de Juego 2D en `rusti-player`:** instancias/clones dinámicos con variables locales y etiquetas/grupos, `depth` dinámico, Matemática 2D (`lerp`, `clamp`, `lengthdir_x/y`, `point_direction`, `point_distance`, `choose`, `sign`, `merge_color`), input `just_pressed`/`just_released`, colisiones por grupo/línea y **Audio nativo en Rust** (`.wav`/`.ogg`, pitch, fade, `track_position`).
2. **Bloque B — Renderizado GPU Avanzado (`glow` OpenGL):** `alpha`, escala X/Y independiente, tinte RGB, flash/fog blanco, blend modes (`add`/`subtract`), primitivas de dibujo, **Nine-Slice**, capa **Draw GUI**, **Surfaces/FBO** y renderizado de **Texto** con fuentes bitmap.
3. **Bloque C — Editor de Sprites/Animaciones (XML/Atlas) + Escenas (Rooms) y Tilemap tipo GameMaker:** importador de SpriteSheets + XML (`TextureAtlas`), animaciones nombradas con FPS en DT, pivote/9-Slice/hitbox integrados, múltiples escenas (`room_goto`) y capas ordenadas por `depth`.

