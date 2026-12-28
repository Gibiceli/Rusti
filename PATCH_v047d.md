# Parche `v0.4.7d` — Registro de cambios (`rusti-player`)

Este archivo documenta de forma exacta qué se modificó en el motor Rusti durante el **Parche `v0.4.7d`**, qué problema real resolvía cada cambio y cómo verificarlo. No se modificó `rusti-editor`, `rusti-mcp` ni `assets/blocks_catalog.json`.

## Resumen de causas raíz detectadas

Al ejecutar un proyecto grande con >1,500 variables globales (`projects/pink_fight_transpiled`, transpilado desde `pink-fight`):
1. **`map_get`/`map_set`, `operator_join` y textos numéricos fallaban con floats enteros:** `serde_json::json!(1.0).to_string()` devuelve `"1.0"` en lugar de `"1"`, provocando fallos de búsqueda en mapas (`"1"` vs `"1.0"`), nombres de disfraces inexistentes (`"spr_headkris_0.0"` en lugar de `"spr_headkris_0"`) y valores numéricos con `.0`.
2. **Barra inferior blanca y caída a `10 FPS · dt 100.0 ms` (incluyendo lag de `Esc`):** `show_bottom_hud` ordenaba, concatenaba y maquetaba sin límite **todas** las variables de `Stage` dentro de un único `egui::Label` envuelto en `TopBottomPanel::bottom`. Con ~1,587 variables globales eso generaba un texto de decenas de miles de caracteres por frame, desbordando la barra inferior en blanco y consumiendo ~80 ms/frame en debug.

## Archivos modificados

| Archivo | Cambio exacto |
|---|---|
| [vm_helpers.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/vm_helpers.rs#L165-L181) | En `val_to_str(v: &Value)`: si `Value::Number` es un `f64` finito con `fract() == 0.0` y `abs() < 2^53`, devuelve `"0"` (si `== 0.0`, evitando `"-0"`) o `format!("{:.0}", f)` en lugar de `"1.0"`. |
| [player_hud.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/player_hud.rs#L147-L187) | En `show_bottom_hud`: muestra como máximo `6` variables de `Stage` más `· (+N más)` si hay más, y renderiza el resumen con `egui::Label::new(label_text).truncate()` en una sola línea. |
| [lib.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/lib.rs#L26) | `RUSTI_VERSION` actualizado de `"v0.4.7c"` a `"v0.4.7d"` y registro de `#[cfg(test)] mod v047d_tests;`. |
| [v047d_tests.rs](file:///C:/Users/Usuario/Rusti/crates/rusti-player/src/v047d_tests.rs) | Tests unitarios `v047d_val_to_str_strips_integral_dot_zero` y `v047d_map_keys_match_float_and_int_strings`. |
| [NATIVE_TASKS.md](file:///C:/Users/Usuario/Rusti/NATIVE_TASKS.md) | Añadida la entrada `[x] Parche v0.4.7d` enlazando a este archivo. |

## Cambios fuera del repo (solo en `F:\Tools\tmp\gml_transpiler`)

Además del parche mínimo en `rusti-player`, en el transpilador externo (`GmlCompiler.cs` y `Program.cs`) se aplicaron mejoras locales para que la réplica de `pink-fight` muestre sprites, HUD y profundidades fieles:
- Herencia de `obj_heroparent` hacia `obj_herokris`, `obj_herosusie` y `obj_heroralsei`.
- Inlining de helpers clave (`scr_charbox`, `scr_enemy_object_init`, `scr_monster_makeinstance`, `scr_monster_statreset`, `scr_monster_actreset`, `scr_monstersetup` rama Pink `118`, `scr_battle_sprite_set/reset`, `scr_enemyblcon`, `scr_moveheart`, `scr_selectionmatrix`, `scr_spellinfo_all`, `scr_turntimer`).
- `OwnerSprites` por objeto (corrigiendo la pérdida de sprites compartidos), `draw_dyn_spr` por objeto, evaluación constante de `S.scr_84_get_sprite(...)`, `looks_hide` en `Create_0` + `visible: false` por defecto en objetos GML con `Draw_0`, inversión de `depth` (GML → Rusti), fuentes/tamaños reales (`fnt_main`/`fnt_mainbig`/`fnt_8bit`/`fnt_small`) y stats reales `240/290/210`.

## Verificación

- `cargo test --workspace` (con `F:\Tools\rust-dlltool` al inicio de `PATH` y `TEMP`/`TMP` en `F:\Tools\tmp`).
- `cargo build -p rusti-player` (perfil `debug` en `F:\Rusti-target\debug\rusti-player.exe`).
- Re-ejecución de `GmlToRusti.exe` (`Orphans=0`, `ParseErrors=0`), `rusti-mcp validate_project` (`valid: true`, `issue_count: 0`) y capturas reales de `rusti-player.exe` comparadas contra `scratch/orig/`.

