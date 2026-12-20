# Explosions and shockwaves per game (#0000)

- [ ] `createObject`: the object of a weapon impact explosion (built on the hit, and kept on the struck unit's root, hit node or offset while the explosion lasts) and of an artillery explosion is not built yet (Fleet Operations hooks, read from the hooks, static) (#1989).
- [ ] Ring kills credited to the craft's last attacker are not modelled: a self-destruct or latinum explosion with `blameTheShooter` and without `blameTheExploder`, or one that is itself a shockwave, names no killer in STA64. Also the original falls back to the victim's last attacker for a kill with no source (debrief record; Fleet Operations experience) (read from the executables and hooks, static) (#1728).
- [ ] A ring spawned by an explosion never raises the struck craft's under-attack response in the original (only artillery rings carry a shooter and team); STA64's blast hits still name the blast's source to the alert, retaliation and engagement steps (read from the executable, static) (#1728).
- [ ] Render: a `selfDestruct` that names a shockwave ODF directly is drawn as a plain fireball without its ring (#1728).
- [ ] Roots `detectCloak` waits for the probe torpedo class (its own PR: probe flight, scanner and expiry, then the Roots cloak reveal) (#1739).
- [ ] Mine array `destructRadius` absent: the engine's mine class takes its parent's acceleration value as the default, not the base class's radius (read from the executable, static) (#2004).
- [?] Bench (#1772): a rumble explosion whose `createObject` names no ODF (or `null`) in a Fleet Operations game: the hook has no guard, expect a crash; STA64 warns and builds nothing.
