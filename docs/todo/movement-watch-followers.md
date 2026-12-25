# A ship stuck beside its place in a formation goes its own way, then its order ends

## Follow-ups

- [ ] Formation followers: while the leader is on its way, a follower pinned more than 500 from its place flies its own way (ADR 0011 G6), and its order is given again each time the watch ends it, one `OrderAbandoned` each minute. Decide whether it should leave the formation then too.
- [ ] Tell the player when a ship gives up its order: the client shows neither `OrderBlocked` nor `OrderAbandoned`, only the computer player reads the second. A message or a voice line and a mark on the map would do; measure first what the original says, if anything.
- [ ] A short order to the side of a ship at rest (Armada II family): a goal inside the ship's turning circle but beyond `tooCloseToTurn` gives it no turn and no speed, and the watch ends the order after a minute. The rule is the engine's as read (static); measure on the bench what the original does before changing it.
- [ ] Waiting for a moving asteroid field counts as headway without a limit (`avoid.rs`, `watchdog.excuse`). Count the waiting per order; after a limit take the best way past, or let the watch run.
- [ ] Two solids that touch or nearly touch: pushes run one after the other, once per tick, and fields push again after the rest (`Sim::separate_units`, `Sim::push_out_of_fields`), so a craft can be put back into the first solid. Repeat the pushes until clear, a few times at most. Steering also takes the first side round a solid without testing it against the next one where the map does not confine ships; take the other side when the first ends in a solid.
- [ ] Two craft in a tight gap: in the Armada II family craft push each other with the full model radius, solids with three quarters of it, so craft side by side press each other at the solids. Using the smaller body beside a solid would leave a rule read from the executable: ask first.
- [ ] The way out of a yard is a straight line that ignores every other solid, and placement does not keep it free. End the guided way out before the first other solid, and pick a free side.
- [ ] Armada I static asteroid fields are planned as a square of a set width, whatever the field's size, while contact is the field's radius plus the craft's body. Block at least radius, body and margin.
