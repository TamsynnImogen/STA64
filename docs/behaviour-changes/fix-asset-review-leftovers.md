# PR #0000: Starbase crew damage, bright star sheets and fades of additive sprites

Evidence grade: read from the executables, static, unless a row says otherwise; nothing here is measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| parts under a model's `crew` node, class with `classLabel = "starbase"` | Sta2Classic, Fo3, FleetOps4, Fo4 | appeared below the race's `crewYellowStatus`, as on a ship | appear below a much smaller share of crew, in fifths of it | the engine scales the value for this class alone; crew colours, reload and repair keep the race's value, as before |
| parts under a model's `crew` node, class with `crewCost` 0 and a `maximumCrew` | Sta2Classic, Fo3, FleetOps4, Fo4 | appeared by the crew share | never appear: the class counts as fully crewed | the original asks `crewCost` first; Armada I does not |
| the `crew` node itself, when it is a mesh or sprite | Sta1Classic | always drawn | drawn below `crewYellowStatus`, as the first part | the original counts it as the first part |
| starfield sprites (`bstar`, `mstar`, `cstar`) | all | always added, dimmed by the picture's alpha: star sheets with an alpha channel nearly vanished | blend as their sprite is named: `additive` adds the whole colour | the original looks stars up in the same sprite tables as every sprite |
| the selection reticle's picture | Sta1Classic, and Fleet Operations without a bracket model | dimmed by its alpha | adds its whole colour | same rule; matters to mods only |
