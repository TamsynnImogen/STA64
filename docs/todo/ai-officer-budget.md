# Computer players and officers

- [ ] A computer player's view cannot tell an officer limit of 0 with no officers in use from no limit: it would then order a build with an officer cost again and again.
- [ ] Armada II family: a pass of the computer player's build planner stops at the first row it cannot pay; the rows after it wait for the next pass (read from the executable, static). In STA64 each yard and construction ship waits for itself and the others go on. This changes the whole build order: compare computer-only matches before and after.
