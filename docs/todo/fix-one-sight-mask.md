# Fog: one sight rule for the sim and the drawn fog (PR #2492)

## Follow-ups

- [ ] [all] The original decides sight per scan cell for both the sim and the drawing; STA64 now decides per point for both (the sensor pass's discs). Moving the sim onto the original's cell grid would move replay and bench digests and is not planned; revisit if a bench comparison shows sight edges where the cell granularity matters.
- [ ] [all] A view the sim did not build (hand-made scenes and tests) carries no sight discs; the client then derives them from the view's units (`render::fog::sight_discs`), which leaves out the sim's fighter and intel rules. Only synthetic views take that path.
- [ ] Review of #2492: the open replay line in docs/todo/odf-station-ghosts.md ("up to the grid's own beat") may be stale now that copies follow the sim's sight rule, not the grid rescan; check it and reword or tick it.
