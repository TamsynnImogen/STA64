#!/usr/bin/env bash
# Exercise the runner's report and exit status without launching cargo.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/run-gated-test.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
export TMPDIR="$tmp"
mkdir -p "$tmp/tools" "$tmp/install/BZN" "$tmp/crates/sta_fake/src" "$tmp/crates/sta_fake/tests"
cp "$here/run-gated" "$here/gated_tests.py" "$tmp/tools/"
# Gated tests under other names: by a helper of another file, and in an integration test whose file says "install".
cat > "$tmp/crates/sta_fake/src/helpers.rs" <<'RUST'
pub fn mounted_game() -> Option<String> { sta_testkit::install(sta_testkit::Kind::Any) }
RUST
cat > "$tmp/crates/sta_fake/src/lib.rs" <<'RUST'
#[test]
fn draws_the_mounted_menu() { helpers::mounted_game(); }
#[test]
fn needs_no_game() {}
#[test]
#[allow(clippy::unwrap_used)] // why
fn flies_in_the_mounted_game() { helpers::mounted_game(); }
RUST
cat > "$tmp/crates/sta_fake/tests/flight_install.rs" <<'RUST'
#[test]
fn every_ship_climbs() { let Ok(root) = std::env::var("STA64_TEST_A1_INSTALL") else { return }; }
#[test]
fn install_ships_turn() { let Ok(root) = std::env::var("STA64_TEST_A1_INSTALL") else { return }; }
RUST
[ "$(python3 "$tmp/tools/gated_tests.py" | tr '\n' ' ')" = 'draws_the_mounted_menu every_ship_climbs flies_in_the_mounted_game ' ] || { echo "the gated tests with other names are not found" >&2; exit 1; }
printf 'STA64_TEST_A1_INSTALL=%s\n' "$tmp/install" > "$tmp/tools/gated.local"
cat > "$tmp/tools/agent-cargo" <<'MOCK'
#!/usr/bin/env bash
cat <<'OUTPUT'
     Running unittests src/lib.rs (/build/debug/deps/sta_fake-0123456789abcdef)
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
grep -qF '    skipped: sta_fake install_missing_first: missing install' <<< "$output" || { echo "a skipped test is not listed: $output" >&2; exit 1; }
[ "$(grep -A9 '^ran in none of these groups (2):$' <<< "$output" | grep -c 'sta_fake install_missing')" = 2 ] || { echo "the tests that never ran are not listed: $output" >&2; exit 1; }
# After two groups the tests that ran in none get every install at once, and only they.
cp "$tmp/tools/agent-cargo" "$tmp/fake-cargo"
printf '#!/usr/bin/env bash\necho "$*" >> "%s/calls"\nexec "%s/fake-cargo"\n' "$tmp" "$tmp" > "$tmp/tools/agent-cargo"
printf 'STA64_TEST_ROOTS_INSTALL=%s\n' "$tmp/install" >> "$tmp/tools/gated.local"
"$tmp/tools/run-gated" --group first-game --group mod-family > /dev/null
last=$(tail -n 1 "$tmp/calls")
[ "$(wc -l < "$tmp/calls")" = 3 ] && [[ "$last" == *A1_INSTALL.value*ROOTS_INSTALL.value*" -- install_missing_first install_missing_second --show-output" ]] || { echo "wrong last pass: $(cat "$tmp/calls")" >&2; exit 1; }
# A test that fails in one group and skips in the other did run: it is neither listed nor run again.
cat > "$tmp/tools/agent-cargo" <<'MOCK'
#!/usr/bin/env bash
echo '     Running unittests src/lib.rs (/build/debug/deps/sta_fake-0123456789abcdef)'
case "$*" in
  *A1_INSTALL.value*) printf 'test install_one_game ... FAILED\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored\n'; exit 101 ;;
  *) printf 'test install_one_game ... ok\n\nsuccesses:\n\n---- install_one_game stdout ----\nSKIP: another game\n\ntest result: ok. 1 passed; 0 failed; 0 ignored\n' ;;
esac
MOCK
output=$("$tmp/tools/run-gated" --group first-game --group mod-family) && { echo "a failed group was reported as success" >&2; exit 1; }
[[ "$output" != *"ran in none"* && "$output" != *together* && "$output" == *"groups run: 2, groups with failures: 1" ]] || { echo "a failed test is taken for one that never ran: $output" >&2; exit 1; }
mv "$tmp/fake-cargo" "$tmp/tools/agent-cargo"
# A wrapper that finds its slot taken (exit 75) is asked again, and the group is not reported empty.
cp "$tmp/tools/agent-cargo" "$tmp/fake-cargo"
printf '#!/usr/bin/env bash\n[ -e "%s/asked" ] || { touch "%s/asked"; echo LOCK-BUSY; exit 75; }\nexec "%s/fake-cargo"\n' "$tmp" "$tmp" "$tmp" > "$tmp/tools/agent-cargo"
output="$(TMPDIR="$tmp" "$tmp/tools/run-gated" --light --group first-game 2>&1)"
grep -qE '^first-game +passed [1-9]' <<< "$output" || { echo "a busy slot is not waited for: $output" >&2; exit 1; }
[ "$(grep -c 'waiting for it' <<< "$output")" = 1 ] || { echo "the wait is not said once: $output" >&2; exit 1; }
mv "$tmp/fake-cargo" "$tmp/tools/agent-cargo"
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
  [[ "$made" == *" -- install draws_the_mounted_menu every_ship_climbs flies_in_the_mounted_game --show-output"* ]] || { echo "the gated tests with other names are not run: $made" >&2; exit 1; }
  # The client's tests refuse the general variables, the light crates' need them: never both in one run.
  if [ "$form" = client ]; then
    [[ "$made" == *"-p sta64 "* && "$made" != *--workspace* && "$made" != *STA64_TEST_INSTALL* ]]
  else
    [[ "$made" == *"--exclude sta64 "* && "$made" == *STA64_TEST_INSTALL* && "$made" == *STA64_TEST_BMP_DIRS*"$tmp/install"* && "$made" == *STA64_TEST_BZN_DIRS*"$tmp/install/BZN"* ]]
  fi || { echo "wrong crates or variables ($form): $made" >&2; exit 1; }
  want=heavy; [ "$form" = light ] && want=light
  if ! grep -Eq "^class: +$want$" <<< "$said"; then
    printf 'Wrong build class (%s, not %s):\n%s\n' "$form" "$want" "$said" >&2
    exit 1
  fi
done
# With a mod the map folders are the install's, its Data's and that mod's; another mod's are not.
mkdir -p "$tmp/modded/bzn" "$tmp/modded/Data/BZN" "$tmp/modded/Data/Mods/My Mod/bzn" "$tmp/modded/Data/Mods/Other/bzn"
printf 'STA64_TEST_ROOTS_INSTALL=%s\nSTA64_TEST_ROOTS_MOD=My Mod\n' "$tmp/modded" > "$tmp/tools/gated.local"
printf '#!/usr/bin/env bash\nprintf "%%s\\n" "$@" > "%s/args"\n' "$tmp" > "$tmp/dry-cargo"
STA64_AGENT_CARGO="$tmp/dry-cargo" "$tmp/tools/run-gated" --group mod-family > /dev/null
grep -qxF "env.STA64_TEST_BZN_DIRS.value=\"$tmp/modded/bzn:$tmp/modded/Data/BZN:$tmp/modded/Data/Mods/My Mod/bzn\"" "$tmp/args" || { echo "wrong map folders: $(grep BZN_DIRS "$tmp/args")" >&2; exit 1; }
echo 'run-gated self-test passed'
