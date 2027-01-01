# Order flow: extra-weapon cap, COMBAT bit, switchToAttack, warpEnable (#1764, #1766, #1769, PR #1900)

## Needs your check

- [x] Bench: a special ordered during warp drops the warp (measured, #1772 batch 4; kept and closes in: `special_order_approach`).

## Follow-ups

- [x] Roots: a test for the transport attack without the assault test. (done: `a_roots_craft_without_the_assault_key_takes_a_transport_attack_and_captures`)
- [x] `warpEnable` (#1769): the cancel ends the craft's orders as a stop does; the engine keeps the order and only stops the warp (the special order replaces the craft's orders and is kept out of reach: `special_order_approach`).
- [ ] Armada II family, after a commanded special took: with `switchToAttack` (on when absent) the craft attacks an enemy target, unless the ordnance marks its targets as invalid, and else attacks without a target; without it and without `needTarget` it goes back to its order before; without it but with `needTarget` it stops. On hold fire it always stops (read from the executable, static).
