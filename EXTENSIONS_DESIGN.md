# Diseño del Sistema de Extensiones de Rusti (`v0.4.7i`)

Este documento define la arquitectura profesional y modular de **Extensiones** de Rusti, basada en:
1. Auditoría real de las **55/56** plantillas `.pmp` encontradas en `F:\cosas\Scratch projects`.
2. Requisitos de simplicidad (evitar un caos de bloques infinitos: cada proyecto activa solo lo que usa mediante el botón **`+`**).
3. Compatibilidad nativa multiplataforma (**Windows** y **Linux** como prioridad, más **macOS** y **Android**).

---

## 1. Auditoría real de `F:\cosas` (55 de 56 `.pmp` analizados)

Se escanearon con lectura case-sensitive las secciones `"extensions"` y `"extensionURLs"` de cada `.pmp` (1 archivo `.pmp` tenía directorio central ZIP dañado: `Enchanting Metamorphosis Alpha 0.4.pmp`).

| Extensión en `.pmp` | Proyectos | Veredicto en Rusti | Dónde va / por qué |
|---|---:|---|---|
| `pmCamera` | 44 | **Ya integrada** | Categoría nativa `Cámara`. |
| `theshovelcanvaseffects` | 43 | **Extensión nueva (Fase 2)** | `screen_fx` (`Efectos de Pantalla / Post-FX` en shader GL: blur, brillo, contraste, saturación, escala de grises, viñeta, pixelado, aberración cromática). |
| `pen` | 36 | **Implementada (`v0.4.8`)** | Extensión activable **`pen_canvas`** (`Lápiz y Vectorial`, 14 bloques: 8 de lápiz persistente sobre `Surface` lazy `__rusti_pen__` + 6 vectoriales teselados en 1 Draw Call). |
| `lmsclonesplus` | 34 | **Ya integrada** | Categoría nativa `Instancias` (ID, tags, jerarquía, `instance_set_var`, `instance_nth_id`, `instance_destroy`). |
| `text` (TurboWarp Lab) | 33 | **Ya integrada** | `Dibujo / GUI` (fuentes bitmap/TTF, alineación, word-wrap) y `Operadores`. |
| `jgTween` | 30 | **Extensión nueva (Fase 2)** | `tween` (`Tween / Easing` compacto: 3–4 bloques `tween_value` con `linear`, `quad`, `cubic`, `bounce`, `elastic`, `back`). |
| `tempVars` | 30 | **No requiere extensión** | Solo 1–2 bloques sueltos opcionales en `Variables`; los bucles `for` y `Mis Bloques` ya tienen variables locales. |
| `pmOperatorsExpansion` | 24 | **Mayormente integrada** | `Operadores` ya incluye `lerp`, `clamp`, `atan2`, `^`, `choose`, `merge_color`, `substring`, `replace_all`. Añadir solo bloques puntuales (`map_range`, `round_to`) si se necesitan. |
| `jgTailgating` | 24 | **No requiere extensión** | 1 bloque opcional en `Movimiento` (`seguir suavemente`) o resuelto con `lerp` + `lengthdir`. |
| `shovelcss` | 21 | **No aplica (CSS web)** | Rusti usa GPU OpenGL `glow`, no DOM/CSS. Lo útil (cursor del SO, bordes/sombras) pasa a `sys_files` / `screen_fx`. |
| `DICandSPmonitorsPlus` | 14 | **No necesaria** | En Rusti los HUDs reales se dibujan con `Draw GUI` + `Nine-Slice` + `draw_text` y el rendimiento se ve con `F3`. |
| `dtbyxeroname` | 13 | **Ya integrada** | Categoría nativa `Tiempo (DT)`. |
| `SPcomments` | 13 | **Feature del editor** | Notas/comentarios visuales en el lienzo de bloques (no extensión de runtime). |
| `twFiles` | 10 | **Implementar YA (`v0.4.7i`)** | **`sys_files` (`Archivos y Ventana`)** — explorador nativo de archivos/carpetas con filtros, lectura/escritura segura (ver Sección 4). |
| `SPmessages` | 6 | **Ya integrada** | `Eventos` v2 (emitir con datos, a objetivo/ID/tag, emitir y esperar con retorno). |
| `SPyoutubeoperations` | 5 | **Descartada** | Depende de iframe/API web de YouTube; incompatible con un motor nativo ligero. |
| `jgDev` | 4 | **Implementar YA (`v0.4.7i`)** | Fusionada en **`debug_engine` (`Debug y Motor`)** (ver Sección 5). |
| `jgRuntime` | 2 | **Implementar YA (`v0.4.7i`)** | Fusionada en **`debug_engine` (`Debug y Motor`)** (`time_scale`, pausa, plataforma, FPS/dt). |
| `jgStorage` | 1 | **Futura (subconjunto de `sys_files`)** | Almacenamiento clave-valor persistente en `%APPDATA%` / `~/.local/share` / `~/Library/Application Support`. |
| `lmsVideo` | 1 | **Futura opcional** | Pesado en dependencias de decodificación de vídeo. |
| `SPlooksExpanded` | 1 | **Mayormente integrada** | `Apariencia` ya tiene `alpha`, `scale_xy`, `tint`, `flash`, `blend_mode`, `antialiasing`. |
| `SPPause` | 1 | **Inútil como extensión** | Cubierta por `time_scale = 0` en `debug_engine`. |
| `pointerlock` | 1 | **Bloques sueltos opcionales** | En `Sensores` / `Ventana`. |
| `SPtuneShark3` | 1 | **Audio ya nativo (`kira`)** | Filtros DSP futuros (reverb / low-pass) dentro de `Sonido`. |
| `jeremygamerFireInTheHole` | 1 | **Descartada** | Extensión meme específica. |
| `jg3d` | 1 | **Descartada** | Fuera de alcance (Rusti es motor 2D). |
| `pmSensingExpansion` | 1 | **Bloques sueltos opcionales** | Añadir solo los reporteros puntuales que falten a `Sensores`. |
| `iygPerlin` | 1 | **1 bloque suelto opcional** | `ruido perlin (x, y)` en `Operadores`. |

---

## 2. Arquitectura del Catálogo de Extensiones (`+`)

### Principios de diseño
- **Cero saturación:** el catálogo base (`assets/blocks_catalog.json`) solo muestra las categorías núcleo y las extensiones **activas en el proyecto actual**.
- **Manifest por proyecto:** `project.rusti.json` guarda `"extensions": ["sys_files", "debug_engine", "loading_screen"]` (retrocompatible: proyectos antiguos sin la clave cargan `[]`).
- **Botón `+` en el editor de bloques:** al final de las pestañas de categorías se muestra un botón **`+`** que abre el modal nativo **`Catálogo de Extensiones`**.
  - Permite **Activar / Desactivar** cada extensión con 1 clic.
  - Muestra estado (`Activa`, `Inactiva`, `Próximamente`), breve descripción, cantidad de bloques y compatibilidad por SO (`Win / Linux / macOS / Android`).
  - Marca el proyecto como `dirty` (`Ctrl+S` guarda `extensions` en `project.rusti.json`).
- **Metadato en `blocks_catalog.json`:**
  - Las categorías y bloques de extensión llevan `"extension": "<id>"` (campo opcional `Option<String>`).
  - La paleta de bloques y `Quick Add` filtran automáticamente ocultando bloques cuya extensión no esté activa.
  - El validador de `rusti-mcp` sigue conociendo todo el catálogo para validar proyectos con extensiones.
  - Si se desactiva una extensión cuyos bloques ya existen en un script, los bloques **no se borran** (siguen abriendo y no corrompen el proyecto).

---

## 3. Pantallas de Carga (`loading_screen`) — ¿Cómo funcionan y cómo se configuran?

En **Scratch / PenguinMod** normalmente no existe una pantalla de carga real porque el navegador descarga el `.sb3`/`.pmp` completo antes de arrancar o usa un loader web fijo. En un **motor nativo** (como Unity/Godot/GameMaker/Rusti) con juegos grandes (cientos de PNG/SVG, WAV/OGG y fuentes):
- Al cambiar de escena o arrancar el juego, cargar archivos desde disco o rasterizar SVGs puede congelar la ventana durante cientos de milisegundos.
- Una **pantalla de carga** resuelve dos cosas:
  1. **Feedback visual inmediato** (fondo, título/texto, barra de progreso `0%–100%`).
  2. **Carga progresiva/asíncrona** (mostrar un frame real de progreso mientras se preparan texturas, audio o salas, en lugar de una ventana congelada).

### Bloques sencillos de `loading_screen` (solo 6 bloques)
- `loading_show(TITLE, SUBTITLE)` — Activa la pantalla de carga con título y subtítulo.
- `loading_set_progress(PERCENT, LABEL)` — Actualiza barra (`0`–`100`) y texto de estado (ej. `"Cargando sprites..."`).
- `loading_set_style(BG_COLOR, BAR_COLOR)` — Personaliza colores de fondo y barra.
- `loading_hide()` — Oculta la pantalla de carga al terminar.
- `loading_preload_room(ROOM)` — Precarga asíncronamente en el motor los recursos de una escena y avanza el progreso real.
- `loading_is_active()` *(booleano)* — Permite evitar que los controles del jugador actúen mientras carga.

En el renderer de `rusti-player`, la pantalla de carga se dibuja encima de la capa `Draw GUI` con coste mínimo (2 rectángulos + 2 textos), y funciona tanto al iniciar el juego como entre transiciones `room_goto`.

---

## 4. Extensión `sys_files` — Archivos y Explorador del Sistema (Multiplataforma)

Diseñada para que sea **legible y amigable** (sin nombres técnicos crípticos) y **no congele** el bucle del juego: el diálogo nativo se ejecuta en un hilo separado (`std::thread` + `mpsc`) y el juego consulta cuando termina.

### Bloques sencillos de `sys_files` (solo 9 bloques)
- `sys_open_file_dialog(TITLE, EXTENSIONS, MULTIPLE)` — Abre el explorador para elegir **uno o varios archivos** filtrando extensiones (ej. `"png,jpg,webp"` o `"json,txt"`, vacío = todos).
- `sys_open_folder_dialog(TITLE)` — Abre el selector de **carpeta**.
- `sys_save_file_dialog(TITLE, DEFAULT_NAME, EXTENSIONS)` — Abre el explorador para elegir ruta de **guardado**.
- `sys_file_dialog_ready()` *(booleano)* — ¿Ya respondió el usuario (aceptó o canceló)?
- `sys_file_dialog_count()` *(reportero)* — Cantidad de rutas devueltas (`0` si canceló).
- `sys_file_dialog_path(INDEX)` *(reportero)* — Ruta (1-indexed) del archivo/carpeta elegida.
- `sys_read_text_file(PATH)` *(reportero)* — Lee un archivo de texto/JSON (UTF-8, tope seguro de `8 MB`).
- `sys_write_text_file(PATH, CONTENT)` — Escribe texto/JSON de forma atómica (`tmp` + `rename`).
- `sys_file_exists(PATH)` *(booleano)* — Comprueba si una ruta existe.

### Matriz de compatibilidad multiplataforma

| Plataforma | Backend de diálogo nativo | Detalles y parches necesarios |
|---|---|---|
| **Windows** | `rfd` → `IFileOpenDialog` / `IFileSaveDialog` (COM) | Nativo sin dependencias extra. Escritura atómica reemplaza archivo destino con `remove`+`rename`. Normalizar separadores `\`/`/`. |
| **Linux (Void / Arch / Debian / Fedora)** | `rfd` → `xdg-desktop-portal` (preferido) o `GTK3` | En `Cargo.toml` de `rusti-editor` y `rusti-player`: activar `features = ["x11", "wayland"]` bajo `[target.'cfg(target_os = "linux")'.dependencies]` para `eframe 0.30`. En Void Linux instalar `gtk+3-devel`, `pkg-config`, `alsa-lib-devel`, `wayland-devel`, `libX11-devel`, `libxkbcommon-devel`, `MesaLib-devel`, y runtime `xdg-desktop-portal` (+ backend GTK/KDE/wlr) o `zenity`. Para `rfd` en Wayland puro, activar `xdg-portal` (evita bloqueo en GTK). |
| **macOS** | `rfd` → `NSOpenPanel` / `NSSavePanel` (AppKit) | En macOS los diálogos **deben** ejecutarse en el hilo principal (dispatch vía `MainThread` / `eframe` en vez de `std::thread`). Si se distribuye firmado/sandboxed en App Store, añadir entitlement `com.apple.security.files.user-selected.read-write`. |
| **Android** | JNI → `Intent.ACTION_OPEN_DOCUMENT` / `ACTION_OPEN_DOCUMENT_TREE` / `ACTION_CREATE_DOCUMENT` (SAF) | Android 10+ (Scoped Storage) **no devuelve rutas POSIX** sino URIs `content://...`. Crear un trait `FilePlatformBackend` que abstraiga `read_uri`/`write_uri` usando `ContentResolver.openInputStream/openOutputStream` vía `ndk-context` + `jni` (sin romper la API de bloques: los bloques siguen recibiendo el string devuelto por `sys_file_dialog_path`). |

> **Regla arquitectónica:** toda llamada del sistema vive encapsulada en `crates/rusti-player/src/sys_dialog.rs` detrás de `#[cfg(target_os = "...")]` para que `rusti-player --no-default-features` (headless / MCP / tests) siga compilando sin `rfd` ni ventanas.

---

## 5. Extensión `debug_engine` — Debug, Gráficos y Motor en Vivo

Inspirada en las opciones gráficas de juegos PC (ej. **bajar la resolución interna tipo GTA 4** para ganar FPS con escalado borroso/nítido) y en `jgDev` + `jgRuntime` + `SPPause`.

### Configuración también en `Proyecto` (`project.rusti.json["settings"]`)
- `fpsMode`: `"delta_time"` | `"fixed"`
- `targetFps`: `10..=240` (o `0` = ilimitado) — **ahora editable en el modal `Proyecto`**.
- `vsync`: `bool`
- `renderScale`: `0.25..=1.0` (default `1.0`) — **resolución interna de renderizado**: al poner `0.5`, el escenario se dibuja en un framebuffer OpenGL `glow` de la mitad de resolución (`W/2 × H/2`) y se estira a la pantalla completa (menos píxeles procesados → más fluidez, look más borroso con `Linear` o pixelado con `Nearest`).
- `smoothTextures`: `bool` (Pixel Perfect vs Suavizado / Antialiasing)
- `antialiasingStrength`: `0.0..=1.0` (default `1.0`) — controla la **fuerza de suavizado/antialiasing** al escalar (mezcla interpolada / umbral de suavizado en el blit final de `renderScale` y en texturas).
- `fullscreen`: `bool` (default `false`)

### Bloques sencillos de `debug_engine` (28 bloques en `v0.4.10`)
- `engine_set_fps(FPS)` / `engine_get_fps()` — FPS límite (`0` = ilimitado) y FPS medidos.
- `engine_set_fullscreen(ENABLED)` / `engine_is_fullscreen()` — Pantalla completa.
- `engine_set_render_scale(SCALE)` / `engine_get_render_scale()` — Resolución interna (`0.25`–`1.0`, estilo GTA 4).
- `engine_set_aa_strength(STRENGTH)` / `engine_set_pixel_perfect(ENABLED)` / `engine_is_pixel_perfect()` — Antialiasing y Pixel Perfect.
- `engine_set_vsync(ENABLED)` / `engine_is_vsync()` — VSync y estado real (`settings.vsync` aplicado en `NativeOptions` al arrancar).
- `engine_set_time_scale(SCALE)` — Velocidad global (`0` = pausa, `0.5` = lenta, `1` = normal).
- `engine_is_debug_mode()` *(booleano)* — Consulta `settings.debugMode` del proyecto.
- `engine_set_debug_keys(ENABLED)` — Permite a un juego exportado habilitar o deshabilitar `F3`/`H`.
- `engine_set_perf_hud(ENABLED)` / `engine_toggle_perf_hud(ENABLED)` / `engine_is_perf_hud()` — Visibilidad del panel flotante minimalista `F3`.
- `engine_set_show_hitboxes(ENABLED)` / `engine_is_show_hitboxes()` — Overlay de hitboxes de colisión.
- `engine_set_collisions_enabled(ENABLED)` / `engine_is_collisions_enabled()` — Activa/desactiva colisiones físicas/sólidos (modo noclip/debug).
- `engine_real_fps()`, `engine_frame_ms()`, `engine_vm_ms()`, `engine_render_ms()`, `engine_draw_calls()`, `engine_instance_count()` — Telemetría real en vivo desde `PerfStats`.
- `engine_os_name()` *(reportero)* — `"windows"`, `"linux"`, `"macos"`, `"android"` o `"other"`.

---

## 6. Fases recomendadas

- **Fase 1 (`v0.4.7i` — implementada en este parche):**
  - Ajustes de `Proyecto` ampliados (`targetFps`, `fpsMode`, `vsync`, `renderScale`, `smoothTextures`, `antialiasingStrength`, `fullscreen`).
  - Fix de miniaturas **bola verde** en el árbol izquierdo (`tree_thumbs.rs` independiente de `Vista previa`).
  - Fix del bug de **ventana maximizada engañosa** (2 clics) en `rusti-editor` y `rusti-player`.
  - Features Linux (`x11`, `wayland`) preparadas en `Cargo.toml` bajo `[target.'cfg(target_os = "linux")'.dependencies]`.
  - Botón **`+`** y modal **`Catálogo de Extensiones`** con `extensions` persistidas en `project.rusti.json`.
  - Extensiones iniciales listas y funcionales en runtime: **`sys_files`**, **`debug_engine`** y **`loading_screen`**.
  - Blit GPU de `renderScale` + `antialiasingStrength` (FBO offscreen cuando `renderScale < 0.99`).
- **Extensión `pen_canvas` (`v0.4.8` — implementada):**
  - `Lápiz y Vectorial` (`#0FBD8C` / `#0B8E69`, 14 bloques activables desde `+`).
  - 6 bloques vectoriales (`vec_draw_line_ex`, `vec_draw_triangle`, `vec_draw_quad`, `vec_draw_bezier`, `vec_draw_arc`, `vec_draw_polygon`) teselados en `vector_draw.rs` en 1 Draw Call (`Solid`).
  - 8 bloques de lápiz persistente (`pen_clear`, `pen_down`, `pen_up`, `pen_set_color`, `pen_set_size`, `pen_set_alpha`, `pen_stamp`, `pen_set_depth`) sobre la `Surface` lazy `__rusti_pen__` (0 VRAM si no se usa, limpieza automática en `reset()`).
- **Extensiones `json_data` y `atlas_xml` + Audio externo en `sys_files` (`v0.4.9c`–`v0.4.9d` — implementadas):**
  - **`sys_files` ampliada a 11 bloques:** añade `sound_load_external` (`stream`/`sfx`, rutas relativas o absolutas para `mods/`) y `sound_unload_external`, 100% compatibles con los bloques de ritmo `v0.4.7k` y limpiados en `reset()`.
  - **`json_data` (`JSON / Datos`, `#D97706` / `#B45309`, 8 bloques activables desde `+`):** `json_parse`, `json_free`, `json_get`, `json_len`, `json_has`, `json_keys`, `json_set`, `json_stringify`. Almacena `serde_json::Value` en memoria (`json_docs`, limpiado en `reset()`) para evitar re-parsear por frame.
  - **`atlas_xml` (`Atlas XML / Sprites`, `#0EA5E9` / `#0284C7`, 9 bloques activables desde `+`):** `atlas_load`, `atlas_load_rml`, `atlas_load_image`, `atlas_draw`, `atlas_draw_part`, `atlas_frame_count`, `atlas_anim_names`, `atlas_is_loaded`, `atlas_unload`. Usa `BatchTextureKey::ExternalAtlas(String)` (1 textura GPU = 1 Draw Call), soporte `rotated`/`frameX`/`frameY`/`frameWidth`/`frameHeight`, intercalado por `depth` en Mundo/Rooms/Draw GUI/Surfaces y liberación VRAM en `atlas_unload`/`reset()`.
- **Extensión `debug_engine` ampliada (`v0.4.10` — 28 bloques):** añade `engine_is_vsync`, `engine_is_debug_mode`, `engine_set_debug_keys`, `engine_set_perf_hud`, `engine_is_perf_hud`, `engine_set_show_hitboxes`, `engine_is_show_hitboxes`, `engine_set_collisions_enabled`, `engine_is_collisions_enabled` y 6 reporteros de telemetría (`engine_real_fps`, `engine_frame_ms`, `engine_vm_ms`, `engine_render_ms`, `engine_draw_calls`, `engine_instance_count`).
- **Volumen master + `sprite_fx` + `screen_fx` + `lighting_2d` (`v0.4.10b`–`v0.4.10d`):**
  - 4 bloques núcleo de audio master (`sound_set_master_volume`, `sound_get_master_volume`, `sound_set_muted`, `sound_is_muted`) + teclas `equal`/`plus`/`minus` en `Sensores`.
  - Modos de mezcla `Multiply` y `Screen` exactos con alfa no premultiplicada en `renderer_shaders.rs` / `renderer_primitives.rs`.
  - **`sprite_fx` (`#9333EA`, 12 bloques):** `AdjustColor`, `RimLight`/`DropShadow` (con `u_frame_bounds` para atlas `.rml`/XML y preservación de `AdjustColor`), `Outline`, `HSV`, `Grayscale`, `Mosaic`, `Wiggle`, `Mask` y shader GLSL custom cacheado en GPU.
  - **`screen_fx` (`#6B46C1`, 15 bloques):** Post-FX de cámara sobre el FBO de `StageScaleGlCache` (0 coste si está inactivo): HSBC, `grayscale`, `blur`, `vignette`, `mosaic`, `chromatic`, `tint`, lluvia refractiva FNF de 3 capas (`screenfx_set_rain_ex` con velocidad, inclinación y refracción), máscara `uMask` por `Surface` (`screenfx_set_rain_mask`), pantalla mojada/humedad (`screenfx_set_wet_lens`: gotas + escurrimiento + vaho + luz) y `wipe`.
  - **`lighting_2d` (`#F59E0B`, 7 bloques):** luz ambiental + hasta 64 luces puntuales/conos (16 activas en GPU) en un solo pase `Multiply` ejecutado antes de `Draw GUI`.
- **Próxima fase:**
  - Extensión `tween` (`jgTween`).
  - Backend macOS main-thread y Android SAF vía JNI para `sys_files`.

