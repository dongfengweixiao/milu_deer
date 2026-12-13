#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Milu Deer Contributors
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

MODE="${1:---user}"
ICONS=(
  milu-deer-root-two-way.svg
  milu-deer-root-two-way-cloud.svg
  milu-deer-root-download-only.svg
  milu-deer-root-download-mirror.svg
  milu-deer-root-upload-only.svg
  milu-deer-root-upload-mirror.svg
  milu-deer-sync-ok.svg
  milu-deer-sync-cloud.svg
  milu-deer-sync-pinned.svg
  milu-deer-sync-syncing.svg
  milu-deer-sync-pending.svg
  milu-deer-sync-error.svg
  milu-deer-sync-conflict.svg
  milu-deer-sync-paused.svg
  milu-deer-sync-ignored.svg
)

case "$MODE" in
  --user)
    rm -f "${HOME}/.local/lib/qt6/plugins/kf6/overlayicon/miludeeroverlayplugin.so"
    rm -f "${HOME}/.local/lib/qt6/plugins/kf6/kfileitemaction/miludeercloudactions.so"
    for icon in "${ICONS[@]}"; do
      rm -f "${HOME}/.local/share/icons/hicolor/scalable/emblems/${icon}"
    done
    rm -f "${HOME}/.config/plasma-workspace/env/milu-deer-qt-plugins.sh"
    echo "Removed user-local Milu Deer Dolphin overlay plugin."
    ;;
  --system)
    PLUGIN_ROOT="$(qmake6 -query QT_INSTALL_PLUGINS 2>/dev/null || echo /usr/lib/qt6/plugins)"
    sudo rm -f "${PLUGIN_ROOT}/kf6/overlayicon/miludeeroverlayplugin.so"
    sudo rm -f "${PLUGIN_ROOT}/kf6/kfileitemaction/miludeercloudactions.so"
    for icon in "${ICONS[@]}"; do
      sudo rm -f "/usr/share/icons/hicolor/scalable/emblems/${icon}"
    done
    echo "Removed system-wide Milu Deer Dolphin overlay plugin."
    ;;
  *)
    echo "Usage: $0 [--user|--system]" >&2
    exit 1
    ;;
esac
