# PR #2506: Roots: shieldScale on every shield draw

Evidence grade: read from the Roots hook and executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shieldScale` on shield caps | Roots | only on a craft drawn at a scale of its own | on every craft, times its drawn scale and the rescale doubling | the hook drops the "drawn scaled" gate of the shield draw |
| `shieldScale` on the shields-down drawing | Roots | only on a craft drawn at a scale of its own | on every craft | same draw as the caps |
| shields-down bands and special bubbles, doubling | Roots, FO 4 | not doubled by the rescale switch (caps were) | doubled like the caps | one shell for all shield drawings |
| `shieldScale` on special shield bubbles | Roots | not applied | on every craft, times its drawn scale | same draw as the caps |
| drawn scale on special shield bubbles | every profile | not applied (bubbles stayed at the craft's own size) | a craft drawn larger in the strategic view has its bubbles at that size, as its caps and shields-down bands | same draw as the caps (the original's drawn-scaled gate is intact outside Roots) |
