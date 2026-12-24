# PR #2635: Fleet Operations 4: team colours off by default, with the Team Colors option

Evidence grade: measured (default off, ships and stations; the seat's colour
with the setting on); read from the executable, static (the other models, the
hidden check box, the `_ntc` textures).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Team groups (`team*` materials) of every model | FleetOps4 | always drawn in the team colour (the race colour in missions, the shared colour for projections and ordnance) | drawn in the material's own colours; the player option "Team Colors" (Graphics page, `team_colors` in `settings.cfg`, default `false`) brings the colours back, live | the original's default (measured) |
| Hull texture `<name>_ntc` | FleetOps4 | not shown | while the option is off, replaces `<name>` where it exists | same rule as in the original (read from the executable, static) |
| Shadows check box on the Graphics page (STA64's own addition) | FleetOps4 | in the place of the original's Team Colors box | moved up, as in Roots | the Team Colors box gets its place |
| "Team Colors" check box | FleetOps4 | none | shown on the Graphics page | the original hides it; showing it is STA64's deliberate addition (docs/DIFFERENCES.md; Cedric, 2026-12-24) |
| `roots_team_colors` in `settings.cfg` | all | the option's name | the option is called `team_colors` and holds for both games; the old name is still read, so a stored choice is kept | the option is no longer Roots' alone |

Armada I, Armada II, Fleet Operations 3.x and STA64's own profile draw team
colours as before and have no such option; Roots is unchanged.
