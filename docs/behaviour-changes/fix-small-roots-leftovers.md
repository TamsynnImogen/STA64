# PR #3066: Damage sparks at a yard's pace, mod picture and icon in the mod list

Evidence grade: read from the executables, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `<system>SparkTime` under a yard's or a repair ship's repair | all | timer on game time | timer on the repair's step, at most one spark a system each simulation tick | the original hands that step to the system's repair routine |
