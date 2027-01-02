# PR #3020: Interface art is smoothed in the Fleet Operations family

Evidence grade: read from the Fleet Operations hooks, static; the smoothing of interface art and the edges of its cells also measured in a frame of Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| sprites under `@tmaterial=interface` (HUD panels, buttons, icons) | Fo3, FleetOps4, Fo4 | Hard pixels, uneven where the art is scaled. | Filtered linearly; at the edge of a picture some of the one beside it on the sheet shows. `font` and `nofilter` stay hard. | The hooks change the filter of this material. |
| HUD text in a font that is not the exact size for the window | Fo3, FleetOps4, Fo4 | Hard pixels. | Filtered linearly, as the exact size is. | The hooks draw it under the same material. |
