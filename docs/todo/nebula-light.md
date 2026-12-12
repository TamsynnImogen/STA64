# Nebula light in the Stock look (#1816, part of #1785)

## Needs your check

- [?] Bench (#1772): compare a nebula's light with the original: a ship parked near the centre of a stock nebula with a non-zero `*_glow_range`, colour, reach and pulse rate against STA64's Stock look.

## Follow-ups

- [ ] Pulse rate: the original steps the tumble phase once per game cycle (one per drawn frame in a single-player game), so its pulse follows the frame rate; STA64 steps at a fixed rate of game time (interim). Measure the original's rate on the bench and set the rate from it (#1785).
- [ ] The nebula puffs' tumble (same phase, per-nebula axes; none in Roots) is not drawn (#1785).
- [ ] Nebula lights on planets and asteroid rocks: whether the original's planet path takes point lights is not traced; asteroid fields use the engine's vertex-buffer path, which takes none (STA64 lights neither).
- [ ] At most 8 nebula lights (nearest the camera) reach the hulls at once; the original has no limit.
- [ ] Armada I: the nebula light's registration and the mesh path that takes it are not traced (STA64 applies the Armada II rule there).
- [ ] Armada II family vertex lighting clamps the summed light to [0, 1] before the texture (read from the executable, static, model 2 routine), as STA64 already does for Armada I; STA64's Armada II family Stock branch clips only the final colour, so a hull near a nebula core (map light plus nebula light above 1) draws brighter than the original. Confirm against hull frames and clamp the sum.
