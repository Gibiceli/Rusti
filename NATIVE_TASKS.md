# Rusti Native — Micro-Tareas Atómicas

Cada tarea está diseñada para completarse en **1 solo chat corto** (sin modo Orquesta), manteniendo cada archivo `.rs` ≤ 350 líneas, sin `wgpu`, sin `Rc`/`RefCell`, y con `cargo test --workspace` en verde al cerrar.

> **Entorno Windows y compilación diaria (`debug`):**
> - Añade `F:\Tools\rust-dlltool` al inicio de `PATH` (sin anteponer `w64devkit\bin`) y fija `$env:TEMP = "F:\Tools\tmp"; $env:TMP = "F:\Tools\tmp"`.
> - Compila SIEMPRE en perfil **`debug`** para el uso diario: `cargo build -p rusti-player -p rusti-editor` (no usar `--release`).

---

## Fase 1 — Editor Visual de Bloques (`crates/rusti-blocks`)

- [x] **Tarea 1.1 — Geometría Scratch de bloques Hat, Stack y Cap en `egui::Painter`:** crear `crates/rusti-blocks/src/shapes.rs` para dibujar muescas superior/inferior reales, sombrero curvo en `Hat` y base plana en `Cap`, reemplazando los rectángulos simples de `canvas.rs`.
- [x] **Tarea 1.2 — Bloques C (`control_forever`, `control_if`, `control_if_else`) con altura dinámica:** calcular medidas recursivas (layout pass puro sobre `HashMap<String, BlockDef>`) para dibujar brazos C que envuelvan exactamente `SUBSTACK` y `SUBSTACK2`.
- [x] **Tarea 1.3 — Paleta lateral y creación de bloques por arrastre:** añadir panel izquierdo de paleta filtrada por `selected_category` que permita arrastrar un `BlockSpec` de `assets/blocks_catalog.json` al lienzo generando un nuevo ID en `HashMap<String, BlockDef>`.
- [x] **Tarea 1.4 — Drag & drop de pilas y snapping magnético (`parent`/`next`/`SUBSTACK`):** mover pilas completas, calcular zona de encaje más cercana con vista previa de sombra y reconectar enlaces por ID sin referencias circulares.
- [x] **Tarea 1.5 — Inputs editables inline y guardado automático a `blocks.json`:** editar números, textos y menús desplegables directamente en cada bloque y persistir `objects/<Name>/blocks.json` desde `rusti-editor` actualizando `last_sig`.
- [x] **Tarea 1.6 — Reporteros ovalados y Booleanos hexagonales con auto-estiramiento y expulsión:** soportar encaje de `reporter`/`boolean` dentro de slots de inputs, expandiendo el ancho del bloque padre y expulsando el reporter previo al lienzo al soltar uno nuevo.
- [x] **Tarea 1.7 — Borrado, duplicado y menú contextual de bloques:** clic derecho (duplicar pila, eliminar bloque/pila) + papelera al arrastrar a la paleta + test unitario de integridad de enlaces (`parent`/`next`) tras editar.

---

## Fase 1.5 — UX del Editor, Pulido de Bloques y Exportación (`crates/rusti-editor` + `crates/rusti-blocks`)

- [x] **Tarea 1.8 — Árbol real de carpetas y gestión de objetos en `rusti-editor`:** reemplazar la lista plana (`Dango [Jugador]`) por carpetas colapsables reales basadas en `object.folder`, botones para crear/duplicar/eliminar/renombrar objetos y carpetas, y reordenamiento respetando `objectsOrder` en `project.rusti.json`.
- [x] **Parche 1.8b — Carpetas anidadas, Drag & Drop, miniaturas reales y buscador `Ctrl+K`:** rutas `/` en `object.folder`, `foldersOrder` en `project.rusti.json`, arrastrar objetos/carpetas, miniaturas + tarjeta hover y buscador acotado sin deformar el `SidePanel`.
- [x] **Parche 1.8c — Sistema de Nodos-Componentes renombrables por objeto (`Script`, `Disfraz`, `Hitbox`):** campo opcional retrocompatible `nodes` en `object.json`, objetos nuevos vacíos, múltiples scripts (`scripts/<id>.blocks.json`) fusionados en `rusti-player`, vistas por nodo y búsqueda `Ctrl+K` extendida a nodos/scripts.
- [x] **Parche 1.8d — Pulido de `rusti-blocks` (Snap izquierdo, coerción permisiva, teclas en inglés y Variables):**
  - Detección de encaje de reporteros/booleanos anclada al **borde izquierdo** del bloque arrastrado (priorizando el slot más interno).
  - Slotting permisivo estilo PenguinMod: booleanos (`<...>`) en slots ovalados (`true -> 1`, `false -> 0`) y reporteros/variables dentro de menús desplegables (`¿tecla (var) presionada?`, `¿tocando (objetivo)?`).
  - Teclas canónicas en inglés (`space`, `up`, `down`, `left`, `right`, `any`, `shift`, `ctrl`, `enter`, `a`–`z`) en UI y `blocks_catalog.json` (manteniendo alias en español en `vm.rs` por retrocompatibilidad).
  - Botón `+ Crear variable` (global o local al objeto) con renombrar y borrar dentro de la categoría `Variables` + exponer en `blocks_catalog.json` los bloques `rustiTilemap_*` ya implementados en `vm.rs`.
- [x] **Tarea 1.9 — Editor visual de Hitbox 1:1 integrado al nodo `Hitbox` (panel central):** al seleccionar un nodo `Hitbox` en el árbol, renderizar directamente en el panel central el disfraz real con zoom y rejilla + la hitbox roja translúcida editable con asas arrastrables (tamaño, radio y offset) sincronizada en vivo con el Inspector derecho y `object.json`.
- [x] **Parche 1.9c — Fix de `Play Externo (F5)`, `Hitboxes ON (H)`, colisiones 1:1 y Menú `Edición` con Undo/Redo independiente (`v0.1.9c`):**
  - `Play Externo (F5)` recompila automáticamente `rusti-player` cuando está desactualizado en el workspace, ejecuta todos los scripts fusionados (`blocks.json` + `scripts/*.blocks.json`) y muestra `v0.1.9c` en el título de ventana de `rusti-editor` y `rusti-player`.
  - Overlay `Hitboxes ON (H)` en `renderer.rs` renderizado por malla + contorno sobre la misma transformación de cámara, rotación, zoom, pivote y escala que los sprites (`box`, `circle`, `capsule`, `pixel_perfect`).
  - Precisión geométrica 1:1 en `physics.rs` (núcleo Minkowski exacto para todos los pares `box`/`circle`/`capsule` con `offset` y `size_pct`), métricas lógicas exactas de SVG/textura (`costume_metrics.rs`) y ajuste 1:1 sin márgenes invisibles en `examples/demo_test_v019` + tests estrictos de frontera `±1 px`, paridad visual-física y simulación completa.
  - Motor de historial independiente (`history.rs`, tope de 80 pasos por scope `Script`/`Hitbox`/`Inspector` con pasos atómicos) + menú superior `Edición` (`Ctrl+Z`, `Ctrl+Y`/`Ctrl+Shift+Z`, `Ctrl+D`, `Supr`) con protección de escritura en `TextEdit`.
- [x] **Tarea 1.10 — Escalabilidad del lienzo visual (`rusti-blocks`):** caché de layout + *viewport culling*, zoom al cursor con rueda, pan con **clic central** o **`Espacio + arrastrar`** (solo cuando ningún `TextEdit` tenga foco), plegado (*collapse*) de bloques Hat/C y **Quick Add por teclado** (`Tab` o `Ctrl+Espacio`) para buscar e insertar bloques sin tocar la paleta.
- [x] **Parche 1.10b — Pulido visual de Quick Add, iconos de plegado vectoriales, versión sincronizada (`v0.1.10b`) y `Play Externo` asíncrono:**
  - Quick Add renderiza **vistas previas reales de bloques Scratch** (misma geometría y colores de la paleta), sustituye glifos `↑/↓` faltantes por texto legible y fija altura mínima/scroll (`constrain(true)`) para que nunca se encoja a 2 filas.
  - Botón de plegado `▾`/`▸` dibujado con **triángulo vectorial** (sin cuadros faltantes de fuente) y posicionado **junto al texto del encabezado** en vez del extremo derecho en bloques C anchos.
  - `rusti_player::RUSTI_VERSION` actualizado a `"v0.1.10b"` como fuente única para `rusti-editor` y `rusti-player`.
  - `Play Externo (F5)` recompila `rusti-player` en segundo plano (sin congelar la interfaz del editor al primer lanzamiento).
- [x] **Tarea 1.11 — Exportador de juego standalone (`Exportar` en barra superior):** añadir botón "Exportar juego" que empaquete `rusti-player.exe` (sin el editor) + los archivos del proyecto `.rusti` en una carpeta lista para distribuir (y opción `.zip`), abriendo directamente el juego al hacer doble clic sin pasar argumentos CLI.

---

## Fase 2 — Bloque A: Núcleo de Juego 2D (`crates/rusti-player`)

- [x] **Tarea 2.1 (`v0.2.1`) — Plantillas e Instancias, Múltiples Hitboxes nombradas y Sistema de Eventos v2:**
  - [x] **Tarea 2.1a (`v0.2.1a`) — Plantillas e Instancias estilo GameMaker + Jerarquía opcional:**
  - Modelo de **Plantillas e Instancias** (`instances.rs`, `ObjectTemplate` + `spawnOnStart: bool` retrocompatible editable desde el Inspector en `rusti-editor`).
  - Pool `HashMap<u64, Instance>` con IDs crecientes, `depth` ordenado en el renderer, `tags`, variables locales aisladas por instancia y Hats de ciclo de vida (`event_on_create`, `event_on_step`, `event_on_destroy`) con cola diferida al final del tick (sin `Rc`/`RefCell`).
  - Jerarquía padre→hijo estrictamente opcional por ID (`parent_id: Option<u64>`, `local_offset`, `inherit_rotation`, `destroy_with_parent`) con prevención de ciclos, actualización BFS multinivel y destrucción en cascada.
  - Nuevos bloques en `assets/blocks_catalog.json` y VM (`instance_create`, `instance_last_created`, `instance_destroy`, `instance_set_depth`, `instance_add_tag`, `instance_remove_tag`, `instance_set_parent`, `instance_detach_parent`, `instance_my_id`, `instance_exists`, `instance_count`, `instance_has_tag`) + `sensing_touchingobject` multi-instancia sin autocolisión.
- [x] **Tarea 2.1b (`v0.2.1b`) — Múltiples Hitboxes nombradas y Sistema de Eventos v2:**
  - Soporte de múltiples nodos `Hitbox` nombrados por objeto (activables/desactivables en runtime para hurtbox + hitboxes de ataque/sensores) preservando `object.json["hitbox"]` para `rusti-mcp`.
  - **Sistema de Eventos v2:** gestor en la categoría Eventos (`+ Crear evento`, renombrar propagando a todos los scripts, borrar), `emitir [evento] con datos (valor)`, `emitir [evento] a [objetivo / ID / tag]`, `emitir y esperar` (con `return` opcional) y reportero `datos recibidos`.
- [x] **Tarea 2.2 — Bloques de Matemática 2D, Control avanzado y Texto:**
  - [x] **Tarea 2.2a (`v0.2.2a`) — Matemática 2D, Operadores y Texto:**
    - Operadores y matemática 2D en `vm_math.rs` + `assets/blocks_catalog.json`: `!=`, `<=`, `>=`, `^` (`pow`), `atan2`, `sign`, `lerp`, `clamp`, `lengthdir_x`, `lengthdir_y`, `point_direction`, `point_distance`, `random_range`, `choose`, `merge_color` y ternario (`operator_ternary`) + tests unitarios.
    - Texto en `vm_text.rs` + `assets/blocks_catalog.json`: `length`, `letter_of` (UTF-8 1-indexed), `contains`, `newline`, `substring` (UTF-8 1-indexed), `starts_with`, `ends_with`, `replace_all` y `operator_join` extensible con botones `-`/`+` (mínimo 2 inputs, `STRING1..STRINGn`) en `rusti-blocks` (`join_controls.rs`) + tests unitarios.
  - [x] **Tarea 2.2b (`v0.2.2b`) — Control avanzado:** `if / else if / else` extensible con `-/+`, `switch`, `for (index) de 1 a 10` con variable local al bucle, `break`/`continue`, `todo de una vez`, `mientras`, `esperar hasta que` y `repetir hasta que`.
  - [x] **Parche 2.2c (`v0.2.2c`) — Vistas previas completas en Paleta/Quick Add, `Nuevo proyecto` y Resolución configurable:**
    - `palette_preview.rs` compartido entre `palette.rs` y `quick_add.rs`: `control_if_else` con rama `si no`, `control_if_else_if` con badges `[-]` `[+]` `[else]`, `si no si <>` y `si no`, `control_switch` con `[-]` `[+]`, `caso (1)` y `por defecto`, `operator_join` con `[-]` `[+]`, slots booleanos hexagonales y soporte limpio para bloques largos (`instance_set_parent`, drag ghost sin recorte en 380px y tooltip).
    - Botón `Nuevo` en barra superior (`project_create.rs` + `project_modals.rs`) con nombre, carpeta destino, presets **Horizontal** (`1280×720`, `640×480`), **Vertical** (`720×1280`, `480×800`), **Cuadrado** (`640×640`) y **Personalizada** (`Ancho × Alto`), generando un proyecto `.rusti` válido y abriéndolo automáticamente.
    - Resolución lógica persistida en `settings.stageWidth`/`stageHeight` de `project.rusti.json` (fallback retrocompatible `480×360` para proyectos antiguos y soporte de lectura en raíz), botón/modal **`Proyecto`** para editarla en cualquier momento, y letterbox proporcional 1:1 en `viewport.rs` y `renderer.rs`.
- [x] **Tarea 2.3 — Input avanzado (`just_pressed`, `just_released`), `move_and_collide` y colisiones por grupo/línea:** historial de teclas frame-anterior en `InputState`, `collision_group(tag)`, `collision_line(x1, y1, x2, y2, tag)` y deslizamiento contra sólidos en `physics.rs` + tests.
- [x] **Tarea 2.4 (`v0.2.4`) — Audio nativo en Rust con `kira`:** crear `crates/rusti-player/src/audio.rs` soportando `.wav`/`.ogg`, loop, `pitch`, rampas de volumen (`fade`), `pause`/`resume`, `stop` y `track_position` para sincronizar ataques con música.
- [x] **Parche 2.4b (`v0.2.4b`) — Gestor visual de Sonidos:** nodos `Sonido` por objeto + sección global `Sonidos` con carpetas lógicas en `project.rusti.json["sounds"]`, prefijos automáticos (`ply_salto`), copia local con importador `.wav`/`.ogg`/`.mp3` (conversión MP3→WAV en Rust puro con `symphonia`+`hound` y opción `ffmpeg`→`.ogg`), editor/preview central (`sound_editor.rs`) con waveform y dropdown dinámico en bloques `sound_*`.
- [x] **Parche 2.4c (`v0.2.4c`) — Fix de nodos `Sonido` recién creados/huérfanos y sección global `Sonidos` visible:** preservado `SoundAsset` con `file: ""` al cargar en `project.rs`, reparación automática (`upsert_sound_asset`) desde `sound_editor.rs`/`sound_panel.rs` sin bloqueo de pantalla, y altura reservada en el panel izquierdo para mantener `Sonidos` (`+ Sonido` / `Importar...`) siempre visible.
- [x] **Parche 2.4d (`v0.2.4d`) — Audio asíncrono, `Play Externo` instantáneo y sesión temporal sin guardar:** prewarm/decodificación `kira` y waveform/import/conversión `.mp3` en hilos `std::thread` + `mpsc` con caché en memoria; `external_player.rs` lanza el binario hermano junto a `current_exe()` sin recompilar (botón `↻` para forzar recompilación); arranque sin CLI crea sesión temporal `Sin título (no guardado)` con `Guardar como...`, aviso al salir/abrir y limpieza automática.
- [x] **Tarea 2.5 (`v0.2.5`) — Listas y diccionarios en `vm_collections.rs`:** almacenamiento en `RustiEngine` (`lists`, `maps`, limpiados en `reset()`), operaciones de listas 1-indexed seguras (`list_add`, `list_get`, `list_replace`, `list_delete`, `list_clear`, `list_len`, `list_contains`, `list_shuffle` con Fisher–Yates y helper determinista) y mapas clave-valor (`map_set`, `map_get`, `map_has`, `map_delete`, `map_clear`, `map_len`), categoría `Datos` en `assets/blocks_catalog.json` y suite `v025_tests.rs`.
- [x] **Tarea 2.6a (`v0.2.6a`) — Motor VM de Mis Bloques (`vm_procedures.rs`):** procedimientos con parámetros locales (`argumentnames`/`argumentids` texto/número/booleano), pila de marcos locales aislados por llamada, recursión con retorno (`procedures_return`) y tope seguro (`128`), modo `warp: true` (`sin refresco de pantalla`) reutilizando el límite por tick, `argument_reporter_*` seguros fuera de procedimiento, categoría `Mis Bloques` (`#FF6680`) en `assets/blocks_catalog.json` y suite `v026_tests.rs`.
- [x] **Tarea 2.6b (`v0.2.6b`) — UI visual de Mis Bloques (`rusti-blocks`/`rusti-editor`):** modal `+ Crear un bloque` (nombre, parámetros texto/número/booleano y checkbox `sin refresco de pantalla`), generación de bloques dinámicos `procedures_definition`/`procedures_call`/`argument_reporter_*` en la paleta y persistencia en `blocks.json`.
- [x] **Parche 2.6c (`v0.2.6c`) — Fixes de UX en `rusti-blocks` y persistencia de posiciones:** `sticky_drag` en `Duplicar bloque` para todos los bloques (confirmar con clic izquierdo, cancelar con `Esc`/clic derecho y `Ctrl+D` intacto), módulo `canvas_drag.rs`, z-order estricto frente→fondo (bloques frontmost → reporteros anidados → `ParamChipHit` → cuerpo `definir`) con arrastre directo anclado a la izquierda al sacar chips, persistencia real de `(x, y)` raíz en `blocks.json`/`scripts/*.blocks.json` (`script_persist.rs`), conservación de `(pan, zoom)` por clave `objeto/script`, y suite `patch_26c_tests.rs`.

---

## Fase 3 — Bloque B: Renderizado GPU Avanzado y Texto (`crates/rusti-player`)

- [x] **Tarea 3.1 (`v0.3.1`) — Propiedades visuales por instancia (`alpha`, `scale_x`, `scale_y`, `tint` RGB, flash/fog blanco) + "Ordenar bloques":** estado visual retrocompatible en `Instance`/`SpriteState` (`vm_visuals.rs`), shader OpenGL `glow` compartido (`renderer_shaders.rs`) entre `rusti-player` y `rusti-editor/src/viewport.rs` (headless `--no-default-features` intacto), 9 bloques nuevos en categoría `Apariencia` de `assets/blocks_catalog.json`, menú contextual manual **"Ordenar bloques"** en espacio vacío (`empty_menu.rs`, sin auto-ordenar al cargar y respetando `sticky_drag`), y suite `v031_tests.rs`.
- [x] **Tarea 3.2 (`v0.3.2`) — Blend modes (`normal`, `add`, `subtract`), primitivas 2D y nitidez SVG `4x`:** `BlendMode` retrocompatible por instancia (`instances.rs`/`vm_helpers.rs`/`vm_visuals.rs`), cola y geometría `DrawCommand` (`draw_2d.rs`) con render OpenGL `glow` compartido (`renderer_primitives.rs` + `renderer_shaders.rs`) e intercalado por `depth` en `rusti-player` y `rusti-editor/src/viewport.rs`, rasterización SVG directa `4x` (techo `1024 px`, métricas lógicas intactas), mipmaps/`Nearest` vs `Linear` (`settings.smoothTextures`), panel `Disfraz` con resolución real (`node_views.rs`), opcodes en `assets/blocks_catalog.json` y suite `v032_tests.rs`.
- [x] **Tarea 3.3 (`v0.3.3`) — Nine-Slice y capa `Draw GUI` fija:** metadato `nineSlice: { l, r, t, b }` retrocompatible en disfraces + override por instancia (`nineslice.rs`), render GPU `glow` reutilizando `renderer_shaders.rs` (con fallback `egui::Mesh`) en `rusti-player` y `viewport.rs`, evento `event_on_draw_gui` con cola `gui_draw_queue` independiente de la cámara (`draw_gui.rs`), bloques `looks_set_nineslice`, `looks_clear_nineslice`, `draw_nineslice` y `draw_sprite_at`, y suite `v033_tests.rs`.
- [x] **Tarea 3.4 (`v0.3.4`) — Surfaces / Framebuffers (FBO) off-screen en OpenGL `glow`:** gestor headless `SurfaceManager` (`surfaces.rs`, tope `32` surfaces, dimensiones `1..=2048`, auto-reset de `active_target` al final de cada tick), ejecución FBO off-screen con `SurfaceGlCache` (`renderer_surfaces.rs`, preservando/restaurando framebuffer, viewport, scissor y blend mode, corrección UV vertical `v=1` arriba y filtro `NEAREST`/`LINEAR`), 9 opcodes en `Apariencia` de `assets/blocks_catalog.json` y suite `v034_tests.rs`.
- [x] **Tarea 3.5 (`v0.3.5`) — Texto bitmap en GPU (mundo, `Draw GUI` y `Surfaces`) y cierre de la Fase 3:** fuente bitmap integrada `"default"` (`8×8` RGBA en memoria con ASCII `32..=126` + español `áéíóúüñÁÉÍÓÚÜÑ¡¿` y fallback `?`, `bitmap_font_data.rs`) + soporte opcional para `fonts/<nombre>.json` + PNG, motor puro de layout headless (`bitmap_text.rs`: `\n`, word-wrap, `left`/`center`/`right`), render GPU en 1 draw call por texto reutilizando el shader de sprites con caché `TextGlCache` y fallback `egui::Mesh` (`renderer_text.rs`) en `rusti-player`, `viewport.rs` y FBOs (`renderer_surfaces.rs`), 5 opcodes en `Apariencia` de `assets/blocks_catalog.json` y suite `v035_tests.rs`.

---

## Backlog de Rendimiento, Exportación y Backends (futuro)

1. **Exportación standalone en < 1 s:** reutilizar un `rusti-player.exe` (`--release`) precompilado por versión en lugar de invocar `cargo build --release` en cada exportación.
2. **Sprite Batching en GPU (`glow`):** agrupar sprites contiguos con misma textura y `blend_mode` en 1 solo VBO/draw call.
3. **Compilador de bloques a Bytecode (`Vec<Op>` + variables indexadas):** traducir bloques en < 1 ms al pulsar Play para eliminar búsquedas en `HashMap<String, _>` por tick y mejorar FPS en pruebas con cientos/miles de instancias.
4. **Perfilador en vivo y backends futuros:** métricas `vm_ms`/`render_ms`/instancias/draw calls, exportador HTML5 vía WebGL2 (WASM reutilizando `glow`) y backend `wgpu` opcional (Vulkan/DX12/Metal).

---

## Fase 4 — Bloque C: Sprites/Animaciones (XML/Atlas) y Escenas + Tilemap tipo GameMaker (`rusti-editor` + `rusti-player`)

- [ ] **Tarea 4.1 — Sistema de disfraces + Importador XML (`TextureAtlas` Sparrow/Starling) y SpriteStrips:** gestión de disfraces por objeto (importar PNG/SVG, renombrar, duplicar, borrar) + parser XML ligero en `rusti-player` que lea `<SubTexture name x y width height frameX frameY/>` y guarde animaciones nombradas con `fps` propio (Delta Time) en `object.json`.
- [ ] **Tarea 4.2 — Editor nativo de Animaciones, Pivote y Nine-Slice en `rusti-editor`:** vista previa animada en vivo, importador visual de XML/SpriteStrip, selector de pivote (`ox, oy`), edición de Nine-Slice y hitbox superpuesta sobre el frame real.
- [ ] **Tarea 4.3 — Editor Vectorial Clásico (Base SVG) en `rusti-editor`:** lienzo vectorial con zoom/rejilla y herramientas de creación (rectángulo, círculo/elipse, línea, relleno y borde) que guarde archivos `.svg` limpios 100% compatibles con el rasterizador de `rusti-player/src/costume.rs`.
- [ ] **Tarea 4.4 — Editor Vectorial Clásico (Selección, Capas y `<path>` Bézier):** seleccionar, mover, escalar, rotar, ordenar capas adelante/atrás, duplicar/borrar formas, herramienta de trazo/curvas Bézier (`<path>`) y `Ctrl+Z`.
- [ ] **Tarea 4.5 — Múltiples Escenas (Rooms) con capas por `depth`:** añadir `rooms/<nombre>.room.json` con resolución configurable (`640×480`, `1280×720`, etc.), lista de capas (`Background`, `Tilemap`, `Instances`, `GUI`) y opcode `room_goto`.
- [ ] **Tarea 4.6 — Editor nativo de Escenas (Rooms) en `rusti-editor`:** crear/editar salas, configurar resolución, gestionar capas por `depth` y colocar/mover instancias iniciales visualmente.
- [ ] **Tarea 4.7 — Editor nativo de Tilemap tipo GameMaker en `rusti-editor`:** paleta de tilesets de imagen (recorte por grid + flip/mirror/rotate) y herramientas de pintura (brocha, goma, relleno) por capa.
- [ ] **Tarea 4.8 (Futura) — Compilador AOT Bloques → Rust (`.rs` → `.exe`):** una vez el catálogo de bloques esté estable, transpilar los scripts de bloques a código Rust nativo para compilar ejecutables finales `.exe` de máximo rendimiento sin overhead de VM.

