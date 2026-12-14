# PR #1974: Special-weapon toggle, turn-to-fire and tip keys follow each game

Evidence grade for every row: read from the executables and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `toggle` on point defence | all | a second order always switched point defence off | it switches it off only when the weapon's `toggle` is set (off unless the ODF chain sets it); otherwise point defence stays on until its special energy runs out | every engine's special-order handler switches an active weapon off only for a toggle weapon; the Roots base game's point defence sets `toggle = 0` |
| `turnToFire = 0` | Fo3, FleetOps4, Fo4 | not read: a craft standing in range turned to face its target | the craft keeps its heading while it stands and shoots | the hooks skip the stand-and-shoot turn for such a craft; shipped data sets it on yards, constructors and freighters, which STA64 does not turn anyway |
| `tip#Sprite` without `tip#` | Fo3, FleetOps4, Fo4 | the tip was a gap: no sprite | the sprite shows, with no text | the hook looks up the text and the sprite apart |
