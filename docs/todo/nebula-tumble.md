# Nebula tumble (#1740 R2)

## Needs your check

- [?] Bench (#1772): a stock Armada II nebula in view for a minute: how far its puffs turn and how fast the light pulses against STA64's Stock look (step factor and turn order read from the executable, not measured).

## Follow-ups

- [x] Nebula tumble: the phase steps at a fixed rate of game time, not once per drawn frame (same item as the pulse rate in `docs/todo/nebula-light.md`). (dup of nebula-light.md:10)
- [x] Nebula tumble: whether the Remaster look's gas volume should tumble is not decided; it does not (#1740 R2). (accepted: Remaster look tumble decision superseded by look removal)
- [x] Nebula tumble, Armada I: the random start orientation, the step factor's range and the turn's axis order are not traced in its executable; STA64 applies the Armada II rule (#1740 R2). (matches: Armada I's nebula tumble is the Armada II rule. The start orientation is a random direction drawn the same way, the three axis weights are drawn in the same order, the step factor has the same constant base and random range, and the turn's matrix builder is the same code, so the axis order is the same. The pulse uses the same phase. STA64 applying the Armada II rule matches; read from the executable, static)
- [x] Nebula tumble: "in view" is STA64's frustum test of the nebula's sphere; the engine steps a nebula that was drawn last frame, after its own occlusion cull of nebulae, which is not reproduced (#1740 R2). (accepted: Occlusion-cull difference minor and not reproduced)
- [x] Nebula tumble, performance: a turning nebula changes its puffs' world transforms every step, so the puff fade's skip for unchanged frames (#1235) no longer applies while a stock nebula is in view; measure with the perf bench and cache per nebula if it shows (#1740 R2). (accepted: Performance watch item only)
