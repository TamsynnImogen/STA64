# Faults between the packages of the second backlog batch (PR #0)

## Needs your check

- [?] [A2 FO Roots] Shoot a rig that is welding a station: the part of the station that stood flies apart; cancel the build instead: it runs back without pieces.
- [?] [A2 FO Roots] Select ships and a yard that builds, press Stop: one voice line, the ships stop, the yard drops its build.
- [?] [A2 FO Roots] A computer player's colony ship that has settled a planet goes to a yard for crew and settles the next one afterwards.

## Follow-ups

- [ ] None of the changes of this PR was compiled or run when it was written (no build was allowed then): run the tests it names before relying on a line here.
- [ ] A computer player's colony ship short of crew stands still when no yard takes it (`sta_ai` `skirmish/a2_support.rs`, `idle_colony_ships`); nothing gives it crew back.
- [ ] A second cause of refused colonise orders of a computer player was suspected beside the missing crew and not found by reading (`fix-ai-bases-and-colonies.md`).
- [ ] The Mine cursor is still offered on a refinery that is being recycled: `offers_drop_off` follows the engine's own offer test and the view carries no row for a station's recycling. Not read: what the originals offer there.
- [ ] A craft that retreats to a spot at its base (no yard) is moved by a scripted warp move; whether it leaves its group was not read (`repair/retreat.rs`, `retreat_to_spot`).
- [ ] A trade route order and a special's follow-up order that end a yard trip or a recycling have no test of their own (`economy/trade.rs`, `orders/flow.rs`); the held special, the repair and the decommission orders have.
- [ ] A craft replaced through a weapon or a script loses the gate it was going to and the ship it followed; only a class swap and a promotion carry them (`replacement.rs`).
- [ ] A rig that is promoted or replaced by a script while it welds deletes its site without a refund (suspected by reading, not run).
- [ ] The stuck-order watch's tables of given-up targets and own picks, and the yards a computer's ship did not reach, are saved but not in the digest; the reason is written beside them. A second reader should say whether a peer could differ in them without differing in a digested order first.
- [ ] [A1] Not read: what a building site shows when its builder dies; it goes at once.
