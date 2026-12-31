# explSound and gate pair sounds (#1791)

## Follow-ups

- [ ] explSound (#1791): mines, omega and latinum-blast explosions spawn no explosion object in STA64 yet, so they play no `explSound` (no shipped Fleet Operations or Roots data gives one a sound). The Fleet Operations rumble explosion plays its own once, like every explosion (read from the hooks, static).
- [ ] explSound ring (#1791): the ring sound is timed audio-side in real time from the definition's radius, where the Stock ring uses the drawn unit's radius and the animation clock; a pause or a radius difference can shift or drop it (interim).
- [ ] Armada I: read which end of a wormhole pair sounds; STA64 uses the lower id. (#1791)
