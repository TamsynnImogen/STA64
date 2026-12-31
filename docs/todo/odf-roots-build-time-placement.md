# Roots keys: build time and station placement

Tracked in #2244 (station copies), #2113 (build boost) and #1772 (bench). The computer players' build time is the `[ ]` line in `docs/todo/odf-roots-build-time.md` (#2050).

## Follow-ups

- [x] [A2 FO Roots] Last-seen copies of stations (#2244): keep a still copy of a station where it was last seen, with its team, until the spot is seen again (also after it is destroyed), lit by the ghost lighting and with its team colour times `ghostTeamColorFactor`. Done in every profile but Native (PR #2483, `docs/todo/odf-station-ghosts.md`); planet copies keep their measured brightness.
- [ ] [A2 FO] A negative `speedModifier` outside Roots: its effect on speed in stock Armada II and the Fleet Operations 3.x and 4.0 engines is not read; STA64 leaves the speed alone.
