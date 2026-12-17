# Nebula light in the Stock look (#1816, part of #1785)

## Needs your check

- [?] Bench (#1772): a stock hull lit by two map lights (or a map light and a nebula core) saturates at the texture's own colour, never brighter.
- [?] Bench (#1772): compare a nebula's light with the original: a ship parked near the centre of a stock nebula with a non-zero `*_glow_range`, colour, reach and pulse rate against STA64's Stock look.

## Follow-ups

- [x] Pulse rate: the original steps the tumble phase once per game cycle (one per drawn frame in a single-player game), so its pulse follows the frame rate; STA64 steps at a fixed rate of game time (interim). Measure the original's rate on the bench and set the rate from it (#1785). (done: odf/roots-nebula-render; static: one step per drawn frame, the refresh rate in fullscreen; STA64 keeps 60 per second of time played)
- [x] The nebula puffs tumble (see `nebula-tumble.md`).
- [ ] Nebula lights on planets and asteroid rocks: Nebula lights on planets (bench): park a planet inside a lit nebula's light range in stock Armada II and see whether the planet's ground brightens with the pulse; if it does, let nebula point lights light planets. (settled: Planets draw through the ordinary craft mesh path after setting up their ground and atmosphere passes, so whether a nebula's point light reaches them depends on the planet material's lighting model, which is not settled statically. Asteroid fields stay on the vertex-buffer path that takes no point lights; read from the executable, static)
- [x] At most 8 nebula lights (nearest the camera) reach the hulls at once; the original has no limit. (accepted: Cap of eight nebula lights is a deliberate limit)
- [ ] Armada I nebula light (bench): with the show-light-source switch on, park a ship inside a lit nebula's falloff and see whether its hull brightens and pulses with the nebula; then decide whether STA64 keeps the Armada II lighting rule there. (settled: Armada I gives each nebula class one point light named for nebulae, with the class's falloff keys. When a nebula is set up it gets a light only if the header's show-light-source switch is on and a one-in-n draw on its class key succeeds. Each step its pulsed colour is written onto the nebula's own light fields, by the same formula as Armada II. The step that hands this light to the renderer, and which mesh path takes it, are not traced; read from the executable, static)
