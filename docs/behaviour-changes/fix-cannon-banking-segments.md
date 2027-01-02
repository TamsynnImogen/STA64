# PR #3055: cannons bank shots and empty volleys can be seen

Evidence grade: read from the executables and hooks, static. Only content that
sets the keys changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `saveFire` on a regular `cannon` | all | no effect | saves shots while its last target exists, in reach or not; any two shots at least `minimumShotInterval` apart, also under a shorter `shotDelay` | the cannon class keeps a second timer |
| depth of the bank (`maxShots`) | Armada II, FO, Roots | no effect | that many times the whole seconds of `shotDelay`, the team's upgrade included | the executables cut the delay there |
| depth of the bank (`maxShots`) | Armada I, Native | no effect | that many times the plain `shotDelay` | Armada I does not cut it; Native follows it |
| `forceAudioVisual` on a regular `cannonimp` | FO, Roots | no effect | a volley that finds nobody plays the fire sound and owner animation, on every update unless `alwaysDeductValues` makes it reload | the hooks' cannon class does so |
