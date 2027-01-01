# PR #3044: The action view draws the stars and background objects from its own eye

Evidence grade: not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| star shell in the action view (cinematic window), Stock look | all with the window | drawn from the map camera's place with the action camera's orientation, so the stars slid when the map camera moved | drawn from the action camera's place | the stars stand in the world; the picture depends on the action camera alone |
| background objects and Armada I planets in the action view | all with the window | drawn from the map camera's place | drawn from the action camera's place | they stand at places on the map |
