# Point defence lasers (fix/point-defence-2874)
- [x] `[FO3]` A point defence laser without `special` has no switch and waits `shotDelay` after each shot, because the profile runs without `pd_energy`; the original runs it as any other laser (read from the hooks, static). Belongs with the Fo3 line in `sweep-1-weapon-targets.md`. (done: fix/fo3-ordnance-defence)
- [ ] An ordnance defence without `specialEnergyCost` on a craft whose special energy pool stands at exactly zero switches itself off (`drain_energy`); not compared with the originals.
