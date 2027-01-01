# Armada I: the node a weapon fires from, and yards without the named node

## Needs your check

- [?] Armada I bench: a ship with a bow and a stern node fires ahead from the bow and astern from the stern, and reaches farther than its `range` from its centre.
- [?] Armada I bench: a ship whose only node is at the far end stays silent at the edge of its range while it keeps its target.
- [?] Armada I bench: an area weapon and a toggle weapon without a usable node still sound, cost energy and reload.
- [?] Armada I bench: where exactly a ship rests while it is repaired. STA64 puts it `dockingBuffer` behind the repair node (or behind the point 1.5 radii ahead of a yard without the node); the reading of the executable leaves the resting place open.

## Follow-ups

- [ ] Armada I measures the distance ahead of a yard without the node by the model's bounding sphere; STA64 uses the yard's class radius (repair) and the horizontal bounding circle (build). Compare the three on the bench.
- [ ] The computer player of Armada I may keep a ship at a target none of its nodes reaches, as the original does; look at long ships with one node in a played match.
- [ ] Armada I takes an ordinary weapon's energy cost at each attempt that finds no usable node (read from the executable, static); STA64 takes none. The same difference is accepted for special weapons of the Armada II family (`docs/DIFFERENCES.md`), not yet for Armada I: accept it or follow the original.
