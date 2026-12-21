# PR #2426: Restore Instant Action loading, build time and profile controls

The Armada II footer was measured. The officer visibility condition is a static hook rule and the default follows the guide on p. 114.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Instant Action footer | Sta2Classic | Launch occupied the right side | Launch sits in the centre and Load Game opens the save browser at the right | Match the original setup footer |
| `GAME_OPTIONS_OFFICERS` | Fo3, FleetOps4, Fo4 | The selector always occupied a row | Respect the mounted switch in Advanced and in the lobby | The hook gates this control separately from the limits it selects |
| Setup controls | Sta2Classic | Resources, presets and Advanced shared the column under the preview | Group them beside the preview and above the footer | Follow their positions in an original Armada II capture |
| Advanced panel | Fo3, FleetOps4, Fo4 | Rows could cover the wrong captions | Centre the existing choices under their own captions and fit their text to the available area | Keep the authored labels visible |
| Player table headings | Fo3, FleetOps4, Fo4 | Every setup picture suppressed the native headings | Supply headings if neither interior cell has even 2:1 contrast | A mod can provide the framing without the column names |
