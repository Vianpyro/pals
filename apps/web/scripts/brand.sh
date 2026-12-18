#!/bin/sh
# Derives favicon.ico and apple-touch-icon.png from favicon.svg (ADR-0055, brand mark).
# From pals/, in the dev container: sh apps/web/scripts/brand.sh. CI runs it and fails on a diff,
# so the outputs are committed; typst is pinned in .devcontainer/Dockerfile, which keeps them byte-stable.
set -eu

dir=apps/web/src/public
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# png SIZE FILL OUT: the mark on a SIZE pt page at 72 ppi, so SIZE px
png() {
  printf '#set page(width: %spt, height: %spt, margin: 0pt, fill: %s)\n#image("/%s/favicon.svg", width: 100%%)\n' \
    "$1" "$1" "$2" "$dir" | typst compile --root . --format png --ppi 72 - "$3"
}

# iOS masks the corners itself: full bleed on the tile's colour
png 180 'rgb("#171b20")' "$dir/apple-touch-icon.png"
png 32 none "$tmp/32.png"

# byte N: one byte, from its decimal value
byte() { printf '%b' "\\0$(printf %o "$1")"; }

# An ICO holding one PNG entry: ICONDIR, then ICONDIRENTRY (32 x 32, 32 bpp, its length, offset 22)
n=$(wc -c <"$tmp/32.png")
{
  byte 0; byte 0; byte 1; byte 0; byte 1; byte 0
  byte 32; byte 32; byte 0; byte 0; byte 1; byte 0; byte 32; byte 0
  byte $((n % 256)); byte $((n / 256 % 256)); byte $((n / 65536 % 256)); byte $((n / 16777216))
  byte 22; byte 0; byte 0; byte 0
  cat "$tmp/32.png"
} >"$dir/favicon.ico"
