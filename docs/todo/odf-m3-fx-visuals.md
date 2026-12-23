# Commando, nanite, shield-type and build-animation effect keys (sweep M3)

The special-weapon visuals of sweep slice M3: the commando fall, the nanite roll, `shieldGeometryName` and the shipyard `buildAnimation`. The black hole and flux wave scale are #2010's.

## Follow-ups

- [?] Commando fall: the pitch steps once per game update with no time factor; STA64 takes its sim tick as the update. The original's update rate and the wrap of the angle are bench questions (#1772).
- [?] Commando fall in the Fleet Operations profiles: their data sets none of the four keys, which STA64 reads as 0 (nothing drawn after the hit); how long the teams stay and fall there is a bench question (#1772).
- [?] Nanite roll: STA64 turns the bolt's rays rather than a model. Settled statically in #2246: a shot with a target spins steadily; only a shot without one speeds up, and its update length is still a bench question (#1772).
- [ ] Commando fall: the team is placed on the target's selection sphere toward the shooter, facing the target; the original keeps its place and facing relative to the target at the hit, which the sim's flat flight does not give (#1989).
- [x] Commando team in flight: drawn as the generic bolt, not its `shotGeometry` model (#1989). Fixed in the Armada II family (#2333, read from the executable, static): its model at unit scale, stepping at its target with its front along its flight; Armada I keeps the bolt.
- [x] Colonizer pods carry the same four fall keys; whether their class uses the commando fall is not traced (#1989). (matches: Colonizer pods do not use the commando fall: their class is built on the missile class, and only the commando team class reads the four fall keys, so the keys in pod files are ignored. STA64 gives the fall to commando teams only; read from the executable, static)
- [ ] `buildAnimation` on class `starbase` (Fleet Operations data sets it): animate a starbase that sets the key while it builds, as STA64 animates shipyards; STA64 animates shipyards only (#1989). (fix: The starbase class is built on the shipyard class, so it reads `buildAnimation` the same way, and the starbase's own update runs the shipyard update, which plays the build animation while the yard is building when the flag is set. STA64 should animate starbases that set the key the same way it animates shipyards; read from the executable, static)
- [ ] `buildAnimation`: the original restarts the play at each flag change; STA64 moves from the current pose. A yard without the key still plays its event tracks on build events, which the original's yard does not do (to be checked, #1989).
- [x] `shieldGeometryName` naming no type of the game: the stock engine has no type for it; STA64 draws the plain hit (#1989). (accepted: Stock engine has no type for it so plain hit is fine)
