# Roots leftovers: loss costs, shields and combat voices (PR #2305)

## Needs your check

- [?] #1772 Roots: a beam hitting a craft with `shieldScale` ends on the larger ellipsoid, off the drawn cap by the scale's share of the shield radius, as in a frame of the original; a torpedo naming a renamed shield type under the Fleet Operations hooks draws that type's model.

## Follow-ups

- [ ] `shieldScale` (Roots), simulation: a shot meets the shield on the ellipsoid with its radii times the key, so a projectile detonates there, earlier, and grazing shots that miss the craft's own ellipsoid hit. STA64's Fleet Operations profiles have no shield contact for projectiles yet; give Fo4 the shield geometry first (#883). (build-ready: Fo4 only: test ellipsoid radii times the key; read from the executable, static)
- [ ] `shieldScale` (Roots): the craft's selection effect is drawn the key times larger (#883). STA64 draws another selection marker under Roots; establish which selection visual Roots shows first.
- [ ] Armada II family: a craft whose model radius is below the header's minimum strategic-view object radius is drawn enlarged by the ratio, capped by the header's maximum strategic-view object scale, while the normal camera is active; Roots then also scales its shield caps by `shieldScale` (#2304). STA64 draws no craft enlarged. (build-ready: Sta2Classic, Fo3, FleetOps4, Fo4: rule as stated, both values from `RTS_CFG.h`; read from the executable, static)
- [x] `missileDetonator`: the shipped detonator craft run the engine's missile controller named by their `aiName`, not the commanded special-weapon task; STA64 parks them outside a very short detonator range, and the Roots detonator, a cannon launching a black-hole ordnance, gets no special slot, so it never fires (#1735). (build-ready: Sta2Classic, Fo3, FleetOps4, Fo4: rule in #1735; read from the executable, static; done: #2310)
- [x] `destroyed*Cost`: the charge's computer-seat factor needs a per-seat computer difficulty, the resource-cost slider and the unit cost modifier as match settings, which STA64 does not have; adding them is new match state (#1993, #2050). (the difficulty handicaps are applied in PR #PR_NUM; what remains, the match options and the other payouts, moved to `docs/todo/odf-ai-handicaps.md`)
- [x] Combat situation (Fo3, FleetOps4, Fo4): besides the phasing cloaks, the hooks set the phase-cloaked flag on a replacement result while it warps in (with no team until its arrival check), so the original never counts it. (settled: #2367; STA64 has no warp-in yet, so the voice follows once `warpIn` does, #2329; read from the hooks, static)
- [ ] `reflectionRatio` (Roots), not reached by Roots data: a producer whose race pays on queue would repeat a finished product without charge, and a construction rig or evolver carrying the zero-ratio missile reflector would repeat too; STA64 repeats neither (#1681).
