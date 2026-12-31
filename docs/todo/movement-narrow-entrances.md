# Pathfinding: a narrow entrance is found when it is the only way

## Follow-ups

- [ ] An aim point none of whose straight legs keeps the exact clearance is still flown to (`plan` in `nav/mod.rs`, the last fallback): steering has to get the ship round the corner. Aim at the next cell of the path instead, and measure what that does to routes.
- [ ] A move whose goal cannot be reached ends at the nearest point without a message (`Plan::Stop` in `nav/mod.rs`). Raise `OrderBlocked` there, as the stuck-order watch does, after checking what the computer player and mission scripts make of it.
