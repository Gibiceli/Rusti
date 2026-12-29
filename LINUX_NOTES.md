# Guía de Compilación y Ejecución en Linux (Void Linux) — `v0.4.7j`

Rusti Native (`rusti-editor`, `rusti-player` y `rusti-mcp`) está preparado en `v0.4.7j` para compilar y ejecutarse de forma nativa en Linux / Void Linux usando OpenGL (`eframe`/`glow`), audio (`kira`/`cpal`+`ALSA`) y **0 crates externos nuevos** en `Cargo.lock`.

## 1. Estado verificado del workspace (`v0.4.7j`)

1. **Backends gráficos en `eframe` (`x11` + `wayland`):**
   - Tanto `crates/rusti-editor/Cargo.toml` como `crates/rusti-player/Cargo.toml` ya incluyen:
     ```toml
     [target.'cfg(target_os = "linux")'.dependencies]
     eframe = { version = "0.30", default-features = false, features = ["glow", "default_fonts", "x11", "wayland"] }
     ```
     *(En `rusti-player` lleva `optional = true` para mantener verde `cargo check -p rusti-player --no-default-features`.)*
2. **Backend real de `rfd 0.15.4` verificado en `Cargo.lock`:**
   - En `Cargo.lock`, `rfd 0.15.4` depende directamente de **`ashpd 0.11.1`** (`zbus 5.19.0` + `wayland-backend`/`wayland-client`/`wayland-protocols`), es decir, usa **`xdg-desktop-portal` (`xdg-portal`)**, **no `gtk3`**.
   - Los crates `gtk`/`gtk-sys` presentes en `Cargo.lock` provienen únicamente del crate legacy `rusti-desktop` (`tao 0.30.8`, `wry 0.47.2`, `webkit2gtk`).
   - En Void Linux no hace falta `gtk+3-devel` para compilar `rusti-editor`, `rusti-player` ni `rusti-mcp` (solo si compilas `rusti-desktop`). En tiempo de ejecución sí conviene tener `dbus` y `xdg-desktop-portal` con un backend de escritorio (por ejemplo `xdg-desktop-portal-gtk`, `xdg-desktop-portal-wlr` o `xdg-desktop-portal-kde`) para que aparezcan los diálogos nativos de `rfd` y de la extensión `sys_files`.
3. **`rusti-mcp` sin GUI ni APIs Win32:**
   - `crates/rusti-mcp` solo depende de `rusti-core`, `rusti-runtime`, `rusti-player` (`default-features = false`), `image`, `ab_glyph`, `serde` y `serde_json`. Usa `std::path::Path` y escrituras atómicas multiplataforma.
4. **`.cargo/config.toml` y `CARGO_TARGET_DIR`:**
   - Cargo no admite `cfg(windows)` para `build.target-dir`, por lo que `.cargo/config.toml` conserva `target-dir = "F:/Rusti-target"` para Windows.
   - En Linux, `./scripts/build_linux.sh` exporta automáticamente `CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"`, evitando que Cargo cree una carpeta literal `F:/Rusti-target`.
   - `export_template.rs` ignora en no-Windows cualquier `target-dir` con letra de unidad Windows (`F:/...`).
5. **Rutas y comandos multiplataforma en runtime:**
   - `external_player.rs`: usa `rusti-player` (sin `.exe`) en Linux/macOS, prioriza el binario hermano junto a `current_exe()`, y como fallback en Linux usa `CARGO_TARGET_DIR` y `./target` (`F:\Rusti-target\...` queda restringido a `#[cfg(target_os = "windows")]`).
   - `img_editor_io.rs` (`Abrir fuera`) y `exporter_fs.rs` (`Abrir carpeta`): `cmd /C start` / `explorer` en Windows, `open` en macOS y `xdg-open` en Linux.
   - `rusti-player/src/main.rs`: autodetecta `./game/project.rusti.json` junto a `current_exe()` igual en Linux y Windows, y maximiza mediante `ViewportCommand::Maximized(true)` tras el arranque (seguro en X11/Wayland).
   - Exportador (`exporter.rs` / `exporter_fs.rs`): en Linux genera `<Nombre>` (sin `.exe`) con permisos **`0o755`** (`PermissionsExt`), empaqueta con `zip -r -q` y, si `zip` no está instalado, cae automáticamente a **`tar -czf <Nombre>.tar.gz`** informando el archivo exacto generado.

## 2. Instalación de dependencias en Void Linux (`glibc`)

```bash
sudo xbps-install -S \
  base-devel pkg-config rust cargo \
  alsa-lib-devel MesaLib-devel \
  libX11-devel libXcursor-devel libXrandr-devel libXi-devel \
  libxcb-devel libxkbcommon-devel wayland-devel
```

*(Opcional si usas `rustup` en lugar de `rust`/`cargo` de `xbps`, instala el toolchain estable con `rustup`.)*

Paquetes recomendados en runtime:

```bash
sudo xbps-install -S xdg-utils xdg-desktop-portal xdg-desktop-portal-gtk dbus zip
```

*(En compositores wlroots como Sway/Hyprland puede añadirse `xdg-desktop-portal-wlr`; con PipeWire instala también `alsa-pipewire`. Si omites `zip`, el exportador usará `tar -czf` automáticamente.)*

## 3. Compilación paso a paso en Void Linux

```bash
chmod +x scripts/build_linux.sh

# Perfil debug (uso diario rápido)
./scripts/build_linux.sh

# Perfil release (distribución final)
./scripts/build_linux.sh --release
```

El script compila `rusti-player`, `rusti-editor` y `rusti-mcp`, copia los 3 binarios juntos en `dist/linux/` con permisos `0755` e imprime la versión verificada (`v0.4.7j`).

### Ejecución

```bash
./dist/linux/rusti-player --version
./dist/linux/rusti-editor
./dist/linux/rusti-mcp --project /ruta/al/proyecto.rusti
```

### Tests en Void Linux

```bash
CARGO_TARGET_DIR=./target cargo check -p rusti-player --no-default-features
CARGO_TARGET_DIR=./target cargo test --workspace
```

*(Si necesitas compilar `rusti-desktop` legacy también, instala `gtk+3-devel` y `webkit2gtk-devel`; el flujo nativo de Rusti no los requiere.)*

## 4. Exportación cruzada por plantillas (`Windows ↔ Linux`, `v0.4.7m`)

- El modal **`Exportar`** incluye selector de plataforma destino: **`Windows (.exe)`** (`windows-x64`), **`Linux (x64)`** (`linux-x64`) y la píldora futura **`HTML5 / WASM (próximamente)`**.
- Al compilar con `./scripts/build_linux.sh`, además de copiar los 3 binarios en `dist/linux/`, se actualiza automáticamente la plantilla **`dist/linux/export_templates/linux-x64/rusti-player`** (y `export_templates/linux-x64/` en el repo si existe) junto con `version.txt`.
- **Cómo exportar a Windows desde Linux (o a Linux desde Windows):**
  1. Consigue el binario `rusti-player.exe` compilado en Windows (o `rusti-player` compilado en Linux).
  2. Abre **`Exportar`**, elige la plataforma destino y pulsa **`Importar plantilla...`**.
  3. Rusti valida la cabecera binaria (*magic bytes*: `MZ` para Windows, `\x7FELF` para Linux, **sin ejecutar nunca el binario del otro SO**) y lo copia a `export_templates/<target>/`.
  4. Si `version.txt` existe y difiere de la versión del editor, se muestra una advertencia amarilla no bloqueante.
  5. Al exportar a `WindowsX64` genera `<Nombre>.exe` + `game/` (+ `<Nombre>_windows.zip`). Al exportar a `LinuxX64` genera `<Nombre>` (con `chmod 0755` en Unix) + `game/` (+ `<Nombre>_linux.zip` o `.tar.gz`); si se exporta a Linux desde Windows, incluye `INSTRUCCIONES_LINUX.txt`.
- `export_templates/` está excluido en `.gitignore` para no subir binarios pesados al repositorio.
