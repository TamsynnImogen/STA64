# Roots engine systems and replace: follow-ups (part of #2028)

- [ ] A system that is on at zero hit points (a script's `active = true` on a destroyed system, or a script's damage that leaves it on) weighs in the Armada II family's hit roll and its next hit switches it off again with its crew loss; it is also mended by passive repair. STA64 gives it no weight and does not mend it (interim). Read from the executable, static. (#2028)
- [ ] An Armada II `Disable*(false)` call only clears the permanent-disable flag in the original; the system comes back at the next update only when it is whole and no timed disable runs. STA64 switches it on at once. Read from the executable, static. (#2028)
