#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Milu Deer Contributors
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

MODE="${1:---system}"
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
  --system)
    EXT_DIR="$(pkg-config --variable=extensiondir libnautilus-extension-4 2>/dev/null || echo /usr/lib/nautilus/extensions-4)"
    sudo rm -f "${EXT_DIR}/libmilu-deer-nautilus.so"
    for icon in "${ICONS[@]}"; do
      sudo rm -f "/usr/share/icons/hicolor/scalable/emblems/${icon}"
    done
    echo "Removed system-wide Milu Deer Nautilus extension. Run 'nautilus -q' to reload."
    ;;
  --user)
    rm -f "${HOME}/.local/lib/nautilus/extensions-4/libmilu-deer-nautilus.so"
    for icon in "${ICONS[@]}"; do
      rm -f "${HOME}/.local/share/icons/hicolor/scalable/emblems/${icon}"
    done
    echo "Removed user-local Milu Deer Nautilus extension."
    ;;
  *)
    echo "Usage: $0 [--system|--user]" >&2
    exit 1
    ;;
esac
