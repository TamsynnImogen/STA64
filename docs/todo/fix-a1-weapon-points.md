# Armada I: the node a weapon fires from, and yards without the named node

## Needs your check

- [?] Armada I bench: a ship with a bow and a stern node fires ahead from the bow and astern from the stern, and reaches farther than its `range` from its centre.
- [?] Armada I bench: an attacker that stops where no node of its weapons reaches a large station: does it stand silent, or close in? STA64 closes in (`docs/DIFFERENCES.md`).
- [?] Armada I bench: an area weapon and a toggle weapon without a usable node still sound, cost energy and reload.
- [?] Armada I bench: where exactly a ship rests while it is repaired. STA64 puts it `dockingBuffer` behind the repair node (or behind the point 1.5 radii ahead of a yard without the node); the reading of the executable leaves the resting place open.

## Follow-ups

- [ ] Armada I measures the distance ahead of a yard without the node by the model's bounding sphere; STA64 uses the yard's class radius (repair) and the horizontal bounding circle (build). Compare the three on the bench.
- [ ] Armada I: an attacker stops closing in as soon as a node of any of its weapons reaches the target; another ordinary weapon of the same ship may stay silent there.
