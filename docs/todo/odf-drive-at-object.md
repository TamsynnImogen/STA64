# Transwarp drive at an object and the damaged-ship hull guard (PR #2520)

## Needs your check

- [?] Sta2Classic: a transwarp drive launched at a unit jumps the caster to the map point nearest the world origin (a deliberate bug-compatible rule taken under "measured rules win"). Overrule it if STA64 should refuse that launch in stock Armada II instead. Optional bench with a mod launcher that clears `targetLocation`: confirm the jump goes to the origin and where exactly the map clamp puts it.

## Follow-ups

- [ ] Fleet Operations profiles: when the drive's target unit is gone before the jump, the hooks fall back to the launching weapon's current target before the caster's own place; STA64 stops the caster without jumping (INTERIM).
- [ ] Armada I: whether a transwarp drive can be launched at a unit, and where it jumps (not measured; STA64 refuses the launch).
- [ ] Transwarp jumps are not clamped onto the map by STA64 except the stock origin case; the original forces every jump onto the map (point launches are checked against the map at the order, so only an object outside the map would differ).
- [ ] `specials::a2::State::valid` does not check `Shot::aim` on load: it should accept a set `aim` only on a transwarp drive shot (`EntityId::NONE` on every other shot) and never the caster itself. A gone object stays legal (the drive then stops at the jump); ids are never reused, so a stale `aim` cannot name a newer unit. Review low, PR #2520.
