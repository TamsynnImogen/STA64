# Order flow: extra-weapon cap, COMBAT bit, switchToAttack, warpEnable (#1764, #1766, #1769, PR #1900)

## Needs your check

- [x] Bench: a special ordered during warp drops the warp (measured, #1772 batch 4; kept and closes in: `special_order_approach`).

## Follow-ups

- [ ] Roots: a test for the transport attack without the assault test.
- [x] `warpEnable` (#1769): the cancel ends the craft's orders as a stop does; the engine keeps the order and only stops the warp (the special order replaces the craft's orders and is kept out of reach: `special_order_approach`).
- [ ] Order flow (review of #1900): Fleet Operations ram (bench): order a ram with `switchToAttack` set and see whether the craft attacks its target after the hit; if it does, let STA64's ram run end in the same follow-up instead of ending on any later order. (settled: The Fleet Operations ram weapon (same module in all three hooks) gives no order of its own. On a hit it disables both craft's engines, removes crew and adds a timed disable, so what the craft does afterwards is left to the engine's special-weapon order handling. Whether that handling then switches the craft to attacking was not settled statically; read from the executable, static)
- [ ] COMBAT bit (review of #1900): the skirmish AI classifies an armed craft without the bit as a warship (`sta_ai` `can_attack`), so its attack orders for that craft are refused; harmless, but the AI should not count it (#2050). (build-ready: No per-game rule needed: the skirmish role check in `sta_ai/src/skirmish/mod.rs` (its `can_attack` call) should also require the COMBAT command bit (the sim already refuses attack orders without it); coordinate on #2050)
