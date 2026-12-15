# Nebula light in the Stock look (#1816, part of #1785)

## Needs your check

- [?] Bench (#1772): a stock hull lit by two map lights (or a map light and a nebula core) saturates at the texture's own colour, never brighter.
- [?] Bench (#1772): compare a nebula's light with the original: a ship parked near the centre of a stock nebula with a non-zero `*_glow_range`, colour, reach and pulse rate against STA64's Stock look.

## Follow-ups

- [ ] Pulse rate: the original steps the tumble phase once per game cycle (one per drawn frame in a single-player game), so its pulse follows the frame rate; STA64 steps at a fixed rate of game time (interim). Measure the original's rate on the bench and set the rate from it (#1785).
- [x] The nebula puffs tumble (see `nebula-tumble.md`).
- [ ] Nebula lights on planets and asteroid rocks: whether the original's planet path takes point lights is not traced; asteroid fields use the engine's vertex-buffer path, which takes none (STA64 lights neither).
- [x] At most 8 nebula lights (nearest the camera) reach the hulls at once; the original has no limit. (accepted: Cap of eight nebula lights is a deliberate limit)
- [ ] Armada I: the nebula light's registration and the mesh path that takes it are not traced (STA64 applies the Armada II rule there). Which nebulae have a light at all follows the original since odf/render-lights (`ST3D_SHOW_LIGHT_SOURCE_INFO` and `one_in_n_chance_of_light_source`).
