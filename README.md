# Rusti — Motor 2D/Apps y Editor Visual en Rust

Motor y editor visual 100% nativo en **Rust** (`wgpu` + `egui`), inspirado en los bloques de **PenguinMod**, diseñado para ser rápido, sin lag, fácil de organizar y con **servidor MCP nativo**.

## Estructura

- `crates/rusti-core`: Formato de proyecto (`rusti.toml`, escenas, objetos, scripts de bloques JSON), AST, validador y buscador global.
- `crates/rusti-runtime`: Motor 2D/Apps nativo con ejecutor rápido de bloques, colisiones AABB, input y eventos.
- `crates/rusti-editor`: Editor visual 100% Rust con tema oscuro suave, bloques minimalistas, jerarquía de objetos por carpetas, inspector, viewport interactivo y búsqueda global (`Ctrl+K`).
- `crates/rusti-mcp`: Servidor MCP nativo (stdio JSON-RPC) para que agentes de IA puedan inspeccionar, buscar, editar y simular proyectos.
- `examples/demo_2d`: Proyecto 2D jugable de ejemplo.

## Comandos

```powershell
# Abrir el editor con el proyecto demo
cargo run -p rusti-editor -- examples/demo_2d

# Ejecutar tests del motor y el core
cargo test --workspace

# Ejecutar el servidor MCP apuntando al demo
cargo run -p rusti-mcp -- --project examples/demo_2d
```

