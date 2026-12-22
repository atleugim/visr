#!/usr/bin/env bash
# Regenerates every platform icon from packaging/icon.png (square, opaque, 1024 px, a black glyph
# on white). Needs ImageMagick, and on macOS Xcode 26 or later for actool. The files it writes are
# generated: rerun this script instead of editing them.
#
# - packaging/windows/visr.ico: the whole square with rounded, transparent corners.
# - packaging/macos/Visr.icns: for macOS before 26, which draws an icon as it is, so it is already
#   rounded and inset on the standard 1024 px grid (an 824 px tile).
# - packaging/macos/dock.png: the same tile at 512 px, which the app shows in the Dock when it runs
#   outside Visr.app, as from `cargo run`, and in the About window on every platform.
# - packaging/macos/Visr.icon and Assets.car: for macOS 26, which shapes, lights and tints the
#   icon itself. The Icon Composer bundle holds the glyph alone over a white fill, and actool
#   compiles it into Assets.car, which Info.plist names with CFBundleIconName.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
source="$root/packaging/icon.png"
macos="$root/packaging/macos"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

magick "$source" -alpha set \
  \( -size 1024x1024 xc:none -fill white -draw "roundrectangle 0,0,1023,1023,184,184" \) \
  -compose DstIn -composite \
  -define icon:auto-resize=256,64,48,32,24,16 \
  "$root/packaging/windows/visr.ico"

# Apple's grid: an 824 px tile, centered, with corners of radius 185.4 (rounded to 185).
magick "$source" -resize 824x824 -alpha set \
  \( -size 824x824 xc:none -fill white -draw "roundrectangle 0,0,823,823,185,185" \) \
  -compose DstIn -composite \
  -compose Over -background none -gravity center -extent 1024x1024 \
  "$work/tile.png"
iconset="$work/Visr.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
  magick "$work/tile.png" -resize "${size}x${size}" "$iconset/icon_${size}x${size}.png"
  magick "$work/tile.png" -resize "$((size * 2))x$((size * 2))" "$iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$iconset" -o "$macos/Visr.icns"
# Stripped of metadata, so the bytes embedded in the binary change only with the picture.
magick "$work/tile.png" -resize 512x512 -strip "$macos/dock.png"

# The glyph alone: dark pixels become opaque black, white ones transparent, so macOS 26 can put
# it over its own dark and tinted fills.
bundle="$macos/Visr.icon"
rm -rf "$bundle"
mkdir -p "$bundle/Assets"
magick "$source" -colorspace gray -negate -background black -alpha shape "$bundle/Assets/glyph.png"
cat > "$bundle/icon.json" <<'JSON'
{
  "fill": {
    "solid": "srgb:1.00000,1.00000,1.00000,1.00000"
  },
  "groups": [
    {
      "layers": [
        {
          "image-name": "glyph.png",
          "name": "glyph",
          "fill-specializations": [
            {
              "appearance": "dark",
              "value": {
                "solid": "srgb:1.00000,1.00000,1.00000,1.00000"
              }
            },
            {
              "appearance": "tinted",
              "value": {
                "solid": "srgb:1.00000,1.00000,1.00000,1.00000"
              }
            }
          ]
        }
      ],
      "shadow": {
        "kind": "neutral",
        "opacity": 0.5
      },
      "translucency": {
        "enabled": true,
        "value": 0.5
      }
    }
  ],
  "supported-platforms": {
    "squares": ["macOS"]
  }
}
JSON

mkdir "$work/actool"
xcrun actool "$bundle" \
  --compile "$work/actool" \
  --app-icon Visr \
  --include-all-app-icons \
  --platform macosx \
  --minimum-deployment-target 11.0 \
  --output-partial-info-plist "$work/actool/partial.plist" \
  --errors --warnings --output-format human-readable-text >/dev/null
cp "$work/actool/Assets.car" "$macos/Assets.car"
