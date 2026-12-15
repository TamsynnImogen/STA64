# STA64 closed alpha — Testbed

Thank you for testing. This is a **closed alpha**: please don't share the files
or post footage without asking first.

STA64 is a new engine for Armada II / Fleet Operations style games. This bundle
runs on its own: **no game install is needed**. It contains the engine and the
*Testbed*, a test mod with two factions and one test map per group of engine
systems.

## Start

- **Linux:** `./run-testbed.sh [Group]`
- **Windows:** `run-testbed.bat [Group]`

If the launcher reports a missing file, check the group spelling and extract
the complete ZIP into a fresh directory. Keep both the base and group folders.

`Group` picks which systems are switched on (default `Sandbox`, everything):

| Group | What it switches on |
|---|---|
| `Combat` | weapons: damage, fire arcs, turrets, shot timing, hit rolls, target masks |
| `Defence` | shields and point defence |
| `Behaviour` | how units pick targets and help each other without orders |
| `Economy` | resources, officers, paying for builds |
| `Production` | yards, construction rigs, upgrade pods, station rotation |
| `Fleet` | breeders, experience, squadrons, wrecks, ship names |
| `Sandbox` | all of the above |

Then **Single Player → Testbed Scenarios** and pick the map for your group.
Each briefing says what to try and lists the group's systems. Systems marked
**"not expected to work yet"** have no engine code behind them so far: no need
to report that they do nothing.

You play the **Terran Union**; the enemy is the **Halcyon Accord**. Instant
Action / skirmish works too, with either faction.

## Cheats (single player only)

Press **Enter**, type the code, **Enter** again: `showmethemoney` (resources),
`expl` (destroy selected), `elim`, `dis` (drop shields of selected), `fps`,
`version`. **Alt+F** / **Alt+V** lift fog / shroud.

## Reporting a bug

1. When you see it, press **Ctrl+F12** in the match. A notice says
   "Capture saved: <folder>". The folder holds a replay, a snapshot and what was
   selected, so the bug can be replayed exactly.
   - Linux: `~/.local/share/sta64/captures/`
   - Windows: `%LOCALAPPDATA%\sta64\captures\`
2. Zip that folder and send it with: the group you ran, the map, what you
   expected and what happened. A screenshot helps, too.
3. Keep both STA64 executables together. Choose **Report a Bug** in the menu
   or use the exit prompt. Preview your selections before saving a diagnostic ZIP.
   Check it for private information before sharing in the invited channel.
   If the browser fails, run `./sta64-maintenance sessions` and then
   `./sta64-maintenance export SESSION --logs --crash --save`. Replace SESSION
   with the listed name. Use `.\sta64-maintenance.exe` on Windows.

## Signed files

The `.sta` archives are signed with the testbed's key; its public half is in
`STA64-Testbed-signing-key.txt`. Every file inside an archive also carries a
SHA-256 checksum, and STA64 refuses a file whose checksum does not match.
(STA64 does not show signatures in game yet; the developers check them with
the `sta-archive` tool.)

## Credits

See `CREDITS.md`. Star Ruler 2 art © Blind Mind Studios, CC-BY-NC 2.0
(non-commercial). Earth Conflict models by Immy. Sounds and skies made for the
testbed (CC0).

## Closed alpha acceptance

Record the package hash, platform, group, map and result for each step. Mark
untested checks explicitly. A switch in the briefing does not prove the map
exercises it.

### Automated gates for the packager

- Verify all LFS payloads, credits, signatures and archive contents, then check
  every entry of SHA256SUMS after extraction. Check the engine and helper pair.
- Run strict checks on eight loose and eight packed selections, the missing-asset
  negative test, eight mission reports and thirteen scenario plans. Confirm twelve
  scripted wins and Sandbox through tick 18,000 without script errors.
- Verify replay and snapshot digests from captures. Run the synthetic paid research
  and managed archive save and peer tests. Paid research is a separate fixture.

### Fresh accounts on both Linux and Windows

- [ ] On Linux extract to a fresh folder and start the shell launcher. On Windows
  extract the entire ZIP to a fresh folder and start the batch launcher. Repeat
  offline. Check the installed version and open its release details.
- [ ] Run all seven groups. Match the briefing to the scenario. Check audible
  Combat effects, mining deliveries, building completion and trade balances.
  Damage a ship, repair it at each yard and check refunds after decommissioning.
- [ ] Save, exit, restart, load and continue. Press Ctrl+F12 and retain the
  capture. Check victory and Admiral's Log in a scripted group.
- [ ] On normal exit preview a local report offline. Inspect the ZIP, copy its
  path and check it can be attached to a private Discord message or email draft.
  Do not send private data. Check that Manual only suppresses the next prompt.
- [ ] On a disposable test account use the supplied crash fixture, then separately
  interrupt both processes. Check the next-launch prompt, draft recovery and
  discard. An external stop should not be labelled a native fault.
- [ ] Only with the QA service fixtures, simulate a failed report submission,
  then save locally. Check the description survived. Approve a signed update,
  verify restart and try a broken trial. Confirm the previous pair still starts,
  saves remain intact and the original installation has not changed.
- [ ] With a disposable managed mod, check pin, update and rollback. Verify
  mismatched peers and saves are refused and work again after rollback.
  Leave service-dependent steps untested if no QA endpoint is supplied.
