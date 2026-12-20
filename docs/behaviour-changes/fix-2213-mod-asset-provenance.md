# PR #2235: the render look follows a front-end mod switch

Evidence grade: not measured (STA64's own start rule, applied again on a remount).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stock or Refit look after "Use mod" in the front end | all | kept the look chosen for the mount the engine started with | chosen for the new mount by the start rule (`STA64_RENDER_PROFILE` when set, else Refit for Native content, else Stock); an F7 toggle is reset by the switch | a Native mod picked after a stock install drew the Stock look it has no data for, and the reverse (#2213, cache and state reset on a mount change) |
