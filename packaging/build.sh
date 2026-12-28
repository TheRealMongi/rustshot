#!/usr/bin/env bash
# Build shareable packages for the current platform.
#
# On Linux  : produces a Debian .deb
# On macOS  : produces a bare-binary tarball and a .app tarball
# On Windows: produces a standalone .exe
#
# All output lands in dist/.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"

case "$(uname -s 2>/dev/null || true)" in
    Darwin)
        "$root/packaging/build-mac.sh"
        ;;
    Linux)
        "$root/packaging/build-deb.sh"
        ;;
    MINGW*|MSYS*|CYGWIN*)
        "$root/packaging/build-exe.sh"
        ;;
    *)
        if [[ "${OS:-}" == "Windows_NT" ]]; then
            "$root/packaging/build-exe.sh"
        else
            echo "Unknown platform; run build-deb.sh, build-mac.sh, or build-exe.sh directly." >&2
            exit 1
        fi
        ;;
esac

echo "Shareable packages are in $root/dist"
