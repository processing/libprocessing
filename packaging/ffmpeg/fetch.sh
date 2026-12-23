#!/usr/bin/env sh
# Fetches the ffmpeg that video is linked against on Linux and Windows: the build pinned in ./prebuilt.
# Usage: packaging/ffmpeg/fetch.sh [folder]   (default: target/ffmpeg)
set -eu

here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/../../target/ffmpeg}
mkdir -p "$out"
out=$(cd "$out" && pwd)

case "$(uname -m)" in
  x86_64|amd64) arch=x86_64 ;;
  aarch64|arm64) arch=aarch64 ;;
  *) echo "no ffmpeg build for $(uname -m)" >&2; exit 1 ;;
esac
case "$(uname -s)" in
  Linux) platform=linux-$arch ;;
  MINGW*|MSYS*|CYGWIN*) platform=windows-$arch ;;
  *) echo "no prebuilt ffmpeg for $(uname -s); use build.sh" >&2; exit 1 ;;
esac

pin=$(grep "^$platform " "$here/prebuilt")
archive=$(echo "$pin" | cut -d' ' -f2)
sum=$(echo "$pin" | cut -d' ' -f3)
file=$out/$(basename "$archive")
root=$out/$sum

if [ ! -d "$root" ]; then
  curl -fsSL -o "$file" "https://github.com/BtbN/FFmpeg-Builds/releases/download/$archive"
  if command -v sha256sum >/dev/null 2>&1; then
    found=$(sha256sum "$file" | cut -d' ' -f1)
  else
    found=$(shasum -a 256 "$file" | cut -d' ' -f1)
  fi
  if [ "$found" != "$sum" ]; then
    echo "$file is not the pinned build: $found" >&2
    exit 1
  fi
  rm -rf "$root.part"
  mkdir -p "$root.part"
  case "$file" in
    *.zip)
      if command -v unzip >/dev/null 2>&1; then
        unzip -q "$file" -d "$root.part"
      else
        "$SYSTEMROOT/System32/tar.exe" -xf "$(cygpath -w "$file")" -C "$(cygpath -w "$root.part")"
      fi
      ;;
    *) tar -xf "$file" -C "$root.part" ;;
  esac
  mv "$root.part"/* "$root"
  rm -rf "$root.part" "$file"
fi

# only an LGPL build may be shipped
if ! head -n 1 "$root/LICENSE.txt" | grep -q "GNU LESSER GENERAL PUBLIC LICENSE"; then
  echo "$root is not an LGPL build; do not ship it" >&2
  exit 1
fi

# cargo on Windows wants its own kind of path
if command -v cygpath >/dev/null 2>&1; then
  root=$(cygpath -m "$root")
fi

echo "FFMPEG_DIR=$root"
case "$platform" in
  windows-*) echo "FFMPEG_LIBRARIES=$root/bin" ;;
  *) echo "FFMPEG_LIBRARIES=$root/lib" ;;
esac
echo "FFMPEG_LICENSES=$root/LICENSE.txt"
