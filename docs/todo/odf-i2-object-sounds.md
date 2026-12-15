# Per-object sound and event keys (PR #1962)

## Needs your check

- [?] #1772 Fleet Operations: compare a selected ship's combat variant (easy, normal, hard) with the original as enemies come into sensor and weapon range; STA64 counts the units the player sees when the line is said, the original reassesses every two seconds.
- [?] #1772 Ambient loops: compare the level of an ambient loop between one and two objects that name the same file with the original; STA64 follows the original's static rule (loop at the nearest object, levels of every object in reach summed in power) but whether the sound system fades it further by distance is not established.
- [?] #1772 3D sound: compare the fade of a positional sound with distance against the original under stock Armada II and under the Fleet Operations sound system, which both read the same audio settings.

## Follow-ups

- [ ] #1791 Repair ships: say `eventRepairTargetStation` when a repair ship is ordered to assist a friendly station, once the sim supports that order (station assistance is not an order yet).
- [ ] Multi-unit fusing weapon: its `eventFire` on fire, its `eventCancel` on a cancelled fusion (advisor line by race, no team gate) and its `offSound` from the fusing fleet; the firing site is not established statically.
- [ ] The four Fleet Operations hook weapon classes that read `eventFire`: when each says it is not established.
- [ ] Construction cancel line: a producer's cancel says a fixed cancel line (research and upgrade have their own under Fleet Operations `constructionVoice`); the sim emits no build-cancel event yet.
- [ ] Armada I construction lines: which producer says which start and end line (the Armada I label set differs) is not established; Armada I keeps the end line by the built unit's kind.
- [ ] A special-weapon order that switches a weapon off says `eventAcknowledge` in the original; STA64 treats every special order as switching on.
- [ ] Ambient loops on nebula areas and other map regions that are not map objects in the sim.
- [ ] Doppler shift (`distanceFactor`, `dopplerFactor`) is not modelled; `sampleRate`, `bitsPerSample` and the stream buffer keys stay unapplied in every game (no audible effect in STA64).
- [ ] Fleet Operations combat situation: Whether a craft whose only weapons are specials runs this assessment at all (who calls it, and under which weapon test) is not traced. (settled: The combat situation is the stock engine's (the hooks only add a helper): it counts every live, visible, not-destroyed craft-type object in range around the unit, and stations are craft-type objects there, so stations count as STA64 counts them. Enemies add to the count and to the enemy attack power by their class's attack power; read from the executable, static)

## Review findings (#1962)

- [x] Fleet Operations combat variants: a class without `attackPower` counts 0.5 in the original (root default), for the unit itself and for every unit around it; STA64 counts 0.
- [x] Fleet Operations after-combat line: the original starts the timer only when an enemy's ordnance or explosion hits the unit and clears it when the unit cloaks; STA64 starts it on any hit and keeps it through a cloak.
- [x] Fleet Operations combat situation: the original assesses only craft with a weapon system (an unarmed unit never says the easy, normal or hard line) and searches a square of that half-side on the map plane; STA64 assesses every unit within a sphere. Whether stations count in the original is not established.
- [x] Separation line: STA64 says a separating weapon's `eventFire` on any replacement of a craft that carries one (a rank promotion too); say it only when the craft separates.
