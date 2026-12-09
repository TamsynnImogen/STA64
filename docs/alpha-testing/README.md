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

Default locations are `~/.local/share/sta64` on Linux, `%LOCALAPPDATA%\sta64` on Windows, and `~/Library/Application Support/sta64` on macOS. Look in `captures` and `logs` under the appropriate location. Review attachments for personal paths and game data before sending. Keep original game executables, archives and mission scripts outside reports and bundles.

## Known alpha limits

An older save or replay can be refused when its format or resolved content differs. Keep the original file and try the STA64 build, installation and mod set used to create it. Record both digests in a content mismatch, along with the build, map and active mod. The standalone scenario briefing lists partial and unimplemented native switches. Campaign parity, all original special weapons, production multiplayer, full editor support, full A2FOExtensions parity and every historical content version are outside the Christmas acceptance scope. Report a regression against a previously verified working case with its build and evidence. See the bundle's asset credits and MIT, Apache 2.0 and third-party notices.

## Legacy behaviour verification

Baseline `ed71b2cdf0cbc0e202fbbba12e71b733d6a15515`. The original executable and mounted data checks below are distinct from STA64 tests. A windowed side-by-side comparison remains open.

| Feature | Original behaviour | STA64 before | Closed proposal | STA64 now | Verification status |
| --- | --- | --- | --- | --- | --- |
| Fleet Operations 4 and Roots repeat build | An active zero-ratio missile reflector rotates completed jobs. A full queue loses one entry on completion. The deferred-payment start path drops jobs blocked by tech or capacity and waits when payment fails. | The control showed the active reflector. Completed jobs did not repeat. | #1684 appended jobs but could start them with a full fleet or a missing lab. Its trigger omitted the missile-reflection condition. | Deferred-payment yards recheck live prerequisites, capacity and affordability when a repeat reaches the head. Pending repeats survive save/load and toggling the reflector off. | Static and data verified on the inspected Roots-hosted builds. STA64 regression coverage. Early-payment yards, exact same-tick ordering across different producers, and original runtime comparison remain open. |
| Stock shield-impact tint | Stock A2 uses a linear red-to-green tint. An attached beam can refresh it. The FO4 family can use a neutral tint instead and select a separate critical cap below the 20 percent boundary. | Stock always applied a damage tint. | #1685 documented the stock gradient with Roots unresolved. | Stock A2 refreshes attached beam tint. FO4 and Roots read `SHIELD_EFFECT_DAMAGE_COLORED`. FO4 and Roots resolve the normal and critical models from mounted ODFs. These choices are cosmetic. | Static and data verified for the inspected profiles. Mounted model resolution and offscreen GPU checks passed. Original windowed colour, shields-down and rescale still need visual checks. |
| Armada I crew, damage and recovery | One pool absorbs shield damage. Residual damage rolls a location. Critical hits can destroy the craft, and subsystem destruction can take crew. Onboard repair uses authored intervals and crew modifiers, and restores a damage-disabled subsystem at full HP. | Hull, crew, critical damage and derelicts already used Armada I rules. Ordinary onboard recovery was missing. | #1686 proposed a fixed 25% per second and left destroyed systems offline. | Armada I restores whole subsystem points on the authored timer and persists progress. Existing crew and critical rules remain in use. | Static verified for ordinary repair. Scripted disable interactions, special modifiers, exact yard acceleration and further original combat comparisons remain open. |

Mounted STA64 fixtures repeated an authored build on base Roots, the bundled AssetVersion 50000 Fleet Ops 4 pack, the 40000 compatibility mount and Classic Enhanced. A mounted Armada I scout restored its engines after their destruction. These fixtures exercised the simulation and mounted content. The original binaries and notes remain in the private research workspace.

Recent saves and replays whose content digest differs after the simulation changes require their original STA64 build and content. The shield colour switch alone does not change the digest. Report repeat-build, shield or combat discrepancies with the relevant profile checklist and link issues #1681, #1621 or #1574.
