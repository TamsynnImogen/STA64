# The computer player's point defence (combat/registered-hits)

- [x] The computer player's point defence: the original switches it on only with more than two allies near, besides a registered enemy hit, and never off again itself, only empty energy does (Armada II family: read from the executable, static). STA64 does not ask for allies and switches it off after three quiet seconds, its own rule (`sta_ai/src/skirmish/pd.rs`). (done: combat/computer-point-defence)
