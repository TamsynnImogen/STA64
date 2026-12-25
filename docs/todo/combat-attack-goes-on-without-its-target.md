# An attack that has lost its target (combat/attack-goes-on-without-its-target)

- [?] Armada II family: a craft with a queued move flies on when its attack target is gone, even with another enemy in reach (STA64's choice, `Sim::attack_goes_on`). Whether the engine fights on first is not measured.
- [ ] Armada II family: a station whose attack target is gone shoots on as its alert level allows, but a mission script that asks for its command no longer reads an attack while another enemy is in reach (`Sim::attack_goes_on`, craft only).
- [?] Armada I: whether an attack goes over to another enemy when its target dies was not compared.
- [ ] An ordered attack whose own target cannot be reached, or flees as fast as the ship, goes on for good: the stuck-order watch only clears the way point, and the approach sets it again on the next tick (`watchdog`, `Sim::steer_attackers`). Give it an end too, or a notice to the player. Stock Armada II gives an attack whose target is gone no end before an obstacle (measured); for an ordered target that is not measured.
- [?] Armada II family: how long the engine chases an enemy that flees as fast as the ship closes in, after the attack's own target is gone, is not measured (on the bench the fleeing ship was the faster one and got out of sight). STA64 ends that attack after a minute without getting nearer (`watchdog`).
