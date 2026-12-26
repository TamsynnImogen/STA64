# PR #2891: Running lights go out on derelicts; crew damage appears step by step

Evidence grade: measured in Armada I and Fleet Operations 4, read from the executable (static) elsewhere; per row below.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `lights` node of a ship's or station's model (`light` in a file without it), with the sprites and meshes under it | all | always drawn | hidden while the craft is derelict (it has crew places and less than one crew member), drawn again once it is crewed | measured in Sta1Classic and FleetOps4; Sta2Classic, Fo3 and Fo4 read from the executable, static; Native follows |
| parts under a model's `crew` node | Sta2Classic, Fo3, FleetOps4, Fo4, Native | never drawn | one after the other as crew is lost: with the default `crewYellowStatus` of 0.5 below 50, 40, 30, 20 and 10 % crew; side by side the last in the file first, in a chain from the top; gone again as the crew returns | measured in FleetOps4; the others read from the executable, static; Native is STA64's own choice |
| parts under a model's `crew` node | Sta1Classic | all of them below half the hull points | one after the other by crew, one step later than in Armada II: below 40, 30, 20 and 10 %; a fifth never | measured in Sta1Classic |
| `crewYellowStatus` of the craft's own race | all | not used for the model | moves those steps: the first at that share of the crew, the others at four, three, two and one fifth of it. With 0 nothing shows until the crew is gone, then every part | measured with a value other than the default in FleetOps4; 0 read from the executable, static |

Unchanged: the system nodes (all shown on a derelict, as before), what hangs directly under `damage`, glow in the hull texture, glTF models, pictures of a craft and holographic disguises. A craft without crew is never derelict and shows no crew part.
