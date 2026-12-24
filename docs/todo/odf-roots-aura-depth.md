# Roots aura tag skips and below-grid placement

## Follow-ups

- [ ] Build position of a class with `moveBelowCombatArea`: combat floor minus `distanceBelowGrid` (dormant: no shipped class is buildable with the flag).
- [x] The wormhole transit code applies a below-area offset with `unwrap_or(true)`: checked, only Armada I reaches it, where an absent flag sinks wormholes as in the original; the Armada II family never reads it for gates (#2176).
