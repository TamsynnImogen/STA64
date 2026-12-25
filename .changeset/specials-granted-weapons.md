---
"sta64": minor
---

Fleet Operations and Roots: a `regeneration` weapon without `special` that a ship is given by `extraWeapon` now heals it. A weapon class the ship already has is not given again, also not when a replacement built with that class takes over given weapons (`transferExtraWeapons`), and a given weapon waits its first `shotDelay` before it fires, except a special with a button, which is ready at once.
