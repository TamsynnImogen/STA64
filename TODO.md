# STA64 TODO

Live working list. Milestones live in [docs/ROADMAP.md](docs/ROADMAP.md);
this list is what's being worked on now and what needs checking by eye.

Legend: `[ ]` to do · `[~]` in progress · `[x]` done · `[?]` done, needs your check in game/viewer

## Where the items are

The items live in [docs/todo/](docs/todo/), one file per pull request (or, for
the lists made before 2026-12-11, one per section of this file), so pull
requests working in parallel never edit the same file.

- A pull request adds its own `docs/todo/<branch>.md`: the branch name without
  `wp/`, any other `/` written `-` (`wp/SIM-04-weapons` →
  `docs/todo/SIM-04-weapons.md`, `fix/minimap` → `docs/todo/fix-minimap.md`).
  It starts with a `# ` title naming the change and its PR number, then a
  `## Needs your check` list of `[?]` lines and a `## Follow-ups` list of
  `[ ]` lines (leave out a list that would be empty).
- Items are ticked, reworded or removed in the file where they are. A file
  with nothing open left may be deleted; git keeps its history.
- Nobody adds lines to this file or to another pull request's file; a
  follow-up of an older item goes in the new pull request's own file and
  names the item it continues.

Views across all files:

```sh
python3 tools/doc_fragments.py todo --check   # every [?] line: what needs your check
python3 tools/doc_fragments.py todo --open    # everything not done
python3 tools/doc_fragments.py todo           # every file, whole
```

## Lists from before the split (2026-12-11)

In the order this file had them:

- [Needs your check](docs/todo/needs-your-check.md)
  - [Playtest checks from the 2026-11-14/15 merges](docs/todo/check-2026-11-14-15-merges.md)
  - [Playtest checks from the 2026-11-15/16 merges](docs/todo/check-2026-11-15-16-merges.md)
  - [Playtest checks from the 2026-11-20 merges](docs/todo/check-2026-11-20-merges.md)
- [Checked earlier (morning list)](docs/todo/checked-earlier-morning-list.md)
- [Now (M2: a map you can fly in)](docs/todo/now-m2-a-map-you-can-fly-in.md)
- [Later](docs/todo/later.md)
  - [Follow-ups from the 2026-11-14/15 merges](docs/todo/later-2026-11-14-15-merges.md)
  - [Follow-ups from the 2026-11-15/16 merges](docs/todo/later-2026-11-15-16-merges.md)
  - [Follow-ups from the 2026-11-20 to 2026-11-25 merges](docs/todo/later-2026-11-20-to-2026-11-25-merges.md)
  - [Follow-ups from the sprite, perf and cutscene waves (2026-11-25 to 2026-11-26)](docs/todo/later-sprite-perf-and-cutscene-waves-2026-11-25-to-2026-11.md)
  - [Follow-ups from the converter, fog and combat-presentation wave (2026-11-26 to 2026-11-27)](docs/todo/later-converter-fog-and-combat-presentation-wave-2026-11-26.md)
  - [Follow-ups from the converter, fog, Lua and save-test wave (2026-11-27)](docs/todo/later-converter-fog-lua-and-save-test-wave-2026-11-27.md)
  - [Follow-ups from the save, group-movement and conversion-hook wave (2026-11-27 to 2026-11-28)](docs/todo/later-save-group-movement-and-conversion-hook-wave-2026-11.md)
  - [Follow-ups from the save screens, conversion front end and explosion wave (2026-11-28)](docs/todo/later-save-screens-conversion-front-end-and-explosion-wave.md)
  - [Follow-ups from the dying phase, warp gates, minimap and cinematic window wave (2026-11-28)](docs/todo/later-dying-phase-warp-gates-minimap-and-cinematic-window.md)
  - [Follow-ups from the shot director, cursor table, menu button and warp switch wave (2026-11-28)](docs/todo/later-shot-director-cursor-table-menu-button-and-warp-switch.md)
  - [Follow-ups from the stock sparks, warp look, mod names and comment sweep wave (2026-11-28)](docs/todo/later-stock-sparks-warp-look-mod-names-and-comment-sweep.md)
  - [Follow-ups from the mission endings check (#1445, 2026-12-03)](docs/todo/later-mission-endings-check-1445-2026-12-03.md)
  - [Follow-ups from the nebula routing fix (#1543, #1502, 2026-12-04)](docs/todo/later-nebula-routing-fix-1543-1502-2026-12-04.md)
  - [Follow-ups from the 2026-12-06 playtest fixes (#1635 to #1649)](docs/todo/later-2026-12-06-playtest-fixes-1635-to-1649.md)
  - [ODF keys with no effect, and keys wrongly called dead (fix/no-effect-odf-keys, 2026-12-10)](docs/todo/later-odf-keys-with-no-effect-and-keys-wrongly-called-dead.md)
  - [Follow-ups from the FO profiles' stock engine rules (fix/fo-profiles-a2-engine-rules, 2026-12-10)](docs/todo/later-fo-profiles-stock-engine-rules-fix-fo-profiles-a2.md)
  - [Follow-ups from special-weapon autonomy and forced fire effects (wp/special-autonomy-force-av, 2026-12-11)](docs/todo/later-special-weapon-autonomy-and-forced-fire-effects-wp.md)
  - [Follow-ups from the cloaking core (#1724, 2026-12-11; read from the executable and hook DLLs, static)](docs/todo/later-cloaking-core-1724-2026-12-11-read-from-the-executable.md)
  - [Planets, nebulae, asteroids, starfield (#1725, read from the executable, static)](docs/todo/later-planets-nebulae-asteroids-starfield-1725-read-from-the.md)
  - [Follow-ups from the physics selector and Borg flight keys (wp/physics-selector-borg-keys, 2026-12-11)](docs/todo/later-physics-selector-and-borg-flight-keys-wp-physics.md)
  - [Follow-ups from the FO hook keys in every FO profile (#1762, wp/fo-hook-keys-all-fo, 2026-12-11)](docs/todo/later-fo-hook-keys-in-every-fo-profile-1762-wp-fo-hook-keys.md)
  - [Follow-ups from the HUD name colours, status tiers and tooltip delays (#1788, #1782; read from the executable and hooks, static)](docs/todo/later-hud-name-colours-status-tiers-and-tooltip-delays-1788.md)
- [Backward compatibility gaps (Armada I, Armada II, Fleet Operations)](docs/todo/backward-compatibility-gaps-armada-i-armada-ii-fleet.md)
  - [Decided (Tammy, 2026-11-16)](docs/todo/compat-decided-tammy-2026-11-16.md)
  - [Loader and parser rules](docs/todo/compat-loader-and-parser-rules.md)
  - [Fixed-name and per-format files](docs/todo/compat-fixed-name-and-per-format-files.md)
  - [Game modes, saves, missions, network](docs/todo/compat-game-modes-saves-missions-network.md)
  - [Suggested order](docs/todo/compat-suggested-order.md)
  - [ODF keys (760 names the originals read that STA64 does not)](docs/todo/compat-odf-keys-760-names-the-originals-read-that-sta64-does.md)
  - [ODF class labels with no code (82)](docs/todo/compat-odf-class-labels-with-no-code-82.md)
  - [Header config names (`*.h`) the originals read](docs/todo/compat-header-config-names-h-the-originals-read.md)
  - [CFG keys](docs/todo/compat-cfg-keys.md)
  - [AIP names](docs/todo/compat-aip-names.md)
  - [Unit voices (#1711, read from the executable, static)](docs/todo/compat-unit-voices-1711-read-from-the-executable-static.md)
  - [Mining and economy keys (#1716, read from the executables and hooks, static)](docs/todo/compat-mining-and-economy-keys-1716-read-from-the.md)
  - [Bore range and missile detonator (read from the executable, static)](docs/todo/compat-bore-range-and-missile-detonator-read-from-the.md)
  - [Weapon for ships and bio pulse (#1723, read from the executable, static)](docs/todo/compat-weapon-for-ships-and-bio-pulse-1723-read-from-the.md)
- [Done recently](docs/todo/done-recently.md)
