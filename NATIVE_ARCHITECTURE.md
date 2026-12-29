# Rusti Native Architecture

Mapa de crates y flujo de datos para el editor 100% nativo en Rust (`eframe`/`egui` + OpenGL `glow`).

## Mapa de Crates del Workspace (`C:\Users\Usuario\Rusti`, target `F:\Rusti-target`)

| Crate | Rol | Backend / Dependencias clave |
|---|---|---|
| `rusti-player` | Núcleo compartido del motor 2D: cargador `.rusti`, física/hitboxes, VM de bloques, Delta Time, rasterizador SVG/PNG y binario runner OpenGL. | Librería headless (`default-features = false`) + binario `eframe` `Renderer::Glow` (sin `wgpu`). |
| `rusti-blocks` | Editor visual de bloques estilo Scratch en `egui::Painter` desacoplado de OpenGL; lee `assets/blocks_catalog.json` y `HashMap<String, BlockDef>`. | `egui`, `serde_json`, `rusti-player` (headless). Cero `Rc`/`RefCell`. |
| `rusti-editor` | Aplicación nativa del editor: árbol de objetos, Inspector (transform + hitbox), lienzo `rusti-blocks`, viewport embebido, recarga en vivo MCP y temas Oscuro/OLED/Claro. | `eframe` (`Renderer::Glow`), `rusti-player` (headless), `rusti-blocks`, `rfd`. |
| `rusti-mcp` | Servidor MCP JSON-RPC 2.0 (**34 herramientas** + `simulate_steps` sobre `rusti-player` headless; ver [MCP_GUIDE.md](MCP_GUIDE.md)). | Intacto. No acoplar a GUI ni OpenGL. |
| `rusti-desktop` | Shell WebView2 del editor JS heredado (`F:\Rusti-mod\penguinmod-gui`). | Intacto hasta completar la migración nativa. |
| `rusti-core` / `rusti-runtime` | Prototipo standalone archivado. | Intactos (compilan y pasan sus tests). |

## Flujo de Datos

```text
Carpeta .rusti en disco
  (project.rusti.json, objects/<Name>/{object.json, blocks.json, costumes/, sounds/}, tilemaps/)
        │
        ├──► rusti-mcp (JSON-RPC IA: leer/editar/validar/simular en disco)
        │         │ (cambio de firma mtime+tamaño detectado cada 1.2 s)
        │         ▼
        ├──► rusti-editor (eframe::Renderer::Glow, ventana maximizada)
        │      ├── project_io.rs  ──► lee/guarda object.json y lanza rusti-player.exe
        │      ├── inspector.rs   ──► edita transform + hitbox opcional
        │      ├── rusti-blocks   ──► renderiza/edita HashMap<String, BlockDef> + blocks_catalog.json
        │      └── viewport.rs    ──► ejecuta rusti_player::RustiEngine embebido (▶ Play / ■ Stop)
        │
        └──► rusti-player.exe (runner independiente maximizado, OpenGL glow)
```

## Reglas para NO Romper `rusti-mcp` ni el Formato `.rusti`

1. **Fuente única de verdad en disco:** toda edición en `rusti-editor` (Inspector, bloques, sprites, escenas) debe preservar el esquema `.rusti`:
   - `project.rusti.json` con `format: "rusti-project"`, `objectsOrder`, `settings` y `extensions`.
   - `objects/<Name>/object.json` con `name`, `isStage`, `hitbox`, `costumes[]`, `sounds[]` y campos extra preservados al guardar.
   - `objects/<Name>/blocks.json` como diccionario Scratch 3.0 por ID (`HashMap<String, BlockDef>` con `opcode`, `parent`, `next`, `inputs`, `fields`, `shadow`, `topLevel`).
2. **Sin `wgpu`:** usar exclusivamente `eframe::Renderer::Glow` (`glow` / `egui_glow`).
3. **Sin `Rc`/`RefCell` ni referencias circulares:** usar siempre mapas por ID (`HashMap<String, BlockDef>` o `HashMap<u64, Instance>`) y colas diferidas para crear/destruir instancias.
4. **Catálogo sincronizado:** cualquier opcode nuevo añadido a `rusti-player/src/vm.rs` debe declararse en `assets/blocks_catalog.json` para aparecer automáticamente en `rusti-blocks`.
5. **Módulos cortos:** ningún archivo `.rs` nuevo debe superar ~350 líneas; mantener `rusti-player` compilable con `--no-default-features` para no romper `rusti-mcp`.
6. **Almacenamiento en `F:`:** compilar siempre con `target-dir = "F:/Rusti-target"` y `TEMP/TMP = F:\Tools\tmp`, manteniendo `C:` libre y `penguinmod-vanilla` intacto.
7. **Versión visible en cada parche:** actualizar `RUSTI_EDITOR_VERSION` en `crates/rusti-editor/src/main.rs` en cada tarea o parche para identificar al instante la build abierta en el título de la ventana y barra superior.

