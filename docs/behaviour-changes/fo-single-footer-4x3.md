# PR #1908: Keep Fleet Operations Single Player footer and Select Mission modal at 4:3 aspect ratio

Evidence grade: verified visually on 16:9 and 21:9 widescreen windows against the 4:3 Single Player and 345:668 Select Mission artwork. Stock Armada II (`Sta2Classic`), Armada I, and the Native profile (`lcars`) are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Single Player footer (`Slot::SpBack`, `Slot::SpLoad`, `Slot::SpLog`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Placed relative to the wide `stock_box`, so on 16:9/21:9 `Previous Menu` and `Load Game` sat outside the 4:3 backdrop frame | Placed relative to the 4:3 `picture_rect(b)` matching the campaign cards and backdrop | Keeps `Previous Menu` and `Load Game` aligned inside the 4:3 Single Player frame at every aspect ratio |
| Select Mission modal (`campaign.rs`, `campaign/layout.rs`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Laid out in the 16:9 `stock_box` with a wide `376x552` panel, stretching the 345:668 modal artwork horizontally | Laid out in the 4:3 `art_box(ctx.b)` with a `268.6x520` panel matching the modal's native 345:668 aspect ratio | Eliminates horizontal stretching of the Select Mission modal and its baked title at every aspect ratio |
