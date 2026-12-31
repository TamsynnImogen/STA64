# Computer fleets call their ships off the way to a repair yard; idle stations and special forces

## Needs your check

- [?] Skirmish against a computer player, stock Armada II and Roots: a damaged ship of a fleet that turns for a yard and is called back by the fleet's next order fights on with the fleet. None should fly back and forth between yard and fleet, and none should stand idle for minutes after its fleet's attack is over: it should fly to a yard then.

## Follow-ups

- [ ] [A2 FO Roots] The engines' mark of a repair trip is the craft's special-forces flag, so a marked craft also answers no call for help, takes no idle job and chooses its specials only in an attack, also after an order called it off. STA64's mark (`Repairs::trip_marked`) stops only a second trip and new goals; the rest holds only while the craft is on its way.
- [ ] [A2 FO Roots] An order to a ship of a yard's line that is docking, or within the yard's radius and its own, is refused in the engines; the yard then lets the ship go unrepaired at its next step and the mark ends as it leaves (read from the executable, static). STA64 takes the ship out of the line, gives it the order and keeps the mark.
- [ ] [FO Roots] Not read: whether a ship that warps to its base for want of a yard carries the mark. STA64 gives it none. A fleet's orders reach it on its way since this change, so under a fleet that orders often (a siege, a defend fleet) it can turn between its base and the fleet until it is repaired or lost; watch for it in a Roots skirmish where the computer player has lost its yards. By the reading no goal test keeps such a ship out, while STA64's goals pass over it as long as it flies there (`WorldView::is_retreating`).
- [ ] [A1] Not read: whether Armada I marks a craft on its way to a yard, and whether its waves call one off. STA64 does neither there.
- [ ] No test runs a computer player and the simulation together through a ship being called off, standing after its fleet's end and being sent to a yard; the two halves are tested apart (`fleets_tests.rs`, `repair/trip_mark_tests.rs`).
- [ ] A fleet in which only marked ships are left still gives its orders, as the engines' fleets do, and calls such a ship off its way once more before the seat sends it to a yard: one detour for a damaged ship. Simpler and kinder to the ship: let it leave that fleet while it is still on its way (review finding, low; a further step away from the originals, so not taken without a word from the coordinator).
- [ ] A skirmish seat that keeps no fleets (a map without bounds) still makes its all-out attack, whose order calls a ship off its way to a yard; nothing gives that ship back, so it never leaves for repair again (review finding, low).
- [ ] Not checked: a carrier's fighter that leaves for a yard by itself. Its carrier ends the trip (`fleet_ops4.rs`) without ending the mark; the seat then orders it to a yard on each AI step and the carrier calls it back. Before this change the retreat rule did the same on every tick (review finding, low).
- [ ] A mission's computer side without a skirmish controller, and a marked ship that a script flags special forces, keep the mark as in the engines: nothing gives such a ship back (review note; faithful, listed so a report of a ship that no longer retreats can be placed).
