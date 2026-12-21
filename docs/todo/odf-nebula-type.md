# Follow-ups from `nebulaType` 6 placement block and 4/5 documentation

- [ ] `nebulaType` 4 (Armada II family): AI scout flee under attack (the scouting routine is the only reachable caller; the idle-craft flee branch is unreachable dead code) and strategic threat-map comparison belong to AI scouting and the strategic planner, not yet modelled in STA64.
- [ ] `nebulaType` 6 (Armada II family): trace/measure the real nebula object bounding-sphere radius and shape tested by the placement object layer; STA64 currently uses the region's `effectRadius` bounding square as an interim stand-in.
