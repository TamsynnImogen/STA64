# PR #3055: cannons bank shots and empty volleys can be seen

Evidence grade: read from the executables and hooks, static. Only content that
sets the keys changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `saveFire` on a `cannon` | all | no effect | saves shots while it holds a target; any two shots at least `minimumShotInterval` apart, also under a shorter `shotDelay` | the cannon class keeps a second timer |
| `forceAudioVisual` on a `cannonimp` | FO, Roots | no effect | a volley that finds nobody plays the fire sound and owner animation | the hooks' cannon class does so |
