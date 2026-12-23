# Roots small batch: unlisted specials, stored special orders, rally height and docs (PR #2515)

## Needs your check

- [?] Roots and Fleet Operations 4: special weapons the team's tech tree does not list as an object of their own now have no palette button (their `wc_` hotkeys still fire them). Play a Roots skirmish per race and check that no player special you expect lost its button; the rule expects only helper weapons to go. If a player-facing one goes, bench it on the original (a Roots special absent from the tree, #1772).
- [?] A special ordered out of reach that is not ready when the craft arrives (reload, special energy, ammunition) is now spent with nothing fired, where STA64 used to wait and fire once ready. Read from the executable (static); the #1769 bench measured the approach, not this arrival case. Bench on stock Armada II: order a special out of reach, let its reload run past the arrival, and see that it never fires.

## Follow-ups

- [ ] Toggle guard, out of reach: a targeted repeat on a running beam whose reload still runs drops the switch-off (beam stays on), then STA64 ends the order; the engine keeps it, closes in and tries the switch-off again on arrival.
- [ ] Toggle guard: STA64 takes the special's cooldown as the engine's shot timer; whether the crew factor and the Fleet Operations 4 and Roots `ignoreShotDelayEffects` rule reach that cooldown for specials is not checked here.
- [ ] A special ordered in reach while not ready: the engine's order path asks no readiness either, so it would spend such an order with its follow-up; STA64 refuses it. Whether the palette or the order entry refuses an order for an unready special first is not read (executable, static).
- [ ] Gate generator and fusing weapon ordered at a target again (`toggle` with `needTarget`): the engine closes an open gate and flips a fusion; STA64 refuses the order (executable, static).
- [ ] Input map: the double-click mouse channels never hold in STA64 (INTERIM); they need a double-click state from the selection code.
- [ ] Input map: the engine's built-in hold controls (camera, zoom, scroll, the modifiers, the mouse holds, waypoint entry, the save keys) hold while their chord holds; every other control fires once. Record the list in code when STA64 binds camera or scroll keys from the map; STA64 fires every pair on the press (executable, static).
- [ ] Input map: `F21` to `F24` and `PA1` stand for no key in STA64; the keys behind them are not traced.
- [ ] Fleet Operations 4 and Roots: the hook applies the `buttonHideUnavailable` test to build buttons too; STA64's build palette is not compared here.
- [ ] Held special in reach and unready while its trigger is also refused (owner cloaked without fire-while-cloaked, weapons held or disabled): the engine's trigger fails first and keeps the order; STA64 spends it (`a2_special_unready` is tested before the cast's other conditions in `orders/a1_special_attack.rs`). Test the trigger's own refusals first.
- [ ] Fleet Operations 4 and Roots special buttons: `commands::possible` builds the owner's tech state for every listed special on every frame; build it only when the entry has a requirement flagged `buttonHideUnavailable`.
