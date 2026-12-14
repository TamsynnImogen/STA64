# PR #1931: Stock Armada I Setup, Advanced, Map Select, and Save/Load layouts

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Instant Action / Setup, Advanced, and Map Select (`UiProfile::Armada1`) | Sta1Classic | Rendered the generic kit panels over the 3D menu scene | Renders the mounted 640x480 setup picture with controls aligned to its roster, preview, settings, and footer slots; renders Advanced as a centred 393:290 modal and Map Select over the 4:3 utility backdrop (executable, static) | Matches stock Armada I's setup and utility screens |
| Save / Load overlays (`UiProfile::Armada1`) | Sta1Classic | Rendered the generic kit modal and buttons | Renders the mounted 4:3 utility backdrop with centred header title, bevelled three-state buttons, and the 359:132 two-button confirm modal for overwrite/delete/leave prompts (executable, static) | Matches stock Armada I's load/save screen and confirm dialogs |
