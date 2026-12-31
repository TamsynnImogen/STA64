# Content loading from the per-game sweep (PR #2133)

## Follow-ups

- [ ] Fleet Operations 3.x and 4 application-folder copy: mount each layer's copy in the per-user AppData folder as the layer's lowest loose root, as a Roots mod's settings-folder copy now is (`Vfs::mount_roots_app_copies` in `crates/sta_vfs/src/lib.rs`). Needs the per-user path per profile and per platform (ADR 0004 D6). Continues compat-loader-and-parser-rules.md.
- [ ] Accelerator-cannon special: an absent `maxCiviliansKilled`/`maxCrewMembersKilled` should take the engine root default (STA64 reads 0); check which other ordnance classes still read an absent `lifeSpan` as 0 instead of never expiring.
- [ ] Unknown weapon `classLabel` (Armada II family): a numbered weapon slot whose ODF names no weapon class is an empty slot. Needs the engines' full weapon class list in `sta_content`. Continues odf-m2-must-stop-gates.md line 5.
- [ ] `list_mods` lists a link to a sibling mod as a second row with the same name (the load order already counts it once). Cosmetic. Continues later-stock-sparks-warp-look-mod-names-and-comment-sweep.md.
- [ ] Roots mods' settings-folder copies are still not read by the headless menu scene, the mission readiness probe, the mission converter's install read, `sta_bench` capture/golden/pair, `sta_tools` and examples; switch them to `sta_content::profile::mount_install`.
- [ ] The Roots `.tt` reader is the same as Fleet Operations 4's: a repeated row adds its group to the earlier ones (read from the hook, static). Turn the rule on for Roots (`ReaderRules::of` in `crates/sta_content/src/techtree.rs`) and compare the tech tree of the installed files before and after. A count by script (2026-12-31): nearly all items that change end withheld either way, but in one tree a few items that are free today would get requirements, so their buttons could be locked. Look at those first. Open too: in the hook a withholding row sets a flag that a later row may not clear, while STA64 lets the last row decide.
- [ ] `pathing_cost` absent in Armada I (paused): `CANNOT_PATH_INTO_COST` minus one. Continues odf-verdicts-d2-map-objects.md.
