# Starfield layers and background spin (#1740 R1, R5)

## Needs your check

- [?] Starfield, Stock look: compare the sky with the original in Armada I, stock Armada II, Fleet Operations 3.x and 4.0 and Roots (star density, layer sizes, parallax when scrolling across the map); bench checklist #1772.
- [?] `Rotation` (bench): compare a black hole's direction of turn for a positive value with the original's. (settled: The item asks for an in-game comparison of a black hole's turn. A static answer does not tick it; read from the executable, static)

## Follow-ups

- [x] Starfield: the engine's own far clip for stars is not applied separately; the background camera's far plane stands. (accepted: No visible effect)
- [x] Starfield: detail row 2 stands in for the player's detail setting (counts and sizes); the Stock look reads the row once when the map is built, so a look switch needs a map reload to change the sky. Done for the Armada II family (`odf/starfield-detail` maps `Settings::graphics_detail` to low/medium/high `ART_CFG.h` rows); live sky rebuild without map reload and Armada I detail row remain in `docs/todo/odf-starfield-detail.md`.
- [x] Starfield: without `cfgSTARFIELD_NUM_*` for a layer, STA64 takes another layer's limit, else its own (`STAR_INDEX_LIMIT_FALLBACK`); the engine's built-in fallback is not read.
- [x] Starfield: the Remaster look keeps its own sky (lattice about the camera, sheet gain) and ignores the per-layer rows and the count rule. (accepted: Remaster look is placeholder)
- [ ] Starfield: treat a detail-row entry the header lacks as minus one (the parser's missing-key answer) in the Armada II family instead of STA64's own sizing. Still open: Armada I's starfield defaults. (fix: The engine has no built-in star defaults: every detail-row entry is read from the header without a fallback, and an entry the header lacks reads as minus one (the config parser's answer for a missing key); read from the executable, static)
- [ ] Starfield, Armada I: every layer draws its `.0` sprite; the engine picks a random index below the layer's `STARFIELD_*_STAR_NUM_REPRESENTATIONS`, so a mod that raises it gets no variety yet (review of #1888).
- [x] Starfield: the far-clip row stays open but has no visible effect while the camera stays within the map (every star lies well inside the engine's star far plane); recheck when maps or camera limits allow views from far outside the shell (review of #1888). (accepted: No visible effect within map)
- [ ] `Rotation`: the review frames (stock Armada II maps) showed no background planet, only suns and gates of that class, so the spin is covered by unit tests only; check a background planet turning on a Fleet Operations or mod map (review of #1888).
