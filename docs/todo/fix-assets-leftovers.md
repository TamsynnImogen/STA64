# The last rules for models, textures and sprites in all five games (PR #3096)

## Needs your check

- [?] [A2] A ship close to the camera turns see-through (`cfgFADE_OUT_*` in `RTS_CFG.h`, on in the stock files). Zoom in on a large station and compare how soon and how far it fades with the original.
- [?] [A1] The mouse cursor at a large window: in the original it grows with the window; whether its edges are smoothed is the graphics driver's choice and was not seen.

## Follow-ups

- [ ] [A1] A yard with `buildAnimation` shuts its model in the original even when the build it was told to start fails for lack of money, and opens it at the next build's end (read from the executable, static). In STA64 that build waits in the queue and the model stays open (`render/anim/motion.rs`).
- [ ] [FO3 FO4 Roots] The near-camera fade follows Armada II's code; whether a hook changes it was not read. The stock files of these games switch it off (`render/near_fade.rs`).
- [ ] [A1] The transporter's glow without its picture: not followed in Armada I (`render/textures/rules.rs` `plain_transport_glow`).
- [ ] [A1] The box of a tooltip keeps STA64's own frame and colours; its text and its place at the pointer follow the game (`ui/stock_tooltip.rs`).
