# Faults between the packages of the second backlog batch (PR #0)

## Needs your check

- [?] [A2 FO Roots] Shoot a rig that is welding a station: the part of the station that stood flies apart; cancel the build instead: it runs back without pieces.
- [?] [A2 FO Roots] Select ships and a yard that builds, press Stop: one voice line, the ships stop, the yard drops its build.
- [?] [A2 FO Roots] A computer player's colony ship that has settled a planet goes to a yard for crew and settles the next one afterwards.
- [?] [A2 FO Roots] Send a group on a long move, damage one ship, order the whole selection to repair: only the damaged ship turns to the yard, the others fly on in their formation; a move order to all of them afterwards groups them again.
- [?] [A2 FO Roots] Decommission a ship at a yard and, while it comes apart in the dock, the yard itself: the ship still goes. Decommission a yard and ships in one order: the yard goes, the ships stay.

## Follow-ups

- [ ] None of the changes of this PR was compiled or run when it was written (no build was allowed then): run the tests it names before relying on a line here.
- [ ] A computer player's colony ship short of crew waits where it is while no yard takes it: its seat has no crew to give, has no yard, or the class is not repaired at yards (`sta_ai` `skirmish/a2_support.rs`, `idle_colony_ships`). It keeps no planet from the seat's other ships and goes to a yard in the first period one takes it; only a class no yard repairs waits for good. Not built: recycling such a ship (not measured what the originals' computer player does with it).
- [ ] A second cause of refused colonise orders of a computer player was found by reading and fixed: a planet the map gave to a seat that is not in the match counted as free. Two smaller ones are left: a colony ship whose engines are off and a pod ship without crew are still given the order, which the simulation refuses (`colony/mod.rs`, `apply_colonize`: `orderable`, `is_derelict`).
- [ ] The Mine cursor is still offered on a refinery that is being recycled: `offers_drop_off` follows the engine's own offer test and the view carries no row for a station's recycling. Not read: what the originals offer there.
- [ ] A trade route order and a special's follow-up order that end a yard trip or a recycling have no test of their own (`economy/trade.rs`, `orders/flow.rs`); the held special, the repair and the decommission orders have.
- [ ] A craft replaced through a weapon or a script loses the gate it was going to and the ship it followed; only a class swap and a promotion carry them (`replacement.rs`).
- [ ] A rig that is promoted or replaced by a script while it welds loses its site without a refund (read, not run): the site goes with its builder whatever took that, as when the rig dies (`spawn.rs`, read from the executables, static). Not read: whether the originals' replacement runs that clean-up or hands the site to the new craft. A welding rig takes no replacement order, so only a script or a capture gets there.
- [x] The full digest (`Sim::digest`) holds neither the yard lines, recycling and recrewing nor the tables this PR added to the combat section beside them (yards and enemies given up, own picks): only the section digests do. Decide whether the full digest takes them. (done: it takes them, peers compare it each turn)
- [ ] [A1] Not read: what a building site shows when its builder dies; it goes at once.
- [ ] In scene runs before this change, guards that came to a temporary gate after their ward did not go through on one map and flew the long way round. `a_guard_behind_its_ward_follows_it_through_a_transwarp_gate` was written for it by reading; if it fails, the carried order is still lost somewhere after the ward is through (`wormholes.rs`, `join_wormholes` and the escort step).
