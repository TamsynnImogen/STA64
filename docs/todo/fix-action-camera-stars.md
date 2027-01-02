# Action view: what still follows the map camera (PR #3044)

## Follow-ups

- [ ] Action view: the point lights on hulls (nebula, weapon and object lights) are chosen by the map camera's frustum, so a hull in the picture but outside the map view is not lit by them. Choose by both views.
- [ ] Action view, Refit look: ship shadows are fitted to what the map camera sees; a subject outside the map view has none.
- [ ] Action view: the CPU effect quads that are not turned per view (beams, ribbons, sparks, impact and fire effects, warp flash, transport glow, shield highlight) and the particles are still laid out from the map camera.
- [ ] Action view: a ship the map view shows as a symbol (zoomed far out or past the culling distance) has no model in the picture either.
- [ ] Action view: a stock nebula's puffs keep the fade the map camera's eye gives them, so they look different in the picture when the map camera moves. Fade per view.
