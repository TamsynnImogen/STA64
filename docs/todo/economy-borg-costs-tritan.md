# Borg resource costs per game; unread resource key spellings ignored

## Needs your check

- [?] Borg build costs per game: bench (#1772) a Borg build in Dominion War, Fleet Operations 4 and Roots (latinum slot charged) against stock Armada II (not charged).
- [?] Promotion payouts: bench (#1772) a Borg promotion with a latinum payout under Fleet Operations 4 (paid in full).

## Follow-ups

- [ ] `usesCrew` (FleetOps4, Fo4): the hooks' crew cost getter returns 0 for a race with `usesCrew = 0`; what reads that getter (the pool draw, the built ship's crew) is not traced, so STA64 does not read the key yet.
- [ ] Tooltips under FleetOps4 and Fo4: a race with `uses<resource> = 0` should not show that cost; the HUD still shows the authored cost.
- [ ] A2FOExtensions extra resource pools (`tritaniumCost`, `supplyCost`, `creditsCost`, `collectiveconnectionsCost`, `normal`/`lots` starting amounts): not implemented; the keys are ignored rather than folded into the stock slots.
- [x] Freighter mining rate: the node's `miningRate` times the freighter race's `miningRateModifier`, not the freighter ODF's rate or 15/s (follow-ups in `docs/todo/economy-mining-rate.md`).
- [x] One amount per resource on a node: keep every `amt<resource>` pool of a node, so supply freighters find dual moons.
- [ ] Direct-credit mining beams (Fo4, #1786): a freighter whose mining beam carries the Roots marker banks what it mines instead of hauling it.
- [x] Self-destruct explosion look without the `selfDestruct` key (render, #1786): the root default, not the plain fireball.
- [x] Freighter hold zero or absent means it cannot carry the resource: with `maxTritan` no longer read, the affected freighters still use the dilithium hold for latinum until this lands.
- [ ] Trickle and orbital defaults, cost and payout factors for the AI handicap (with sta_ai #916).
