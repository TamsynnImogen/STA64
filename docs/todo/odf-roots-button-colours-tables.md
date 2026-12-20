# Button colours and Admiral's Log table screens per game (odf-roots-button-colours-tables)

## Needs your check

- [?] `[A2 FO]` Bench (#1772): the pressed, active and disabled faces of panel, grid and minimap filter buttons in stock Armada II and Roots: the art times `colorPressed`, `colorActive` and `colorDisabled` in display values, an armed command keeping the active colour while hovered (applied from the button routine, static; only normal and mouse over are measured).
- [?] `[A2 FO]` Admiral's Log, classic looks: the overlay pictures sit over the lists at their own size, cut to their rectangles; the Tally effectiveness text and the column headers take `generalTextColor`, the Timeline legend the engine's default label colour.

## Follow-ups

- [ ] `[FO4 Roots]` Special-weapon buttons: the hooks draw a recharge wipe (half-colour face plus an overlay cut by the energy fraction) when a hook option is on; trace the option's source, then draw it.
- [ ] `[A2 FO]` A shared button ODF that leaves a face colour out: the original keeps a zero-initialised default (inferred); STA64 keeps its own tints for such an install (INTERIM). Settle statically or on the bench.
- [ ] `[A1]` Armada I reads the same five colours once and tints its cinematic, control, pause and objectives buttons with them; STA64 still uses its own colours there (A1 paused).
