# Parche `v0.4.7e` — Bloques de instancias cruzadas + Bytecode `while`/`break`/`continue`

Este archivo documenta los cambios exactos realizados en el motor Rusti para el **Parche `v0.4.7e`**, todos 100% genéricos y visuales en el catálogo de bloques (sin ninguna lógica específica de un juego).

## Problemas reales que resuelve

1. **Inicialización y comunicación entre instancias dinámicas (`instance_create` + configuración en el mismo tick / `with`):**
   - Antes, al crear una instancia con `instance_create` (creación diferida al final del tick), no existía bloque visual para fijar variables o atributos (`depth`, `alpha`, `visible`, `x`, `y`) sobre esa nueva instancia ni sobre todas las instancias de una plantilla, y `event_on_create` sobrescribía cualquier estado previo.
   - Tampoco se podía iterar visualmente por las instancias de una plantilla (`instance_nth_id`) ni consultar/destruir por nombre de plantilla en `instance_exists` / `instance_destroy`.
2. **Rendimiento Bytecode VM en scripts con bucles `while` / `repeat_until` / `break` / `continue`:**
   - Cualquier script que usara `control_while`, `control_repeat_until`, `control_break` o `control_continue` caía a `fallback_only = true` (intérprete JSON lento), bajando los FPS en escenas grandes.

## Archivos modificados

| Archivo | Cambio exacto |
|---|---|
| [blocks_catalog.json](file:///C:/Users/Usuario/Rusti/assets/blocks_catalog.json) | Añadidos 3 bloques en categoría `instances`: `instance_set_var` (`fijar variable [NAME] de [TARGET] a [VALUE]`), `instance_set_attr` (`fijar atributo [ATTR] de [TARGET] a [VALUE]`) e `instance_nth_id` (`ID de instancia # [INDEX] de [OBJECT]`). |
| [instances.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/instances.rs) | Campo `pending_init: HashMap<u64, Vec<(bool, String, Value)>>` en `InstancePool` (limpiado en `clear` y `clear_keep_ids`). |
| [vm_object_sense.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_object_sense.rs) | Resolución unificada por ID vivo, ID en cola `DeferredOp::Create`, `"esta"` o nombre de plantilla; ejecución de `instance_set_var`, `instance_set_attr`, `instance_nth_id`, `apply_pending_init`, `eval_instance_exists_any`, `eval_instance_count_any` y lectura pendiente en `sensing_object_var`/`sensing_object_attr`. |
| [vm.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm.rs) | En `flush_deferred_ops`: tras disparar `event_on_create` de una instancia recién creada, aplica `self.apply_pending_init(id)` respetando el orden FIFO. |
| [vm_exec.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_exec.rs) | Despacho de `instance_set_var`, `instance_set_attr` y soporte de nombre de plantilla en `instance_destroy`. |
| [vm_eval.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_eval.rs) | `instance_exists` acepta tanto ID numérico como nombre de plantilla (incluyendo instancias en cola); `instance_count` cuenta vivas + en cola. |
| [bytecode.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode.rs) | Movido `script_requires_fallback` aquí, permitiendo compilar `control_while`, `control_repeat_until`, `control_break` y `control_continue` a bytecode nativo. |
| [bytecode_compiler.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode_compiler.rs) | `loop_stack` en `ScriptCompiler` y emisión directa de `Op::Jump`/`Op::JumpIfFalse` para `control_while`, `control_repeat_until`, `control_break` y `control_continue` (345 líneas ≤ 350). |
| [bytecode_vm.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode_vm.rs) | Contador `loop_iters` en saltos hacia atrás respetando `MAX_LOOP_ITERS_PER_TICK` incluso dentro de `control_all_at_once`. |
| [lib.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/lib.rs) | `RUSTI_VERSION = "v0.4.7e"` y registro de `v047e_tests`. |
| [v047e_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/v047e_tests.rs) | Tests de regresión de `pending_init` post-`Create_0`, `instance_nth_id` y `while`+`break` en bytecode nativo. |
| [NATIVE_TASKS.md](file:///C:/Users/Usuario/Rusti/NATIVE_TASKS.md) | Registrado `[x] Parche v0.4.7e`. |

