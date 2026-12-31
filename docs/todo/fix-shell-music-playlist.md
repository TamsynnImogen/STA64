# Menu music: every race's tracks after the shell track (#2627)

## Follow-ups

- [ ] The originals fade the menu music out when a match loads; STA64 cuts it. Measure the length first.
- [ ] Each music track is decoded in one go on the main thread when it starts, which can drop frames in the menu and in a match. Decode it in the background.
