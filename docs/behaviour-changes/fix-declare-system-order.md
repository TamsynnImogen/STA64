# PR #2727: Declare the order of the client's systems where it matters

No original game was measured for this: it is STA64's own order of work within a frame.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Sky under a scripted camera, match started from the command line | all | the sky followed the camera one frame late | the sky follows in the same frame, as in a match started from the menu | the two starts ran the systems in a different order; the order of a start from the menu is now declared |
| Other input, sound, save and notice steps, match started from the command line | all | some ran in another order than after a start from the menu, so an effect could show one frame earlier or later | the order of a start from the menu | as above |
