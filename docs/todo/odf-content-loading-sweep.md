# Content loading from the per-game sweep (PR #2133)

## Follow-ups

- [ ] Fleet Operations 3.x and 4 application-folder copy: mount each layer's copy in the per-user AppData folder as the layer's lowest loose root, as a Roots mod's settings-folder copy now is (`Vfs::mount_roots_app_copies` in `crates/sta_vfs/src/lib.rs`). Needs the per-user path per profile and per platform (ADR 0004 D6). Continues compat-loader-and-parser-rules.md line 20.
- [ ] Absent weapon defaults, rest (Armada II family): `maxCiviliansKilled` and `maxCrewMembersKilled` take the weapon class's built-in root value, an absent `lifeSpan` never expires, and the probe ordnance's absent scan range; STA64 reads them as zero or does not model them. Continues odf-verdicts-d5-weapons.md line 23.
- [ ] Unknown weapon `classLabel` (Armada II family): a numbered weapon slot whose ODF names no weapon class is an empty slot. Needs the engines' full weapon class list in `sta_content`. Continues odf-m2-must-stop-gates.md line 5.
- [ ] Formations: a file whose `m_formationID` matches a built-in shape replaces it. STA64's built-in shapes (`BuiltIn` in `crates/sta_content/src/formation.rs`) carry no id; give them the engine's ids first. Continues later-converter-fog-lua-and-save-test-wave-2026-11-27.md line 64.
- [ ] `list_mods` lists a link to a sibling mod as a second row with the same name (the load order already counts it once). Cosmetic. Continues later-stock-sparks-warp-look-mod-names-and-comment-sweep.md line 24.
- [ ] `renderIgnoreCameraDistance` (FleetOps4, Fo4): the draw pass consumer (draw past the camera-distance cut-off). Continues docs-odf-sweep-key-corrections.md line 20.
- [ ] The Roots settings-folder copies join the mount at the game's main mount and on a mod switch (`sta_content::profile::mount_install`); the other `Vfs::mount_install` callers (audio, mission host, tools, tests) still mount without them. Move them over where they read mod content.
- [ ] The Roots settings folder's base-game copy: the hook evidence covers a mod's copy only; whether the base game reads anything from the folder's root besides saves, logs and settings is not traced.
- [ ] `requiredAlliedRace` with a name no race has: the original stops loading; STA64 warns and drops the requirement (interim). Keep or refuse the content once mod-facing load errors have a rule.
- [ ] Roots `.tt` tech tree: Fo4 keeps the legacy `.tt` reader rules (`ReaderRules::of` in `crates/sta_content/src/techtree.rs`) until the Roots `.tt` reader is traced.
- [ ] `pathing_cost` absent in Armada I (paused): `CANNOT_PATH_INTO_COST` minus one. Continues odf-verdicts-d2-map-objects.md line 11.
