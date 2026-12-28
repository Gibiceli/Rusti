# Parche `v0.4.7i` — Catálogo de Extensiones (`+`), `sys_files`, `debug_engine`, `loading_screen`, Ajustes de Proyecto, Miniaturas y Maximizado Real

Fecha: 2026-12-28
Diseño completo y auditoría de `F:\cosas`: ver [EXTENSIONS_DESIGN.md](EXTENSIONS_DESIGN.md).

## 1. Auditoría de `F:\cosas` (55/56 proyectos `.pmp`)
Se analizaron 55 archivos `.pmp` en `F:\cosas\Scratch projects` (1 archivo, `Enchanting Metamorphosis Alpha 0.4.pmp`, tenía directorio central ZIP dañado) con lectura case-sensitive:
- **Ya integradas en Rusti:** `pmCamera` (44), `lmsclonesplus` (34), `text` (33), `dtbyxeroname` (13), `SPmessages` (6), `SPlooksExpanded` (1), `SPtuneShark3` (1).
- **Implementadas en `v0.4.7i`:** `twFiles` (10) → **`sys_files`**; `jgDev` (4) + `jgRuntime` (2) + `SPPause` (1) → **`debug_engine`**; más **`loading_screen`** (pantalla de carga configurable).
- **Fase 2 (marcadas como "Próximamente" en el catálogo):** `theshovelcanvaseffects` (43) → `screen_fx`, `pen` (36) → `pen_canvas`, `jgTween` (30) → `tween`.
- **Bloques sueltos / editor / descartadas:** `tempVars` (30), `pmOperatorsExpansion` (24), `jgTailgating` (24), `SPcomments` (13, notas visuales en lienzo), `shovelcss` (21, CSS web), `SPyoutubeoperations` (5), `jeremygamerFireInTheHole` (1), `jg3d` (1).

## 2. Catálogo de Extensiones con botón `+`
- **`assets/blocks_catalog.json`:** campo opcional `"extension": "<id>"` en categorías y bloques; añadidas 3 categorías nuevas y 26 bloques (`sys_files`: 9, `debug_engine`: 11, `loading_screen`: 6).
- **`crates/rusti-blocks` (`catalog.rs`, `canvas.rs`, `canvas_paint.rs`, `palette.rs`, `quick_add.rs`):**
  - El lienzo filtra pestañas, paleta y `Quick Add` según `active_extensions` (si se desactiva una extensión, los bloques existentes en scripts **no se borran**).
  - Nuevo botón verde **`+`** al final de la barra de categorías que abre el modal nativo `Catálogo de Extensiones`.
- **`crates/rusti-editor/src/extensions_modal.rs`:** `egui::Modal` con Activar/Desactivar, cantidad de bloques, compatibilidad por SO y tarjetas "Próximamente" (`screen_fx`, `tween`, `pen_canvas`).
- **`project.rusti.json`:** clave retrocompatible `"extensions": [...]` (`ProjectSettings` / `RustiProject.extensions`), marcada en `dirty_state.dirty_extensions` y preservada en recargas MCP (`mcp_sync.rs`).

## 3. Extensiones runtime (`rusti-player`)
- **`sys_files` (`crates/rusti-player/src/sys_dialog.rs`):**
  - Explorador nativo no bloqueante (`std::thread` + `mpsc` vía `rfd = "0.15"` bajo feature `gui`) para elegir 1 o varios archivos con filtros (`parse_extension_filters`), carpetas o guardar como.
  - Lectura UTF-8 segura con tope de `8 MB` (`read_text_file_safe`), escritura atómica (`tmp` + `rename` en `write_text_file_atomic`) y `sys_file_exists`.
  - Compatibilidad: **Windows** (COM) y **Linux** (`xdg-desktop-portal`/GTK3 + `eframe` con features `x11` y `wayland` añadidas bajo `[target.'cfg(target_os = "linux")'.dependencies]` en `rusti-player/Cargo.toml` y `rusti-editor/Cargo.toml`). Notas de **macOS** (dispatch en hilo principal en apps sandboxed) y **Android** (SAF `content://` vía JNI) documentadas en [EXTENSIONS_DESIGN.md](EXTENSIONS_DESIGN.md).
  - En modo `--no-default-features` (headless/MCP/tests) compila como stub seguro sin `rfd`.
- **`debug_engine` (`crates/rusti-player/src/vm_extensions.rs`, `renderer.rs`, `renderer_scale_gl.rs`):**
  - 11 bloques: `engine_set_fps` (`0` = ilimitado o `10..=240`), `engine_get_fps`, `engine_set_fullscreen`, `engine_is_fullscreen`, `engine_set_render_scale` (`0.25..=1.0` o `25..=100%`), `engine_get_render_scale`, `engine_set_aa_strength` (`0..=100%`), `engine_set_vsync`, `engine_set_time_scale` (`0..=8`, `0` = pausa manteniendo FPS reales), `engine_toggle_perf_hud` (`F3`) y `engine_os_name`.
  - **Resolución interna GPU (`renderer_scale_gl.rs`):** bypass de coste cero cuando `render_scale >= 0.99`. Cuando `< 0.99`, renderiza la escena en un FBO RGBA reducido (`W*scale × H*scale`) y compone sobre el viewport con un shader GLSL 140/120 (compatible con Core Profile vía VAO) que mezcla `nearest` y `linear` según `antialiasing_strength` (`0..=1`), preservando alfa premultiplicado del fondo de sala.
- **`loading_screen` (`crates/rusti-player/src/loading_screen.rs`, `renderer.rs`):**
  - 6 bloques: `loading_show`, `loading_set_progress`, `loading_set_style`, `loading_hide`, `loading_preload_room`, `loading_is_active`.
  - Overlay nativo dibujado encima del escenario (título, subtítulo, barra `0–100%` y estado), configurable en colores.

## 4. Configuración de Proyecto ampliada (`Proyecto`)
- `crates/rusti-player/src/project_types.rs` y `project.rs`: nuevos campos con `#[serde(default)]` y sanitización segura: `targetFps` (`0` o `10..=240`), `renderScale` (`0.25..=1.0`), `antialiasingStrength` (`0.0..=1.0`), `fullscreen` (`bool`).
- `crates/rusti-editor/src/project_modals.rs`, `project_create.rs`, `project_dirty.rs`, `session_actions.rs`: el modal `Proyecto` ahora edita modo FPS (`Delta Time` / `Fijo`), `FPS límite` (presets `30/60/120/144/240/Ilimitado`), `VSync`, `Iniciar en pantalla completa`, slider de `Resolución interna` (con tamaño en píxeles en vivo), filtro `Pixel Perfect / Suavizado` y slider `Fuerza de antialiasing`.

## 5. Fix de miniaturas "bola verde" en el árbol izquierdo
- **Causa raíz:** en `v0.4.7h`, `viewport.ensure_textures(ctx)` quedó condicionado a `show_scene_in_studio` (`Vista previa`, oculto por defecto), por lo que `object_tree` caía al círculo verde fallback.
- **Solución:** nuevo módulo `crates/rusti-editor/src/tree_thumbs.rs` (`TreeThumbnailCache`) que mantiene miniaturas `≤ 96×96` RGBA indexadas por `(PathBuf, mtime_ns, len, smooth)` de forma **siempre activa** e independiente de `Vista previa`, actualizándose al cambiar archivos de sprite o filtro de suavizado.

## 6. Fix real de ventana maximizada (bug de 2 clics) en Editor y Player
- **Causa raíz:** `eframe 0.30.0` crea ventanas ocultas (`visible: false`) y llama `set_visible(true)` tras pintar el frame 0; pasar `.with_maximized(true)` en `ViewportBuilder` dejaba `WindowFlags::MAXIMIZED` activo en `winit 0.30.13` mientras DWM seguía desincronizado (un clic restauraba y el segundo maximizaba de verdad).
- **Solución:** eliminado `.with_maximized(...)` de `ViewportBuilder` en `rusti-editor/src/main.rs` y `rusti-player/src/main.rs`; se espera a `startup_frames == 3` (tras `set_visible(true)` sobre una ventana normal) y se envía **una sola vez** `ViewportCommand::Maximized(true)` (o `Fullscreen(true)` si `settings.fullscreen == true`).
- **Verificación real en Windows (Win32 `IsZoomed` / `GetWindowPlacement`):**
  - `rusti-editor.exe`: `IsZoomed=True`, `IsIconic=False`, `showCmd=3`, `WS_MAX=True`, `rect=(-8,-8)-(1374,736)`.
  - `rusti-player.exe --maximized`: `IsZoomed=True`, `IsIconic=False`, `showCmd=3`, `WS_MAX=True`, `rect=(-8,-8)-(1374,736)`.

## 7. Pruebas y compilación (`debug`)
- `cargo tree -p rusti-player -p rusti-editor -i wgpu`: sin dependencias `wgpu` en Windows.
- `cargo test --workspace --no-fail-fast`: **276 tests passed, 0 failed**:
  - `rusti-blocks`: 42 + 5 (`drag_snapping`)
  - `rusti-core`: 11 + 1 (`demo_project`)
  - `rusti-desktop`: 3
  - `rusti-editor`: 58 (incluye `tree_thumbs::tests::downscales_large_images_and_invalidates_key_on_file_change` y `project_settings_full_and_extensions_persist_round_trip`)
  - `rusti-mcp`: 3
  - `rusti-player`: 145 (`--lib`, incluye `sys_dialog`, `v047i_tests`) + 3 (`main.rs`) + 4 (`patch_v019c`)
  - `rusti-runtime`: 1
- `cargo build -p rusti-player -p rusti-editor -p rusti-mcp` (`debug` en `F:\Rusti-target\debug\`): OK (`BUILD_EXIT=0`).
- `cargo check -p rusti-player --no-default-features` (headless sin `rfd`/`eframe`): OK (`HEADLESS_EXIT=0`).
- Nota: 4 warnings menores `dead_code` preexistentes/derivados en `rusti-editor` (`update_project_settings`, `zoom_in_step_max`, `zoom_out_step_max`, `first_costume_texture`).

## 8. Seguimiento (`v0.4.7i` — limpieza de warnings y toggle izquierdo)
- **0 warnings en `rusti-editor`:** `update_project_settings` (`project_create.rs`), `zoom_in_step_max` y `zoom_out_step_max` (`sprite_studio_canvas.rs`) marcados con `#[cfg(test)]`; eliminado `StageViewport::first_costume_texture` (`viewport.rs`), reemplazado por `tree_thumbs.rs`.
- **Botón para ocultar/mostrar panel izquierdo:** `show_left_panel` (por defecto `true`) en `main.rs` y toggle **`Ocultar izq.` / `Panel izq.`** en `session_actions.rs` (junto a `Vista previa`). Al ocultarse también omite `tree_thumbs.sync_all` y `show_left_sidebar`.
- **Verificación:** `cargo test -p rusti-editor` (58 passed, 0 failed, **0 warnings**) y `cargo build -p rusti-editor` (`debug`, `BUILD_EXIT=0`, **0 warnings**).

## 9. Corrección sobre `v0.4.7i` — Cargador real editable (`loading_screen`), AA / Pixel Perfect y textos nítidos
*(Sin cambiar versión: se mantiene `v0.4.7i`.)*
- **Cargador real asíncrono y 100% editable (`crates/rusti-player/src/loading_screen.rs`, `vm_extensions.rs`, `vm.rs`, `renderer.rs`):**
  - El overlay preprogramado ya **no** aparece salvo que se llame explícitamente `loading_show(...)` (`overlay_active`).
  - Nueva cola real en hilo de fondo (`std::thread` + `mpsc`, cero congelamiento) con subida GPU escalonada de **1 textura por frame** en `renderer.rs` (`take_one_preloaded_costume`).
  - Nuevos comandos: `loading_reset`, `loading_add_room(ROOM)`, `loading_add_file(PATH)`, `loading_add_custom(LABEL)`, `loading_complete_custom(LABEL)`, `loading_start`. `loading_preload_room` ahora encola los recursos reales de la escena en vez de saltar falsamente a `100%`.
  - Nuevas variables/reporteros en vivo para dibujar pantallas propias con bloques (`draw_rect`, `draw_text`, sprites): `loading_progress` (`0–100`), `loading_current_item`, `loading_loaded_count`, `loading_total_count`, `loading_is_done`, `loading_file_content(PATH)` (más `loading_is_active`).
  - `extensions_modal.rs`: conteos actualizados (`debug_engine`: 13 bloques, `loading_screen`: 18 bloques).
- **Fix de Antialiasing y bloque `Pixel Perfect`:**
  - `engine_set_aa_strength` ahora actualiza también `smooth_textures_runtime = clamped > 0.01`, por lo que `0%` vs `100%` cambia de inmediato incluso con `render_scale == 1.0`.
  - Nuevos bloques en `debug_engine`: `engine_set_pixel_perfect(ENABLED)` y `engine_is_pixel_perfect()`.
  - `vm.rs` (`from_project`/`reset`) y `project_modals.rs` ahora mantienen sincronizados `smooth_textures` y `antialiasing_strength` (elegir `Pixel Perfect` fija AA a `0%`; subir AA `> 0%` activa `Suavizado`).
- **Fix de textos borrosos (`crates/rusti-player/src/bitmap_font_data.rs`):**
  - La fuente integrada `"default"` (`8×8` píxeles) tenía `smooth: None`, así que heredaba `GL_LINEAR` cuando `smoothTextures == true`, desenfocando todas las letras. Se fijó `smooth: Some(false)` para mantenerla siempre nítida (`GL_NEAREST`) sin afectar fuentes `.ttf`/`.otf` importadas con `smooth: true`.
- **Proyecto de ejemplo `projects/demo_extensions` actualizado:**
  - Añadida tecla **`V`** (`engine_set_pixel_perfect`) y lectura `Pixel Perfect:` en el HUD.
  - Tecla **`L`** ahora usa la cola real (`loading_add_room` + 2 pasos propios + `loading_start`) y **`HudTexto`** dibuja una barra de carga **100% propia con bloques** leyendo `loading_progress`, `loading_current_item`, `loading_loaded_count` y `loading_total_count`.
  - Validado con `rusti-mcp.exe` (`validate_project`): `valid: true`, `issue_count: 0`.
- **Verificación:**
  - `cargo test --workspace --no-fail-fast`: **277 passed, 0 failed, 0 warnings** (`rusti-player --lib`: 146 passed, incluyendo `loading_screen::tests::real_loader_reads_files_and_tracks_custom_steps` y las aserciones de `pixel_perfect`/AA/`default_font().smooth` en `v047i_tests.rs`).
  - `cargo build -p rusti-player -p rusti-editor -p rusti-mcp` (`debug` en `F:\Rusti-target\debug\`): **OK, 0 warnings** (`rusti-player.exe` recompilado tras cerrar PID 6176: `BUILD_EXIT=0`).
