# Declared order of the client's systems (PR #2727)

## Follow-ups

- [ ] The fire arc preview and the range rings are drawn before the HUD takes this frame's copy of the match and before the placement ghost moves (`ui/hud/mod.rs`), so they trail a moving ship or ghost by a frame. Draw them after `ghost::update_ghost`. The order is older than PR #2727, which left it as it was.
