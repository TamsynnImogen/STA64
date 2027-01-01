---
"sta64": minor
---

Animated lights and sprites play at the pace of the original games. Armada I: blinking lights on ships and stations stop in a pause and follow the game speed. In all original games a weapon's `spriteDuration` now sets the length of the animation itself, so every other light, explosion or shot that names the same `@animation` changes its pace too, and a weapon without the key sets the engine's own length.
