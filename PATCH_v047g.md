# Parche `v0.4.7g` — Coerción booleano ↔ número en `val_equals` y ruta rápida sin asignaciones en Bytecode

Este archivo documenta los cambios exactos realizados en el motor Rusti para el **Parche `v0.4.7g`**, 100% genéricos y aplicables a cualquier proyecto Rusti.

## Problemas reales que resuelve

1. **Comparaciones `bool == 1` / `bool == 0` fallaban en `operator_equals` / `operator_neq`:**
   - `val_equals` convertía ambos lados a `String` con `val_to_str` (`true` → `"true"`) y llamaba `.parse::<f64>()`, que fallaba. Como resultado, `sensing_key_just_pressed(...) == 1`, `sensing_keypressed(...) == 1`, `instance_exists(...) == 1/0` y cualquier reportero booleano comparado con `1`/`0` devolvía siempre `false` (bloqueando saltar/avanzar diálogos, menús y comprobaciones de existencia).
   - La cadena vacía `""` sigue siendo distinta de `0` (`!val_equals("", 0)`), y `true == "true"` sigue funcionando.
2. **Asignaciones innecesarias de `String` y `Value` en el hot path de la Bytecode VM:**
   - `val_equals` ahora usa `val_as_f64` sin llamar a `format!` ni `.parse::<f64>()` para números y booleanos.
   - `bytecode_expr.rs` añade ruta rápida numérica en `eval_expr_eq` y helpers `eval_map_get_ref`/`eval_obj_var_ref` que evitan clonar claves `ConstStr`.

## Archivos modificados

| Archivo | Cambio exacto |
|---|---|
| [vm_helpers.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_helpers.rs) | Añadido `val_as_f64` y actualizado `val_equals` sin asignaciones para `Number`/`Bool` y coerción `true↔1`, `false↔0`. |
| [bytecode_expr.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/bytecode_expr.rs) | Ruta rápida numérica en `eval_expr_eq` y helpers `eval_map_get_ref`/`eval_obj_var_ref` sin clonar `ConstStr`. |
| [lib.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/lib.rs) | `RUSTI_VERSION = "v0.4.7g"` y registro de `v047g_tests`. |
| [v047f_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/v047f_tests.rs) | Comprobación de versión relajada a `starts_with("v0.4.7")`. |
| [v047g_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/v047g_tests.rs) | Tests de coerción booleano↔número, igualdad numérica y no-coerción `"" != 0`. |
| [NATIVE_TASKS.md](file:///C:/Users/Usuario/Rusti/NATIVE_TASKS.md) | Registrado `[x] Parche v0.4.7g`. |

