# Questions from the closed bench checklist

From #1772, closed on 2026-12-31. They stood nowhere else.

- [?] Roots: does a weapon whose `fireEventID` names an existing event fire only into the rear arc? Fire it at targets ahead and behind. (#2946)
- [?] Stock Armada II: from which distance does a tractor beam let go of its target? (#2946)
- [?] Armada II family: does the turn factor at rest follow the authored impulse speed, or the speed a script has set or an order has capped? STA64 takes the authored one. (#1736, #2946)
- [?] Armada II family: how a slow, cube-like ship gains speed during the warp entry. (#1742, #2946)
- [?] Armada II family: how far the pulse speeds of several nebulae differ. (#1838, #2946)
- [?] Stock Armada II: does a tooltip show, stay or start its delay again while a mouse button is held? (#1161, #2946)
- [?] Stock Armada II: the briefing text at a second window size. (#1160, #2946)
- [?] Armada II family, repeat build: two products, full queue, shortage, cancel, switching off, a lost prerequisite, a yard paid in advance. (#1681, #2946)
- [?] Stock Armada II, a weapon slot with two nodes and a target beside the second: do the hits gather at the target's nodes on that side? (#2946)
- [?] Stock Armada II, two weapon enhancers with different `cycleColor*` in one match: does the second show the first one's colour? (#2946)
- [?] A computer scout that flees on a map with two `nebulaType` 4 nebulae: does it take the first one the map lists, also when that one is farther? (#2946)
- [?] Fleet Operations 3.x and 4: does an `invincible` object lose hull to collisions, gravity or the blast of a self-destruct? (#2948)
- [?] Fleet Operations 3.x: does a change of alliance refresh a build page that is already open? (#2948)
- [?] Fleet Operations 3.x and 4: how many team colours does the lobby offer? (#1752, #2948)
- [?] Fleet Operations 3.x and 4: one scene of ordnance that drains or disables a system, and the officer texts in the HUD. (#1355, #1761, #2948)
- [x] `[A1 A2 FO3 FO4 Roots]` `clearEffects`: a nebula with this key removes every special-weapon effect from the craft inside it, on every tick of its effect (read from the executable, static; `docs/data/odf/cleareffects.toml`). STA64 does not read the key. First list which of its effects the rule covers. (done in fix/special-effects-rules: the list is in `crates/sta_sim/src/specials/a2/clear.rs`)
