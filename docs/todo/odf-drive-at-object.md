# Transwarp drive at an object and the damaged-ship hull guard (PR #2520)

## Follow-ups

- [ ] Armada I: whether a transwarp drive can be launched at a unit, and where it jumps (not measured; STA64 refuses the launch).
- [ ] `specials::a2::State::valid` does not check `Shot::aim` on load: it should accept a set `aim` only on a transwarp drive shot (`EntityId::NONE` on every other shot) and never the caster itself. A gone object stays legal (the drive then stops at the jump); ids are never reused, so a stale `aim` cannot name a newer unit. Review low, PR #2520.
