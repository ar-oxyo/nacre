#!/usr/bin/env bash
# Retire Nacre. La configuration est gardée, sauf avec --purge.
set -euo pipefail

uuid=nacre@ar-oxyo.github.io
gnome-extensions disable "$uuid" 2>/dev/null || true
rm -f "$HOME/.local/bin/nacre"
rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$uuid"
rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/nacre"
if [[ "${1:-}" == --purge ]]; then
    rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/nacre"
fi
echo "Nacre est retiré."
