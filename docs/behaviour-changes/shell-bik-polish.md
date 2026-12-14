# PR #1932: Shell Bink hover polish (no black flash + feathered Armada I inset edges)

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `MovieTarget::Panel` initial buffer (`media/mod.rs`) | Sta1Classic, Sta2Classic | Overwrote the panel image with opaque black (`[0, 0, 0, 255]`) while buffering frame 0, causing a brief black flash when hovering animated shell buttons | Initialises `MovieTarget::Panel` with transparent `[0, 0, 0, 0]` until frame 0 arrives so the idle art stays visible until animation starts | Eliminates the hover black flash on both Armada I and Armada II |
| Armada I inset Bink edge feathering (`shell_art.rs`, `media/mod.rs`) | Sta1Classic | Rendered Armada I's inset Main Menu and Single Player Bink clips with hard rectangular edges over the 640x480 backdrop | Smoothstep-feathers the outer 16px alpha along interior edges of Armada I's idle and hover Bink clips, and keeps the top-centre Instant Action button on its dark translucent fill | Softens the hard Bink-vs-BMP colour seam around clickable regions and restores Instant Action label contrast |
