# Map objects: nebula damage variance, flux box, quantum singularity search, Roots latinum lifeTimer (#1814, part of #1785)

## Follow-ups

- [x] A quantum singularity's craft appears neutral beside the gate (`stock.rs`); it should be built as `shipID` for no team and come out of the gate's transit, hostile to every other kind, from a gate that is its own partner, placed by the wormhole class's own test. (#1785) (done: fix/singularity-and-commando)
- [x] Nebula `lifeTimer` above 0 on map-placed nebulae (every profile; dormant in shipped data): the nebula should be removed when it runs out; STA64's map nebulae are regions, not units (#1785). (done: odf/roots-nebula)
- [x] Nebula flux: the original counts nebula kinds by its class layers (at most 13); STA64 counts every kind at the cell. Only a map with more than 13 nebula classes differs (dormant). (accepted: Only maps with more than 13 nebula classes differ; dormant)
