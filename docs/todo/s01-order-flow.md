# Order flow: extra-weapon cap, COMBAT bit, switchToAttack, warpEnable (#1764, #1766, #1769, PR #1900)

## Needs your check

- [?] Bench: an armed craft without the bit refuses an attack order and still auto-fires.
- [x] Bench: a special ordered during warp drops the warp (measured, #1772 batch 4; kept and closes in: `special_order_approach`).

## Follow-ups

- [ ] `canAttack` (#1766): the engine reads it only in the idle/stop handler and the AI queue/repair handlers, never to accept or hide an attack order. STA64 still refuses a player attack and hides the button for a `canAttack` off craft (`combat/weapons.rs` `takes_attack_order`, `can_attack`, `ui/hud/commands.rs`): posted on #883; the break-off of the AI queue/repair handlers is AI (#916). Confirm on the bench, then drop the refusal.
- [ ] COMBAT bit (#1766): the palette patterns still treat an absent `combat` as on (`attack_modes_off` only for 0), the order gate treats it as off; the engine's palette source test needs the bit set, so absent is off there too (read from the executable, static): move `attack_modes_off` to the same default (sim attack patterns and their tests change); anchored attack has no STA64 order. Roots drops the assault-flag test of transport attack: the assault flag is not modelled for it here.
- [ ] `switchToAttack` (#1769): Armada I reads the key, its rule is not traced; a special there is unchanged. Armada II family: STA64 fires on the order, so the engine's waiting state (the special replacing the craft's order until the shot) and "return to the previous order" are not modelled; a toggle-off or beam-cancel order is not told from a cast; `Order::Cloak` has no follow-up; the AI's own special choice goes the same path as a commanded special (the engine's AI path is not traced, #916).
- [x] `warpEnable` (#1769): the cancel ends the craft's orders as a stop does; the engine keeps the order and only stops the warp (the special order replaces the craft's orders and is kept out of reach: `special_order_approach`).
- [ ] `maxExtraWeapons` (#1764): the `isHero` parts stay open (name rule #1767, info-bar marker, AI utilities #916). Granted Fleet Operations extra weapons count against the same cap; not bench-checked.
- [ ] Order flow (review of #1900): a Fleet Operations ram takes no `switchToAttack` / `needTarget` follow-up, because any later order ends STA64's ram run; the hooks' ram process is not traced, so whether the engine attacks after a ram is open.
- [ ] Order flow (review of #1900): a transwarp drive (target a point, key absent) is followed by an untargeted attack during its charge-up; the engine's drive sets its own movement command at launch, which may supersede the follow-up (not traced).
- [ ] COMBAT bit (review of #1900): the skirmish AI classifies an armed craft without the bit as a warship (`sta_ai` `can_attack`), so its attack orders for that craft are refused; harmless, but the AI should not count it (#916).
- [ ] COMBAT bit (review of #1900): the right-click vote still offers Attack for an armed craft without the bit and the sim drops it, which matches the engine (its cursor test does not read the bit, read from the executable, static); bench-confirm the cursor.
