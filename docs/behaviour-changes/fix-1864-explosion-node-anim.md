# PR #1872: [#1864] Explosion sprite nodes play their node animation

Evidence grade: read from the executable, static; data read from the installs.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Sprite-node animation of a fireball model | Fo3, FleetOps4, Fo4 (visible); Sta2Classic (no visible change expected: node animations end with their flipbooks); Sta1Classic (same path; changes only where nodes carry an animation) | Sprites without a flipbook stayed at their fixed node colour for the fireball's whole length; node colour and draw animations were not played | The node animation plays once from the explosion's creation and holds its last key: the colour multiplies the node colour, black draws nothing, a draw value of false hides the node. Glow sprites fade in and out and are gone before the fireball ends | The original's sprite nodes play their node animation once (rule read from the executable) |
