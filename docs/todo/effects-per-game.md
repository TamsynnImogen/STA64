# Effects per game (#1783)

## Needs your check

- [?] Bench (#1772): in a Fleet Operations game, the hit that empties a target's shields shows the hull impact explosion, and the impact explosion's size follows `explosionSizeFactor`.
- [?] Bench (#1772): Evolution `unibeam` shots show the phaser ribbon and muzzle flare under the Stock look.
- [?] Bench (#1772): a mod craft without `fireball` dies with the default explosion.

## Follow-ups

- [ ] Fusing weapon (#1783): gather the ships in formation at `initialDistance` spacing, then close at a fixed speed to `finalDistance` before the fused ship is built (STA64 uses both only as reach and contact distance). Also check that the ODF reader takes the unquoted strings the engine takes.
- [ ] Impact explosion sound (audio/sfx.rs) still picks by the hit's shield damage and sizes the ring sound by `Radius` alone: switch it to `WeaponDef::impact_explosion` / `impact_radius` once #1795 merges.
- [ ] Impact explosion place: the shield one at the ordnance's own place, the hull one at the target's hit node and attached to the target (STA64 draws both at the beam's end point).
- [ ] Uni torpedo impact path and the other beam classes (`utribeam`, `pdlbeam`, `tractor_bm`, `holding_bm`): confirm they raise the impact explosions; `unibeam` team colour (dormant in the shipped configs).
- [ ] Armada I: ignore an authored `fireball` on planets and other non-craft classes (`sta_content/src/unit.rs` reads it for every unit). What A1 shows when a planet dies is not read.
