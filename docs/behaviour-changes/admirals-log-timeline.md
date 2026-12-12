# PR #1877: Admiral's Log timeline graph in the classic looks

Evidence grade: read from the executable, static (a row marked N is STA64's own rule, not measured). Native and the Remaster look keep the themed dialog; Armada I has no log.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Timeline screen | Sta2Classic, Fo3, FleetOps4, Fo4 (classic looks) | STA64's own list of snapshot lines inside the frame | a graph in `timeLineArea`: one line per pixel, column c shows snapshot c x count / width (rounded down); seats stacked from the top in seat order, each band rounded on its own, the last seat closing the column; a snapshot without strength draws nothing | the engine draws the graph |
| strength | same | live ships and stations counted per seat (themed list) | the summed raw build cost over all four resources of a seat's live craft (N: a craft under construction is left out) | the engine's snapshot |
| timeline icons | same | none | colonisation and battle icons of one fixed square size, one event per seat per column, one icon width left of the column on the middle of the seat's band, left edge raised to a fixed minimum in dialog coordinates, battle icons of a seat kept only beyond a fixed minimum distance, planet icons not spaced, planet icons first and battle icons on top | the engine's fixed icon rules |
| planet keys absent | same | n/a | no planet icons; the planet label is still drawn in its rectangle | the Fleet Operations data lacks the icon key |
| legend | same | none | three labels and two icons from the layout rectangles | the engine's legend |
| `cfgTIMELINE_FREQ` | same | fixed snapshot every 30 s | game seconds between snapshots, first one at once, the engine's own interval when absent (N: STA64 also uses it for a value that is not positive) | the engine reads the entry |
| snapshot cap | same | the oldest of 240 dropped | at a fixed snapshot limit every second one is kept (the opening stays) and the interval doubles | the engine keeps the whole match |
