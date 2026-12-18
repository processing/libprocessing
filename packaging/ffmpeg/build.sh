#!/usr/bin/env sh
# Builds the ffmpeg that video is linked against on macOS: LGPL, static, from the sources vcpkg.json pins.
# Usage: packaging/ffmpeg/build.sh [folder]   (default: target/ffmpeg)
set -eu

here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/../../target/ffmpeg}
mkdir -p "$out"
out=$(cd "$out" && pwd)
baseline=$(sed -n 's/.*"builtin-baseline": "\([0-9a-f]*\)".*/\1/p' "$here/vcpkg.json")

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) triplet=arm64-osx ;;
  Darwin-x86_64) triplet=x64-osx ;;
  *) echo "no ffmpeg build for $(uname -s) $(uname -m); use fetch.sh" >&2; exit 1 ;;
esac

vcpkg=$out/vcpkg
if [ ! -d "$vcpkg/.git" ]; then
  git init -q "$vcpkg"
  git -C "$vcpkg" remote add origin https://github.com/microsoft/vcpkg
fi
if [ "$(git -C "$vcpkg" rev-parse -q --verify HEAD 2>/dev/null || true)" != "$baseline" ]; then
  git -C "$vcpkg" fetch -q --depth 1 origin "$baseline"
  git -C "$vcpkg" checkout -q FETCH_HEAD
fi
tool=$vcpkg/vcpkg
[ -x "$tool" ] || "$vcpkg/bootstrap-vcpkg.sh"

# each library is kept as it is built, so a changed pin rebuilds only what changed
export VCPKG_DEFAULT_BINARY_CACHE="$out/archives"
mkdir -p "$VCPKG_DEFAULT_BINARY_CACHE"

"$tool" install \
  --x-manifest-root="$here" \
  --x-install-root="$vcpkg/installed" \
  --overlay-triplets="$here/triplets" \
  --triplet="$triplet" \
  --host-triplet="$triplet"

installed=$vcpkg/installed/$triplet

# the build is only what we may ship if it is LGPL 2.1 with nothing GPL linked in
notice=$installed/share/ffmpeg/copyright
if ! grep -q "GNU LESSER GENERAL PUBLIC LICENSE" "$notice" || ! grep -q "Version 2.1" "$notice"; then
  echo "ffmpeg was not built as LGPL 2.1 (see $notice); do not ship it" >&2
  exit 1
fi
for forbidden in x264 x265 xvid fdk-aac; do
  if ls "$installed"/lib/*"$forbidden"* >/dev/null 2>&1 || [ -d "$installed/share/$forbidden" ]; then
    echo "the build contains $forbidden; do not ship it" >&2
    exit 1
  fi
done

# what is left is what a later run or a cache needs: the tool, the libraries, the archives
rm -rf "$vcpkg/buildtrees" "$vcpkg/packages" "$vcpkg/downloads"

echo "PKG_CONFIG_PATH=$installed/lib/pkgconfig"
echo "FFMPEG_LICENSES=$installed/share"
