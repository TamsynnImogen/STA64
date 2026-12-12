# PR #0: [#1864] Explosion sprite nodes play their node animation

| Before | After | Profiles |
|---|---|---|
| A fireball's sprite nodes without a flipbook stayed at their fixed node colour for the fireball's whole length; node colour and draw animations were not played. | A sprite node plays its node animation once from the explosion's creation and holds the last key: the colour multiplies the node colour, black draws nothing, a draw value of false hides the node. Glow sprites fade in and out and are gone before the fireball ends. | Fo3, FleetOps4, Fo4: visible. Sta2Classic: no visible change expected (node animations end with their flipbooks). Sta1Classic: same code path, unchanged where nodes carry no animation. |
