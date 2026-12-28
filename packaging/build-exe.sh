#!/usr/bin/env bash
# Build a shareable Windows rustshot.exe.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"

is_windows=0
case "$(uname -s 2>/dev/null || true)" in
  MINGW*|MSYS*|CYGWIN*) is_windows=1 ;;
esac
if [[ "${OS:-}" == "Windows_NT" ]]; then
  is_windows=1
fi

exe=""
if [[ "$is_windows" -eq 1 ]]; then
  echo "Building RustShot ${version} for Windows..."
  cargo build --release --bin rustshot
  exe="$CARGO_TARGET_DIR/release/rustshot.exe"
else
  target="x86_64-pc-windows-gnullvm"
  mingw_bin=""
  if command -v x86_64-w64-mingw32-clang >/dev/null 2>&1; then
    mingw_bin="$(dirname "$(command -v x86_64-w64-mingw32-clang)")"
  else
    for candidate in \
      "${LLVM_MINGW_BIN:-}" \
      "$HOME/.cache/llvm-mingw/llvm-mingw-20261215-msvcrt-ubuntu-22.04-x86_64/bin"
    do
      if [[ -n "$candidate" && -x "$candidate/x86_64-w64-mingw32-clang" ]]; then
        mingw_bin="$candidate"
        break
      fi
    done
    if [[ -z "$mingw_bin" ]]; then
      found="$(find "$HOME/.cache/llvm-mingw" -type f -name 'x86_64-w64-mingw32-clang' 2>/dev/null | head -n 1 || true)"
      if [[ -n "$found" ]]; then
        mingw_bin="$(dirname "$found")"
      fi
    fi
  fi
  if [[ -z "$mingw_bin" ]]; then
    echo "A Windows .exe can be built on Windows with cargo, or on Linux with llvm-mingw." >&2
    echo "Install llvm-mingw and put x86_64-w64-mingw32-clang on PATH, or set LLVM_MINGW_BIN." >&2
    exit 1
  fi
  if ! rustup target list --installed | grep -qx "$target"; then
    echo "Rust target $target is not installed. Run: rustup target add $target" >&2
    exit 1
  fi
  echo "Cross-building RustShot ${version} for Windows with ${mingw_bin}..."
  export PATH="$mingw_bin:$PATH"
  cargo build --release --target "$target" --bin rustshot
  exe="$CARGO_TARGET_DIR/$target/release/rustshot.exe"
fi

if [[ ! -f "$exe" ]]; then
  echo "Windows binary was not produced at $exe" >&2
  exit 1
fi

mkdir -p "$root/dist"
cp "$exe" "$root/dist/rustshot.exe"
cp "$exe" "$root/dist/rustshot-${version}-windows-x86_64.exe"
chmod 755 "$root/dist/rustshot.exe" "$root/dist/rustshot-${version}-windows-x86_64.exe" || true
echo "Wrote $root/dist/rustshot.exe"
echo "Wrote $root/dist/rustshot-${version}-windows-x86_64.exe"
