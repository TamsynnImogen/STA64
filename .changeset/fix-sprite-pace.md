---
"sta64": minor
---

Animated lights and sprites play at the pace of the original games. Armada I: blinking lights on ships and stations stop in a pause and follow the game speed. In all original games the `spriteDuration` of a weapon in the match now sets the length of the last `@anim` of its sprite, so every other light, particle or shot that names the same `@animation` changes its pace too, and a weapon without the key sets the engine's own length.
