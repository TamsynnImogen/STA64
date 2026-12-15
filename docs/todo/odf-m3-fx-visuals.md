# Commando, nanite, shield-type and build-animation effect keys (sweep M3)

The special-weapon visuals of sweep slice M3: the commando fall, the nanite roll, `shieldGeometryName` and the shipyard `buildAnimation`. The black hole and flux wave scale are #2010's.

## Follow-ups

- [?] Commando fall: the pitch steps once per game update with no time factor; STA64 takes its sim tick as the update. The original's update rate and the wrap of the angle are bench questions (#1772).
- [?] Commando fall in the Fleet Operations profiles: their data sets none of the four keys, which STA64 reads as 0 (nothing drawn after the hit); how long the teams stay and fall there is a bench question (#1772).
- [?] Nanite roll: STA64 takes its sim tick as the update the roll steps by, and turns the bolt's rays rather than a model; confirm the speeding spin on the original (#1772).
- [ ] Commando fall: the team is placed on the target's selection sphere toward the shooter, facing the target; the original keeps its place and facing relative to the target at the hit, which the sim's flat flight does not give (#1989).
- [ ] Commando team in flight: drawn as the generic bolt, not its `shotGeometry` model (#1989).
- [ ] Colonizer pods carry the same four fall keys; whether their class uses the commando fall is not traced (#1989).
- [ ] `buildAnimation` on class `starbase` (Fleet Operations data sets it): the starbase's own update is not traced, so STA64 animates shipyards only (#1989).
- [ ] `buildAnimation`: the original restarts the play at each flag change; STA64 moves from the current pose. A yard without the key still plays its event tracks on build events, which the original's yard does not do (to be checked, #1989).
- [x] `shieldGeometryName` naming no type of the game: the stock engine has no type for it; STA64 draws the plain hit (#1989). (accepted: Stock engine has no type for it so plain hit is fine)
