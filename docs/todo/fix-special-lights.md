# Lights of special weapons, and lights that hold still when the camera moves (PR #0000)

## Needs your check

- [?] Special ordnance lights (Stock look): in stock Armada II, on a high graphics detail, fire a psionic disruption, a repulsion wave and a nebula creator next to other ships and compare which hulls light up, from where and for how long.
- [?] Wave lights: in stock Armada II, a craft under its own speed boost, one held by a psionic insanity and one whose cloak an ally enhances; compare the band's direction, width, pace and colour. Pause the game: the band runs on.
- [?] A battle with many lit shots: no hull light switches when the camera pans, and the frame time holds.
- [?] Cost of the lights on a weak graphics chip: a performance run (docs/TESTBENCH.md, "Performance runs") of one scene with hulls filling the view and 0, 16 and 200 lit shots among them, on an integrated chip at 1920x1080, on the commit before and on this one: GPU time of the main pass and the frame time, median and slowest hundredth. With 200 shots in one knot the log line about a crowded place must appear and the frame time must stay near the one with 16.

## Follow-ups

- [ ] A place more than 32 point lights reach at once takes the first 32 (nebulae, objects, special ordnance, then shots), and which those are can change with the view there, because the grid follows the lights in view. A grid fixed to the map, or a finer one, would end that.
- [ ] A gravity mine under the Fleet Operations games and Roots has no row in the view, so it has neither a model nor its `lightColor` light there; stock Armada I and II draw and light it.
- [ ] A point-defence shot without a stock drawing (Armada I, Native) shows only its muzzle flash and carries no `lightColor` light.
- [ ] The nebula creator's light stands at the cloud's centre; the original's ordnance may keep the firing hardpoint's place (INTERIM). The repulsion wave's light for its `lifeSpan` is read for the Armada II family and taken for Armada I (INTERIM).
- [ ] Armada I: whether a nebula out of sight still lights hulls is not read; it takes the Armada II family's rule.
- [ ] A nebula that has no model (a gas volume only) hangs under no sight gate, so its light does not go out when it is out of sight.
