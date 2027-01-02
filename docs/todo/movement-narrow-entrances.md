# Pathfinding: a narrow entrance is found when it is the only way

## Follow-ups

- [ ] An aim point none of whose straight legs keeps the exact clearance is still flown to (`plan` in `nav/mod.rs`, the last fallback): steering has to get the ship round the corner. Aim at the next cell of the path instead, and measure what that does to routes.
