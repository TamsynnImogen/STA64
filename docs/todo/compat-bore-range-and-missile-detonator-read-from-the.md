# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Bore range and missile detonator (read from the executable, static)

- [ ] `[A2 FO]` `missileDetonator`: no collision avoidance of the detonator weapon's current target (the craft flies into it); not modelled yet.
- [ ] `[A2 FO]` `missileDetonator` (INTERIM): the craft runs the attack approach with the detonator's range; the original runs its commanded special-weapon task. What the craft does after the weapon fires depends on weapon flags not traced yet; STA64 ends the attack order. Bench: approach distance and post-fire behaviour.
- [ ] `[A2 FO]` `missileDetonator` naming a regular (non-special) weapon: the original fires it through the commanded special-weapon task; STA64 only closes to its range and lets regular fire take over.
- [ ] `[A1 A2 FO]` Bore `attackRange` (INTERIM): the beam start is the caster's centre, not its hardpoint's world position. Absent key: zero, inferred from the prototype class having no default.
