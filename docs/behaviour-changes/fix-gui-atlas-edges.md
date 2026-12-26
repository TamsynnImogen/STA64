# PR #2881: GUI sprites across a texture edge

Evidence grade: measured in Roots with a synthetic texture. Other profiles use the shared GUI reader.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| SPR GUI rectangle | shared GUI sprite reader | any edge outside the sheet rejected the picture | render the full rectangle, repeating the texture on each crossed axis, including CPU recharge faces | the original Roots GUI repeats the sheet for partial overflow, negative origins and a rectangle wholly beyond the sheet |
