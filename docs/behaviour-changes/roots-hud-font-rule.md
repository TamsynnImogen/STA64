# PR #1876: Roots HUD text follows Roots' own font rule

Evidence grade: read from the executable, static (not seen on screen).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| HUD text role sizes | Fo4 (Roots) | the stock Armada II rule's base sizes, or the plain path | the default role asks for a smaller base size than the stock rule; title and big keep the stock sizes | Roots' hook replaces the engine's font setup |
| extra small text role | Fo4 (Roots) | none | a further, smaller role with its own font set (no text asks for it yet) | the hook adds it |
| glyph scale | Fo4 (Roots) | the stock per-tier scale, or the plain path | one texel per physical pixel on both axes, whatever the font's tier | the hook draws at the display's own pixel size |
| glyph sampling | Fo4 (Roots) | nearest when the chosen size equals the target, else linear (stock), or the plain path | the inverse: linear when the size equals the target, else nearest | the hook swaps the stock choice |
