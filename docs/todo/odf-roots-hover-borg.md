# PR #2275: ODF: hover and Borg flight control per game

- [ ] Borg righting error per axis (interim, STA64's own): STA64 takes the yaw, pitch and bank errors separately; the engine takes them from the rotation between the attitude the craft has and the one it wants. The two differ only while a craft is tilted and turning at once. Nothing in STA64 tilts a Borg craft yet; fold into #2272, where the colonize tilt makes it reachable.
- [ ] Borg craft that cannot spin (`maxRotationSpeed = 0`): the original's law then decays the spin rate, while STA64 sets it to zero at once, for the yaw as for pitch and bank. Not observable today (no such craft is ever turning or tilted). Match the decay when #2272 makes it reachable.
- [ ] Before #2272: check whether any stock, Fleet Operations or Roots map places a Borg craft pitched or banked, which would make the righting reachable without the colonize tilt.
