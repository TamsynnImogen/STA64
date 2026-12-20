# Roots keys: build time and station placement

Tracked in #2244 (station copies), #2113 (build boost) and #1772 (bench). The computer players' build time is the `[ ]` line in `docs/todo/odf-roots-build-time.md` (#2050).

## Needs your check

- [?] [Roots] Build boost: the original's enhancer outlives the switched-off boost by a fraction of a second, so a build may gain a little after the toggle goes off; STA64 stops at once. Bench: a yard that switches its boost off mid-build finishes on the same tick as the original's.
- [?] [FO4 Roots] `footprintAligned`: a station ordered on a cell edge lands in the same cell as in the original (STA64 snaps in fixed point, the engine in floating point).

## Follow-ups

- [ ] [A2 FO Roots] Last-seen copies of stations (#2244): keep a still copy of a station where it was last seen, with its team, until the spot is seen again (also after it is destroyed), lit by the ghost lighting and with its team colour times `ghostTeamColorFactor`. The ghost lighting on hull and planet copies is #2054 (`docs/todo/odf-render-lights.md`); rocks already use it. Until both land, the four `ghost*` keys stay partial in every game.
- [ ] [A2 FO] A negative `speedModifier` outside Roots: its effect on speed in stock Armada II and the Fleet Operations 3.x and 4.0 engines is not read; STA64 leaves the speed alone.
