# Order flow: extra-weapon cap, COMBAT bit, switchToAttack, warpEnable (#1764, #1766, #1769, PR #1900)

## Needs your check

- [x] Bench: a special ordered during warp drops the warp (measured, #1772 batch 4; kept and closes in: `special_order_approach`).

## Follow-ups

- [ ] Roots: a test for the transport attack without the assault test.
- [x] `warpEnable` (#1769): the cancel ends the craft's orders as a stop does; the engine keeps the order and only stops the warp (the special order replaces the craft's orders and is kept out of reach: `special_order_approach`).
- [ ] Armada II family, after a commanded special took: with `switchToAttack` (on when absent) the craft attacks an enemy target, unless the ordnance marks its targets as invalid, and else attacks without a target; without it and without `needTarget` it goes back to its order before; without it but with `needTarget` it stops. On hold fire it always stops (read from the executable, static).
- [ ] COMBAT bit (review of #1900): the skirmish AI classifies an armed craft without the bit as a warship (`sta_ai` `can_attack`), so its attack orders for that craft are refused; harmless, but the AI should not count it (#2050). (build-ready: No per-game rule needed: the skirmish role check in `sta_ai/src/skirmish/mod.rs` (its `can_attack` call) should also require the COMBAT command bit (the sim already refuses attack orders without it); coordinate on #2050)
