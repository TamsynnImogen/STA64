# Explosions and shockwaves per game (#2249)

- [ ] `createObject`: the object of a weapon impact explosion (built on the hit, and kept on the struck unit's root, hit node or offset while the explosion lasts) and of an artillery explosion is not built yet (Fleet Operations hooks, read from the hooks, static) (#1989).
- [x] A ring spawned by an explosion never raises the struck craft's under-attack response in the original (only artillery rings carry a shooter and team); STA64's blast hits still name the blast's source to the alert, retaliation and engagement steps (read from the executable, static) (#1728).
