#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Milu Deer Contributors
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD_DIR="${SCRIPT_DIR}/build"
MODE="${1:---system}"

if ! pkg-config --exists libnautilus-extension-4; then
  echo "Error: libnautilus-extension-4 development files not found." >&2
  echo "Install them first:" >&2
  echo "  Arch Linux:    sudo pacman -S libnautilus-extension" >&2
  echo "  Ubuntu/Debian: sudo apt install libnautilus-extension-dev" >&2
  echo "  Fedora:        sudo dnf install nautilus-devel" >&2
  exit 1
fi

case "$MODE" in
  --system)
    EXT_DIR="$(pkg-config --variable=extensiondir libnautilus-extension-4)"
    PREFIX="/usr"
    ;;
  --user)
    EXT_DIR="${HOME}/.local/lib/nautilus/extensions-4"
    PREFIX="${HOME}/.local"
    ;;
  *)
    echo "Usage: $0 [--system|--user]" >&2
    exit 1
    ;;
esac

if command -v meson >/dev/null 2>&1; then
  meson setup "${BUILD_DIR}" "${SCRIPT_DIR}" \
    --wipe \
    --buildtype=release \
    --prefix="${PREFIX}" \
    -Drequire_nautilus=true \
    -Dextensiondir="${EXT_DIR}" 2>/dev/null || \
  meson setup "${BUILD_DIR}" "${SCRIPT_DIR}" \
    --buildtype=release \
    --prefix="${PREFIX}" \
    -Drequire_nautilus=true \
    -Dextensiondir="${EXT_DIR}"
  meson compile -C "${BUILD_DIR}"
  if [[ "$MODE" == "--system" ]]; then
    sudo meson install -C "${BUILD_DIR}"
  else
    meson install -C "${BUILD_DIR}"
  fi
else
  cmake -S "${SCRIPT_DIR}" -B "${BUILD_DIR}" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="${PREFIX}" \
    -DNAUTILUS_EXTENSION_DIR="${EXT_DIR}"
  cmake --build "${BUILD_DIR}" -j
  if [[ "$MODE" == "--system" ]]; then
    sudo cmake --install "${BUILD_DIR}"
  else
    cmake --install "${BUILD_DIR}"
  fi
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  if [[ "$MODE" == "--system" ]]; then
    sudo gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
  else
    gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" >/dev/null 2>&1 || true
  fi
fi

echo "Installed Milu Deer Nautilus 4 extension to ${EXT_DIR}."
if [[ "$MODE" == "--user" ]]; then
  echo "Note: Nautilus scans system extensiondir by default; to test from user dir run:"
  echo "  NAUTILUS_4_EXTENSION_DIR=\"${EXT_DIR}\" nautilus -q && NAUTILUS_4_EXTENSION_DIR=\"${EXT_DIR}\" nautilus &"
else
  echo "Restart Nautilus to load the extension: nautilus -q"
fi
