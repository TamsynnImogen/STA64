# Map objects: nebula damage variance, flux box, quantum singularity search, Roots latinum lifeTimer (#1814, part of #1785)

## Needs your check

- [?] Bench (#1772): in stock Armada II, a craft sitting in a damaging nebula loses hull in small uneven steps, not a steady drain.
- [?] Bench (#1772): a nebula flux fired so that a craft sits near a corner of the `damage_range` square (outside the circle) still hits it, and a craft in two different kinds of nebula takes two hits.
- [?] Bench (#1772): a quantum singularity opens its gate in a random direction from the caster, never within 100 of the map edge.
- [?] Bench (#1772): in Roots, a latinum-class debris field disappears when its `lifeTimer` runs out.

## Follow-ups

- [ ] Quantum singularity mechanism: the original stuffs the ship into a self-partnered team-0 wormhole and it comes out of it; STA64 spawns it neutral beside the gate. The original's spot test is the wormhole class's own placement test, STA64's a body clearance (#1785).
- [ ] Nebula `lifeTimer` above 0 on map-placed nebulae (every profile; dormant in shipped data): the nebula should be removed when it runs out; STA64's map nebulae are regions, not units (#1785).
- [x] Nebula flux: the original counts nebula kinds by its class layers (at most 13); STA64 counts every kind at the cell. Only a map with more than 13 nebula classes differs (dormant). (accepted: Only maps with more than 13 nebula classes differ; dormant)
- [ ] Nebula damage below 0 (dormant in shipped data): in every profile a nebula tick whose damage comes out negative does nothing to the craft (the damage routine ignores amounts not above zero; no healing). Armada II family: the nebula's shield-low voice check runs on any nonzero amount, so a negative tick can still say the low-shield line: let a negative tick trigger that check in Sta2Classic, Fo3, FleetOps4, Fo4. Armada I's nebula damage has no voice check. (build-ready: A2, FO 3.x, FO 4, Roots: as stated (executable, static). A1: amount drawn only when damageValue is non-zero, craft damage routine returns for amounts not above zero, no voice call in the nebula damage routine (executable, static))
