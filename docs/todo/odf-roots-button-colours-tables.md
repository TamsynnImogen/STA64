# Button colours and Admiral's Log table screens per game (odf-roots-button-colours-tables)

## Needs your check

- [?] `[A2 FO]` Bench (#1772): the pressed, active and disabled faces of panel, grid and minimap filter buttons in stock Armada II and Roots: the art times `colorPressed`, `colorActive` and `colorDisabled` in display values, an armed command keeping the active colour while hovered (applied from the button routine, static; only normal and mouse over are measured).
- [?] `[A2 FO]` Admiral's Log, classic looks: the overlay pictures sit over the lists at their own size, cut to their rectangles, and now also over the list controls (filter and sort buttons, scroll bars): check the original's paint order there; the Tally effectiveness text and the column headers take `generalTextColor`, the Timeline legend the engine's default label colour.

## Follow-ups

- [x] `[FO4 Roots]` Special-weapon buttons (#2407): the hooks fill the button by the weapon's recharge (special energy over its cost, or its reload progress, held to 1) whenever exactly one craft is selected and the button is enabled; there is no option (read from the Roots hook, static; Evolution the same patch, inferred). Draw the fill, then grade the five face keys `yes` for FleetOps4 and Fo4.
- [x] `[A2 FO]` (Settled statically: the engine keeps its own grey per state, and a part outside 0..1 is used as written; see docs/todo/odf-button-colours.md.) A shared button ODF that leaves a face colour out, or gives a part outside 0..1: the original keeps a zero-initialised default for a missing key (inferred) and uses an out-of-range part as written; STA64 treats both as left out and keeps the previous rule (the present colours as a plain tint on the grid, its own tints elsewhere; INTERIM). Settle statically or on the bench.
- [ ] `[A1]` Armada I reads the same five colours once and tints its cinematic, control, pause and objectives buttons with them; STA64 still uses its own colours there (A1 paused).
