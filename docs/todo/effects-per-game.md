# Effects per game (#1783)

## Needs your check

- [?] Bench (#1772): in a Fleet Operations game, the hit that empties a target's shields shows the hull impact explosion, and the impact explosion's size follows `explosionSizeFactor`.
- [?] Bench (#1772): Evolution `unibeam` shots show the phaser ribbon and muzzle flare under the Stock look.
- [?] Bench (#1772): a mod craft without `fireball` dies with the default explosion.

## Follow-ups

- [ ] #1783 left: transwarp drive `initialDistance` (owner moves there during charge-up: done in #2246 for the Armada II family, no format bump; the drive model is in docs/todo/odf-roots-misc-singletons.md), fusing `initialDistance` / `finalDistance` (formation spacing and the crunch at a fixed speed; ask the group-movement agent before reusing formation code), `effectRadius` (no clamp, 0 = no effect; dormant), the unquoted-string reader check, the Fo3 shield-hit model gate (#1781).
- [ ] Impact explosion sound (audio/sfx.rs) still picks by the hit's shield damage and sizes the ring sound by `Radius` alone: switch it to `WeaponDef::impact_explosion` / `impact_radius` once #1795 merges.
- [ ] Impact explosion place: the shield one at the ordnance's own place, the hull one at the target's hit node and attached to the target (STA64 draws both at the beam's end point).
- [ ] Uni torpedo impact path and the other beam classes (`utribeam`, `pdlbeam`, `tractor_bm`, `holding_bm`): confirm they raise the impact explosions; `unibeam` team colour (dormant in the shipped configs).
- [ ] Armada I planets: What, if anything, Armada I shows when a planet is destroyed (if planets can die there) is not traced. (fix: In Armada I `fireball` (and `selfDestruct`) belong to the craft class reader only; a planet class is built on the plain object class and never reads them, so a planet takes neither its own `fireball` nor the craft default. STA64 reads `fireball` for every unit; under Armada I it should ignore it on planets (and other non-craft classes); read from the executable, static)
