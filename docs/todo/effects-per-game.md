# Effects per game (#1783)

## Needs your check

- [?] Bench (#1772): in a Fleet Operations game, the hit that empties a target's shields shows the hull impact explosion, and the impact explosion's size follows `explosionSizeFactor`.
- [?] Bench (#1772): Evolution `unibeam` shots show the phaser ribbon and muzzle flare under the Stock look.
- [?] Bench (#1772): a mod craft without `fireball` dies with the default explosion.

## Follow-ups

- [ ] #1783 left: transwarp drive `initialDistance` (drive model ahead, owner moves there during charge-up; sim change, replay format bump), fusing `initialDistance` / `finalDistance` (formation spacing and the crunch at a fixed speed; ask the group-movement agent before reusing formation code), `effectRadius` (no clamp, 0 = no effect; dormant), the unquoted-string reader check, the Fo3 shield-hit model gate (#1781).
- [ ] Impact explosion sound (audio/sfx.rs) still picks by the hit's shield damage and sizes the ring sound by `Radius` alone: switch it to `WeaponDef::impact_explosion` / `impact_radius` once #1795 merges.
- [ ] Impact explosion place: the shield one at the ordnance's own place, the hull one at the target's hit node and attached to the target (STA64 draws both at the beam's end point).
- [ ] Uni torpedo impact path and the other beam classes (`utribeam`, `pdlbeam`, `tractor_bm`, `holding_bm`): confirm they raise the impact explosions; `unibeam` team colour (dormant: `NORMAL_WEAPON_TEAM_COLOR` is 0 in every game).
- [ ] Armada I planets: whether a planet without `fireball` takes the default explosion.
