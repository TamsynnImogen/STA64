# Station collision by shield ellipsoid

## Follow-ups

- [x] The craft side of a craft-station contact is its round body; the original uses the craft's own shield ellipsoid along the line between the centres. Between two craft the ellipsoid was tried (#2792) and left ships stuck. (accepted: contact and route planning use the same body, `docs/DIFFERENCES.md`)
- [x] Route planning still plans round the footprint box: block the union of the box and the shield outline in the planner grids and its blocked-leg test (the follow-up planner PR, #2371).
- [x] Roots' `shieldScale` key (meaning not traced) may change the shield ellipsoid there; STA64 ignores it. (traced since, `docs/data/odf/shieldscale.toml`: it scales the ellipsoid of the ordnance hit test, the shield drawing and the placement up buffer, not the craft-station contact; STA64 applies the hit test in `combat/ordnance_motion.rs`)
- [ ] Whether the original's repair queue, like its build queue, is exempt from station collision is not established; STA64 steps the repair entry and exit clear of the outline instead.
