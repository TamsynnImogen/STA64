---
"sta64": minor
---

Armada II, Fleet Operations and Roots: a reflector or point defence can be switched on while the ship is still cloaking, and from a full cloak when the weapon sets `cloakEnable` (a reflector also inside a cloak enhancer's range). Cloaking switches a running reflector off, unless a Fleet Operations cloak leaves the weapons on. Switching point defence on needs its full `specialEnergyCost`, a computer ship no longer picks another special while one of the two is running, and it switches point defence on while its cloak runs only when the weapon sets `cloakEnable`.
