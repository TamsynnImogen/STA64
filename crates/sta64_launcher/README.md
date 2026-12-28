# STA64 Launcher

Build with `tools/agent-cargo build --release -p sta64_launcher`. The output is
one desktop executable, `sta64-launcher` (`.exe` on Windows). The library,
release picker and procedural artwork use egui with OpenGL. The folder picker
uses a system dialog (on Linux, the desktop portal).

The launcher searches common games folders two levels deep on startup.
**Add folder** remembers another game or library folder. Expand a game to
launch a mod. The game receives the install path and the mod folder via
`--install-root` and `--mod`. Original game executables are never launched.

Use the version in the upper right to switch releases. The launcher checks
the latest 100 public GitHub releases, including prereleases, for desktop
archives matching the current OS and architecture. It checks size and SHA-256
against the GitHub asset metadata before extracting the game and maintenance
executables. This trusts the GitHub release publisher. The launcher keeps its
own copies under `~/.sta64-launcher` and changes its selection only after
installation succeeds. Existing installs and the maintenance tool's signed
update channel are separate. Each desktop release includes the launcher beside the game executable.
On macOS, the launcher is inside `STA64.app/Contents/MacOS/`.

Before a release is selected, the launcher can use a sibling STA64 binary
from the same build. A release folder name supplies its version when available.
For a separate local build, set `STA64_BIN` to the executable and
`STA64_BIN_VERSION` to its version. Older builds can start the game when
asked for their version, so the launcher never probes them. To try the
launcher with isolated preferences and downloads, set `STA64_LAUNCHER_HOME`
to a new directory.

The library reads loose ICO files declared in host and mod metadata. A game
without a host icon can inherit the icon of its sole standalone mod. Next it
tries GOG game icons and Windows launcher resources, then a planet. Mods
without an icon keep their cube. Installation artwork stays on the local
machine and is loaded again on rescan.
