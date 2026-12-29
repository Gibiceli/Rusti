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

echo "==> Binarios listos en ${DIST_DIR}:"
ls -lh "${DIST_DIR}/rusti-player" "${DIST_DIR}/rusti-editor" "${DIST_DIR}/rusti-mcp"
echo "==> Versión: $("${DIST_DIR}/rusti-player" --version)"

