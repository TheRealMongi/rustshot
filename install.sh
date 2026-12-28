#!/usr/bin/env bash
# Install RustShot for the current Linux user.
set -euo pipefail

root="$(cd "$(dirname "$0")" && pwd)"
prefix="${PREFIX:-$HOME/.local}"
bindir="$prefix/bin"
appdir="$prefix/share/applications"
icondir="$prefix/share/icons/hicolor/256x256/apps"
desktop_src="$root/rustshot.desktop"

if [[ ! -x "$root/target/release/rustshot" ]]; then
  echo "Building RustShot..."
  (cd "$root" && cargo build --release)
fi

mkdir -p "$bindir" "$appdir" "$icondir"
install -m 755 "$root/target/release/rustshot" "$bindir/rustshot"
"$bindir/rustshot" --export-icon "$icondir/rustshot.png"

desktop_dst="$appdir/rustshot.desktop"
sed "s|^Exec=.*|Exec=$bindir/rustshot|" "$desktop_src" > "$desktop_dst"
chmod 644 "$desktop_dst"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$appdir" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$prefix/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed $bindir/rustshot"
echo "Open RustShot from the application menu, or run: $bindir/rustshot"
if [[ ":$PATH:" != *":$bindir:"* ]]; then
  echo "Add $bindir to PATH if the rustshot command is not found."
fi
