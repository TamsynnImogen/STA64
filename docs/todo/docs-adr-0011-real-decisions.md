# ADR 0011 cut to its decisions (PR #NNNN)

## Follow-ups

Open points that only the long text of ADR 0011 recorded:

- [ ] Formation move, Armada II family: a follower does not steer for a slot that lies behind it. The rule was read from the executable only in part (static) and STA64 does not have it; read the rest or measure it (TOOL-26), then implement it in `crates/sta_sim/src/group/formation_move.rs`.
- [ ] Roots: the per-class value its formation scale comes from is not identified, and it appears never to dissolve a group (inferred). STA64 uses the Armada II rules for both (interim, `crates/sta_sim/src/group.rs`); measure with TOOL-26.
