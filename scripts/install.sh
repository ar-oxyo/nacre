#!/usr/bin/env bash
# Installe Nacre pour l'utilisateur courant, sans sudo et sans activer l'extension.
set -euo pipefail
cd "$(dirname "$0")/.."

uuid=nacre@ar-oxyo.github.io
bin="$HOME/.local/bin"
ext="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$uuid"

# L'archive d'une version contient déjà le binaire ; le dépôt, lui, se compile.
if [ -x ./nacre ]; then
    built=./nacre
else
    cargo build --release --locked
    built=target/release/nacre
fi

mkdir -p "$bin" "$ext"
# Remplacement atomique : le binaire en cours d'exécution n'est pas tronqué.
install -m755 "$built" "$bin/.nacre.new"
mv -f "$bin/.nacre.new" "$bin/nacre"
install -m644 extension/extension.js extension/metadata.json "$ext/"

cat <<TXT

Nacre est installé, mais pas activé.

  1. Se déconnecter puis se reconnecter : GNOME ne découvre une extension qu'à l'ouverture de session.
  2. gnome-extensions enable $uuid

Un autre notch occupe déjà le centre de la barre ? Le quitter avant l'étape 2.
Configuration : ~/.config/nacre/config.toml
TXT
