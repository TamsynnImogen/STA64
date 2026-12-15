#!/usr/bin/env bash
# Package the closed alpha (TOOL-25, docs/ALPHA_TESTBED.md).
#
#   tools/testbed/bundle.sh <testbed repo> <sta64 binary> <version> [out dir]
#
# Needs a finished tools/testbed/build.sh run (its build/check tree is the
# installed layout: Data/Mods/<Mod>/<Mod>.sta + info.ini). Writes
# <out>/STA64-Testbed-<version>-<os>-<arch>/ and a .zip of it, with the game
# and maintenance binaries, the eight mod folders, a launcher, the tester README, CREDITS.md and
# SHA256SUMS. The OS is taken from the binary (.exe = windows).
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
src=$(cd "${1:?usage: bundle.sh <testbed repo> <sta64 binary> <version> [out dir]}" && pwd)
bin=${2:?sta64 binary}
ver=${3:?version}
out=${4:-$src/dist}
case "$(basename "$bin")" in
    sta64.exe) os=windows; suffix=.exe ;;
    sta64) os=linux; suffix= ;;
    *) echo "expected sta64 or sta64.exe" >&2; exit 1 ;;
esac
helper="$(dirname "$bin")/sta64-maintenance$suffix"
[[ "$ver" =~ ^[[:alnum:]][[:alnum:].+_-]*$ ]] || { echo "invalid version" >&2; exit 1; }
for file in "$bin" "$helper"; do
    [[ -f "$file" && -s "$file" ]] || { echo "missing or empty $file" >&2; exit 1; }
done
arch=x86_64
name="STA64-Testbed-$ver-$os-$arch"
dir="$out/$name"
check="$src/build/check"
[[ -d "$check/Data/Mods/STA64Testbed" ]] || { echo "run tools/testbed/build.sh first"; exit 1; }

# A child with only info.ini can still mount its parent successfully.
# Check the entire packed selection before replacing a previous bundle.
mods=(STA64Testbed STA64Testbed_{Combat,Defence,Behaviour,Economy,Production,Fleet,Sandbox})
for mod in "${mods[@]}"; do
    folder="$check/Data/Mods/$mod"
    for file in "$folder/info.ini" "$folder/$mod.sta"; do
        [[ -f "$file" && -s "$file" && ! -L "$file" && ! -L "$folder" ]] ||
            { echo "missing or invalid Testbed file: $file" >&2; exit 1; }
    done
done

rm -rf "$dir" "$out/$name.zip"
mkdir -p "$dir"
for mod in "${mods[@]}"; do
    folder="$check/Data/Mods/$mod"
    mkdir -p "$dir/Data/Mods/$mod"
    cp "$folder/info.ini" "$folder/$mod.sta" "$dir/Data/Mods/$mod/"
done
cp "$bin" "$helper" "$dir/"
cp "$here/tools/testbed/README-TESTERS.md" "$dir/README.md"
cp "$src/CREDITS.md" "$dir/"
cp "$here/LICENSE-MIT" "$here/LICENSE-APACHE" "$here/THIRD-PARTY-NOTICES.txt" "$dir/"
# The public half of the signing key, for players who want to trust it.
if [[ -n "${STA64_TESTBED_PUBKEY:-}" ]]; then
    printf '%s STA64 Testbed\n' "$STA64_TESTBED_PUBKEY" > "$dir/STA64-Testbed-signing-key.txt"
fi
if [[ $os == linux ]]; then
    chmod +x "$dir/sta64" "$dir/sta64-maintenance"
    strip "$dir/sta64" "$dir/sta64-maintenance" 2>/dev/null || true
    cat > "$dir/run-testbed.sh" <<'RUN'
#!/usr/bin/env sh
# ./run-testbed.sh [Group]   Group: Combat Defence Behaviour Economy Production Fleet Sandbox (default)
here=$(cd "$(dirname "$0")" && pwd)
group=${1:-Sandbox}
for mod in STA64Testbed "STA64Testbed_$group"; do
    for file in "$here/Data/Mods/$mod/info.ini" "$here/Data/Mods/$mod/$mod.sta"; do
        if [ ! -f "$file" ] || [ ! -s "$file" ]; then
            echo "Missing or empty $file. Check the group and extract the full package again." >&2
            exit 1
        fi
    done
done
exec "$here/sta64" --install-root "$here" --mod "STA64Testbed_$group" --nointro
RUN
    chmod +x "$dir/run-testbed.sh"
else
    cat > "$dir/run-testbed.bat" <<'RUN'
@echo off
rem run-testbed.bat [Group]   Group: Combat Defence Behaviour Economy Production Fleet Sandbox (default)
setlocal
set "GROUP=%~1"
if not defined GROUP set "GROUP=Sandbox"
for %%M in ("STA64Testbed" "STA64Testbed_%GROUP%") do (
    for %%F in ("%~dp0Data\Mods\%%~M\info.ini" "%~dp0Data\Mods\%%~M\%%~M.sta") do (
        if not exist "%%~F" goto missing
        if exist "%%~F\" goto missing
        if %%~zF equ 0 goto missing
    )
)
"%~dp0sta64.exe" --install-root "%~dp0." --mod "STA64Testbed_%GROUP%" --nointro
exit /b %errorlevel%
:missing
echo Missing or empty Testbed file. Check the group and extract the full package again. 1>&2
exit /b 1
RUN
fi
(cd "$dir" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
(cd "$out" && zip -qr "$name.zip" "$name")
echo "bundle: $out/$name.zip ($(du -h "$out/$name.zip" | cut -f1))"
