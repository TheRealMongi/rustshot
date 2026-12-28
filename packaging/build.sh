#!/usr/bin/env bash
# Build the shareable Linux .deb and Windows .exe packages.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
"$root/packaging/build-deb.sh"
"$root/packaging/build-exe.sh"
echo "Shareable packages are in $root/dist"
