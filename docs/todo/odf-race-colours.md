# Race colours for raced objects in scripted missions (#2526)

## Needs your check

- [?] Mission frame (bench C12, #1772): one scripted mission frame per family (stock Armada II, a Fleet Operations game, Roots) shows raced objects in their race's colour and, under the Fleet Operations tables, most playable races in the first entry's colour; nothing outside the traced paths (the hooks' own colour code) overrides it. Then grade `empty`, `borg`, `dominion`, `federation`, `klingon` and `romulan` `yes` for A2, FO3, FO4 and Roots.

## Follow-ups

- [ ] Skip conditions: the original's object draw leaves the colour unset for an object carrying either of two object flags whose meaning was not read (read from the executable, static); STA64 colours every raced object. Read what the two flags are.
- [x] Radar and marks: the original's radar and selection colour paths were not traced as race colour readers (the colour query's only other caller is the construction effect); STA64 keeps the seat colour there. Confirm on the bench frame. (read since: the race colour's only readers are the mission object colour query and its inline copy in the object draw, in stock Armada II, the Roots engine and all three hooks, static; so radar and marks keep the seat colour; the frame stays the bench check above)
- [ ] A construction rig's station: the original gives it the rig's race when the build starts, STA64 when it completes (`sta_sim::team_pool`), so a station under construction from a re-raced rig is drawn in its definition race's colour until it completes.
- [ ] Armada I: whether its engine has the rule is not read; `Sta1Classic` keeps the team colour.
- [ ] A race whose `name` matches a unit's `race` only when letter case is ignored: the original finds no race for the unit (team colour, and stock Armada II stops when one is built); STA64 plays it as that race, so in a mission the unit takes that race's colour.
- [ ] A projected model (`render/units.rs` `sync_projections`) keeps the projected owner's seat colour in a mission; whether the original's object draw gives it the real object's race colour, the projected one's, or none is not read. (review of #2526)
- [ ] `Races::get` tries an ODF stem before a race `name`, so a unit `race` that equals another race file's stem resolves to that file; the crew thresholds in `ui/hud/stock/infobar.rs` (`tier`) and `ui/hud/stock/gpu.rs` (`crew_colour`) look a unit's race up this way. Units find their race by `name` (as `ContentDb::mission_race_colour` now does); switch these callers to a name lookup. (review of #2526)
