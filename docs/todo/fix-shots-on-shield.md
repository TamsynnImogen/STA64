# Shots end on the shield; misses fly past (fix/shots-on-shield)

## Needs your check

- [?] Stock look, Armada II or Roots: fire pulses and torpedoes at a ship with raised shields from the side. Each shot ends on the shield with its shield hit there, not inside the hull; with the shields down it reaches the hull.
- [?] Stock look: a fight with weapons that often miss. The shots that miss pass beside the target and fly on; no shield or hull effect appears for them.
- [?] Fleet Operations 3: a ship whose shields are held down, and a special weapon's shield bubble. Both are drawn at twice the size, as the shield hits are.
- [?] Stock look, Armada II, Fleet Operations or Roots: a shockwave ring (an exploding station) is twice as bright as before, like the shield hits. Armada I's ring looks as before.
- [?] Stock look, Armada II: a ship whose last shield points are shot away by a torpedo. The torpedo's shield explosion stands on the shield, not inside the hull.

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
- [ ] Armada I: the gain on a shockwave ring's colour is not measured (nor is its shield hit's); the ring keeps the stored colour there. Fleet Operations and Roots take Armada II's measured gain because their engines keep the routines; no frame of theirs was measured.
- [ ] A shot drawn along the straight line whose target's shields fall or rise while it flies skips to its new end in one frame (forward when they fall, back when they rise), along its own line.
- [ ] The shield hit of a flying shot has its pole on the line from the shield's centre against the flight; the shot ends where its course to its hull node meets the shield. For a node far from the centre the two are apart; give the shield hit the shot's end (`ShotEnds`).
- [ ] A miss of a weapon class that fires nothing draws no shot under the Stock look; the muzzle flash and other effects made for its `Fired` are still drawn. Check what the original shows there.
- [ ] A special weapon that an ordered cast misses flies past by the simulation's own point (`specials::a2::order`, the class radius, its random numbers); one that fires by itself and misses is drawn past by the client's rule above. Bring the two together.
