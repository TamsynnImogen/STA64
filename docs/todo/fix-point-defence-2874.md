# Point defence lasers (fix/point-defence-2874)
- [?] Armada I: whether its point defence laser waits `shotDelay` after each shot, stops at an empty pool and takes shots aimed at anyone (kept as it was, no evidence recorded; `LaserRules::Armada1`).
- [ ] An ordnance defence without `specialEnergyCost` on a craft whose special energy pool stands at exactly zero switches itself off (`drain_energy`); not compared with the originals.
