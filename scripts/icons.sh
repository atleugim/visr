#!/usr/bin/env bash
# Regenerates every platform icon from packaging/icon.png (square, opaque, 1024 px: a light figure
# on a dark background that runs from one color at the top to another at the bottom). Needs
# ImageMagick, and on macOS Xcode 26 or later for actool. The files it writes are generated: rerun
# this script instead of editing them.
#
# - packaging/windows/visr.ico: the whole square with rounded, transparent corners.
# - packaging/macos/Visr.icns: for macOS before 26, which draws an icon as it is, so it is already
#   rounded and inset on the standard 1024 px grid (an 824 px tile).
# - packaging/macos/dock.png: the same tile at 512 px, which the app shows in the Dock when it runs
#   outside Visr.app, as from `cargo run`, and in the About window.
# - packaging/macos/Visr.icon and Assets.car: for macOS 26, which shapes, lights and tints the
#   icon itself. There is no layered source, so the layers are cut from the picture with masks:
#   the background becomes the bundle's fill under a grain, and the helmet and the eyes become two
#   layers, so the eyes keep their glow in dark and the system can light the helmet on its own.
#   actool compiles the bundle into Assets.car, which Info.plist names with CFBundleIconName.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
source="$root/packaging/icon.png"
macos="$root/packaging/macos"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# A color read as "r,g,b" from 0 to 1, as 0 to 255 for ImageMagick.
rgb255() {
  awk -F, '{ printf "%d,%d,%d", $1 * 255 + 0.5, $2 * 255 + 0.5, $3 * 255 + 0.5 }' <<<"$1"
}

# The source's average color under a mask, as "r,g,b" from 0 to 1.
mean_color() {
  local share
  share="$(magick "$1" -format "%[fx:mean]" info:)"
  magick "$source" "$1" -compose Multiply -composite \
    -format "%[fx:mean.r/$share],%[fx:mean.g/$share],%[fx:mean.b/$share]" info:
}

# The cut eyes lit with a glow and a core of the given colors, into $3.
lit_eyes() {
  magick "$work/eyes-cut.png" \
    \( -size 1024x1024 xc:"srgb($(rgb255 "$1"))" "$work/glow-alpha.png" -compose CopyAlpha -composite \) \
    -compose Over -composite \
    \( -size 1024x1024 xc:"srgb($(rgb255 "$2"))" \( "$work/eye-cores.png" -blur 0x1.5 \) \
    -compose CopyAlpha -composite \) -compose Over -composite "$3"
}

composer() {
  awk -F, '{ printf "srgb:%.5f,%.5f,%.5f,1.00000", $1, $2, $3 }' <<<"$1"
}

top="$(magick "$source" -format "%[fx:p{4,4}.r],%[fx:p{4,4}.g],%[fx:p{4,4}.b]" info:)"
bottom="$(magick "$source" -format "%[fx:p{4,1019}.r],%[fx:p{4,1019}.g],%[fx:p{4,1019}.b]" info:)"
magick -size 1024x1024 gradient:"srgb($(rgb255 "$top"))"-"srgb($(rgb255 "$bottom"))" "$work/bg.png"

# The helmet: what is light, or held inside what is light, and not reached from the corners. Its
# edge is softened by how light it is, and the background mixed into the edge is taken out.
magick "$source" -colorspace gray -threshold 40% -fill red \
  -draw "color 0,0 floodfill" -draw "color 1023,0 floodfill" \
  -draw "color 0,1023 floodfill" -draw "color 1023,1023 floodfill" \
  -fill white +opaque red -fill black -opaque red -colorspace gray "$work/helmet-mask.png"
magick "$source" -colorspace gray -level 23%,67% \
  \( "$work/helmet-mask.png" -morphology Dilate Disk:3 \) -compose Multiply -composite \
  \( "$work/helmet-mask.png" -morphology Erode Disk:3 \) -compose Lighten -composite \
  "$work/helmet-alpha.png"
magick "$source" "$work/bg.png" "$work/helmet-alpha.png" -channel RGB \
  -fx "u[2] < 0.01 ? 0 : (u - (1 - u[2]) * v) / u[2]" +channel "$work/helmet-color.png"

# The eyes: the light spots the dark visor slit closes in, with the glow around them. The slit's
# own color, taken away from the eyes' glow, also paints them out of the helmet.
magick "$source" -colorspace gray -threshold 30% -negate "$work/helmet-mask.png" \
  -compose Multiply -composite "$work/slit.png"
magick "$work/slit.png" -negate -fill red -draw "color 0,0 floodfill" -fill black -opaque red \
  -colorspace gray "$work/eye-spots.png"
magick \( "$work/eye-spots.png" -morphology Dilate Disk:22 \) \
  \( "$work/slit.png" -morphology Erode Disk:3 \) -compose Minus -composite "$work/slit-core.png"
slit="$(mean_color "$work/slit-core.png")"
magick "$work/eye-spots.png" -morphology Dilate Disk:9 -blur 0x2 "$work/eye-room.png"
magick "$source" -colorspace gray -level 10%,90% "$work/eye-room.png" -compose Multiply -composite \
  "$work/eye-alpha.png"

# The eyes shine more than in the picture: a wider glow, in the hue of their own halo brought to
# full light, stays inside the slit, and the eyes' cores go back on top of it in their own color.
magick \( "$work/eye-spots.png" -morphology Erode Disk:2 \) \
  \( "$work/eye-spots.png" -morphology Dilate Disk:6 \) -compose Minus -composite "$work/halo.png"
halo="$(mean_color "$work/halo.png")"
glow="$(awk -F, '{ m = $1 > $2 ? $1 : $2; m = m > $3 ? m : $3
  printf "%f,%f,%f", ($1 / m + 1) / 2, ($2 / m + 1) / 2, ($3 / m + 1) / 2 }' <<<"$halo")"
magick "$work/eye-spots.png" -morphology Erode Disk:6 "$work/eye-cores.png"
core="$(mean_color "$work/eye-cores.png")"
magick "$work/slit.png" "$work/eye-room.png" -compose Lighten -composite -morphology Dilate Disk:1 \
  \( "$work/eye-spots.png" -blur 0x10 -level 0%,75% \) -compose Multiply -composite \
  "$work/glow-alpha.png"

bundle="$macos/Visr.icon"
rm -rf "$bundle"
mkdir -p "$bundle/Assets"
# A grain over the background, coarse enough to show at Dock size. A fixed seed keeps it the same
# on every run, and as a layer of its own it stays over the system's dark and tinted fills.
magick -size 512x512 xc:gray50 -seed 7 -attenuate 1.5 +noise Gaussian -colorspace gray \
  -filter point -resize 1024x1024 -alpha set -channel A -evaluate set 18% +channel -depth 8 -strip \
  "$bundle/Assets/grain.png"
magick "$source" "$work/eye-alpha.png" -channel RGB \
  -fx "u[1] < 0.01 ? 0 : (u - (1 - u[1]) * srgb($(rgb255 "$slit"))) / u[1]" +channel \
  "$work/eye-alpha.png" -compose CopyAlpha -composite "$work/eyes-cut.png"
lit_eyes "$glow" "$core" "$work/eyes-blue.png"
lit_eyes 1,0.8,0.2 1,0.96,0.78 "$work/eyes-yellow.png"
# The middle eye is yellow: a band from halfway to its left neighbor to halfway to its right one.
band="$(magick "$work/eye-spots.png" -define connected-components:verbose=true \
  -connected-components 8 null: | awk '$NF == "gray(255)" { split($2, b, /[x+]/); print b[3], b[3] + b[1] }' \
  | sort -n | awk '{ l[NR] = $1; r[NR] = $2 } END { printf "%d,0,%d,1023", (r[1] + l[2]) / 2, (r[2] + l[3]) / 2 }')"
magick -size 1024x1024 xc:black -fill white -draw "rectangle $band" -blur 0x3 "$work/middle.png"
magick "$work/eyes-blue.png" \
  \( "$work/eyes-yellow.png" \( +clone -alpha extract "$work/middle.png" -compose Multiply -composite \) \
  -alpha off -compose CopyOpacity -composite \) -compose Over -composite -strip "$bundle/Assets/eyes.png"
magick "$work/helmet-color.png" \
  \( -size 1024x1024 xc:"srgb($(rgb255 "$slit"))" "$work/eye-room.png" -compose CopyAlpha -composite \) \
  -compose Over -composite "$work/helmet-alpha.png" -compose CopyAlpha -composite -strip \
  "$bundle/Assets/helmet.png"

# The flat icons show the layers over the background, so their eyes shine as on macOS 26.
magick "$work/bg.png" "$bundle/Assets/grain.png" -compose Over -composite \
  "$bundle/Assets/helmet.png" -compose Over -composite \
  "$bundle/Assets/eyes.png" -compose Over -composite -depth 8 "$work/art.png"

magick "$work/art.png" -alpha set \
  \( -size 1024x1024 xc:none -fill white -draw "roundrectangle 0,0,1023,1023,184,184" \) \
  -compose DstIn -composite \
  -define icon:auto-resize=256,64,48,32,24,16 \
  "$root/packaging/windows/visr.ico"

# Apple's grid: an 824 px tile, centered, with corners of radius 185.4 (rounded to 185).
magick "$work/art.png" -resize 824x824 -alpha set \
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

cat > "$bundle/icon.json" <<JSON
{
  "fill": {
    "linear-gradient": ["$(composer "$top")", "$(composer "$bottom")"],
    "orientation": {
      "start": { "x": 0.5, "y": 0 },
      "stop": { "x": 0.5, "y": 1 }
    }
  },
  "groups": [
    {
      "layers": [
        { "image-name": "eyes.png", "name": "eyes", "glass": false }
      ],
      "shadow": { "kind": "none", "opacity": 0 },
      "translucency": { "enabled": false, "value": 0 }
    },
    {
      "layers": [
        { "image-name": "helmet.png", "name": "helmet" }
      ],
      "shadow": { "kind": "neutral", "opacity": 0.5 },
      "translucency": { "enabled": true, "value": 0.3 }
    },
    {
      "layers": [
        { "image-name": "grain.png", "name": "grain", "glass": false }
      ],
      "shadow": { "kind": "none", "opacity": 0 },
      "translucency": { "enabled": false, "value": 0 }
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
