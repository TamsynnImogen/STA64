# buttonSlot: a special press orders every craft with the weapon, ready or not (PR #2559)

## Needs your check

- [?] Roots: select several craft with the same targeted special, one of them recharging, and order it at a unit in reach. The ready ones fire; the recharging one drops its old orders and does not fire later by itself. With its weapons system down instead, it keeps the order and fires when the system is back.
- [?] Roots: select several craft with the same special without a target, one of them recharging, and press the button. It switches on for the ready ones only, and the recharging one does not follow later.

## Follow-ups

- [x] `buttonSlot`, no craft in Roots data meets it: a targeted order for a ram weapon, a transwarp drive or a terrain artillery weapon is still refused by a craft that cannot fire it now, which goes on with its old orders. The original gives them the common rule: closes in, spent when recharging (a ram asks no recharge) or short of energy, kept with the weapons off (executable and hooks, static). Small: drop their exclusion in `a2_special_hold_valid`; check that a ready transwarp drive out of reach then closes in as the original's does. Done in sweep/2026-12-24-leftovers: all three take the common rule, and a ready drive out of reach closes in and then jumps. STA64's rams have no recharge, so nothing asks one.
- [ ] Stock Armada II light: the original also counts craft that cannot fire now, so a button with one craft on and another off and recharging is unlit there; STA64 lights it (`special_ready_members`). The Fleet Operations builds light it either way.
- [ ] In the original every special press clears the craft's ordered attack target, also when nothing fires (executable, static). STA64 leaves the target when an unready special without a target is pressed.
- [ ] In the original the switch-off press of a mixed selection also drops the warp of the craft whose weapon is off (executable, static); STA64 orders only the craft that have it on.
- [ ] A craft that cannot move and is out of reach refuses a targeted special in STA64; the original stores the order.
- [ ] A cease-fire turns a waiting special order into a stop in the original (executable, static); check what STA64 does with one held at that moment.
- [ ] INTERIM: a craft held in stasis is left out of the press; whether the original orders it is not read.
- [x] `allowBuildQueuePop`: a mission script's removal of one queue item (`BuildQueueEdit::Remove` in `production/script.rs`) goes through `cancel_build` and is silently refused for an item whose class sets 0, while a script's stop drops it. Give the script path its own removal, with a test. Done in sweep/2026-12-24-leftovers: the script path removes the item itself (what a script's removal may do is ours; the hooks gate the player's cancel alone).
- [x] `allowBuildQueuePop`: a construction ship on its way to build a station whose class sets 0 keeps that job through a stop or a move (`Production::cancel`) although it flies elsewhere, while a stop does end a station already under construction. The hooks ask only the build in work and the queue: let the pending job go as any other. Done in sweep/2026-12-24-leftovers: a station not yet begun goes with a stop or a move.
