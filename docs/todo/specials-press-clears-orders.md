# A special's button press is an order to every craft that has the weapon

## Follow-ups

- [ ] A special whose weapon sets `overrideCeaseFire`, ordered at a target under a cease-fire: STA64 lets it go on. In the original the attack routine turns every attack-class order into a stop first, so it may never fire (executable, static; whether a hook lifts that for the attack routine is not read).
- [ ] A special that needs several ships (`multiReqClass0`), ordered at a target: the original clears the ordered target and ends the warp here too, and stores no order (executable, static). STA64 leaves the orders of a craft that cannot fire alone.
- [ ] A special that a waiting station fires with `needTarget` on and `switchToAttack` off ends in a stop, which cancels the station's running build. What the original's stop does to it is not read.
- [ ] A computer player's special at a target still gets the `switchToAttack` and `needTarget` follow-up, which the original gives only after a command (executable, static).
