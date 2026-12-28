#!/usr/bin/env bash
# Package a release build of sta64 for one target (TOOL-09).
#
#   packaging/package.sh <linux|windows|macos> <arch> <binary> <version> <out dir>
#
# linux   -> sta64-<version>-linux-<arch>.tar.gz   (sta64, desktop entry, icon, README, licences)
# windows -> sta64-<version>-windows-<arch>.zip    (sta64.exe with its embedded icon, README, licences)
# macos   -> sta64-<version>-macos-<arch>.zip      (STA64.app: Info.plist, icns, binary, licences)
# The archive and a SHA-256 sidecar use SOURCE_DATE_EPOCH or the checkout's commit time.
# Set STA64_PACKAGE_COMMIT to the full source revision used to compile the binary.
# Prints the artefact path. Used by .github/workflows/release.yml; runs locally too.
set -euo pipefail
os=${1:?os}; arch=${2:?arch}; bin=${3:?binary}; ver=${4:?version}; out=${5:?out dir}
root=$(cd "$(dirname "$0")/.." && pwd)
[[ $ver =~ ^[A-Za-z0-9][A-Za-z0-9._+-]*$ ]] || { echo "Invalid release version: $ver" >&2; exit 2; }
[[ $arch =~ ^[A-Za-z0-9_-]+$ ]] || { echo "Invalid release architecture: $arch" >&2; exit 2; }
revision=${STA64_PACKAGE_COMMIT:-}
[[ -z $revision || $revision =~ ^[0-9a-f]{40}$ ]] || { echo "STA64_PACKAGE_COMMIT must be a full Git revision" >&2; exit 2; }
epoch=${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct)}
name="sta64-$ver-$os-$arch"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$out"
out=$(cd "$out" && pwd)

# Our licence and the notices of what the binary contains travel with every copy.
copy_licences() {
    cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$root/THIRD-PARTY-NOTICES.txt" "$1/"
}

copy_mcp() {
    local d="$1"
    mkdir -p "$d/tools" "$d/docs"
    cp "$root/tools/sta64_mcp.py" "$d/tools/"
    cp "$root/docs/MCP.md" "$d/docs/"
}

copy_tester_docs() {
    mkdir -p "$1/docs/alpha-testing"
    # Keep local notes out of releases and fail if a tester guide is missing.
    local guide
    for guide in README armada-i armada-ii fleet-operations native performance roots ui; do
        cp "$root/docs/alpha-testing/$guide.md" "$1/docs/alpha-testing/"
    done
    cp "$root/docs/MAINTENANCE.md" "$1/docs/"
    cp "$root/docs/FO_PROFILE_DETECTION.md" "$1/docs/"
    cp "$root/README.md" "$1/"
}

write_archive() {
    "${PYTHON:-python3}" "$root/packaging/write_archive.py" "$1" "$2" "$epoch"
    echo "$2"
}

record_revision() {
    if [[ -n $revision ]]; then
        printf '%s\n' "$revision" > "$1/BUILD-COMMIT"
    fi
}

case "$os" in
linux)
    d="$stage/$name"; mkdir -p "$d"
    cp "$(dirname "$bin")/sta64-maintenance" "$d/sta64-maintenance"
    cp "$(dirname "$bin")/sta64-launcher" "$d/sta64-launcher"
    chmod +x "$d/sta64-maintenance" "$d/sta64-launcher"
    cp "$bin" "$d/sta64"; chmod +x "$d/sta64"; strip "$d/sta64" 2>/dev/null || true
    cp "$root/packaging/linux/sta64.desktop" "$d/"
    cp "$root/assets/icons/STA64.png" "$d/sta64.png"
    copy_tester_docs "$d"
    copy_mcp "$d"
    copy_licences "$d"
    record_revision "$d"
    write_archive "$d" "$out/$name.tar.gz" ;;
windows)
    d="$stage/$name"; mkdir -p "$d"
    cp "$(dirname "$bin")/sta64-maintenance.exe" "$d/sta64-maintenance.exe"
    cp "$(dirname "$bin")/sta64-launcher.exe" "$d/sta64-launcher.exe"
    cp "$bin" "$d/sta64.exe"
    copy_tester_docs "$d"
    copy_mcp "$d"
    copy_licences "$d"
    record_revision "$d"
    write_archive "$d" "$out/$name.zip" ;;
macos)
    app="$stage/STA64.app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$bin" "$app/Contents/MacOS/sta64"; chmod +x "$app/Contents/MacOS/sta64"
    cp "$(dirname "$bin")/sta64-launcher" "$app/Contents/MacOS/sta64-launcher"
    chmod +x "$app/Contents/MacOS/sta64-launcher"
    sed "s/@VERSION@/$ver/g" "$root/packaging/macos/Info.plist" > "$app/Contents/Info.plist"
    iconset="$stage/STA64.iconset"; mkdir -p "$iconset"
    for s in 16 32 128 256 512; do
        sips -z $s $s "$root/assets/icons/STA64.png" --out "$iconset/icon_${s}x${s}.png" >/dev/null
        sips -z $((s * 2)) $((s * 2)) "$root/assets/icons/STA64.png" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
    done
    iconutil -c icns "$iconset" -o "$app/Contents/Resources/STA64.icns"
    copy_tester_docs "$app/Contents/Resources"
    copy_mcp "$app/Contents/Resources"
    copy_licences "$app/Contents/Resources"
    record_revision "$app/Contents/MacOS"
    write_archive "$app" "$out/$name.zip" ;;
*) echo "unknown os $os" >&2; exit 2 ;;
esac
