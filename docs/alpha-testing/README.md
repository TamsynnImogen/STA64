# STA64 Christmas 2026 closed-alpha tester guide

Keep the bundle and evidence in the invited tester channel. Use your own installed game for compatibility tests. The standalone Testbed runs without an Armada installation.

## Install and launch

1. Verify the archive against the SHA-256 supplied with your invitation. Extract the whole archive to a new writable folder. Keep the executable, launchers and any `Data` folder in their original locations.
2. In a Testbed bundle, run `./run-testbed.sh Sandbox` on Linux, `run-testbed.bat Sandbox` from Command Prompt on Windows, or `./run-testbed.command Sandbox` from Terminal on macOS. Replace `Sandbox` with the group in the [Native checklist](native.md). In an engine-only bundle, run `./sta64` on Linux, `sta64.exe` on Windows, or open the enclosed macOS app. Use its `Contents/MacOS/sta64` executable to pass arguments.
3. For a clean-install test, use a fresh OS account or set `STA64_CONFIG_DIR` and `STA64_DATA_DIR` to new writable directories before launching. Keep previous installs and saves in place. Record the full revision from `BUILD-COMMIT` beside the executable.
4. Start Testbed Scenarios from Single Player. Use Instant Action for a regular skirmish. Finish or exit and start a second match without relaunching the engine.
5. Start with default graphics settings. Record Stock or Refit rendering, the selected HUD, display resolution, scaling, window mode and any changed bindings before running a UI or performance test.

- Linux builds use the Ubuntu 24.04 runtime baseline. On Ubuntu 24.04, the required shared libraries come from `libasound2t64`, `libudev1` and `libwayland-client0`. Keep the active graphics driver and desktop runtime installed. If the loader reports a missing library, record the terminal message.
- Windows x86-64 builds require the Microsoft Visual C++ v14 x64 runtime and a working graphics driver. Run from a terminal to preserve startup output. [Microsoft runtime downloads](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist/)
- On macOS, report the exact Gatekeeper or launch message if the app cannot start.

## Mount a game you own

Use the game installation folder. For the flat stock installs, select the folder containing the original executable and data. For a `Data/Mods` installation, select the folder above `Data`. Point the engine at the intended mod folder name when testing a mod. The same arguments work with `./sta64`, `sta64.exe`, or the macOS app executable.

```sh
./sta64 --install-root "/path/to/installed/Armada" --mission-report
./sta64 --install-root "/path/to/installed/Armada II" --mission-report
./sta64 --install-root "/path/to/Fleet Operations" --mod "Exact Mod Folder Name" --mission-report
```

Use `--mission-report` to check recognition and map availability, then omit it to enter the frontend. In the last example omit `--mod` to test the base installation. Record the detected profile and asset version where shown. A Fleet Operations 4 content pack that declares a Roots asset version tests Roots rules. See the [profile guide](../FO_PROFILE_DETECTION.md) for the distinction. Keep converted missions in STA64's per-user data folder. Use your original installation and existing files without moving its data into the alpha bundle.

## Checklists and recording results

- [Armada I](armada-i.md)
- [Armada II Classic](armada-ii.md)
- [Fleet Operations 4](fleet-operations.md)
- [Roots](roots.md)
- [STA64 Native and standalone Testbed](native.md)
- [Performance and stability](performance.md)
- [General UI and usability](ui.md)

Use **P** for pass, **F** for fail, **NT** for not tested and **NA** for not applicable. One row may need multiple runs for different factions, maps or HUDs. Record each run and use NA with a reason when a mechanic does not exist in the mounted profile or scenario. For parity claims, record the original build and the steps you ran in it. Mark other expectations as install data, documentation, or unverified. For timed checks, record the start and stop events and use the same game speed.

| Build and OS | Profile, asset version, mod | Checklist ID | Status | Map, factions, seed and settings | Reproduction steps | Expected behaviour and basis | Actual behaviour | Evidence |
|---|---|---|---|---|---|---|---|---|
| | | | NT | | | | | |

## Report bugs

In the match, press **Ctrl+F12** and note the capture folder shown on screen. Send the capture and the filled result row privately. Include the exact command, selected units, expected and actual outcomes, repeat rate, and a save just before the action if available. Add screenshots or video of user-owned content only through the agreed private channel. For freezes and launch failures, include the final log and describe what the screen last showed.

Open **Esc → Diagnostics** during a match to see the session log path. The `logs` directory holds `session-*.txt`, `panic-*.txt` and `fatal-exit-*.txt`. For a crash, attach the matching report and session log.

The default data directories are `~/.local/share/sta64` on Linux, `%LOCALAPPDATA%\sta64` on Windows, and `~/Library/Application Support/sta64` on macOS. Look under `logs` and `captures` there, or in the configured data location if you set an override. Review attachments for personal paths and game data before sending. Keep original game executables, archives and mission scripts outside reports and bundles.

## Known alpha limits

An older save or replay can be refused when its format or resolved content differs. Note the creating build and exact refusal. The standalone scenario briefing lists partial and unimplemented native switches. Campaign parity, all original special weapons, production multiplayer, full editor support, full A2FOExtensions parity and every historical content version are outside the Christmas acceptance scope. Report a regression against a previously verified working case with its build and evidence. See the bundle's asset credits and MIT, Apache 2.0 and third-party notices.
