# Parche `v0.4.7f` — Índice `by_template` en `InstancePool`, mapa O(1) de plantillas y Bytecode nativo extendido

Este archivo documenta los cambios exactos realizados en el motor Rusti para el **Parche `v0.4.7f`**, todos 100% genéricos y reutilizables en cualquier proyecto Rusti (sin ninguna lógica específica de un juego).

## Problemas reales que resuelve

1. **Escaneo lineal + `sort_unstable()` en cada consulta de instancia:**
   - `resolve_target_instance_ids` en `vm_object_sense.rs` escaneaba linealmente todas las instancias vivas (`pool.items.values()`), reservaba un `Vec<u64>` y llamaba a `sort_unstable()` en **cada** `sensing_object_var`, `instance_set_var`, `instance_count` e `instance_nth_id`, además de buscar la plantilla linealmente en `self.templates`.
2. **Clonado completo de `BlockDef` y `FallbackBlock` en Bytecode VM:**
   - Operadores y bloques muy frecuentes (`operator_neq`, `operator_gte`, `operator_lte`, `operator_join`, `operator_letter_of`, `operator_length`, `instance_my_id`, `map_get`, `map_set`, `sensing_object_var`, `instance_set_var`, `sensing_key_just_pressed`, `sensing_key_just_released`) caían a `FallbackBlock`, donde además se clonaban ambos `HashMap`s de `inputs` y `fields` en cada ejecución.

## Archivos modificados

| Archivo | Cambio exacto |
|---|---|
| [instances.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/instances.rs) | Índice `by_template: HashMap<usize, Vec<u64>>` ordenado en `InstancePool` + helpers `remove(id)` y `live_ids_by_template(tpl_idx)` actualizados en `spawn_immediate`, `insert_reserved`, `remove`, `clear` y `clear_keep_ids` (338 líneas ≤ 350). |
| [vm.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm.rs) | Mapa `template_idx_map: HashMap<String, usize>` para `find_template_idx` O(1) en `from_project`/`reset` y uso de `pool.remove(vid)` en `flush_deferred_ops` (346 líneas ≤ 350). |
| [vm_object_sense.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_object_sense.rs) | Uso de `live_ids_by_template`, ruta rápida sin reserva de memoria en `resolve_target_instance_id` y helpers compartidos `eval_object_var_val` / `exec_instance_set_var_val` (311 líneas ≤ 350). |
| [project_types.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/project_types.rs) | `#[derive(PartialEq)]` en `BlockDef`. |
| [bytecode.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode.rs) | Nuevas variantes `ExprOp` (`Neq`, `Lte`, `Gte`, `Join`, `LetterOf`, `StrLen`, `MyId`, `MapGet`, `ObjectVar`, `KeyJustPressed*`, `KeyJustReleased`) y `Op` (`MapSet`, `InstanceSetVar`); `FallbackBlock` guarda `Arc<BlockDef>` pre-compilado (312 líneas ≤ 350). |
| [bytecode_compiler.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode_compiler.rs) | Conecta `c_ext_rep`/`c_ext_stmt` y `FallbackBlock(Arc<BlockDef>)` (350 líneas ≤ 350). |
| [bytecode_compiler_ext.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode_compiler_ext.rs) | Compilación nativa de los nuevos operadores, mapas, `sensing_object_var`, `instance_set_var`, `instance_my_id` y teclas `just_pressed`/`just_released` (74 líneas ≤ 350). |
| [bytecode_expr.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode_expr.rs) | Evaluación nativa de las nuevas variantes `ExprOp` y `FallbackBlock(Arc<BlockDef>)` sin búsqueda ni clonado de `HashMap` (289 líneas ≤ 350). |
| [bytecode_vm.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode_vm.rs) | Ejecución nativa de `Op::MapSet`, `Op::InstanceSetVar` y `Op::FallbackBlock { block: Arc<BlockDef> }` (279 líneas ≤ 350). |
| [vm_eval.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_eval.rs) | Extraído `eval_reporter_block` para invocar reportes `FallbackBlock` sin clonar `BlockDef` (336 líneas ≤ 350). |
| [lib.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/lib.rs) | `RUSTI_VERSION = "v0.4.7f"`, módulo `bytecode_compiler_ext` y suite `v047f_tests` (342 líneas ≤ 350). |
| [v047e_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/v047e_tests.rs) | Comprobación de versión relajada a `starts_with("v0.4.7")`. |
| [v047f_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/v047f_tests.rs) | Tests de `find_template_idx`, índice `by_template` en `InstancePool` y ejecución nativa en bytecode de `map_set`, `map_get`, `operator_join`, `operator_gte`, `operator_letter_of`, `sensing_object_var` e `instance_set_var`. |
| [NATIVE_TASKS.md](file:///C:/Users/Usuario/Rusti/NATIVE_TASKS.md) | Registrado `[x] Parche v0.4.7f`. |

