# PR #1920: Stock Armada II in-mission menu, confirmation modal, and Save/Load art

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| In-mission Escape menu & confirmation modal (`UiProfile::Armada2`) | Sta2Classic | Rendered plain kit panels and buttons without mounted shell artwork | Renders 4:3 art-aligned layouts over the mounted options and two-button dialog backdrops with mounted shell button art and wrapped unclipped prompt text (read from data + arranged) | Matches stock Armada II's in-mission menu and confirmation dialogs |
| Save / Load screens (`UiProfile::Armada2`) | Sta2Classic | Rendered plain kit panels and buttons without mounted shell artwork | Renders 4:3 art-aligned layouts over the mounted load/save and two-button dialog backdrops with mounted footer and dialog button art (read from data + arranged) | Matches stock Armada II's Save and Load screens |
