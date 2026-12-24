# Skirmish AI and unseen wormhole arrivals (#2221, PR #2239)

## Follow-ups
- [ ] #2221: measure on the stock Armada II and Roots benches whether an attacker whose target leaves its team's sight (through a wormhole, or by cloaking) flies on towards the target's current position or stops at the last seen one. STA64 re-steers it to the current position each time it reaches its last steered point (`steer_attackers`), which its own comment there does not describe.
- [ ] #2221: Record whether the originals' computer player uses fog when single units pick and chase targets (strategic map: no visibility test, known); correct the comment in `crates/sta_ai/src/skirmish/wormhole_perception_tests.rs`.
