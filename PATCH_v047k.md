# Parche `v0.4.7k` — Motor de Audio Híbrido (Streaming + SFX), MP3 Nativo, Importación Asíncrona y Bloques de Ritmo/BPM

Fecha: 2026-12-28

## 1. Diagnóstico de los problemas reportados
1. **Música decodificada entera a RAM (`StaticSoundData`):** en `audio_async.rs`, canciones largas `.ogg`/`.wav` se cargaban completas a `Vec<Frame>` antes de sonar, tardando segundos y consumiendo decenas de MB de RAM.
2. **Lectura completa síncrona de `.wav` en el hilo principal:** `probe_wav_duration_secs` en `audio_track.rs` llamaba `std::fs::read(path)` solo para leer la cabecera RIFF/WAVE de 44 bytes.
3. **Retraso y salto de posición/volumen al dar `Play` o `Externo (F5)`:**
   - El reloj virtual `track.position` avanzaba mientras `AudioManager` y el archivo seguían cargando; al abrirse el dispositivo, arrancaba a mitad de pista con `Tween::default()` (`10 ms`) en vez de `0 ms`.
   - `fade_in_tween` no se desactivaba explícitamente (`None`), y `prewarm()` lanzaba un hilo sin límite por cada archivo de sonido.
4. **Cachés destruidas en `rusti-editor`:**
   - `StageViewport::reload_project()` reemplazaba todo `AudioEngine`, cerrando el `AudioManager` abierto y vaciando la caché de sonidos en cada cambio.
   - `SoundEditorState::reset_project()` vaciaba cachés de audio y waveform incluso cuando seguía siendo el mismo proyecto, y reconstruía el registro en cada frame.
5. **Importación lenta y bloqueante sin indicador:**
   - El botón global `Importar...` (`sound_panel.rs`) ejecutaba `import_audio_file()` de forma síncrona en el hilo de UI sin spinner ni barra de carga.
   - Los archivos `.mp3` se convertían a `.wav` sin comprimir (hasta 10× más grandes) aunque `kira 0.12.6` ya dispone de `symphonia-bundle-mp3` en `Cargo.lock`.
   - `load_wav_waveform()` cargaba todas las muestras de un `.wav` gigante en un `Vec<f32>` en memoria.

## 2. Cambios en el motor de audio (`crates/rusti-player`)
- **Feature `"mp3"` nativa (`crates/rusti-player/Cargo.toml`):** habilitada en `kira` (`["cpal", "wav", "ogg", "vorbis", "pcm", "mp3"]`), reutilizando `symphonia-bundle-mp3-0.6.1` ya presente en `Cargo.lock` (0 descargas nuevas).
- **Metadatos retrocompatibles en `SoundAsset` (`src/sounds.rs`):** añadidos campos opcionales con `#[serde(default)]`: `stream: Option<bool>`, `bpm: f64`, `offset_ms: f64`, `duration_secs: Option<f64>`, más `should_stream()` automático (streaming para `.ogg`, `.mp3`, carpetas de música, `looping`, tamaño `>= 1 MB` o duración `>= 8 s`) y `is_mp3()`.
- **Motor híbrido `Static` + `Streaming` (`src/audio.rs`, `src/audio_poll.rs`, `src/audio_track.rs`, `src/audio_async.rs`, `src/audio_clock.rs`):**
  - Un único hilo worker FIFO (`rusti-audio-loader`) en lugar de un hilo por archivo.
  - `StreamingSoundData::from_file` para música (arranque en ms y mínimo uso de RAM) con fallback automático a `StaticSoundData` si un contenedor carece de `num_frames`.
  - `probe_wav_duration_secs` reescrito en modo solo-cabecera (`File` + `Read` + `Seek`), manejando chunks impares RIFF/WAVE sin leer el archivo entero.
  - `fade_in_tween(None)`, `Duration::ZERO` en cambios instantáneos de volumen/pitch/paneo/pausa/reanudar/stop y arranque exacto en `0.0` (o `pending_seek`) respetando fades pendientes (elimina el salto de volumen al 100%).
  - **Voces SFX solapadas (`sfx_voices`, tope 32):** los efectos estáticos cortos ya no se cortan entre sí en ráfagas rápidas (ej. hit-sounds de juegos de ritmo).
  - **Sincronización exacta por reloj de audio (`kira::clock::ClockHandle`):** `play_synced` espera a que todas las pistas del grupo estén listas (ej. `Inst.ogg` + `Voices.ogg` de FNF) y las programa con el mismo `StartTime::ClockTime`.
  - `warm_device_only()` para abrir el dispositivo sin decodificar archivos, `prewarm()` limitado solo a SFX estáticos, `set_project_root()` que preserva el dispositivo si la ruta no cambió e `invalidate_file()`.
  - `audio_clock.rs` con utilidades puras de ritmo (`beat_from_pos_ms`, `step_from_pos_ms`, `clamp_bpm`, `clamp_offset_ms`).
  - Todos los archivos divididos limpiamente bajo el tope de `350` líneas.
- **`RUSTI_VERSION = "v0.4.7k"`** en `crates/rusti-player/src/lib.rs`.

## 3. Nuevos bloques de música y ritmo (`assets/blocks_catalog.json`, `vm_sound.rs`, `rusti-blocks`, `rusti-mcp`)
Añadidos 10 bloques en la categoría `sound` (100% retrocompatibles con los 11 existentes):
- `sound_play_music` — `reproducir música [SOUND] (stream)`
- `sound_play_synced` — `iniciar pistas sincronizadas [SOUND1] y [SOUND2] desde [START] s`
- `sound_seek` — `ir a segundo [SECONDS] en [SOUND]`
- `sound_set_panning` — `fijar paneo de [SOUND] a [PAN]`
- `sound_set_bpm` — `fijar BPM de [SOUND] a [BPM] con offset [OFFSET] ms`
- `sound_track_position_ms` — `posición de pista [SOUND] (ms)`
- `sound_track_duration` — `duración de pista [SOUND] (s)`
- `sound_track_beat` — `beat actual de [SOUND]`
- `sound_track_step` — `step actual de [SOUND]`
- `sound_is_ready` — `¿sonido [SOUND] listo?`

También actualizados:
- `crates/rusti-blocks/src/inline_inputs.rs`: `SOUND1` y `SOUND2` comparten el desplegable dinámico de sonidos.
- `crates/rusti-editor/src/sound_io.rs`: `SOUND_OPCODES` y propagación de renombre para `SOUND`, `SOUND1` y `SOUND2`.
- `crates/rusti-mcp/src/assets_ops.rs` y `tools_schema.rs`: soporte `.mp3` y campos opcionales `stream`, `bpm`, `offset_ms`, `duration_secs`.

## 4. Mejoras en `rusti-editor`
- **`viewport.rs`:** `reload_project()` conserva `AudioManager`, reloj de sincronización y caché SFX entre recargas.
- **`main.rs` / `session_actions.rs`:** `warm_device_only()` al arrancar el editor; al pulsar `Play` se detiene la vista previa del editor de sonido para evitar doble audio.
- **`sound_convert.rs`:** copia `.mp3` nativo por defecto (solo convierte con `ffmpeg` si el usuario marca el checkbox); `load_wav_waveform()` ahora calcula picos en streaming sin cargar el `.wav` entero a RAM.
- **`sound_async.rs` / `sound_panel.rs` / `sound_tree.rs` / `font_panel.rs`:** importación global 100% asíncrona con polling en `update()` y banner visual reutilizable con **`egui::Spinner` + nombre de archivo + segundos transcurridos + barra animada**. Badges `[stream]`/`[loop]`/`[sfx]` y tooltip con duración y BPM.
- **`sound_editor.rs`:** caché persistente mientras no cambie `project_root`, invalidación automática del audio al reemplazar archivo, selector **Modo de carga** (`Auto` / `Streaming (música)` / `Estático (SFX RAM)`), controles de **BPM** y **Offset (ms)**, clic/arrastre sobre la forma de onda para **seek** y etiqueta dinámica `MP3 (stream)` / `OGG (stream)`.

## 5. Verificación y pruebas
- Nuevos tests:
  - `crates/rusti-player/src/audio_clock.rs` (`beat_and_step_math_matches_rhythm_timing`).
  - `crates/rusti-player/src/v047k_tests.rs` (retrocompatibilidad JSON, `should_stream`, chunk RIFF impar header-only, bloques `sound_play_synced`/`sound_seek`/`sound_set_bpm`/`sound_track_position_ms`/`sound_track_duration`/`sound_track_beat`/`sound_track_step`/`sound_set_panning`/`sound_is_ready`, catálogo).
  - `crates/rusti-editor/src/sound_tests.rs` (`import_mp3_keeps_native_mp3_by_default_without_wav_bloat`).
- Resultado real de compilación y tests (`CARGO_TARGET_DIR="$PWD/target"` en Linux):
  - `cargo check -p rusti-player --no-default-features`: **OK (0 warnings, 0 errors)**.
  - `cargo test -p rusti-core -p rusti-blocks -p rusti-player -p rusti-editor -p rusti-mcp -p rusti-runtime --no-fail-fast`: **283 passed, 0 failed**:
    - `rusti-blocks`: 42 + 5 (`drag_snapping`)
    - `rusti-core`: 11 + 1 (`demo_project`)
    - `rusti-editor`: 62
    - `rusti-mcp`: 3
    - `rusti-player`: 151 (`--lib`) + 3 (`main.rs`) + 4 (`patch_v019c`)
    - `rusti-runtime`: 1
  - Nota: `rusti-desktop` (WebView legacy) no se compiló en Linux porque requiere `libsoup-3.0` (`webkit2gtk`), no instalado en este entorno.
  - `./scripts/build_linux.sh` (`debug`): **OK** — binarios actualizados en `dist/linux/` (`rusti-editor`, `rusti-mcp`, `rusti-player`), versión verificada: `v0.4.7k`.
  - Limpieza posterior de warnings en `sound_async.rs` (`is_global`) y `sound_convert.rs` (`#[cfg(test)]` en `convert_mp3_to_wav` y helpers).
