# PR #PRNUM: ordnance look, light and sound keys per game

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet Operations engines and
Roots' engine run the same routines, and their hooks leave them alone, read from the hooks, static). Armada I and
Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `lengthScale`, `radiusScale` absent on a mining beam | Sta2Classic, Fo3, FleetOps4, Fo4 | one | the engine's class default | the model beam classes' constructor sets its own defaults |
| `lengthScale`, `radiusScale` zero or below on a mining beam | Sta2Classic, Fo3, FleetOps4, Fo4 | one | the class default (INTERIM: the engine applies the value unchecked) | follows the absent rule until what the engine draws is measured |
| Tractor, holding and hologram generator beams, Stock look | Sta2Classic, Fo3, FleetOps4, Fo4 | the Remaster look's cone or beam recipe | the ordnance's `shotGeometry` model, scaled by `radiusScale` and `lengthScale` like the mining beam; the hologram generator's for its `lifeSpan` | the engine draws these classes with the mining beam's model beam routine |
| Repulsion field shot (`rfield`), Stock look | Sta2Classic, Fo3, FleetOps4, Fo4 | the generic bolt, no light | a pulse streak of its `Sprite`, `Radius` and `Length`, lit from its head by its `lightColor` | the engine builds the class on the pulse class and registers its ordnance light |
