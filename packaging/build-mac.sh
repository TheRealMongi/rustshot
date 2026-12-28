#!/usr/bin/env bash
# Build a distributable macOS binary (and optional .app bundle) for RustShot.
#
# Output (placed in dist/):
#   rustshot-<version>-macos-<arch>.tar.gz   – tarball containing the bare
#                                               binary (easy to install via
#                                               /usr/local/bin or Homebrew).
#
# The script auto-detects the host architecture and builds a native binary.
# To cross-compile for the other slice, set RUSTSHOT_TARGET explicitly:
#   RUSTSHOT_TARGET=aarch64-apple-darwin ./packaging/build-mac.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"

# Determine the Rust target triple.
if [[ -n "${RUSTSHOT_TARGET:-}" ]]; then
    target="$RUSTSHOT_TARGET"
else
    machine="$(uname -m)"
    case "$machine" in
        arm64|aarch64) target="aarch64-apple-darwin" ;;
        x86_64)        target="x86_64-apple-darwin"  ;;
        *)
            echo "Unrecognised machine type: $machine" >&2
            exit 1
            ;;
    esac
fi

# Derive a human-readable arch tag for the output filename.
case "$target" in
    aarch64-apple-darwin) arch_tag="arm64" ;;
    x86_64-apple-darwin)  arch_tag="x86_64" ;;
    *)                    arch_tag="$target" ;;
esac

echo "Building RustShot ${version} for ${target}..."
cargo build --release --target "$target" --bin rustshot

bin="$CARGO_TARGET_DIR/$target/release/rustshot"
if [[ ! -x "$bin" ]]; then
    echo "Release binary was not produced at $bin" >&2
    exit 1
fi

mkdir -p "$root/dist"

# ── Bare binary tarball ──────────────────────────────────────────────────────
# Users can unpack this and copy the binary to /usr/local/bin.
tarball="$root/dist/rustshot-${version}-macos-${arch_tag}.tar.gz"
(
    cd "$(dirname "$bin")"
    tar czf "$tarball" rustshot
)
echo "Wrote $tarball"

# ── Minimal .app bundle ──────────────────────────────────────────────────────
# A .app lets macOS associate the binary with the Screen Recording permission
# prompt and appear properly in System Settings → Privacy & Security.
app_dir="$root/dist/RustShot.app"
contents="$app_dir/Contents"
macos_dir="$contents/MacOS"
resources_dir="$contents/Resources"

rm -rf "$app_dir"
mkdir -p "$macos_dir" "$resources_dir"

cp "$bin" "$macos_dir/rustshot"

# Export the icon and convert to icns if iconutil is available.
"$macos_dir/rustshot" --export-icon "$resources_dir/rustshot.png" 2>/dev/null || true
if command -v iconutil >/dev/null 2>&1 && [[ -f "$resources_dir/rustshot.png" ]]; then
    iconset="$resources_dir/rustshot.iconset"
    mkdir -p "$iconset"
    sips -z 16 16   "$resources_dir/rustshot.png" --out "$iconset/icon_16x16.png"       2>/dev/null || true
    sips -z 32 32   "$resources_dir/rustshot.png" --out "$iconset/icon_16x16@2x.png"    2>/dev/null || true
    sips -z 32 32   "$resources_dir/rustshot.png" --out "$iconset/icon_32x32.png"       2>/dev/null || true
    sips -z 64 64   "$resources_dir/rustshot.png" --out "$iconset/icon_32x32@2x.png"    2>/dev/null || true
    sips -z 128 128 "$resources_dir/rustshot.png" --out "$iconset/icon_128x128.png"     2>/dev/null || true
    sips -z 256 256 "$resources_dir/rustshot.png" --out "$iconset/icon_128x128@2x.png"  2>/dev/null || true
    sips -z 256 256 "$resources_dir/rustshot.png" --out "$iconset/icon_256x256.png"     2>/dev/null || true
    sips -z 512 512 "$resources_dir/rustshot.png" --out "$iconset/icon_256x256@2x.png"  2>/dev/null || true
    sips -z 512 512 "$resources_dir/rustshot.png" --out "$iconset/icon_512x512.png"     2>/dev/null || true
    cp               "$resources_dir/rustshot.png"      "$iconset/icon_512x512@2x.png"  2>/dev/null || true
    iconutil -c icns -o "$resources_dir/rustshot.icns" "$iconset" 2>/dev/null || true
    rm -rf "$iconset"
fi

cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>io.github.therealmongi.rustshot</string>
    <key>CFBundleName</key>
    <string>RustShot</string>
    <key>CFBundleDisplayName</key>
    <string>RustShot</string>
    <key>CFBundleVersion</key>
    <string>${version}</string>
    <key>CFBundleShortVersionString</key>
    <string>${version}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleExecutable</key>
    <string>rustshot</string>
    <key>CFBundleIconFile</key>
    <string>rustshot</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.graphics-design</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <!-- Required for screen capture permission to appear in
         System Settings → Privacy & Security → Screen Recording. -->
    <key>NSScreenCaptureDescription</key>
    <string>RustShot needs screen recording permission to capture screenshots.</string>
</dict>
</plist>
PLIST

echo "Wrote $app_dir"

# Pack the .app into a tarball as well.
app_tarball="$root/dist/RustShot-${version}-macos-${arch_tag}.app.tar.gz"
(
    cd "$root/dist"
    tar czf "$app_tarball" RustShot.app
)
echo "Wrote $app_tarball"
