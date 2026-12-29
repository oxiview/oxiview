#!/bin/sh
# Refresh the committed website data from the window-free native catalog.
set -eu
cd "$(dirname "$0")/../.."
command -v cwebp >/dev/null || { echo "cwebp is required to encode the catalog." >&2; exit 1; }
workdir="${LINEAR_EXPORT_ROOT:-$HOME/.tmp}"
mkdir -p "$workdir"
stage=$(mktemp -d "$workdir/oxiview-linear-XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
cargo run --release -p oxiview-ui-design -- --render "$stage" --catalog
for input in "$stage"/*.png; do
    cwebp -quiet -lossless -mt -m 4 -q 65 "$input" -o "${input%.png}.webp"
done
mkdir -p website/content website/assets/linear
cp "$stage"/*.webp website/assets/linear/
cp "$stage/linear.mjs" website/content/
