#!/usr/bin/env bash
# Exercise the runner's report and exit status without launching cargo.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/run-gated-test.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
export TMPDIR="$tmp"
mkdir "$tmp/tools" "$tmp/install"
cp "$here/run-gated" "$tmp/tools/run-gated"
printf 'STA64_TEST_A1_INSTALL=%s\n' "$tmp/install" > "$tmp/tools/gated.local"
cat > "$tmp/tools/agent-cargo" <<'MOCK'
#!/usr/bin/env bash
cat <<'OUTPUT'
test install_exercises_game ... ok
test install_missing_first ... ok
test install_missing_second ... ok

successes:

---- install_missing_first stdout ----
SKIP: missing install
SKIP: missing second prerequisite
SKIP: missing third prerequisite

---- install_missing_second stdout ----
SKIP: missing install

successes:
    install_exercises_game
    install_missing_first
    install_missing_second

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
OUTPUT
if [ "${RUN_GATED_FAKE_ERROR:-0}" = 1 ]; then
  echo 'error: a later cargo test target could not start' >&2
  exit 101
fi
MOCK
chmod +x "$tmp/tools/agent-cargo"

output=$("$tmp/tools/run-gated" --group first-game)
if ! grep -Eq 'passed +1 +failed +0 +skipped +2' <<< "$output"; then
  printf 'Wrong pass/skip count:\n%s\n' "$output" >&2
  exit 1
fi
if output=$(RUN_GATED_FAKE_ERROR=1 "$tmp/tools/run-gated" --group first-game); then
  printf 'A cargo error was reported as success:\n%s\n' "$output" >&2
  exit 1
fi
grep -q '^groups run: 1, groups with failures: 1$' <<< "$output"

# The command the real wrapper makes of it: the build folder reaches cargo, and the light form is a light build.
# cargo ignores a `--config` before the subcommand when another one follows it.
cat > "$tmp/dry-cargo" <<WRAPPER
#!/usr/bin/env bash
"$here/agent-cargo" --dry-run "\$@"
exit 1  # run-gated keeps the output of a failed group only
WRAPPER
chmod +x "$tmp/dry-cargo"
for form in light client; do
  rm -f "$tmp"/run-gated.??????
  STA64_AGENT_CARGO="$tmp/dry-cargo" CARGO_TARGET_DIR="$tmp/build" "$tmp/tools/run-gated" "--$form" --group first-game > /dev/null 2>&1 || true
  said=$(cat "$tmp"/run-gated.?????? 2>/dev/null || true)
  made=$(grep '^cmd:' <<< "$said" || true)
  if [[ "${made%% test *}" != *"$tmp/build"* || "${made#* test }" == *--config* ]]; then
    printf 'The build folder does not reach cargo (%s):\n%s\n' "$form" "$said" >&2
    exit 1
  fi
  want=heavy; [ "$form" = light ] && want=light
  if ! grep -Eq "^class: +$want$" <<< "$said"; then
    printf 'Wrong build class (%s, not %s):\n%s\n' "$form" "$want" "$said" >&2
    exit 1
  fi
done
echo 'run-gated self-test passed'
