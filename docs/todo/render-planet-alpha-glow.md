# Render: optional planet ground glow from the texture's alpha channel (STA64_groundAlphaGlow)

## Needs your check

- [?] Planet ground alpha glow: look at a real modded planet with city lights painted into the alpha channel of both ground halves (Stock and Refit, day and night side, with clouds and a colony), and check the lights read as intended and that a half without alpha stays dark.

## Follow-ups

- [ ] Ground textures in PNG or KTX2 cannot be checked for alpha on the CPU and do not glow (warning logged); decide whether to read their alpha too.
- [ ] Frames from a real modded planet's alpha channel (clouds and a colony on top) were not made with installed content; covered by the `[?]` line above.
