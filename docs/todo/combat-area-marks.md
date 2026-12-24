# Area weapons ask the "not a target" marks

- [ ] `hitMode` 1 to 6 still ask the owner's sight (`combat/cannon_targets.rs`); the Fleet Operations hooks do not (read from the hooks, static). Drop it together with the weapons of effect objects (#2250), where it matters.
- [ ] `hitCloaked` in Fleet Operations 3.x and 4.0: the hooks count a craft that is engaging or disengaging its cloak as cloaked too (read from the hooks, static); STA64 counts only the full cloak. Roots counts only the full cloak, as STA64 does.
- [ ] `hitMode` 0 with `ignoreValidAsTarget`: the hooks then let a target through whose class sets `invalidAsTarget` as well (read from the hooks, static); STA64 still passes it over, because the shared pick test (`targeting::candidate`) asks the class itself.
- [ ] A target inside a nebula that hides it is passed over in every `hitMode` (`screened`); the hooks ask that in mode 0 only (read from the hooks, static).
