# PR #2649: Area weapons ask the "not a target" marks

Evidence grade: read from the executable, static (the Fleet Operations 3.x, 4.0 and Roots hooks); not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Area weapon (`cannonimp`), `hitMode` 0: further targets | Fo3, FleetOps4, Fo4 | Any visible enemy; a "not a target" mark and a mission's target ban were not asked | A unit marked for the owner's team or banned by the mission is passed over; the weapon's `ignoreValidAsTarget` lifts the mark | The hooks ask the engine's valid-target test in this mode |
| `hitInvalid`, `hitCloaked` with `hitMode` 0 | Fo3, FleetOps4, Fo4 | Applied: they could let unseen, cloaked or `invalidAsTarget` units through, or shut out a detected cloaked one | Not asked in this mode | The hooks read both keys in modes 1 to 6 only |
| Enemy test with `hitMode` 0 | Fo3, FleetOps4, Fo4 | The relation of the two seats | The relation of the two units (a unit that is everyone's enemy counts) | The valid-target test asks the units |
| `hitInvalid` with `hitMode` 1 to 6 | Fo3, FleetOps4, Fo4 | Asked the class's `invalidAsTarget` and the owner's sight, not the marks; value 2 took units the owner does not see | Asks the marks and the class's `invalidAsTarget`; value 2 takes marked units only. The mission's ban is still not asked | The hooks test the mark |
| Whose mark counts with `hitMode` 1 to 6 | Fo3, FleetOps4, Fo4 | None | The owner's team's and that of any higher-numbered team | The hooks test the shifted mask, not one bit |
| `hitCloaked` and the `avoidanceClass` that fires from its cloak | Fo4 | A fully cloaked unit of the class counted as cloaked, so an area weapon without the key missed it | It never counts as cloaked: value 0 hits it, value 2 does not | Roots' fully-cloaked test answers no for the class |
