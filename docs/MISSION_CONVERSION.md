# Mission conversion

Status: implemented. The Rust converter (`sta_mission_convert`) is the supported route and runs inside the game; the Python tools are reference only.

STA64 never loads the original games' mission DLLs. It converts the ones in the
player's own install into Lua scripts that the mission host can run. The DLLs
are only read as bytes, never loaded or executed (ADR 0004 D2). The output goes
to the user data directory and is never committed or shipped (ADR 0003).

## Inputs

- **Armada II:** the mission DLL (`*S.dsl`), the rule DLL if there is one
  (`*R.drl`), and the engine executable with its linker `.map`, used to name the
  engine calls.
- **Armada I:** its mission DLLs, handled by a separate front end
  (`crates/sta_mission_convert/src/a1/`).

## Pipeline (`crates/sta_mission_convert`)

1. **Parse** (`pe`, `image`, `map`): the PE file's sections, imports, strings
   and numbers, and the engine's vtable names.
2. **Disassemble** (`disasm`): an x86 listing in the text format `objdump`
   prints.
3. **Recognise** (`dsl`): thunks, exported data, and compiler or C runtime
   routines, including MSVC 6 `std::vector` members.
4. **Lift** (`lift`, `call`): rebuild control flow and follow registers, the
   stack and the x87 FPU into expression and statement trees. Calls through the
   engine's interface become named API calls.
5. **Decode rules** (`drl`): a rule DLL holds code, not a rule table, so each
   rule's registration, condition and action are followed symbolically.
6. **Emit** (`emit`, `prelude`, `convert`): render Lua behind a prelude of our
   own that reproduces the engine's rule and script scheduling.

What the converter cannot decode is reported or marked as not decoded, not
guessed at. Some failures drop that one mission; malformed input can abort the
whole run.

## Output and cache (`output`, `cache`)

- Scripts go to `<data>/converted/<key>/missions/*.lua`, with a manifest of
  their hashes.
- The converter deletes only files it wrote that are still unchanged, so the
  player's edits are left alone.
- It refuses to write into an install or the repository.
- Each mission is cached by a hash of its input files and the converter build.
  Failures are not cached.

## In the game (`crates/sta64/src/game/`)

- `mission_convert.rs` decides whether a run is allowed and runs it on a worker
  thread, with progress and cancel. A stamp file skips unchanged installs, and a
  lock file stops two game processes converting one install at once.
- `convert_frontend.rs` starts a run by itself, once per session, when the
  campaign cards are first shown for a base-game install that needs it, and
  reloads the campaigns afterwards.
- With a mod active, a run starts only from the buttons on the mission list.
- Converted Lua runs through `sta_mission`'s Armada I and II APIs, in the same
  restricted state as every script (ADR 0004 D13).

## Python reference tools

The Rust crate is a port of `tools/dsl_to_lua.py`, `tools/drl_to_lua.py` and
`tools/a1_to_lua.py`; install-gated parity tests compare the two.
`tools/convert_install_missions.py` is superseded: it uses a different output
folder key, so the game does not find what it writes.

## Limits

A converted mission is not necessarily playable. Open checks on mission fidelity
and playthroughs are in [`TODO.md`](../TODO.md). See also
[MISSIONS.md](MISSIONS.md) and [MISSION_DLL_API.md](MISSION_DLL_API.md).
