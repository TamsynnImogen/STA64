# ODF: station buffers, special-weapon autonomy flag and crew cost per game (PR #2316)

## Follow-ups

- [ ] [FO Roots] `crewCost` on the Fleet Operations cannon class (`cannonimp`, Fo3, FleetOps4, Fo4): the hooks read it with the other use costs and charge them only when the class has costs; STA64 charges no use cost on that class yet. The fire path is `crates/sta_sim/src/combat/weapons.rs`; it goes with the `alwaysDeductValues` line of #1958. No shipped Roots weapon sets it. (build-ready: FO 3.x, FO 4, Roots: same five-cost check and debit as the other hook classes, crew unscaled (hook, static))
- [ ] [A2 FO Roots] STA64 gives a build's crew back on the refunds it makes beyond a cancel (a destroyed yard or rig, a captured yard or rig, a Stop on a rig, a Stop on a yard that refunds its waiting items paid on queueing), as it does the other costs; the originals' refund on those paths is not read. Same interim as the resource refunds there.
- [ ] [FO4 Roots] Race `usesCrew = 0` frees that race of every crew cost under the FleetOps4 and Roots hooks (no shipped race sets it); STA64 does not read the key, so such a race still pays `crewCost`.
- [ ] [A2 FO Roots] The originals play a voice line when a build cannot start for lack of crew; STA64 plays none for that case. The stock HUD names the crew shortfall through `production::afford::build_shortfall` (`Shortfall::Crew`) but no event carries it to the audio yet.
