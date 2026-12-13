# Order flow: extra-weapon cap, COMBAT bit, switchToAttack, warpEnable (#1764, #1766, #1769, PR #1900)

## Needs your check

- [?] Bench: an armed craft without the bit refuses an attack order and still auto-fires.
- [?] Bench: a special ordered during warp drops the warp.

## Follow-ups

- [ ] `canAttack` (#1766): the engine reads it only in the idle/stop handler and the AI queue/repair handlers, never to accept or hide an attack order. STA64 still refuses a player attack and hides the button for a `canAttack` off craft (`combat/weapons.rs` `takes_attack_order`, `can_attack`, `ui/hud/commands.rs`): posted on #883; the break-off of the AI queue/repair handlers is AI (#916). Confirm on the bench, then drop the refusal.
- [ ] COMBAT bit (#1766): the palette patterns still treat an absent `combat` as on (`attack_modes_off` only for 0), the order gate treats it as off; anchored attack has no STA64 order. Roots drops the assault-flag test of transport attack: the assault flag is not modelled for it here.
- [ ] `switchToAttack` (#1769): Armada I reads the key, its rule is not traced; a special there is unchanged. Armada II family: STA64 fires on the order, so the engine's waiting state (the special replacing the craft's order until the shot) and "return to the previous order" are not modelled; a toggle-off or beam-cancel order is not told from a cast; `Order::Cloak` has no follow-up; the AI's own special choice goes the same path as a commanded special (the engine's AI path is not traced, #916).
- [ ] `warpEnable` (#1769): the cancel ends the craft's orders as a stop does; the engine keeps the order and only stops the warp.
- [ ] `maxExtraWeapons` (#1764): the `isHero` parts stay open (name rule #1767, info-bar marker, AI utilities #916). Granted Fleet Operations extra weapons count against the same cap; not bench-checked.
