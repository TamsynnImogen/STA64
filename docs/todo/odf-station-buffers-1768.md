# Station placement buffers (#1768)

- [ ] [A2 FO Roots] Station grid cells: the engine quantises the grid layer to `STATION_PLACEMENT_GRID_SIZE` cells; STA64 tests exact rectangles. Exact cell coverage at box edges is a bench question (#1772).
- [ ] [A2 FO Roots] Object layer: the engine tests other objects by position plus bounding-sphere radius; STA64 still tests other stations by their box and other units by STA64's clearance square.
- [x] [A2 FO Roots] Map depth: `downBuffer`/`upBuffer`, the vertical object test and the starbase exceptions apply only on the deepest map-depth option, which STA64 does not have. Implement together with a map-depth option if one is added. (accepted: No map-depth option exists)
- [ ] [A2 FO Roots] `MAP_EDGE_BUFFER`: the executable's value when the header does not set the entry is not read; STA64 uses no margin then.
- [ ] [A1] Placement edge margin and buffers under Armada I are not measured; STA64 keeps its own edge rule there.
- [x] [FO] `beneficialBuild`, `beneficialBuildForce`, `beneficialBuildRadius`, `beneficialBuildInvert`, `footprintAligned`, `createFootprint`, `destroyFootprint`: the hooks' placement and planner keys are not read. (dup of odf-r2-placement-rules.md:15 beneficialBuild keys)
- [ ] [Roots] `southBuffer = 0` on a moving ship selects the stationary death sequence duration; not implemented.
- [ ] [Roots] `downBuffer = 0` makes two hook hit-effect routines read the shields as full; not implemented.
- [?] [Roots] Does a non-ghost caller of the placement test (the AI) get the rotated footprint, and which on-screen direction is the clockwise rotate command against STA64's turns (#1772).
- [ ] [A2 FO Roots] A negative `footprintBuffer` is clamped to 0 for the site's own map-edge and grid tests; whether the engine shrinks the box instead is not read.
- [x] [Roots] `rotated_footprint_adds_the_buffer_on_every_side` covers the rotation module under the other Armada II profiles; a Fo4 case (with its `southBuffer` default) is missing. (accepted: Missing test case only)
- [x] [A1] `MAP_EDGE_BUFFER` enters the content digest under Armada I when its header sets it, although Armada I does not apply it; digest only, no rule change. (accepted: Digest only with no rule change)
