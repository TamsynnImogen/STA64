# PR #3058: Avatar box, selection highlight and other interface keys of Roots

Evidence grade for every row: read from the hooks, static. Files without the keys look as before, except for the last
row.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `avatarBoxIcon`, `avatarBoxTooltip` | Fleet Operations 3.x and 4, Roots | not read | the local player's first craft or station with an icon fills the layout's avatar box for the match, with the tooltip | the hooks' avatar box |
| `selectHighlight` | Fleet Operations 3.x and 4, Roots | not read | an own unit of the class that is selected or under the pointer takes its team colour in place of the map's ambient light | the hooks' draw of such an object |
| `renderIgnoreCameraDistance` | Fleet Operations 4, Roots | a symbol past the handoff distance or when small, not drawn past the culling distance in a cutscene | the model stays drawn in both | the hook passes the distance test over for the class |
| Tooltip of the selected unit's systems picture | Fleet Operations 3.x and 4, Roots | `hullTooltip` (not in 3.x), else the craft's own name; the class's `verboseTooltip` after the longer delay | `hullTooltip` (not in 3.x), else the class's `unitName`; the same text at both delays | the picture's tooltip routine |
