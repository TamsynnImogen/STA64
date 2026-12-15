# FO special-weapon effect keys per game (#1957)

## Needs your check

- [?] Uni boarding (#1772): bench a Uni torpedo with `boardingPercent = 1`, a short `boardingTime` and a `boardingRate` on an enemy ship in Fleet Operations 4.0: one party should act once when the time runs out, not a stream. STA64's "once at expiry" is inferred from the engine's timer class.
- [?] Roots `requiredCrew` (#1772): what the player sees when the source's production queue is busy (does the replacement wait, and for how long?).
- [?] Resource weapons (#1772): does an always-active resource weapon on a station under construction grant? STA64 waits for it to be built.

## Follow-ups

- [ ] Button (toggled) `resourceweapon`s: a press toggles the weapon; while active it grants per second (or the lump every tick with `oneTimeMode`) and charges `specialEnergyCost`, turning off when energy would go negative. Not implemented; the weapons are skipped.
- [ ] `specialEnergyCost` on always-active resource weapons: charged per second (or once with `oneTimeMode`), no grant without the energy. Dormant in shipped data; not implemented.
- [ ] Roots `requiredCrew`: a flag rule tied to the owner's production queue (only partly traced). Not implemented; waits for the bench question above.
- [ ] `alwaysDeductValues` and `forceAudioVisual` on `cannonimp` (all FO): a fire cycle that fires nothing charges costs and resets the cooldown, or plays the fire sound and owner animation. Not implemented.
- [ ] `showOnlyIfHasTech` (3.x only): hide a special-weapon button while its technology is unavailable. Not implemented.
- [ ] `destroyed*Cost`: the hooks scale the charge by the unit cost modifier and the AI difficulty factor; STA64 charges the plain amount.
- [ ] Negative `drainShieldRate`: the engine adds shields while they are above zero (read from the executable, static; the cap is not traced); STA64 drops it. Negative `drainCrewRate` and `drainHullRate`: what the engine does with them is not traced; STA64 drops them.
- [ ] Uni boarding race: the hooks take the attacker craft's race at the hit; STA64 takes it at expiry and falls back to the team's race when the attacker is gone.
- [ ] `autoExpireTime` applies to every craft class in the hooks; STA64 expires hidden helpers only.
- [ ] AI special-weapon autonomy: the engine sets autonomy 2 for AI units in Fleet Operations profiles when the setup has automatic special weapons; STA64 does so only in stock Armada II. (build-ready: A2, FO 3.x, FO 4, Roots: the stock craft initialisation sets special-weapon autonomy 2 for computer units when the setup has automatic special weapons; the routine is unchanged in the FO and Roots engines, so it applies there too (executable, static). A1: not concerned. STA64 (`sta_sim/src/spawn.rs:205-221`) forces it only in Sta2Classic; extend to Fo3, FleetOps4, Fo4)
- [ ] `requiredDilithium` / `requiredLatinum` / `requiredMetal` / `requiredBiomatter` on a replacement weapon: the 3.x hook checks each pool holds the amount times the cost multiplier (a float, nothing spent); the Evolution and Roots hooks load them as ints and never use them. Not implemented.
- [x] `ignoreShotDelayEffects` on a non-cannon weapon (FleetOps4, Fo4): no sim test pins that its reload skips the reload upgrade and the fire-rate factor of a timed special while keeping the crew factor; only the reader gate is tested. (accepted: Test-only gap)
- [x] The permanent `ResourceGranted` effect of a used `oneTimeMode` resource weapon keeps the specials step from taking its empty shortcut in Fleet Operations games with such weapons: it costs time only, no rule changes. A record outside the timed-effect list would avoid it. (accepted: Costs time only and no rule change)
