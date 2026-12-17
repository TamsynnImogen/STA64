# Replace and promotion weapon-state copy: follow-ups (part of #2028)

- [?] `preserveStatus` matching: whether the Fleet Operations hooks' own weapon classes keep the patched equivalence test (weapon type, `buttonSlot`, ordnance) or the engine's original one (weapon type and ordnance only). STA64 applies the patched test to every class but the ranged object affector. Bench only (#1772). (#2028)
- [ ] A replacement weapon's children are carried as the first live children up to the smaller `concurrentChilds`; the hooks copy fixed child slots, so a free slot below a live child is copied as free. STA64 keeps no slot positions (interim, step rule). (#2028)
