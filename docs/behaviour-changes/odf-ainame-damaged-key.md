# PR #2553: aiName: the Roots damaged-ship key takes only drawn units; a scavenger's tow warns the owner

Evidence grade: read from the executables, static; the view rectangle also read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| damaged-ship key (select-next-ship): a large unit that shows while its origin is behind the camera | Fo4 | never taken | taken when the origin's mirrored projection falls in the view | the routine divides the projection with no depth test |
| the same key: a unit whose origin is on screen but that is not drawn (its root switched off) | Fo4 | taken | passed over | the routine takes only objects the renderer drew in the frame; an own cloaked one is drawn |
| unowned scavenger taking a derelict in tow | Sta2Classic, Fo3, FleetOps4, Fo4 | silent | the computer's scavenger line is said once to the derelict's owner | the salvage controller says it as it orders the way home |
