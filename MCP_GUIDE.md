# Guía de `rusti-mcp` para Agentes de IA y Desarrolladores (`v0.4.7j`)

Guía de referencia rápida para evitar confusiones al editar proyectos `.rusti` usando **`rusti-mcp`** (servidor **MCP JSON-RPC 2.0 por stdio**, 100% headless, sin GUI ni OpenGL).

---

## 1. Conexión MCP (`stdio` JSON-RPC 2.0)

El binario se compila con `cargo build -p rusti-mcp` (en Windows: `F:\Rusti-target\debug\rusti-mcp.exe`; en Linux tras `./scripts/build_linux.sh`: `./dist/linux/rusti-mcp`).

Acepta `--project /ruta/al/proyecto` (o variable de entorno `RUSTI_PROJECT`); además, casi todas las herramientas aceptan `project_path` por llamada.

### Ejemplo de configuración para clientes MCP

**Windows:**
```json
{
  "mcpServers": {
    "rusti": {
      "command": "F:\\Rusti-target\\debug\\rusti-mcp.exe",
      "args": ["--project", "C:\\ruta\\a\\mi_juego"]
    }
  }
}
```

**Linux (Void Linux):**
```json
{
  "mcpServers": {
    "rusti": {
      "command": "/ruta/a/Rusti/dist/linux/rusti-mcp",
      "args": ["--project", "/ruta/a/mi_juego"]
    }
  }
}
```

---

## 2. Flujo de trabajo recomendado para IAs

1. **Inspeccionar:** llama a `project_info`, `list_rooms`, `list_objects`, `list_tilemaps`, `list_sounds` y `list_fonts`.
2. **Consultar opcodes reales:** llama a `get_blocks_catalog` (opcionalmente filtrando por `category`) **antes** de inventar opcodes o nombres de `inputs`/`fields`.
3. **Editar con herramientas atómicas:** usa `upsert_object`, `upsert_sprite_rml`, `import_frame`, `upsert_script`, `upsert_tilemap`, `upsert_room`, `upsert_sound`, `upsert_font` y `update_project_settings`.
4. **Validar estrictamente:** llama a `validate_project` y corrige cualquier error hasta obtener `valid: true` y `issue_count: 0`.
5. **Simular sin abrir ventana:** usa `simulate_steps` con `steps`, `dt`, `keys_down` y `mouse_x`/`mouse_y`/`mouse_down` para verificar posiciones, variables y colisiones.
6. **Verificar visualmente con capturas de pantalla** (ver [Sección 5](#5-capturas-de-pantalla-para-verificación-visual)).

---

## 3. Las 34 herramientas disponibles (`tools/list`)

| Grupo | Herramientas |
| --- | --- |
| **Proyecto y catálogo** (3) | `project_info`, `update_project_settings`, `get_blocks_catalog` |
| **Escenas (`Rooms`)** (5) | `list_scenes`, `list_rooms`, `read_room`, `upsert_room`, `delete_room` |
| **Objetos e Hitbox** (5) | `list_objects`, `read_object`, `upsert_object`, `delete_object`, `update_hitbox` |
| **Sprites `.rml` y frames** (3) | `read_sprite_rml`, `upsert_sprite_rml`, `import_frame` |
| **Scripts de bloques** (5) | `list_scripts`, `read_script`, `upsert_script`, `delete_script`, `arrange_script` |
| **Tilemaps** (4) | `list_tilemaps`, `read_tilemap`, `upsert_tilemap`, `delete_tilemap` |
| **Sonidos** (3) | `list_sounds`, `upsert_sound`, `delete_sound` |
| **Fuentes bitmap/TTF** (3) | `list_fonts`, `upsert_font`, `delete_font` |
| **Búsqueda, validación y simulación** (3) | `search_project`, `validate_project`, `simulate_steps` |

> Si usas bloques de extensiones (`sys_files`, `debug_engine`, `loading_screen`, etc.), habilita primero sus IDs en `project.rusti.json["extensions"]`.

---

## 4. Formatos propios de Rusti (lo que más confunde a las IAs)

### A. Sistema de coordenadas y reglas de runtime
- **Origen centrado:** `(0, 0)` es el centro lógico de la escena/pantalla; **`+X` es derecha y `+Y` es arriba** (opuesto a coordenadas de pantalla en otros motores).
- **Resolución lógica vs tamaño de escena:** `settings.stageWidth × settings.stageHeight` fija la cámara/viewport y `Draw GUI`; cada sala (`rooms/*.room.json`) puede medir hasta **`32768 × 32768 px`**.
- **Coerción en bloques:** `true == 1` y `false == 0` en comparaciones numéricas/booleanas (`operator_equals`/`operator_neq`).
- **Enteros sin `.0`:** `val_to_str` convierte `1.0 → "1"` y `-0.0 → "0"` (importante para claves de mapas y nombres de frames/disfraces).
- **Instancias:** `spawnOnStart: true` crea una instancia automáticamente al entrar a la sala (o usa la capa `Instances` de la sala). No hay `Rc`/`RefCell`: todo se enlaza por ID.

### B. Scripts (`blocks.json` y `scripts/*.blocks.json`)
Formato Scratch 3.0 por ID. `upsert_script` valida estrictamente contra `blocks_catalog.json`, auto-ordena las raíces `(x, y)` y sincroniza `nodes[]` en `object.json`.

- **Literal de texto:** `[1, [10, "hola"]]`
- **Literal numérico:** `[1, [4, "120"]]`
- **Bloque encajado (reportero/booleano/SUBSTACK):** `[2, "id_del_bloque_hijo"]`

```json
{
  "hat_1": {
    "opcode": "event_whenflagclicked",
    "next": "mv_1",
    "parent": null,
    "inputs": {},
    "fields": {},
    "topLevel": true
  },
  "mv_1": {
    "opcode": "motion_changexby",
    "next": null,
    "parent": "hat_1",
    "inputs": {
      "DX": [1, [4, "10"]]
    },
    "fields": {},
    "topLevel": false
  }
}
```

### C. Sprites `.rml` (`objects/<Nombre>/sprite.rml`)
Formato de texto plano propio de Rusti (*Rusti Motion Layout*). `upsert_sprite_rml` lo valida y crea el nodo `Sprite` en `object.json` si falta.

```text
rml 1

settings {
    smooth = false
    svg_scale = auto
    nine_slice = none
}

category "idle" {
    fps = 12
    loop = loop
    pivot = auto
    hitbox = rect 32 48 0 0 false false
    sensor "espada" rect 24 18 22 0 true true
    frame "frames/idle_0.png"
}
```

Valores clave:
- `smooth`: `auto` | `true` | `false`
- `svg_scale`: `auto` | `1` | `2` | `4` | `8`
- `nine_slice`: `none` | `<l> <r> <t> <b>`
- `loop`: `loop` | `once` | `pingpong`
- `pivot`: `auto` | `<px>, <py>`
- `hitbox`: `none` | `rect <w> <h> <ox> <oy> <trigger> <debug>` | `circle <r> <ox> <oy> <trigger> <debug>`
- `sensor`: `sensor "<nombre>" rect <w> <h> <ox> <oy> <enabled> <trigger>` (o `circle <r> <ox> <oy> <enabled> <trigger>`)

### D. Escenas (`rooms/<Nombre>.room.json`)
Cuatro tipos de capa (`kind`): `background`, `tilemap`, `assets` e `instances`.

```json
{
  "name": "Nivel1",
  "width": 1280,
  "height": 720,
  "backgroundColor": [31, 41, 37, 255],
  "clampCamera": true,
  "layers": [
    { "name": "Fondo", "depth": 100, "visible": true, "kind": "background", "color": [31, 41, 37, 255], "parallaxX": 1.0, "parallaxY": 1.0, "tileX": false, "tileY": false, "offsetX": 0.0, "offsetY": 0.0 },
    { "name": "Mapa", "depth": 50, "visible": true, "kind": "tilemap", "tilemap": "mapa_1", "offsetX": 0.0, "offsetY": 0.0 },
    { "name": "Decoración", "depth": 20, "visible": true, "kind": "assets", "items": [] },
    { "name": "Instancias", "depth": 0, "visible": true, "kind": "instances", "items": [{ "object": "Jugador", "x": 0.0, "y": 0.0 }] }
  ]
}
```

### E. Tilemaps (`tilemaps/<Nombre>.tilemap.json`)
- `solidTiles`: array de IDs de tile sólidos (`> 0`).
- `transforms`: máscara de bits opcional por celda (`bit0 = flip_x`, `bit1 = flip_y`, `bits2..3 = rot_90` en `0..=3`).

```json
{
  "name": "mapa_1",
  "tileSize": 32.0,
  "cols": 15,
  "rows": 12,
  "tileset": "tiles/suelo.png",
  "solidTiles": [1],
  "palette": [
    { "id": 0, "name": "Vacío", "color": null, "solid": false },
    { "id": 1, "name": "Piedra", "color": "#4a5d54", "solid": true }
  ],
  "layers": [
    { "id": "colision", "name": "Colisión", "visible": true, "solid": true, "data": [0] }
  ]
}
```

*(En uso real, `data` tiene `cols * rows` elementos.)*

---

## 5. Capturas de pantalla para verificación visual

`rusti-mcp` es **100% headless** y **no incluye aún una herramienta MCP nativa tipo `take_screenshot`**. Sin embargo, las IAs con acceso a terminal o automatización de escritorio **sí pueden tomar capturas reales del juego en ejecución** para comprobar visualmente sprites, UI, `Draw GUI`, tilemaps y hitboxes:

1. Lanza `rusti-player` en modo ventana (puedes añadir `--show-hitboxes` para comprobar colisiones/sensores 1:1 o `--no-vsync` para pruebas de rendimiento):
   - **Windows:** `F:\Rusti-target\debug\rusti-player.exe "C:\ruta\proyecto" --windowed --show-hitboxes`
   - **Linux:** `./dist/linux/rusti-player /ruta/proyecto --windowed --show-hitboxes`
2. Espera ~1–2 s a que renderice y captura la ventana a un PNG:
   - **Windows (PowerShell):** usa `System.Drawing.Graphics::CopyFromScreen` (o `PrintWindow` con el HWND del proceso `rusti-player`) y guarda un `.png`.
   - **Linux (X11):** `import -window "$(xdotool search --name 'Rusti Player' | head -n1)" captura.png` o `scrot -u captura.png`.
   - **Linux (Wayland):** `grim captura.png` (o `grim -g "$(slurp)" captura.png`).
3. Cierra el proceso temporal de `rusti-player`, inspecciona el PNG y corrige cualquier fallo usando `rusti-mcp` → `validate_project` → `simulate_steps`.

*(Si tu agente no tiene acceso a pantalla/display, apóyate en `validate_project` y en los snapshots JSON de `simulate_steps`.)*

---

## 6. Convivencia en vivo con `rusti-editor`

- `rusti-editor` vigila `saved_path` **por archivo individual**.
- Cuando `rusti-mcp` modifica archivos que **no** tienen cambios locales sin guardar en el editor, `rusti-editor` los recarga automáticamente.
- Si existe un conflicto (por ejemplo sobre una escena en `dirty_rooms` o un script abierto editado sin guardar), el editor muestra una **barra de conflicto** y `*` en el título sin pisar el trabajo del usuario.
- Recomendación para IAs: evita editar `work_dir` temporal; apunta siempre a la carpeta real del proyecto (`saved_path`) con `project.rusti.json`.
