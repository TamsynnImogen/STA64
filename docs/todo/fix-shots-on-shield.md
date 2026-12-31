# Shots end on the shield; misses fly past (fix/shots-on-shield)

## Needs your check

- [?] Stock look, Armada II or Roots: fire pulses and torpedoes at a ship with raised shields from the side. Each shot ends on the shield with its shield hit there, not inside the hull; with the shields down it reaches the hull.
- [?] Stock look: a fight with weapons that often miss. The shots that miss pass beside the target and fly on; no shield or hull effect appears for them.
- [?] Fleet Operations 3: a ship whose shields are held down, and a special weapon's shield bubble. Both are drawn at twice the size, as the shield hits are.
- [?] Stock look: a shockwave ring (an exploding station) is twice as bright as before, like the shield hits.

## Follow-ups

- [ ] A shot that missed: a planet or another craft in its way does not stop it; the original tests what it flies through.
- [ ] A shot that missed is aimed one radius of the drawn model beside the target; the original takes the object's bounding radius. Compare the two on a long, thin model.
- [ ] A shot that missed and has no `lifeSpan` flies as far as its weapon's range; the original's life for such ordnance is not established.
- [ ] A beam that missed is not drawn when `RTS_CFG.h` has no `BEAM_MISS_LIFETIME`; the engine's own default time is not read (the same gap as for a beam that loses its target).
- [ ] The side a missed shot passes on comes from the client's hash of the shot (shooter, weapon, tick), not from the simulation's random numbers as in the original; nothing in the rules depends on it.
- [ ] The Remaster look and STA64's own drawings still draw a missed shot into its target; `SimEvent::ShotMissed` is there for them to read.
- [ ] A shot or beam handed to a replacement unit aims at the new unit's centre; no hull node of the new model is chosen for the drawing.
- [ ] A shot the sim flies itself (the Fleet Operations and Roots flight) is drawn where the sim has it; only shots drawn along the straight line are cut at the shield by the drawing. Check the two agree at the shield within a tick's flight.
- [ ] A shot drawn along the straight line takes the same time to the shield as it would to the node, so it flies a little slower than its `shotSpeed` over the last stretch.
- [ ] Armada I: whether a flying shot ends on the shield and where a miss goes is not read; both keep the old drawing.
