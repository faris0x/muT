#!/usr/bin/env bash
# Copyright (c) 2026 Faris Alfarhan
# SPDX-License-Identifier: AGPL-3.0-only
#
# Build the static release archive and the native packages with YAP.
#
# Usage: scripts/package.sh [version] [--no-package] [--no-build]
#   version       defaults to the Cargo.toml version
#   --no-package  stop after the static archive and checksum
#   --no-build    reuse an existing target/.../release/mut
#
# YAP distros can be overridden with YAP_DISTROS="arch ubuntu ...".

set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"

version=""
build=1
package=1
for argument in "$@"; do
  case "$argument" in
    --no-package) package=0 ;;
    --no-build) build=0 ;;
    -h|--help)
      sed -n '5,16p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    -*)
      echo "package: unknown option $argument" >&2
      exit 2
      ;;
    *)
      version="$argument"
      ;;
  esac
done
if [ -z "$version" ]; then
  version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
fi
if [ -z "$version" ]; then
  echo "package: cannot read the version" >&2
  exit 1
fi

target=x86_64-unknown-linux-musl
stage="$root/dist/stage/mut-$version-x86_64"
archive="$root/packaging/yap/mut-$version-x86_64.tar.gz"

echo "package: μT $version for $target"
if [ "$build" -eq 1 ]; then
  cargo build --release --locked --target "$target"
fi

binary="$root/target/$target/release/mut"
if [ ! -x "$binary" ]; then
  echo "package: $binary is missing; run without --no-build" >&2
  exit 1
fi

rm -rf "$stage"
mkdir -p "$stage/resources"
install -m 755 "$binary" "$stage/mut"
if command -v strip >/dev/null 2>&1; then
  strip --strip-all "$stage/mut"
fi
install -m 644 LICENSE NOTICE README.md "$stage/"
install -m 644 resources/mut.1 resources/mut.desktop resources/mut.svg "$stage/resources/"

mkdir -p "$(dirname "$archive")"
tar -C "$root/dist/stage" -czf "$archive" "mut-$version-x86_64"
checksum=$(sha256sum "$archive" | cut -d' ' -f1)
echo "package: $archive"
echo "package: sha256 $checksum"

python3 - "$version" "$checksum" <<'PY'
from pathlib import Path
import sys
version, checksum = sys.argv[1], sys.argv[2]
path = Path("packaging/yap/PKGBUILD")
text = path.read_text()
lines = []
for line in text.splitlines():
    if line.startswith("pkgver="):
        line = f"pkgver={version}"
    elif line.startswith("source="):
        line = f'source=("mut-${{pkgver}}-x86_64.tar.gz")'
    elif line.startswith("sha256sums="):
        line = f"sha256sums=('{checksum}')"
    lines.append(line)
path.write_text("\n".join(lines) + "\n")
PY

if [ "$package" -eq 0 ]; then
  echo "package: static archive ready"
  exit 0
fi

if ! command -v yap >/dev/null 2>&1; then
  echo "package: yap is not installed; the static archive is ready" >&2
  exit 0
fi

distros=${YAP_DISTROS:-"arch alpine ubuntu-noble rocky-9"}
for distro in $distros; do
  echo "package: yap pull $distro"
  yap pull "$distro"
  echo "package: yap build $distro"
  yap build --sbom --skip-sync --no-makedeps ${YAP_FLAGS:-} "$distro" "$root/packaging"
done

# YAP writes relative to its packaging workdir, or to the parent when the
# rootless backend is used. Collect the artifacts into the repository.
for source in "$root/packaging/dist" "$root/../dist"; do
  if [ -d "$source" ]; then
    find "$source" -maxdepth 1 -type f -name 'mut[-_]*' -exec cp -f {} "$root/dist/" \;
  fi
done

echo "package: artifacts in $root/dist"
