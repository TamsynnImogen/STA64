# ODF: special-weapon buttons, toggles and resource weapons per game (PR #2209)

## Follow-ups

- [ ] `alwaysDeductValues` (`cannonimp`, Fleet Operations hooks): a fire cycle that made no shot still charges the weapon's energy and resource costs, plays the fire voice and resets the cooldown. Trace which costs the hook charges (the weapon's energy-cost call and the class's resource-cost flag) and map them onto STA64's cannon fire path in `crates/sta_sim/src/combat/weapons.rs`.
- [x] `toggle`: a `needTarget` special with `toggle` set, ordered again at a new target while active, re-fires at that target in the original; STA64 has no such case yet. A channelled special ends on any untargeted repeat in STA64, whatever its `toggle` (not traced). (done: branch `wp/odf-roots-leftovers-buttons-move`; traced: the repeat switches it off, in reach the order ends there, out of reach the craft closes in and fires anew; every sustained-beam class forces `toggle` on, so the untargeted end matches; the shot-timer case is in `docs/todo/odf-roots-leftovers-buttons-move.md`)
- [ ] `toggle`, Fleet Operations hooks: the toggle cannon (a cannon with `toggle` set flips on each activation) is not modelled.
- [ ] `showChoiceDialog`, FO 3.x: its hook opens the command info bar once, when the unit is made; Evolution and Roots re-open it whenever it is hidden. STA64 re-opens it in every hook profile.
- [x] `hasNegativeEffectOnOwner`: the Fleet Operations effect bar (effect icons for granted weapons and `showAsEffectIcon`, red when the key is set, hidden with `showEffectIcon = 0`) is not drawn; Fo3, FleetOps4 and Fo4 only.
- [ ] Resource weapons: whether a press is refused while the carrier's weapons are off, or while it is cloaked, is not traced; STA64 takes every press from the owner, except under the Fleet Operations cease-fire, which drops it with the other special orders (not traced either).
- [ ] Special-weapon list, `special` flag: the engine lists a weapon only when its `special` key is set; `commands::special_list` places every weapon STA64 counts as a special, whatever the key.
