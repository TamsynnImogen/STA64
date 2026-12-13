# PR #1929: Stock Armada I in-game pause menu and Options layouts

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| In-game pause menu & confirm modal (`UiProfile::Armada1`) | Sta1Classic | Rendered the generic kit modal and buttons over the running match | Renders the mounted 4:3 utility backdrop with the title in its top header bar, bevelled three-state buttons, and the 359:132 two-button confirm modal with flanking Yes/No buttons (executable, static) | Matches stock Armada I's dialog art and proportions |
| Options hub & subpages (`UiProfile::Armada1`) | Sta1Classic | Rendered the kit options column over the 3D menu scene | Renders the mounted 4:3 utility backdrop with centred header title, bevelled three-state buttons, and subpage controls inside the dark interior frame (executable, static) | Matches stock Armada I's utility screen framing |
