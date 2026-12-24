# Attacks on a target that loses its crew (combat/derelict-ends-attack)

- [ ] Armada II family: an attack ordered on a unit that already was a derelict outlasts a second loss of its crew in the engine (read from the executable, static); here it ends then on a human's seat (`combat/targeting.rs`, `end_attacks_on_lost_crews`).
- [?] Roots: the attack a computer's ship had picked itself ended when its derelict target was crewed again, and was not taken up again for a while (measured, not explained; an ordered one went on). STA64 goes on shooting in both cases.
- [ ] Armada II family: a human's attack whose target loses its crew goes over to another living enemy in reach in the engine (read from the executable, static); here it ends, as measured with no other enemy near.
- [ ] When the AI takes over the seat of a player who left, it must set the seat's AI-team flag, so that the rules for a computer's units apply to it (`ai_team.rs`, `a2_computer_seat`).
