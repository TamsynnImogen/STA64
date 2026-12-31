# Where shots start and hit

- [ ] Fleet Operations 3: whether a repulsion field fired by a hook cannon (`cannonimp`) flies to its target, as in Fleet Operations 4 and Roots, is not established; STA64 lets it hit at once there.
- [ ] Armada II family: a repulsion field that meets a station does nothing to it (read from the executable, static); whether it ends there or flies on is not read. STA64 ends it.
- [ ] Craft with shield sectors of their own under the Armada II family: what a nebula takes off the shields comes from the first sector only; the extension takes damage without a direction from the whole charge, so every sector should lose its share (`nebula.rs`; the rule is `an_unplaced_hit_drains_every_sector`).
- [ ] A running beam's search for a planet, the plasma special's location at launch and the chain's first location (`odf-roots-fire-nodes.md`, `odf-hit-location-followups.md`) each need the node or location saved with the beam or shot: build them together, with one new snapshot record.
