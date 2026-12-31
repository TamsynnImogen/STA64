# PR #0: Colony ships and planets follow the original's conditions

Evidence grade: read from the executable, static (Armada II; the Fleet Operations builds and Roots keep the
stock colony routines). STA64's own profile runs the same code. Armada I has no colony ships.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| start of a colony beam ship (`crewRedStatus`, `specialEnergy`) | A2, FO | at any crew and energy | crew share above `crewRedStatus` and full special energy; the cursor shows it | the original's order test asks both |
| crew of a colony beam ship at the end | A2, FO | stays aboard | what is above the `crewRedStatus` share goes to the planet, up to its limit | the original hands it over |
| second colony beam ship of the same player | A2, FO | refused | works on the planet beside the first | only another player's colonizer bars it |
| maximum crew of a planet | A2, FO, Native | set when a ship handed over its crew | follows the population; crew above it is lost | every write of the population sets it |
| pod without `ignoreShield` on a planet with shields up | A2, FO | landed its colonists | lost with its colonists | the pod is a shot and ends on the shield |
| derelict colony ship | A2, FO, Native | could colonize | takes no colonize order, and stops colonizing | a derelict has nobody to do it |
| landing colony ship | A2, FO | refused only another colonize order | refuses every order | the original's landing cannot be interrupted |
| colonizer pods in flight | A2, FO | not drawn | drawn as their `shotGeometry` model | they are objects in the original |
