#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PROFILE="debug"
PROFILE_ARGS=()

for arg in "$@"; do
  case "$arg" in
    --release)
      PROFILE="release"
      PROFILE_ARGS=(--release)
      ;;
    --help|-h)
      echo "Uso: ./scripts/build_linux.sh [--release]"
      exit 0
      ;;
    *)
      echo "Argumento no reconocido: $arg" >&2
      echo "Uso: ./scripts/build_linux.sh [--release]" >&2
      exit 1
      ;;
  esac
done

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

echo "==> Compilando rusti-player, rusti-editor y rusti-mcp (${PROFILE})..."
echo "    CARGO_TARGET_DIR=${CARGO_TARGET_DIR}"

cargo build "${PROFILE_ARGS[@]}" -p rusti-player -p rusti-editor -p rusti-mcp

DIST_DIR="$PWD/dist/linux"
mkdir -p "$DIST_DIR"

for bin in rusti-player rusti-editor rusti-mcp; do
  cp -f "${CARGO_TARGET_DIR}/${PROFILE}/${bin}" "${DIST_DIR}/${bin}"
  chmod 0755 "${DIST_DIR}/${bin}"
done

VER="$("${DIST_DIR}/rusti-player" --version)"

TPL_DIST="${DIST_DIR}/export_templates/linux-x64"
mkdir -p "$TPL_DIST"
cp -f "${DIST_DIR}/rusti-player" "${TPL_DIST}/rusti-player"
chmod 0755 "${TPL_DIST}/rusti-player"
printf '%s\n' "$VER" > "${TPL_DIST}/version.txt"

if [ -d "${PWD}/export_templates" ]; then
  TPL_REPO="${PWD}/export_templates/linux-x64"
  mkdir -p "$TPL_REPO"
  cp -f "${DIST_DIR}/rusti-player" "${TPL_REPO}/rusti-player"
  chmod 0755 "${TPL_REPO}/rusti-player"
  printf '%s\n' "$VER" > "${TPL_REPO}/version.txt"
fi

echo "==> Binarios listos en ${DIST_DIR}:"
ls -lh "${DIST_DIR}/rusti-player" "${DIST_DIR}/rusti-editor" "${DIST_DIR}/rusti-mcp" "${TPL_DIST}/rusti-player"
echo "==> Versión: ${VER}"

