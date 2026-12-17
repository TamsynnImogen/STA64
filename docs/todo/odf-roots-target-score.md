# Target score and beneficial specials (#2180)

## Follow-ups

- [ ] Commanded special: the engine also refuses the special's target as the regular weapons' target when the path to it is blocked by a planet; STA64 has no such test here.
- [ ] Commanded special: the engine keeps the last commanded special's `beneficial` for later orders' target choice (a flag the regular-weapon branch does not clear); not followed. Bench: after a beneficial special order ends, does a later attack-move pick differ?
- [ ] Fleet Operations hooks: the hooks also clear the commanded special's target when it is not visible to the own team at the moment it is set; STA64 tests visibility every tick instead.
- [ ] `attackPower` best-score floor: the attack-without-target fallback takes the nearest candidate by centre distance; the engine measures surface to surface.
- [ ] `beneficial`, Fleet Operations hooks: a hit by a beneficial weapon plays no under-attack alert on either side (target and shooter); STA64 still plays them (audio, separate package).
- [ ] `beneficial`, stock engine: a beneficial beam on a target without shields up draws no hull impact; STA64 draws it (render).
- [ ] Bench: Fleet Operations, two enemies in range with the same shields and different hull: the automatic pick is the one with less hull.
