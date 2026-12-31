# Rusti Native (`v0.4.10`) — Motor 2D y Editor Visual en Rust

> *El lugar donde aprender no tiene límites.*

**Rusti** es un motor 2D y editor visual **100% nativo en Rust** (`eframe`/`egui` + OpenGL **`glow`**, sin `wgpu` y sin `Rc`/`RefCell`), inspirado en la accesibilidad de los bloques tipo **PenguinMod / Scratch**, pero con arquitectura moderna de alto rendimiento, multiplataforma (**Windows** y **Linux / Void Linux**), exportador standalone y **servidor MCP nativo** para colaborar en vivo con inteligencias artificiales.

---

## ¿Cómo funciona Rusti?

Todo proyecto `.rusti` vive como una **carpeta legible en disco** (amigable para Git, para el editor y para IAs):

```text
mi_proyecto/
├── project.rusti.json          # Manifiesto: resolución, FPS, VSync, renderScale, AA, extensiones, orden de objetos/salas
├── objects/<Nombre>/
│   ├── object.json             # Propiedades, nodos (Script/Sprite/Hitbox/Sonido), hitboxes, variables
│   ├── blocks.json             # Script principal (diccionario Scratch 3.0 por ID)
│   ├── scripts/*.blocks.json   # Scripts adicionales por nodo
│   ├── sprite.rml              # Formato propio Rusti Motion Layout (categorías, fps, pivote, hitbox, sensores)
│   └── frames/                 # PNG/SVG originales
├── rooms/*.room.json           # Escenas hasta 32768×32768 px (4 capas: background, tilemap, assets, instances)
├── tilemaps/*.tilemap.json     # Tilemaps con tileset, solidTiles y transforms (flip/rot 90°)
├── sounds/                     # Audio .wav / .ogg (importación desde .mp3/.wav/.ogg)
└── fonts/                      # Fuentes bitmap proporcionales horneadas desde .ttf / .otf
```

### Características principales (`v0.4.10`)

- **Editor visual de bloques (`rusti-blocks`):** geometría real Hat/Stack/Cap/C, reporteros y booleanos con slotting permisivo, selector de teclas con captura física, variables globales/locales, **`Mis Bloques`** con parámetros y **color personalizable**, selector visual de color en slots, desplegables buscables, **`Ordenar bloques`**, plegado, zoom/pan con caché, globo de inspección en vivo y Quick Add (`Tab`/`Ctrl+Espacio`).
- **Sistema de Extensiones (`+`):** activa o desactiva categorías opcionales (`pen_canvas`, `sys_files`, `debug_engine` con 28 bloques, `loading_screen`, `json_data`, `atlas_xml`, `sprite_fx`, `screen_fx`, `lighting_2d`) por proyecto desde el catálogo integrado.
- **Sprite Studio (`.rml`) + Editor de Imagen integrado:**
  - 3 vistas (`Principal`, `Editar`, `Hitbox` con zoom hasta **`3200%`**, presets, alpha-fit, flechas y zonas sensor duplicables).
  - 4ª vista **`Dibujar`**: editor **Píxeles PNG** (straight RGBA Source-Over, espejo X, bote, gotero) y **Vectorial SVG**, más botón **`Abrir fuera`** con recarga automática por `mtime`.
- **Escenas (`Rooms`) y Tilemap nativo:** salas hasta **`32768 × 32768 px`**, `Shift+arrastrar`, bloqueo de superposición (`Superponer`), guía/límite de cámara y editor de Tilemap integrado (`B`/`E`/`F`/`U`/`I`, `H`/`V`/`R`, sólidos).
- **Motor GPU + Bytecode (`rusti-player`):**
  - Compilador de bloques a **Bytecode** (`Vec<Op>` + variables indexadas) para ejecutar cientos/miles de instancias con bajo overhead.
  - Batching GPU en un solo pase OpenGL `glow`, `alpha`/`tint`/`flash`, blend modes (`normal`, `add`, `subtract`, `multiply`, `screen`), shaders por sprite (`sprite_fx`), Post-FX de cámara (`screen_fx`), iluminación 2D (`lighting_2d`), `Nine-Slice`, `Surfaces` (FBO off-screen), capa **`Draw GUI`** con `camera_set_gui_zoom`, texto bitmap proporcional, `renderScale` (`25%`–`100%`) y mezcla `Pixel Perfect` / `Antialiasing`.
  - Audio nativo con **`kira`** (`.wav`/`.ogg`/`.mp3` streaming + SFX, sincronización por reloj, volumen master + mute, loop, pitch, fade, BPM y posición de pista).
- **Sesión aislada `work_dir` + Sync MCP por archivo:** edita sin sobrescribir `saved_path` hasta pulsar **`Guardar` (`Ctrl+S`)** o **`Guardar como...` (`Ctrl+Shift+S`)**, y detecta cambios externos de `rusti-mcp` archivo por archivo sin pisar borradores locales.
- **Exportador standalone multiplataforma:**
  - **Windows:** `<Nombre>.exe` + `game/` (+ `.zip` opcional con PowerShell).
  - **Linux:** `<Nombre>` sin `.exe` con permisos `0755` + `game/` (+ `.zip` o fallback automático `.tar.gz`).
  - Reutiliza `rusti-player` precompilado verificando `--version` para exportar al instante.
- **Servidor MCP nativo (`rusti-mcp`):** 34 herramientas JSON-RPC 2.0 por stdio (CRUD completo, `get_blocks_catalog`, `validate_project` y simulación headless `simulate_steps`).

---

## Arquitectura del Workspace

| Crate | Rol |
| --- | --- |
| `crates/rusti-player` | Motor 2D headless (`--no-default-features`), compilador bytecode, física/hitboxes 1:1, `.rml`, audio `kira` y runner OpenGL `glow`. |
| `crates/rusti-blocks` | Lienzo visual de bloques estilo Scratch/PenguinMod desacoplado de OpenGL. |
| `crates/rusti-editor` | Editor nativo: árbol de carpetas/nodos, Sprite Studio, Editor de Imagen, Escenas, Tilemap, Sonidos, Fuentes, Sync MCP y Exportador. |
| `crates/rusti-mcp` | Servidor MCP JSON-RPC 2.0 (34 herramientas) sin GUI ni dependencias Win32. |
| `crates/rusti-core` | Modelo puro SVG/Píxeles (`svg_doc`, `pixel_doc`), utilidades y pruebas compartidas. |
| `crates/rusti-runtime` | Runtime legacy del prototipo inicial. |
| `crates/rusti-desktop` | Shell WebView legacy (no usado por el editor nativo). |

---

## Compilación y uso rápido

### Windows (PowerShell, perfil `debug` diario)
```powershell
$env:PATH = "F:\Tools\rust-dlltool;" + $env:PATH
$env:TEMP = "F:\Tools\tmp"; $env:TMP = "F:\Tools\tmp"

cargo build -p rusti-player -p rusti-editor -p rusti-mcp --quiet
cargo test --workspace --quiet
& "F:\Rusti-target\debug\rusti-editor.exe"
```

### Void Linux (un solo comando)
```bash
sudo xbps-install -S git base-devel pkg-config rust cargo alsa-lib-devel MesaLib-devel libX11-devel libXcursor-devel libXrandr-devel libXi-devel libxcb-devel libxkbcommon-devel wayland-devel xdg-utils xdg-desktop-portal xdg-desktop-portal-gtk dbus zip && git clone https://github.com/Gibiceli/Rusti.git && cd Rusti && chmod +x scripts/build_linux.sh && ./scripts/build_linux.sh
```
*(Añade `--release` a `./scripts/build_linux.sh` para distribución final; los 3 binarios quedan en `dist/linux/`.)*

### Servidor MCP (`rusti-mcp`)
```bash
# Linux
./dist/linux/rusti-mcp --project /ruta/al/proyecto

# Windows
F:\Rusti-target\debug\rusti-mcp.exe --project C:\ruta\al\proyecto
```

---

## Documentación

- [CONTROLS.md](CONTROLS.md) — Atajos, Sprite Studio, Editor de Imagen, Escenas, Tilemap, Proyecto y Exportador (`v0.4.10`).
- [MCP_GUIDE.md](MCP_GUIDE.md) — Guía completa de `rusti-mcp` para IAs (34 herramientas, `.rml`, `blocks.json`, `room.json`, `tilemap.json`, flujo y **capturas de pantalla**).
- [LINUX_NOTES.md](LINUX_NOTES.md) — Dependencias, `rfd`/`xdg-portal`, compilación y tests en Void Linux.
- [NATIVE_ARCHITECTURE.md](NATIVE_ARCHITECTURE.md) — Mapa de crates, flujo de datos y reglas para no romper el formato `.rusti`.
- [EXTENSIONS_DESIGN.md](EXTENSIONS_DESIGN.md) — Diseño del sistema de extensiones (`+`).
- [NATIVE_TASKS.md](NATIVE_TASKS.md) — Historial de fases, parches y roadmap (próximo paso: compilador AOT Bloques → Rust y exportador HTML5/WASM).
