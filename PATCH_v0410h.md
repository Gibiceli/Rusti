# Notas del parche `v0.4.10h` — Sincronización MCP en vivo, Auto-guardado, Recientes, Carga asíncrona y Compatibilidad

## 1. Sincronización en vivo para MCP / cambios externos (sin reiniciar el editor)
- **Detección automática más rápida y completa (`300 ms`):** [mcp_sync.rs](file:///home/zerpaz/Rusti/crates/rusti-editor/src/mcp_sync.rs) compara directamente todos los archivos relevantes (`project.rusti.json`, `rooms/`, `tilemaps/`, `fonts/`, `sounds/`, `backgrounds/`, `objects/`).
- **Bloques animados en vivo:** al actualizar el script abierto desde una herramienta externa (como `rusti-mcp`), [block_anim.rs](file:///home/zerpaz/Rusti/crates/rusti-blocks/src/block_anim.rs) interpola suavemente el desplazamiento de los bloques que cambian de sitio y resalta con un brillo escalonado los bloques recién construidos sin mover la cámara (`pan`/`zoom`).
- **Tolerancia a escrituras en curso:** si el proyecto está temporalmente incompleto mientras la IA escribe varios archivos, el editor espera y reintenta en el siguiente ciclo de `300 ms`.
- **Barra superior de confirmación:** al detectar cambios dentro de la carpeta del proyecto aparece un aviso en la parte superior con:
  - **Guardar los cambios:** acepta y confirma la versión actual como base oficial del proyecto (también guarda cualquier cambio local pendiente y sella `rustiVersion`).
  - **Descartar los cambios:** restaura tanto la sesión temporal como la carpeta del proyecto al respaldo previo capturado antes del primer cambio externo.
  - **Aplicar conflictos** *(cuando el mismo archivo tenía cambios locales sin guardar y cambios externos simultáneos)*.

## 2. Auto-guardado configurable (carpeta, tiempo y cantidad)
- Nuevo botón **`Auto`** en la barra superior de `rusti-editor`.
- Configura en [autosave.rs](file:///home/zerpaz/Rusti/crates/rusti-editor/src/autosave.rs) y [editor_prefs.rs](file:///home/zerpaz/Rusti/crates/rusti-editor/src/editor_prefs.rs):
  - **Activar / desactivar** auto-guardado automático.
  - **Intervalo de tiempo:** de `10 s` a `3600 s` (presets rápidos: `30 s`, `1 min`, `2 min`, `5 min`, `10 min`).
  - **Cantidad máxima de copias:** de `1` a `100` (elimina automáticamente las copias `autosave_*` más antiguas).
  - **Carpeta dedicada:** por defecto `<proyecto>/.rusti_autosave/` (o `~/.config/rusti/autosaves/<nombre>/` en sesiones sin guardar), con opción para elegir otra carpeta, abrirla en el explorador o crear una copia inmediata.
- Las copias se generan en segundo plano sin bloquear el editor y evitan recursión sobre `.git` y `.rusti_autosave`.

## 3. Ventana de Proyectos recientes al pulsar «Abrir»
- Al pulsar **`Abrir`** en la barra superior se muestra el modal **Proyectos recientes** ([project_modals_extra.rs](file:///home/zerpaz/Rusti/crates/rusti-editor/src/project_modals_extra.rs)).
- Lista nombre, versión registrada (resalta proyectos antiguos en ámbar), ruta completa y última apertura, junto con botones para **Examinar carpeta...**, **Quitar** y **Limpiar inexistentes**.
- La lista y la configuración de auto-guardado se guardan en `~/.config/rusti/editor_prefs.json` (`%APPDATA%/Rusti/editor_prefs.json` en Windows).

## 4. Carga asíncrona con pantalla «Cargando...» animada
- Abrir proyectos grandes ya no congela la ventana: [project_loader.rs](file:///home/zerpaz/Rusti/crates/rusti-editor/src/project_loader.rs) realiza la copia a `work_dir`, la reparación opcional, la lectura de objetos/escenas/recursos y el orden de carpetas en un hilo en segundo plano.
- Mientras tanto se muestra un overlay centrado con **`Cargando...`**, nombre del proyecto, fase actual, reloj transcurrido, anillo giratorio animado y barra deslizante.

## 5. Aviso de proyectos creados en versiones antiguas
- Antes de abrir un proyecto (tanto desde **Abrir** / **Recientes** como por línea de comandos), [project_compat.rs](file:///home/zerpaz/Rusti/crates/rusti-editor/src/project_compat.rs) comprueba `rustiVersion` en `project.rusti.json` y detecta campos faltantes (`formatVersion`, listas principales, claves de `settings`, `blocks.json`).
- Si el proyecto es antiguo (o carece de `rustiVersion`), muestra un aviso con 3 opciones:
  - **Cancelar**
  - **Intentar reparar** *(crea primero un respaldo completo `backup_pre_repair_*` en la carpeta de auto-guardado, rellena los campos faltantes sin perder datos y actualiza `rustiVersion`)*
  - **Entrar de todas formas** *(lo abre sin modificar la versión guardada en disco)*
- Los proyectos nuevos y los que guardes desde ahora incluyen automáticamente `"rustiVersion"`.
