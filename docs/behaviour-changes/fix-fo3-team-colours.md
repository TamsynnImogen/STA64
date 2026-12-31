# PR #2940: Fleet Operations 3: team colours off by default, with the Team Colors option

Evidence grade: read from the executable, static (the setting, its default, the
hidden check box, the drawing rule, the `_ntc` textures). Not seen on a frame of
Fleet Operations 3; Fleet Operations 4, with the same setting and the same
drawing routine, was measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Team groups (`team*` materials) of every model | Fo3 | always drawn in the team colour | drawn in the material's own colours; the player option "Team Colors" (Graphics page, `team_colors` in `settings.cfg`, default `false`) brings the colours back, live | the original's default (read from the executable, static) |
| Hull texture `<name>_ntc` | Fo3 | not shown | while the option is off, replaces `<name>` where it exists | same rule as in the original (static); a `.dds` is taken too, which the original does not look for |
| "Team Colors" check box | Fo3 | none | shown on the Graphics page; STA64's own Shadows box moves up for it | the original hides it; showing it is STA64's deliberate addition, as in Fleet Operations 4 (docs/DIFFERENCES.md) |

The other games are unchanged. The minimap, selection marks and swatches keep the team colours.
