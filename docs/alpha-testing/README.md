# STA64 Christmas 2026 closed-alpha tester guide

Keep the bundle and evidence in the invited tester channel. Use your own installed game for compatibility tests. The standalone Testbed runs without an Armada installation.

## Install and launch

1. Verify the archive against the SHA-256 supplied with your invitation. Extract the whole archive to a new writable folder. Keep the executable, launchers and any `Data` folder in their original locations.
2. In a Testbed bundle, run `./run-testbed.sh Sandbox` on Linux, `run-testbed.bat Sandbox` from Command Prompt on Windows, or `./run-testbed.command Sandbox` from Terminal on macOS. Replace `Sandbox` with the group in the [Native checklist](native.md). To launch an engine-only build on macOS, open the enclosed app. Use its `Contents/MacOS/sta64` executable to pass arguments.
3. For a clean-install test, use a fresh OS account, or on Linux point `XDG_CONFIG_HOME` and `XDG_DATA_HOME` at new directories before launching. Keep previous installs and saves in place. Record the build shown in the game or log.
4. Start Testbed Scenarios from Single Player. Use Instant Action for a regular skirmish. Finish or exit and start a second match without relaunching the engine.
5. Start with default graphics settings. Record Stock or Refit rendering, the selected HUD, display resolution, scaling, window mode and any changed bindings before running a UI or performance test.

On Linux, check the startup log for a missing runtime library if the binary exits before the menu. On Windows, run from a terminal to preserve startup output. On macOS, report the exact Gatekeeper or launch message if the app cannot start.

## Mount a game you own

Use the game installation folder. For the flat stock installs, select the folder containing the original executable and data. For a `Data/Mods` installation, select the folder above `Data`. Point the engine at the intended mod folder name when testing a mod. The same arguments work with `./sta64`, `sta64.exe`, or the macOS app executable.

```sh
./sta64 --install-root "/path/to/installed/Armada" --mission-report
./sta64 --install-root "/path/to/installed/Armada II" --mission-report
./sta64 --install-root "/path/to/Fleet Operations" --mod "Exact Mod Folder Name" --mission-report
```

Use `--mission-report` to check recognition and map availability, then omit it to enter the frontend. In the last example omit `--mod` to test the base installation. Record the detected profile from the `Profile:` line printed at start (it names the detection step and the file that decided, for example a parent mod's or the base game's `info.ini`).

When an asset looks as if it came from the wrong mod, ask where it resolves from. Give a path as the game knows it, or a bare model, texture or sound name; `--where` can be repeated, and it prints every layer that has the file, the one used first:

```sh
./sta64 --install-root "/path/to/Fleet Operations" --mod "Exact Mod Folder Name" --where sprites/sprites.spr --where ModelName
``` A Fleet Operations 4 content pack that declares a Roots asset version tests Roots rules. See the [profile guide](../FO_PROFILE_DETECTION.md) for the distinction. Keep converted missions in STA64's per-user data folder. Use your original installation and existing files without moving its data into the alpha bundle.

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

Default locations are `~/.local/share/sta64` on Linux, `%LOCALAPPDATA%\sta64` on Windows, and `~/Library/Application Support/sta64` on macOS. Look in `captures` and `logs` under the appropriate location. Review attachments for personal paths and game data before sending. Keep original game executables, archives and mission scripts outside reports and bundles.

## Known alpha limits

An older save or replay can be refused when its format or resolved content differs. Keep the original file and try the STA64 build, installation and mod set used to create it. Record both digests in a content mismatch, along with the build, map and active mod. The standalone scenario briefing lists partial and unimplemented native switches. Campaign parity, all original special weapons, production multiplayer, full editor support, full A2FOExtensions parity and every historical content version are outside the Christmas acceptance scope. Report a regression against a previously verified working case with its build and evidence. See the bundle's asset credits and MIT, Apache 2.0 and third-party notices.
