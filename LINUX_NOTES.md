# Aviso de Compatibilidad y Compilación en Linux (Void Linux)

Rusti usa un stack multiplataforma (`eframe`/`glow` OpenGL, `kira`/`cpal`+`ALSA`, `rfd`, `image`, `ab_glyph`, `symphonia`, `hound`), pero antes de compilar y ejecutar en Linux / Void Linux hay que tener en cuenta los siguientes puntos verificados en `v0.4.7c`:

## 1. Ajustes necesarios en el repo antes de compilar en Linux

1. **Habilitar `x11` y `wayland` en `eframe`:**
   - Tanto `crates/rusti-editor/Cargo.toml` como `crates/rusti-player/Cargo.toml` usan `eframe = { version = "0.30", default-features = false, features = ["glow", "default_fonts"] }`.
   - En `eframe 0.30.0`, las features `x11` y `wayland` solo vienen activadas en `default`. Al usar `default-features = false`, en Linux no habrá backend de ventana hasta añadir `"x11", "wayland"` (por ejemplo bajo `[target.'cfg(target_os = "linux")'.dependencies]`).
2. **Ruta fija de Windows en `.cargo/config.toml`:**
   - Actualmente `.cargo/config.toml` define `target-dir = "F:/Rusti-target"`.
   - En Linux se debe pasar `CARGO_TARGET_DIR=./target` al compilar (o eliminar esa línea de la copia local) para evitar que Cargo cree literalmente una carpeta `F:/Rusti-target`.
3. **Fallbacks menores de Windows:**
   - `crates/rusti-editor/src/external_player.rs` conserva rutas fallback `F:\Rusti-target\...\rusti-player.exe`, pero en Linux funciona correctamente mientras `rusti-player` esté junto a `rusti-editor`.
   - El crate legacy `crates/rusti-desktop` sí contiene rutas fijas de Windows (no se usa en el editor nativo actual).

## 2. Exportación para Linux desde Windows

- El botón **`Exportar`** actual compila y empaqueta el binario del **sistema operativo donde se ejecuta el editor** (en Windows produce `.exe`).
- Para generar ejecutables nativos de Void Linux hoy, hay que compilar directamente en Void Linux (o en una VM/contenedor Void):
  ```bash
  CARGO_TARGET_DIR=./target cargo build -p rusti-editor -p rusti-player
  ```
  *(Añadir `--release` para distribución final).*

## 3. Dependencias en Void Linux (`xbps-install`)

Recomendado en **Void Linux `glibc`** (más directo para `gtk+3`, `mesa` y drivers gráficos):

- **Compilación:** `base-devel`, `pkg-config`, `rustup` (o `rust` y `cargo`), `alsa-lib-devel`, `gtk+3-devel` (diálogos `rfd`), `MesaLib-devel`, `libX11-devel`, `libXcursor-devel`, `libXrandr-devel`, `libXi-devel`, `libxcb-devel`, `libxkbcommon-devel`, `wayland-devel`.
- **Runtime opcional:** `zip` (para el botón de exportar `.zip`), `xdg-utils` (`xdg-open` para abrir carpetas y editor de imagen externo), y `alsa-pipewire` si se utiliza PipeWire.

