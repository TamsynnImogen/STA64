# Faults between the packages of the third backlog batch (PR #0)

## Needs your check

- [?] [A2 FO Roots] Leave a ship with boarding parties idle at high autonomy beside an enemy with its shields down and little crew, out of its guns' reach: it boards and takes the ship, and does not turn away after about a minute.
- [?] [A2 FO Roots] Give a computer player a mod whose dearest ship costs more than the store maximum: it builds the rest of its list and its fleet, and does not sit on its money.
- [?] [A2 FO Roots] Network game with three players: force two desyncs that the host does not repair; after each one the other guests are told that the repair takes long and their game ends by itself.

## Follow-ups

- [ ] None of the changes of this PR was compiled or run when it was written (no build was allowed then): run the tests it names before relying on a line here.
- [ ] The empty-snapshot fixture's count of next-tick lists and the test of the record of builds and trade visits that are over belong to the packages that added those records (the watch's answers; the script yards): move them there if those land on `main` apart from the batch.
- [ ] Check on the original: damaged life support that a crew-disabling nebula switched off stays off while a script forbids repair, so the crew drains and the ship ends derelict; a yard still mends it. Both rules are read from the executables, static; their meeting is not.
- [ ] A yard inside a disabling nebula never mends the systems that nebula times, yet the ship still counts as in need of repair and keeps the berth until ordered away. Decide whether it leaves once the rest is done.
- [ ] Not read: whether the originals scale hull loss by a special weapon's drain and by a script's damage call with the campaign level; STA64 scales neither.
- [ ] A system flagged as permanently disabled that is online and undamaged comes back after a nebula's timer (`nebula.rs`); by the rule the flag follows it would not.
- [ ] The transport attack asks no sight of its target: a cloaked enemy with shields down in transporter range can be boarded (`combat/boarding.rs`, `can_board`). Not read what the originals do.
- [ ] A computer player's seat without income whose stock is below the held-back price of a first freighter it could pay one day still waits (`sta_ai` `skirmish/mod.rs`); a price above the store maximum is passed over now.
- [ ] A script that pops or clears a computer player's yard queue leaves the planner counting those jobs as under way (`sta_ai` `skirmish/mod.rs`, `queued`); so on `main`.
- [ ] The test of a second desync's report (`sta64` `game/net_match_tests.rs`) injects the same fault twice into one guest; if the second is not taken as a new desync there, the test's set-up needs another fault, not the rule.
- [x] The full digest that lockstep compares (`Sim::digest`) held neither the watch's own picks and answers nor the repair trips given up; only the combat section digest did. (done: it hashes all that the sections hash; the digest tests fail when a section moves without it)
- [ ] View shapes changed without a view-log revision of their own: the producer rows, the planets' last races, the damage a script reads, the crew-free cost rule and the drones' status. The combined branch's one revision covers them; each needs its own if the packages land on `main` apart.
- [ ] Lights of shots without a stock drawing follow "shooter hidden at the fire, or ground in sight" (`fx/special_lights.rs`), the shots themselves the per-game sight rule (`StockShots::shot_in_sight`): a light can shine for a shot that is not drawn and the other way round. Only hulls that are drawn are lit, so nothing was seen to leak.
- [x] The golden bytes of the protocol test (`sta_net/src/proto.rs`) are still those of protocol 123: set them once from the first test run. (done: the value of protocol 125)
- [ ] `Sim::digest` and the section digests each walk the state by their own list (`lib.rs`, `digest.rs`). Let both walk one shared list, so that a part added to one cannot be missed in the other; today only the tests that go through `effect` in `digest.rs` catch it, and only for the states they change (no case yet for a recycling, a recrewing, a gate's link or transit and a moved nebula).
