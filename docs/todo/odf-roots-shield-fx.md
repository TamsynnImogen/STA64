# Shield and hit effects per game (PR #2322)

## Needs your check

- [?] #1772 Armada II family: where the shield generator's off-time after a nebula or a stock decloak counts down, and so how a yard or repair-beam repair inside that first second combines with it (STA64 adds what is left of the second to the wait); whether the Fleet Operations hooks' repair check still counts low shields as a need.
- [?] #1772 Fleet Operations hooks: what a photon or Uni torpedo with `explosionHit` or `explosionShieldHit` shows when it hits something other than a craft.
- [?] #1772 `ShieldSpecial1` to `4`: what an empty value, `null` or a model missing from the install draws.

## Follow-ups

- [ ] FO 3.x, FO 4: the ordnance classes beam and `plasmaoverdrive` are not run as beams, so their `explosionHit` comes at the hit instead of from the beam update; check that `warpcoreoverload` (drawn as one beam per target, `stock_shots.rs`) takes the beam path. Roots data does not use them with the key. (#1783)
- [ ] Impact explosions: the shield explosion faces from the shooter to the hit, not along the torpedo's own heading; an attached rumble explosion keeps its own turn (#1783).
- [ ] Torpedo impact explosions on a craft under yard or repair-beam repair: the client's per-hit shield reading does not take out that tick's repair refill, so a hit that emptied the shields can show the shield explosion (#1783).
