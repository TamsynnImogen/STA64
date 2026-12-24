---
"sta64": patch
---

A plain cloak no longer makes you wait: a ship can decloak the moment its cloak is full, and cloak again the moment it is visible. A button press while the cloak is still changing is remembered and acts when the change is done. The Fleet Operations cloak (`cloakingdeviceimp`) waits its `shotDelay` only after a decloak, and in Fleet Operations 4 and Roots its button shows that wait. In Armada II, ships covered by a cloak enhancer now fire all their ordinary weapons from the cloak.
