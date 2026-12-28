#!/usr/bin/env bash
# Build a Debian package that installs RustShot system-wide.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "dpkg-deb is required to build the .deb package." >&2
  exit 1
fi
if ! command -v fakeroot >/dev/null 2>&1; then
  echo "fakeroot is required to build the .deb package." >&2
  exit 1
fi

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
arch="$(dpkg --print-architecture)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"

echo "Building RustShot ${version} for ${arch}..."
cargo build --release --bin rustshot

bin="$CARGO_TARGET_DIR/release/rustshot"
if [[ ! -x "$bin" ]]; then
  echo "Release binary was not produced at $bin" >&2
  exit 1
fi

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

install -d \
  "$stage/DEBIAN" \
  "$stage/usr/bin" \
  "$stage/usr/share/applications" \
  "$stage/usr/share/icons/hicolor/256x256/apps" \
  "$stage/usr/share/doc/rustshot"

install -m 755 "$bin" "$stage/usr/bin/rustshot"
"$stage/usr/bin/rustshot" --export-icon "$stage/usr/share/icons/hicolor/256x256/apps/rustshot.png"
sed 's|^Exec=.*|Exec=/usr/bin/rustshot|' "$root/rustshot.desktop" \
  > "$stage/usr/share/applications/rustshot.desktop"
chmod 644 "$stage/usr/share/applications/rustshot.desktop"
install -m 644 "$root/LICENSE" "$stage/usr/share/doc/rustshot/copyright"
install -m 644 "$root/README.md" "$stage/usr/share/doc/rustshot/README.md"

depends="libc6, libgcc-s1"
if command -v dpkg-shlibdeps >/dev/null 2>&1; then
  mkdir -p "$stage/debian"
  cat > "$stage/debian/control" <<EOF
Source: rustshot
Package: rustshot
Architecture: ${arch}
Depends: \${shlibs:Depends}
Description: probe
EOF
  shlibs="$(
    cd "$stage"
    dpkg-shlibdeps -O -eusr/bin/rustshot 2>/dev/null | sed -n 's/^shlibs:Depends=//p'
  )"
  rm -rf "$stage/debian"
  if [[ -n "$shlibs" ]]; then
    depends="$shlibs"
  fi
fi
depends="${depends}, libwayland-client0, libwayland-egl1, libxkbcommon0, libgl1, libegl1, libx11-6, libxcb1, libxi6, libxcursor1, libxrandr2"

installed_size="$(du -sk "$stage/usr" | awk '{print $1}')"
maintainer="${RUSTSHOT_MAINTAINER:-TheRealMongi <192910765+TheRealMongi@users.noreply.github.com>}"

cat > "$stage/DEBIAN/control" <<EOF
Package: rustshot
Version: ${version}
Section: graphics
Priority: optional
Architecture: ${arch}
Maintainer: ${maintainer}
Installed-Size: ${installed_size}
Depends: ${depends}
Recommends: xdg-desktop-portal
Homepage: https://github.com/TheRealMongi/rustshot
Description: Local screenshot tool with full-screen, region, and window capture
 RustShot captures the screen, a region, or a window, then opens a preview
 where the image can be cropped, marked, captioned, saved, or copied.
 Nothing is uploaded.
EOF

cat > "$stage/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
EOF

cat > "$stage/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
EOF

chmod 755 "$stage/DEBIAN/postinst" "$stage/DEBIAN/postrm"

mkdir -p "$root/dist"
deb="$root/dist/rustshot_${version}_${arch}.deb"
fakeroot dpkg-deb --build "$stage" "$deb"
echo "Wrote $deb"
