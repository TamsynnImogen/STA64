# aiName: Roots idle routines, repair gates and the computer red-alert pursuit (PR #2521)

## Follow-ups

- [ ] The repair order's flag: STA64 treats every `Order::Repair` as a player's flagged order (it closes in at medium autonomy under Roots); the flag of the computer player's and of a mission script's repair orders in the original is not read, nor the player palette's (inferred set).
- [x] Roots: the colony ship leaves its AI fleet when it starts to colonize, and the craft's busy test for the computer player changed; both AI-side, not built. (done in odf/ainame-roots-colony: a colony ship leaves the computer player's fleet on a colonize order under Roots, `crates/sta_ai/src/skirmish/fleets.rs`; the busy test is no AI rule: it only gates which commands a craft may take, and the colony ship's is unchanged; read from the executable, static)
- [ ] Review nit (#2521): a Roots repair ship lowered from high to medium autonomy while closing in on an unflagged target keeps its last approach point as its movement target (`step_beams` neither sets nor clears it); whether the original's ship goes on to that point is not read. (The `hold` names in `repair/service.rs` are now `unflagged`.)
