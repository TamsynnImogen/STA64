# Roots weapon, AI and other keys (part of #883)

The 25 keys in this PR are build-ready: the rule for each game, Roots first, is in the key file note under "Roots and Armada II family rule", with the place where it is tracked. The lines below are the new items that had nowhere to be tracked yet, and the bench questions left open. None of the bench questions blocks the build work.

- [ ] `eventMoveFleeCombat`, `eventRepairCombat` (Fo3, FleetOps4, Fo4): the combat situation behind the combat voice variants is reassessed on the engine's own interval or when a tracked unit dies, not on every line, and it counts only units the team can see, with the team's sensor upgrade. Build-ready, #2112. (Read from the hooks, static)
- [ ] `buildTime`, `ship` (Armada II family): a game-setup build-time modifier, neutral by default, scales items whose class sets `ship` or `evolve`, with the matching recycle rule. In Roots a negative speed-enhancer factor speeds up the producer's builds instead of slowing the unit. Build-ready, #2113. (Read from the executables and hooks, static)
- [?] `extraWeaponHardpoints` (Fo3): when a Fleet Operations 3 unit has no `extraWeaponHardpoints`, does a weapon it gains in play fire, and from where? STA64 keeps the stock fallback until a bench run answers it (#1772).
- [?] `trekPhysicsFile` (FleetOps4): when `GAME_OPTIONS_PHYSICS` is absent from the game's config, does the game-options form still show the TrekPhysics checkbox? It decides the default visibility of the planned match option (#1772).
- [?] `destroyedBiomatterCost` (Fo3, FleetOps4, Fo4): does a captured or decommissioned craft charge its old owner the destroyed cost? The cost multipliers do not wait for this answer (#1772).
