# explSound and gate pair sounds (#1791)

## Needs your check

- [?] explSound (#1791, bench #1772): a self-destruct shockwave and an artillery impact play their explosion ODF's `explSound` once; a self-destructing ship plays the `selfDestruct` object's sound, not the fireball's.
- [?] Armada II gates (#1791, bench #1772): one opening and one closing sound per wormhole pair, at the end that triggered it.

## Follow-ups

- [ ] explSound (#1791): mines, omega and latinum-blast explosions and the Fleet Operations rumble explosion spawn no explosion object in STA64 yet, so they play no `explSound`.
- [ ] explSound ring (#1791): the ring sound is timed audio-side in real time from the definition's radius, where the Stock ring uses the drawn unit's radius and the animation clock; a pause or a radius difference can shift or drop it (interim).
- [ ] Gate pair sounds (#1791, INTERIM): in Armada I and Armada II the lower-id end sounds; the original sounds the end whose own update switched the pair (the one holding the queued craft or the emptied queues), so the sound can sit at the other end.
