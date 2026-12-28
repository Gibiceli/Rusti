# Parche `v0.4.7h` — Escenas largas, `Shift+arrastrar`, Hitbox 1:1 escalada, Editor mejorado, colores en Mis Bloques, iconos vectoriales, ventana maximizada y sync MCP por archivo

Este archivo documenta los cambios realizados en el motor Rusti (`rusti-player`, `rusti-blocks`, `rusti-editor`) durante el **Parche `v0.4.7h`**, junto con las verificaciones ejecutadas. No se eliminó documentación previa.

## Problemas reales que resuelve

1. **Límite de tamaño de escena (`4096 px`) insuficiente para niveles largos:** ampliado a `32768×32768 px` en motor y editor con rejilla recortada al viewport y paso adaptativo.
2. **Imán resbaloso, `Encajar` recortado/limitado, catálogo plano sin filtro, falta de pintado continuo y superposición de objetos en Escenas:**
   - El redondeo al punto medio (`round`) hacía saltar la celda bajo el cursor; ahora el modo `Colocar` usa `floor` (`snap_world_cell`) con resaltado de celda.
   - `Encajar` tenía `180 px` exactos en su píldora (se recortaba) y tope mínimo `10%` (insuficiente para escenas `>8000 px`).
   - El panel `Objeto a colocar` listaba todos los objetos sin buscador ni filtro por carpeta.
   - No había pintado continuo (`Shift+arrastrar`) ni bloqueo por defecto contra apilar objetos encima de otros.
3. **Editor de hitboxes limitado y zoom insuficiente para sprites pequeños (`800%`):** subido a `3200%`, con presets rápidos, ajuste automático a píxeles opacos, `Rejilla (G)`/`Imán (S)`, duplicar sensor y movimiento fino con flechas.
4. **Desajuste entre tamaño/escala/flip y hitbox:** `scale_x`/`scale_y`, `size_pct` y el flip `left-right` solo transformaban el sprite dibujado, no su hitbox. Ahora escalan y reflejan ambos 1:1 respecto al pivote (comportamiento GameMaker).
5. **UI, rendimiento, iconos y ventana:**
   - Eliminado el botón `↻` de recompilar `rusti-player`.
   - Panel de Vista previa / Inspector (`rusti_stage_inspector`) oculto por defecto para evitar lag y dar espacio al código, con toggle `Vista previa` / `Ocultar vista` en la barra superior (`Play` lo abre automáticamente).
   - Color personalizable en **Mis Bloques** (`fields["COLOR"]`).
   - Eliminados glifos Unicode/emojis que renderizaban como cuadros `□` (`🦀`, `▾`, `▸`, `♪`, `∞`, `⚠`, `⏳`, `▶`, `⏸`, `■`).
   - Ventana maximizada en `rusti-editor` y `rusti-player` vía `ViewportBuilder::with_maximized(...)`, `with_active(true)` y `Minimized(false)` previo si arranca minimizada.
6. **MCP no actualizaba proyectos abiertos con cambios sin guardar:** nuevo motor de sincronización por archivo (`mcp_sync.rs`) que auto-sincroniza archivos sin conflicto aunque haya otros cambios sin guardar, y muestra una barra no bloqueante (`Aplicar versión MCP` / `Mantener míos`) cuando ambos modificaron el mismo archivo.

## Archivos creados y modificados

### `rusti-player`

| Archivo | Cambio exacto |
|---|---|
| [physics_scale.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/physics_scale.rs) | Nuevo módulo con `get_hitbox_world_scaled`, `active_hitboxes_world_scaled`, `named_hitbox_world_scaled`, `is_hitbox_touching_solid_scaled`, `is_any_hitbox_touching_solid_scaled` y helpers por `Instance` (escala y flip 1:1 respecto al pivote). |
| [instances.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/instances.rs) | Añadido `Instance::flip_x_lr(&self) -> bool`. |
| [rooms.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/rooms.rs) | Límite de `RoomDef` (`width`/`height`) ampliado de `4096` a `32768`. |
| [vm_rooms.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_rooms.rs) | `enter_room_now` ampliado de `4096` a `32768`. |
| [vm_events.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_events.rs) | Colisiones `target_matches_world`, `is_hitbox_touching_object` e `is_touching_object_multi` migradas a `physics_scale`. |
| [vm_eval.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_eval.rs) | `rustiTilemap_isTouchingSolid` migrado a `is_any_hitbox_touching_solid_scaled`. |
| [bytecode_expr.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode_expr.rs) | Fast-path `is_touching_edge_fast` migrado a `physics_scale` y eliminado import sin usar de `crate::physics`. |
| [physics_ext.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/physics_ext.rs) | `collect_solid_hitboxes`, `move_and_collide` e `is_touching_group` migrados a `physics_scale`. |
| [raycast.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/raycast.rs) | Raycast migrado a `instance_active_hitboxes_world`. |
| [renderer.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/renderer.rs) | Overlay `H` migrado a `active_hitboxes_world_scaled`; arranque maximizado robusto (`Minimized(false)` + `Maximized(true)` + `Focus` con `startup_frames < 3`). |
| [main.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/main.rs) | Añadidos `.with_minimize_button(true)`, `.with_maximized(maximize)` y `.with_active(true)` en `ViewportBuilder`. |
| [lib.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/lib.rs) | Registrado `pub mod physics_scale;`, `#[cfg(test)] mod v047h_tests;` y `RUSTI_VERSION = "v0.4.7h"`. |
| [v047g_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/v047g_tests.rs) | Aserción de versión relajada a `RUSTI_VERSION.starts_with("v0.4.7")`. |
| [v047h_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/v047h_tests.rs) | Nuevas pruebas: escala/flip 1:1 con pivote frente a `compute_sprite_quad_fast` (incluyendo `size_pct=200`, `scale_x<0`, `flip_x_lr` y círculo) y escenas `16000×2048` sin clamping a `4096`. |

### `rusti-blocks`

| Archivo | Cambio exacto |
|---|---|
| [custom_blocks.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-blocks/src/custom_blocks.rs) | `MYBLOCKS_DEFAULT_HEX`, `MYBLOCKS_PRESET_COLORS`, `colors_for_hex`, `colors_for_block`, campo `color: Option<String>` en `CustomBlockDef`/`CustomBlockAction` y helpers `create_definition_block_colored` / `apply_update_to_blocks_colored` guardando `fields["COLOR"]`. |
| [custom_blocks_modal.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-blocks/src/custom_blocks_modal.rs) | Selector de 10 colores rápidos + RGB en el modal de crear/editar bloque con vista previa en vivo, paleta, chips y drag ghost coloreados; eliminado import sin usar `MYBLOCKS_STROKE`. |
| [custom_blocks_paint.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-blocks/src/custom_blocks_paint.rs) | Chips de parámetros en `paint_def_header` pintados con el color del bloque; eliminados imports sin usar. |
| [canvas_paint.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-blocks/src/canvas_paint.rs) | Override de color para `procedures_definition`, `procedures_call` y `procedures_call_reporter`. |
| [reporters.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-blocks/src/reporters.rs) | Override de color para llamadas `procedures_call*` anidadas en slots. |
| [custom_blocks_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-blocks/src/custom_blocks_tests.rs) | Prueba `custom_block_color_persists_and_propagates_to_calls`. |

### `rusti-editor`

| Archivo | Cambio exacto |
|---|---|
| [room_io.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/room_io.rs) | `default_room_def` ampliado a `32768`. |
| [room_inspector.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/room_inspector.rs) | `DragValue` de `Ancho`/`Alto` en `160..=32768` con `speed(8)`. |
| [room_inspector_items.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/room_inspector_items.rs) | Buscador `Buscar objeto...`, filtro por carpeta, checkbox `Superponer`, botón `Ning.` y scroll acotado (`max_height(210.0)`). |
| [room_render_ui.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/room_render_ui.rs) | Nuevo `snap_world_cell` (`floor`) para evitar saltos en mitad de celda. |
| [room_canvas_draw.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/room_canvas_draw.rs) | `draw_room_grid` recortado al viewport visible con paso adaptativo; nuevos `is_placement_occupied` y `draw_snap_cell_highlight`. |
| [room_editor.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/room_editor.rs) | Nuevos campos `allow_overlap` (`false`), `brush_search`, `brush_folder`, `paint_stroke_active`; default `snap_enabled: true`, `grid_step: 32.0`; `zoom_control_pill_bounds` (`2%`–`1600%`) y atajos `F` / `0` para `Encajar`. |
| [room_canvas.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/room_canvas.rs) | Zoom `2%`–`1600%`, espera a tamaño real `>32 px` en `fit_requested`, snap por celda en `Colocar`, resaltado de celda, bloqueo de superposición (`Ocupado`) y pintado/borrado continuo `Shift+arrastrar` con 1 paso atómico de Undo/Redo. |
| [sprite_studio_canvas.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/sprite_studio_canvas.rs) | `MAX_STUDIO_ZOOM = 32.0`, `MAX_DRAW_ZOOM = 32.0`, `MIN_ROOM_ZOOM = 0.02`, `MAX_ROOM_ZOOM = 16.0`, `clamp_zoom_bounds`, `compute_fit_zoom_bounds` con margen `0.88`. |
| [sprite_studio_theme.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/sprite_studio_theme.rs) | `zoom_control_pill_bounds` ampliado a `200 px` (sin recorte en `Encajar`); eliminados imports sin usar. |
| [hitbox_presets.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/hitbox_presets.rs) | Nuevo módulo con presets (`Completo`, `Cuerpo`, `Pies`, `Sup.`, `Inf.`, `Pivote`), `fit_rect_to_opaque_pixels` (alpha > 8), `apply_rect_to_rml_hitbox`, `show_preset_buttons` y `read_nudge_delta` (flechas `1 px`, `Shift = 4 px`, `Alt = 0.5 px`). |
| [sprite_studio_hitbox.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/sprite_studio_hitbox.rs) | Presets, `Ajustar a píxeles visibles`, `Rejilla (G)`/`Imán (S)`, duplicar sensor, flechas para mover y aviso de escala unificada con pivote. |
| [hitbox_editor.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/hitbox_editor.rs) | Presets `Pies`/`Cuerpo`, flechas para mover, zoom `10%–3200%` y test actualizado a `32.0`. |
| [custom_blocks_io.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/custom_blocks_io.rs) | Propaga `color` en `Create`/`Update` hacia todos los scripts del objeto. |
| [sound_tree.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/sound_tree.rs) | Triángulo vectorial `draw_vec_triangle` en lugar de `▸`/`▾` y etiquetas `[loop]`/`[sfx]` en lugar de `∞`/`♪`. |
| [sound_editor.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/sound_editor.rs) | Eliminados `⏳`, `⚠`, `▶`, `⏸`, `■` (`[!]`, `Reproducir`/`Pausar`/`Detener`). |
| [sound_panel.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/sound_panel.rs) | Reemplazado `⚠` por `[!]`. |
| [inspector.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/inspector.rs) | Reemplazado `⚠` por `[!]`. |
| [external_player.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/external_player.rs) | Pasa `--maximized` al lanzar `rusti-player` desde `F5`. |
| [project_dirty.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/project_dirty.rs) | Añadido `dirty_rooms: HashSet<String>` y `mark_room_dirty`. |
| [room_app_bridge.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/room_app_bridge.rs) | Marca `dirty_rooms` al editar/deshacer escenas. |
| [mcp_sync.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/mcp_sync.rs) | Nuevo motor de sync MCP por archivo (`snapshot_folder_files`, `diff_snapshots`, `is_rel_dirty`), auto-sync de no conflictivos, barra de conflicto `[Aplicar versión MCP]`/`[Mantener míos]`, actualización en vivo del título del SO con `*` y test unitario. |
| [session_actions.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/session_actions.rs) | Emblema vectorial en lugar de `🦀`, eliminado `↻`, botones `Play`/`Stop`/`Externo (F5)` sin glifos rotos, toggle `Vista previa` / `Ocultar vista` (`Play` abre el panel), y refresh de baseline MCP tras guardar. |
| [main.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/main.rs) | Registrados `hitbox_presets` y `mcp_sync`, panel `rusti_stage_inspector` oculto por defecto (`show_scene_in_studio == false`), `sync_window_title_if_changed`, `show_mcp_conflict_banner`, y `ViewportBuilder` con `.with_maximized(!windowed)` + `.with_active(true)` + `.with_minimize_button(true)`. |
| [v043_editor_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/v043_editor_tests.rs) | Actualizadas las dos aserciones de `MAX_STUDIO_ZOOM` (`8.0` → `32.0`) y los valores de `compute_fit_zoom` (`0.88` padding). |
| [NATIVE_TASKS.md](file:///C:/Users/Usuario/Rusti/NATIVE_TASKS.md) | Añadida la entrada `[x] Parche v0.4.7h` enlazando a este archivo. |

## Verificación

- `cargo test --workspace` (con `F:\Tools\rust-dlltool` al inicio de `PATH` y `TEMP`/`TMP` en `F:\Tools\tmp`):
  - `rusti-blocks`: `42` ok + `5` (`drag_snapping`)
  - `rusti-core`: `11` ok + `1` (`demo_project`)
  - `rusti-desktop`: `3` ok
  - `rusti-runtime`: `1` ok
  - `rusti-player`: `142` ok (`--lib`) + `3` (`main.rs`) + `4` (`patch_v019c`)
  - `rusti-editor`: `56` ok
- `cargo build -p rusti-player -p rusti-editor -p rusti-mcp` (perfil `debug` en `F:\Rusti-target\debug\`): compilación limpia con `0` errores.

## Notas pendientes menores

- Quedan 2 warnings de `dead_code` sin impacto (`zoom_in_step_max` y `zoom_out_step_max` en [sprite_studio_canvas.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-editor/src/sprite_studio_canvas.rs)).
- 5 archivos quedaron ligeramente por encima de `350` líneas (`room_canvas.rs` 359, `hitbox_editor.rs` 357, `sprite_studio_hitbox.rs` 380, `main.rs` 355, `custom_blocks.rs` 385), candidatos a modularización menor si se quiere mantener el tope estricto.
- El toggle de `Vista previa` controla `rusti_stage_inspector` (panel derecho con el viewport en vivo e Inspector); el árbol izquierdo de `Objetos / Escenas` sigue visible.

