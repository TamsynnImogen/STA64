# PR #1917: Stars are drawn at the original size again

Evidence grade: read from the executable, static (stock Armada II; the Fleet Operations builds
run the starfield routines unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| star sprite and sheet size in the Stock look | A1, A2, FO, Roots | drawn at half the original size (a quarter of the area): the sky was patchy and faint | drawn at the original size | the engine's quad has its corners at plus and minus the drawn size, so its edge is twice that size |
