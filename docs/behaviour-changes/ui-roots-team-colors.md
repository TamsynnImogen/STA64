# PR #2621: Roots: Team Colors option, off by default

Evidence grade: measured (the option, its default, ships and projections in a
mission and on a bare map); read from the executable, static (the other models,
skirmish and multiplayer, the replacement textures).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Team groups (`team*` materials) of hulls, stations, construction, placement ghosts, last-seen copies, holographic projections and model ordnance | Fo4 (Roots) | always drawn in the team colour (the race colour in missions, the shared colour for projections and ordnance) | drawn in the material's own colours, with no team or race colour; the player option "Team Colors" (Graphics page, `roots_team_colors` in `settings.cfg`, default `false`) brings the colours back, live | the original has this option, off by default, and colours team groups only while it is on (measured in a mission and on a bare map; every game type and every model: read from the executable, static) |
| Hull texture `<name>_ntc` | Fo4 (Roots) | not looked for | while the option is off, a model whose hull texture has an `<name>_ntc` version is drawn with that one | same option in the original (read from the executable, static) |
| Shadows check box on the Graphics page (STA64's own addition) | Fo4 (Roots) | in the place where the original has "Team Colors" | moved to a free place on the page | the original's box gets its own place (read from the executable, static) |

Unchanged: the minimap, race icons, selection marks, name and bar colours, the
set-up screen's swatches, sprites and beams. The option is not part of the
simulation, saves, replays or a multiplayer match: a mission script that sets a
player's colour still does, and it shows on hulls once the option is on. Every
other profile draws team colours as before.
