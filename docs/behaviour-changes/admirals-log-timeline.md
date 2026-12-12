# PR #1877: Admiral's Log timeline graph in the classic looks

Evidence grade: read from the executable, static (rows marked N are STA64's own interim rules, not measured). Native and the Remaster look keep the themed dialog; Armada I has no log.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Timeline screen | Sta2Classic, Fo3, FleetOps4, Fo4 (classic looks) | STA64's own list of snapshot lines inside the frame | a graph in `timeLineArea`: one line per pixel, each seat's strength share stacked to the full height in the seat colour | the engine draws the graph |
| timeline icons | same | none | colonisation points with `timelinePlanetIcon`, battle points with `timelineBattlesIcon`, 26x26, battles at least 10 px apart, kept off the left edge (N: height on the graph, right edge) | the engine's fixed icon rules |
| planet keys absent | same | n/a | no planet icons and no planet legend | the Fleet Operations data lacks them |
| legend | same | none | three labels in `timeLineTextArea`, `timeLineBattlesArea`, `timeLinePlanetArea`; two icons in their icon areas | the engine's legend |
| `cfgTIMELINE_FREQ` | Sta2Classic, Fo3, FleetOps4, Fo4 | fixed snapshot every 30 s | snapshot rate from the entry, the engine's value (2) when absent (N: unit read as per game minute) | the engine reads the entry |
| timeline strength | same | n/a | live ships and stations per seat (N: what the engine counts is not established) | not measured |
