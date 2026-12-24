---
"sta64": minor
---

Armada II and Fleet Operations: a special-weapon button now orders every selected ship that has the weapon, also one that is recharging, short of energy, cloaked or has its weapons down, as in the original. So a ship that is not ready now drops what it was doing and flies at the target too: it fires if it is ready on arrival, and if it is still recharging or short of energy the order ends without a shot. With its weapons down it keeps the order until they are back. Without a target, a ship that is not ready does nothing. In Fleet Operations builds `allowBuildQueuePop = 0` now protects the queued ship that sets it, not the whole queue of the yard that sets it.
