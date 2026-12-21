# PR #2456: computer player strategic map of threat, value and losses (Armada II family)

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet
Operations hooks for the threat weight and the unit filter).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| what the computer player's strategy counts | Sta2Classic, Fo3, FleetOps4, Fo4 | only units its team's sensors see | the strategic map also counts every unit on the map, seen or not (the waves and home defence still pick from seen units until the goals part replaces them) | the engines' map pass has no visibility test |
| `intrinsicValue` | Sta2Classic, Fo3, FleetOps4, Fo4 | read, unused | summed per strategic-map cell over the units of seats that are not allies (neutral owner left out); Fleet Operations profiles skip cloaked units and classes with `IamGameToTheDeathCondition = 0` | the engines' map pass |
| `attackPower` (computer player) | Sta2Classic, Fo3, FleetOps4, Fo4 | not on any computer-player map | strategic-map threat: maximum hull times the value (Sta2Classic), maximum hull plus maximum shields, times the value (Fleet Operations profiles) | as above |
| `danger_diminishment`, strategic map settings' cell widths | Sta2Classic, Fo3, FleetOps4, Fo4 | stored, unused | decay of the loss log per map pass; widths of the map's grids | as above |
