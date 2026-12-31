# Per-object sound and event keys (PR #1962)

## Follow-ups

- [ ] Fusing special as a timed fleet, Armada II family: at the start test and take `fusingMetalCost` from the leader's team, and the leader's captain says `eventFire` (local player only); without the metal the advisor says the shortage line and the fleet disbands. Any break-up before the fused ship is built (`disbandTime` runs out, a member lost) has the advisor say `eventCancel` and refunds the cost, except in the shortage case (read from the executable, static; unchanged in Roots). Armada I has no fusing class.
- [x] Construction cancel line: a producer's cancel says a fixed cancel line (research and upgrade have their own under Fleet Operations `constructionVoice`); the sim emits no build-cancel event yet (#2318). (build-ready: Armada II, Fleet Operations 3.x, 4 and Roots: when the player cancels the running build the producer says the construction-cancelled line; a queued entry is removed silently. A research station first says its research-cancelled line (the upgrade-cancelled line for an upgrade item), the evolver its upgrade-cancelled line, then each the producer's line as well; under the Fleet Operations hooks the cancelled item's `constructionVoice` picks those lines as it does the start and end lines. Read from the executable and hooks, static; whether the audio queue keeps both lines is a bench question) (done: #2325)
- [ ] Armada I, a starbase's upgrade: the original says the upgrade's begin line before it tests the price, so an unpaid one says it too, and with every upgrade slot full it says the insufficient-space line and nothing else (read from the executable, static). STA64 says the begin line when the upgrade starts.
- [x] A special-weapon order that switches a weapon off says `eventAcknowledge` in the original; STA64 treats every special order as switching on. (done: #2178, for the point defence toggle)
- [x] Doppler shift (`distanceFactor`, `dopplerFactor`) is not modelled; `sampleRate`, `bitsPerSample` and the stream buffer keys stay unapplied in every game (no audible effect in STA64). (done in odf/audio-keys: the camera's motion shifts live positional sounds in the Armada II family, per sound system; leftovers in `docs/todo/odf-audio-keys.md`)

## Review findings (#1962)

- [x] Fleet Operations combat variants: a class without `attackPower` counts 0.5 in the original (root default), for the unit itself and for every unit around it; STA64 counts 0.
- [x] Fleet Operations after-combat line: the original starts the timer only when an enemy's ordnance or explosion hits the unit and clears it when the unit cloaks; STA64 starts it on any hit and keeps it through a cloak.
- [x] Fleet Operations combat situation: the original assesses only craft with a weapon system (an unarmed unit never says the easy, normal or hard line) and searches a square of that half-side on the map plane; STA64 assesses every unit within a sphere. Whether stations count in the original is not established.
- [x] Separation line: STA64 says a separating weapon's `eventFire` on any replacement of a craft that carries one (a rank promotion too); say it only when the craft separates.
