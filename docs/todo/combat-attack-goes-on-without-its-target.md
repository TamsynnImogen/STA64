# An attack that has lost its target (combat/attack-goes-on-without-its-target)

- [?] Armada II family: a craft with a queued move flies on when its attack target is gone, even with another enemy in reach (STA64's choice, `Sim::attack_goes_on`). Whether the engine fights on first is not measured.
- [ ] Armada II family: a station whose attack target is gone shoots on as its alert level allows, but a mission script that asks for its command no longer reads an attack while another enemy is in reach (`Sim::attack_goes_on`, craft only).
- [?] Armada I: whether an attack goes over to another enemy when its target dies was not compared.
- [?] Armada II family: the attack without a target ends after a minute without getting nearer to its enemy (`watchdog`, STA64's own limit). What the engine does with an enemy in sight that stands behind an obstacle, or that flees as fast as the ship, is not measured. An ordered attack on its own target still has no such end.
- [?] Armada II family: whether a computer's ship told to attack without a target retreats to repair as one on an ordered target does was not measured.
