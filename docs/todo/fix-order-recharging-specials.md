# Aimed specials shared with Armada I take an order while they recharge

## Follow-ups

- [ ] `[A1]` What an order for an aimed special does while the weapon recharges or its target is out of reach is not read; STA64 refuses it there, though the rail button is enabled once the weapon is researched.
- [ ] `[A2 FO Roots]` A press of a special without a target that is shared with Armada I (a mine layer, a chain pulsar) on a craft that cannot fire it now does not apply its `regularWeaponDelay`; the family's own specials do, as the original (read from the executables, static). `ordered_at` (`sta_sim` `specials/a2.rs`) knows only the aimed ones.
