# STA64

A native 64-bit engine for Star Trek Armada II and Fleet Operations content,
written in Rust on [Bevy](https://bevyengine.org).

STA64 is a clean-room engine. It ships **no original game content**: it reads
models, textures, ODFs, maps and sounds from a user-owned Armada II / Fleet
Operations install at run time. New content uses open formats (JSON5, glTF/GLB,
KTX2, OGG).

The features that today come from patching the old 32-bit engine —
FleetOpsHook.dll, A2FOExtensions and the Armada II Refit layers — are built
into STA64 as first-class, data-driven systems instead. See
[docs/NATIVE_FEATURES.md](docs/NATIVE_FEATURES.md).

## Platforms

| Target | Status |
|---|---|
| Linux x86-64 | primary |
| Windows x86-64 | required |
| macOS Apple Silicon (aarch64) | planned, built in CI |
| Linux ARM64 | planned, built in CI |

## Layout

| Crate | Purpose | Bevy? |
|---|---|---|
| `sta_vfs` | Install/mod mounting: `Data` + `ParentMod` chain, FPQ archives, case-insensitive lookup | no |
| `sta_fpq` | FPQ v2 archive reader + bounds-checked LZO1X decoder (`--example fpq` lists/extracts) | no |
| `sta_odf` | ODF parser, `#include` resolution, typed accessors | no |
| `a2fmt` | SOD / TGA / sprite-table / ODF readers, vendored from Armada II Refit (MIT) | no |
| `sta_assets` | Layer-aware model/texture lookup and decoding over the VFS | no |
| `sta_bzn` | BZN maps, text and binary | no |
| `sta_sim` | Deterministic fixed-point lockstep simulation | no |
| `sta64` | The game: rendering, UI, audio, input, glue | yes |

Format and simulation crates stay Bevy-free so they can be tested headless,
reused by tools, and kept bit-identical across platforms.

## Building

```sh
cargo test --workspace --exclude sta64   # fast, no Bevy
cargo run -p sta64 -- --install-root "/path/to/Fleet Ops" --mod "Fleet Ops 4.0" [--view fdefiant]
```

For Fleet Operations and Roots, `--install-root` accepts the game folder or
its `Data` folder containing `Mods` or `info.ini`. If you omit the flag,
STA64 starts from the folder containing its executable. Pass the mod folder
name alone to `--mod`.

`--map [<name>]` opens the map view instead (Left/Right steps through maps,
WASD pans).

`--skirmish [<map>]` plays a match on a multiplayer map: you (seat 0, or
`--seat <n>`) against one opponent, each starting with its race's starting
forces and resources, with the HUD, fog, music, sound effects and voices, and a
notice and banner when a side is eliminated:

```sh
cargo run -p sta64 --release -- --install-root "/path/to/Fleet Ops" --mod "Fleet Ops 4.0" \
    --skirmish blueamber [--seat 0] [--opponent skirmish|idle] [--race federation] [--opponent-race klingon]
```

`--opponent skirmish` (the default) seats the skirmish AI, `--opponent idle` an
opponent that never sends a command. Without a map name the map browser opens
(Left/Right change the map). `sta64 --help` lists every flag.

In a match, use the arrow keys to pan and Home to reset the camera.
Ctrl+V resets the cinematic camera framing. Press S or Space to stop
selected units (in Armada II, Fleet Operations and Roots the stop key of the
install's `Input.map` instead), T to arm Transport, and Y to select units of the same type.
O toggles point defence where available (Shift+O in Armada I).

Press R to send damaged ships to an eligible repair yard. Armada II ranks
yards by travel time and queue length. Right-click a friendly yard to choose
it yourself. In Armada II-family profiles ships align to the yard's repair
hardpoint, and the yard sends them to its rally point when they are done.
Shift+R in stock Armada II and X in Fleet Operations 4 and Roots also
send ships to a yard automatically. Options → Controls rejects overlapping bindings.

For now `sta64` opens a model viewer over every model the mounted install
exposes. Left/Right steps through models, T cycles team colour, left-drag
orbits, right-drag pans, the wheel zooms and R resets the view.

Optional checks against real installs (skipped when unset):
`A2_GAME=<Armada II dir>` for `a2fmt`, `STA64_TEST_INSTALL` + `STA64_TEST_MOD`
for `sta_vfs`/`sta_assets`, `STA64_TEST_FPQ=<file.fpq>` for `sta_fpq`.

The toolchain is pinned in `rust-toolchain.toml`. Linux builds need the usual
Bevy system packages (`alsa-lib-devel`, `systemd-devel`/`libudev`, Wayland/X11
headers).

## Reporting an error

Windows and Linux packages include **Report a Bug** and **Maintenance settings**.
Review the preview before saving an offline ZIP or sharing selected excerpts.
For source builds, build both `sta64` and `sta_maintenance` in the same profile
to enable supervision. See [desktop maintenance](docs/MAINTENANCE.md) for
privacy, signing, optional service configuration and recovery.

Open **Esc → Diagnostics** during a match to see recent warnings and the path
to the full session log. Missing ODF references identify the originating
definition, the command, and the file the game could not load. You can
continue playing when the game has a safe fallback.

STA64 writes `session-*.txt`, `panic-*.txt`, and `fatal-exit-*.txt` locally in
its user data folder's `logs` subdirectory. On Linux that is normally
`~/.local/share/sta64/logs`. On Windows look under `%LOCALAPPDATA%\sta64\logs`
and on macOS under `~/Library/Application Support/sta64/logs`. A
`STA64_DATA_DIR` override puts the logs in that folder's `logs` subdirectory.
For a crash, review and share the matching crash report and session log.

## Licence

STA64 is licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
Release archives also carry [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
After a change to `Cargo.lock`, regenerate it with
`python3 tools/third_party_notices.py`; CI checks that it is current and that
every dependency's licence is on the list in that script.

## Docs

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — engine structure and rules
- [docs/NATIVE_FEATURES.md](docs/NATIVE_FEATURES.md) — FleetOpsHook / A2FOExtensions / Refit → native systems
- [docs/BEHAVIOUR_CHANGES.md](docs/BEHAVIOUR_CHANGES.md) — removed or changed STA64 behaviour, one file per PR in `docs/behaviour-changes/`
- [docs/MISSIONS.md](docs/MISSIONS.md) — mission scripts without DLLs (integrated MMM Lua)
- [docs/MISSION_CONVERSION.md](docs/MISSION_CONVERSION.md) — how the original mission DLLs become Lua on the player's machine
- [docs/MISSION_DLL_API.md](docs/MISSION_DLL_API.md) — every engine call the stock A1/A2 mission DLLs make, and what STA64's Lua lacks
- [docs/TESTBENCH.md](docs/TESTBENCH.md) — test bench plan: scenes, scenarios, determinism, parity with stock
- [docs/MCP.md](docs/MCP.md) — let an MCP client play an authorized seat in a local match
- [docs/ROADMAP.md](docs/ROADMAP.md) — milestones
- [docs/WORKPLAN.md](docs/WORKPLAN.md) — seams and parallel work packages for M2–M5
- [docs/STA_ARCHIVE.md](docs/STA_ARCHIVE.md) — the open `.sta` mod archive format (draft)
- [AGENTS.md](AGENTS.md) — rules for agent sessions: claiming packages, freezes, builds
- [docs/data/](docs/data/README.md) — every ODF/TT/XML/CFG/AIP feature in A1, A2 and FO, with what STA64 reads (one file per key; `tools/odf_data.py`), and the same for the model, texture and sprite formats (`tools/asset_data.py`)
