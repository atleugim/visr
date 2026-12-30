#!/usr/bin/env bash
# Signs a published release, so Visr offers it as an update. It needs gh and minisign, and runs on
# the computer that has the secret key, which never goes to GitHub.
set -euo pipefail

usage="usage: sign-release.sh vX.Y.Z <secret-key-file>"
tag="${1:?$usage}"
secret="${2:?$usage}"
root="$(cd "$(dirname "$0")/.." && pwd)"
repo="${VISR_REPO:-atleugim/visr}"

[[ "$tag" =~ ^v[0-9]+(\.[0-9]+)+$ ]] || { echo "$usage" >&2; exit 1; }
[ -f "$secret" ] || { echo "$secret not found" >&2; exit 1; }
# The script changes folder below, where a relative path would no longer lead to it.
secret="$(cd "$(dirname "$secret")" && pwd)/$(basename "$secret")"

dir="$(mktemp -d)"
trap 'rm -rf "$dir"' EXIT

gh release download "$tag" --repo "$repo" --dir "$dir"
cd "$dir"
rm -f SHA256SUMS.minisig

# The checksums have to be those of the files published, and of this version.
shasum -a 256 -c SHA256SUMS
for ending in macos-universal.dmg windows-x64.exe windows-arm64.exe; do
  awk -v name="visr-$tag-$ending" '$2 == name { found = 1 } END { exit !found }' SHA256SUMS \
    || { echo "SHA256SUMS has no visr-$tag-$ending" >&2; exit 1; }
done

echo
GH_PAGER="cat" gh release view "$tag" --repo "$repo" --json author,publishedAt,url \
  --jq '"Published by \(.author.login) on \(.publishedAt)\n\(.url)"'
read -r -p "Sign it, so every Visr offers it as an update? [y/N] " answer
[ "$answer" = y ] || { echo "Not signed."; exit 1; }

# -H: Visr doesn't take the other kind of signature, which old versions of minisign make.
minisign -S -H -s "$secret" -t "visr $tag" -x SHA256SUMS.minisig -m SHA256SUMS

# Visr only takes these two keys.
signed=false
for key in release spare; do
  public="$root/packaging/keys/$key.pub"
  if minisign -V -H -q -p "$public" -x SHA256SUMS.minisig -m SHA256SUMS 2>/dev/null; then
    signed=true
  fi
done
$signed || { echo "That key isn't one of packaging/keys, so nothing was uploaded." >&2; exit 1; }

gh release upload "$tag" SHA256SUMS.minisig --repo "$repo" --clobber
echo "Signed: Visr now offers $tag."
