# Attacks on a target that loses its crew (combat/derelict-ends-attack)

- [x] Armada II family: an attack whose target loses its crew (a human's) or dies (anyone's) goes over to another living enemy in reach in the engine (read from the executable, static); here it ends (`combat/targeting.rs`, `end_attacks_on_lost_crews`; `combat/weapons.rs`, the attacks on dying targets). Measured only with no other enemy near. One change for both, with a bench run that has a second enemy near. Done: `Sim::lose_targets`.
- [ ] When the AI takes over the seat of a player who left, it must set the seat's AI-team flag, so that the rules for a computer's units apply to it (`ai_team.rs`, `a2_computer_seat`).
