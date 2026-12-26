---
"sta64": minor
---

Ships and stations that lose their whole crew now go dark: everything under the model's `lights` node is hidden until they are crewed again. The fires and vents under a model's `crew` node appear one by one as crew is lost, measured against the race's `crewYellowStatus`. Before, Armada II, Fleet Operations and Roots never showed them, and Armada I showed all of them at half hull.
