# PR #2917: Respect a mod's compact quad shield art

Evidence grade: read from the published extension source, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Quad shield panel art | Content with four directional shield pools and a stock panel | The HUD used a separate cropped canvas per edge. | A drawable pair of compact frames covers all four edges with opposite edges mirrored. An incomplete pair selects the four-canvas layout. | Support both representations accepted by the extension. |
