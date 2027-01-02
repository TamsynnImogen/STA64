# PR #0000: Probes are let go and drawn, called ships have their caller's race, a shortage is said once

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| special `minelayer` whose ordnance is a `probetorpedo` | A2, FO, Roots | its button did nothing | each press lets one probe go from the launcher's node nearest the ship's stern, straight ahead at `shotSpeed`; it scans `rangeScan` for its owner's team for `lifeSpan`; energy, ammunition and `shotDelay` are charged, `fireSound` plays | the mine launcher releases whatever its ordnance is (read from the executable, static; the hooks leave it alone) |
| probes in flight, `sprite`, `length`, `radius`, light | A2, FO, Roots | not drawn | a streak with the ordnance's sprite back towards the launcher | read from the executable, static |
| `fireSound` of an area launcher with a probe | A2, FO, Roots | silent | heard once per volley | as above |
| custom fire arc on a special used without a target | FO, Roots with the arc keys | the special was refused | the arc is not asked | there is no target the arc could leave out |
| race of what a replacement weapon, a promotion or a script's replace makes | FO 3.x, FO 4, Roots | its own class's, unless a capture or a script had given the old object a race | always the race the old object has, hidden helpers included, so a called ship has the race of the station or ship that called it; only an old object without a race leaves the new one its own | read from the three hooks, static |
| cannon with an `ionstorm_tp` ordnance whose `objectName` is no ion storm | A2, FO, Roots | the order was refused | the object is made where the shot arrives, for nobody, with its own race; its weapons then act | the torpedo builds any class named (read from the executable, static) |
| voice for a build that cannot be paid | A2, FO, Roots | repeated for as long as the head of a queue waited | once when a yard comes to that build, and once more for every build order given to it meanwhile | while it waits the yard tests its stores in silence (read from the executable, static; no hook changes it) |
