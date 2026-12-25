# An attack that has lost its target (combat/attack-goes-on-without-its-target)

- [?] Armada II family: a craft with a queued move flies on when its attack target is gone, even with another enemy in reach (STA64's choice, `Sim::attack_goes_on`). Whether the engine fights on first is not measured.
- [ ] Armada II family: a station whose attack target is gone shoots on as its alert level allows, but a mission script that asks for its command no longer reads an attack while another enemy is in reach (`Sim::attack_goes_on`, craft only).
- [?] Armada I: whether an attack goes over to another enemy when its target dies was not compared.
