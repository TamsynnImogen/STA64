# Order flow: extra-weapon cap, COMBAT bit, switchToAttack, warpEnable (#1764, #1766, #1769, PR #1900)

## Needs your check

- [?] Bench: an armed craft without the bit refuses an attack order and still auto-fires.
- [x] Bench: a special ordered during warp drops the warp (measured, #1772 batch 4; kept and closes in: `special_order_approach`).

## Follow-ups

- [ ] `canAttack` (#1766): drop the refusal: an armed craft with `canAttack = 0` accepts and carries out a player attack order and auto-fires (measured, stock A2); the key only stops the idle/stop handler's own self-engagement and the computer player's queue/repair handlers (AI, #2050). Show the attack button in every profile. Armada I has the reader only, no consumer found. (build-ready: A2: order accepted, approach and fire, auto-fire on (measured, bench C1900-1). FO 3.x, FO 4, Roots: same idle-only reader; the hooks replace the queue handler and patch the stop handler but add no order refusal (executable, static). A1: reader, no consumer found (executable, static))
- [ ] Attack patterns: an absent `combat` key must count as off, as for orders (`attack_modes_off`, `sta_content/src/unit.rs`, is off only for an explicit 0). Also check: Roots' transport attack without the assault test.
- [ ] Switching off a running special without a target (speed boost, area effect, sustained beam) still runs the follow-up of a cast: with `switchToAttack` on (the default) the craft gets an attack order without a target and loses its move. Give the untargeted switch-off no follow-up.
- [x] `warpEnable` (#1769): the cancel ends the craft's orders as a stop does; the engine keeps the order and only stops the warp (the special order replaces the craft's orders and is kept out of reach: `special_order_approach`).
- [ ] Bench, Fleet Operations: does a craft at its `maxExtraWeapons` still receive a granted extra weapon?
- [ ] Order flow (review of #1900): Fleet Operations ram (bench): order a ram with `switchToAttack` set and see whether the craft attacks its target after the hit; if it does, let STA64's ram run end in the same follow-up instead of ending on any later order. (settled: The Fleet Operations ram weapon (same module in all three hooks) gives no order of its own. On a hit it disables both craft's engines, removes crew and adds a timed disable, so what the craft does afterwards is left to the engine's special-weapon order handling. Whether that handling then switches the craft to attacking was not settled statically; read from the executable, static)
- [ ] Transwarp drive with `switchToAttack` on: does the follow-up attack replace the move ahead after launch? STA64 applies it like for any special.
- [ ] COMBAT bit (review of #1900): the skirmish AI classifies an armed craft without the bit as a warship (`sta_ai` `can_attack`), so its attack orders for that craft are refused; harmless, but the AI should not count it (#2050). (build-ready: No per-game rule needed: the skirmish role check in `sta_ai/src/skirmish/mod.rs` (its `can_attack` call) should also require the COMBAT command bit (the sim already refuses attack orders without it); coordinate on #2050)
- [ ] COMBAT bit (review of #1900): the right-click vote still offers Attack for an armed craft without the bit and the sim drops it, which matches the engine (its cursor test does not read the bit, read from the executable, static); bench-confirm the cursor.
