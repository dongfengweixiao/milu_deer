#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Milu Deer Contributors
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD_DIR="${SCRIPT_DIR}/build"
MODE="${1:---user}"

case "$MODE" in
  --user)
    PREFIX="${HOME}/.local"
    PLUGIN_ROOT="${PREFIX}/lib/qt6/plugins"
    ;;
  --system)
    PREFIX="/usr"
    PLUGIN_ROOT="$(qmake6 -query QT_INSTALL_PLUGINS 2>/dev/null || echo /usr/lib/qt6/plugins)"
    ;;
  *)
    echo "Usage: $0 [--user|--system]" >&2
    exit 1
    ;;
esac

cmake -S "${SCRIPT_DIR}" -B "${BUILD_DIR}" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_INSTALL_PREFIX="${PREFIX}" \
  -DKDE_INSTALL_QTPLUGINDIR="${PLUGIN_ROOT}"

cmake --build "${BUILD_DIR}" -j

if [[ "$MODE" == "--system" ]]; then
  sudo cmake --install "${BUILD_DIR}"
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    sudo gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
  fi
  echo "Installed Milu Deer Dolphin overlay plugin system-wide to ${PLUGIN_ROOT}/kf6/overlayicon/."
else
  cmake --install "${BUILD_DIR}"
  ENV_DIR="${HOME}/.config/plasma-workspace/env"
  mkdir -p "${ENV_DIR}"
  cat > "${ENV_DIR}/milu-deer-qt-plugins.sh" <<EOF
# Added by Milu Deer Dolphin overlay plugin installer
export QT_PLUGIN_PATH="${PLUGIN_ROOT}:\${QT_PLUGIN_PATH:-}"
EOF
  chmod +x "${ENV_DIR}/milu-deer-qt-plugins.sh"
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" >/dev/null 2>&1 || true
  fi
  echo "Installed Milu Deer Dolphin overlay plugin for current user to ${PLUGIN_ROOT}/kf6/overlayicon/."
  echo "Note: For immediate testing in the current session without re-logging into Plasma:"
  echo "  QT_PLUGIN_PATH=\"${PLUGIN_ROOT}:\${QT_PLUGIN_PATH:-}\" dolphin &"
  echo "Or re-login / install with --system so Dolphin discovers it automatically."
fi
