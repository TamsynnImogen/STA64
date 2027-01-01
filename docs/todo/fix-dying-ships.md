# How ships die

- [ ] The damaging ring of a self-destruct, a latinum load and a mine array starts at once: its explosion's `shockwaveDelay` and `shockwaveMinimum` are used for the drawn ring only (Armada II family; the original starts one ring, after the delay and above the minimum; read from the executable, static).
- [ ] Armada I: whether a kill without a source falls to the victim's last attacker, whether a death `fireball`'s shockwave hurts, whether a dying ship burns or tumbles, and whether its construction bees play their model's animation (not read; STA64 keeps no credit, no damage, no burning, moving bees).
- [ ] A freighter with latinum aboard that is destroyed while it is recycled, where the class has no dying phase: STA64 starts its `fireball` ring (`spawn.rs`, `Removal::Decommissioned`); whether the original lets the load explode then is not read (Armada II family).
