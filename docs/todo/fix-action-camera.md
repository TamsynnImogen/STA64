# Cinematic window: what the shot director still lacks (PR #0000)

## Needs your check

- [?] Stock Armada II, Fleet Operations 3 and Roots, cinematic window: watch a fight, a construction ship at work, a freighter unloading, a wormhole and a dying ship beside the original. Look at the wide shot that opens every cut (much longer in Fleet Operations 3), at beams with both ships in the picture, and at which side of the fight the camera stands on (ours; not readable).

## Follow-ups

- [ ] Armada II cinematic window: a torpedo's shot is one of its target and a bullet's looks at the target from the start, as STA64 has no entity for a shot in flight; the original's camera follows the shot (read from the executable, static). The view's shot rows have the places, but only for torpedoes that fly.
- [ ] Armada II cinematic window: the jumps of a chain pulsar give shots of their own in the original (read from the executable, static); no event reports a jump to the client.
- [ ] Armada II cinematic window: the shot of an explosion's shockwave starts with the explosion; in the original it starts with the ring, after `shockwaveDelay` (read from the executable, static).
- [ ] Armada II cinematic window: the far plane drops whole objects that lie beyond it; the original also cuts through those that reach across it. Whether it cuts the fog and shroud layers too was not read; STA64 draws them to the horizon.
- [ ] Armada I cinematic window: whether its camera has a far plane of its own, and what it does with `CINEMATIC_NEAR_CLIPPING_PLANE` and `CINEMATIC_FAR_CLIPPING_PLANE`, was not read.
