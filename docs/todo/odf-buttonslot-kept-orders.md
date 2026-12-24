# buttonSlot: a special press orders every craft with the weapon, ready or not (PR #2559)

## Needs your check

- [?] Roots: select several craft with the same targeted special, one of them recharging, and order it at a unit in reach. The ready ones fire; the recharging one drops its old orders and does not fire later by itself. With its weapons system down instead, it keeps the order and fires when the system is back.
- [?] Roots: select several craft with the same special without a target, one of them recharging, and press the button. It switches on for the ready ones only, and the recharging one does not follow later.

## Follow-ups

- [ ] `buttonSlot`, holds the Roots grade: a targeted order for a ram weapon, a transwarp drive, a terrain artillery weapon or a weapon that needs several ships is still refused by a craft that cannot fire it now, which goes on with its old orders. Read whether the original gives those classes the common rule (closes in; spent when recharging, kept with the weapons off), then drop their exclusion in `a2_special_hold_valid` and `take_unready_a2_special`.
- [ ] Stock Armada II light: the original also counts craft that cannot fire now, so a button with one craft on and another off and recharging is unlit there; STA64 lights it (`special_ready_members`). The Fleet Operations builds light it either way.
- [ ] In the original every special press clears the craft's ordered attack target, also when nothing fires (executable, static). STA64 leaves the target when an unready special without a target is pressed.
- [ ] In the original the switch-off press of a mixed selection also drops the warp of the craft whose weapon is off (executable, static); STA64 orders only the craft that have it on.
- [ ] A craft that cannot move and is out of reach refuses a targeted special in STA64; the original stores the order.
- [ ] A cease-fire turns a waiting special order into a stop in the original (executable, static); check what STA64 does with one held at that moment.
- [ ] INTERIM: a craft held in stasis is left out of the press; whether the original orders it is not read.
