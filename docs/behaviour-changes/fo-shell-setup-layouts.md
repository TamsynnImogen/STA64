# PR #1890: Fleet Operations 4:3 art-aligned Setup, Map Select, Advanced, and Single Player layouts

Evidence grade: read from the executable, static (Fleet Operations hook VCL form resources and shell dialog scaling across FO 3.x, FO 4 and Roots: identical normalized 4:3 coordinates across 800x600 and 1200x900) and measured on the bench (Roots 5.0Z12). Stock Armada II (`Sta2Classic`), Armada I, and the Native profile (`lcars`) are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Game Setup (`Screen::Setup`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Generic arranged 800x600 layout with visible fallback boxes and right-aligned Launch | 4:3 art-aligned layout over the mounted setup backdrop: seat rows, colour palette, top-right map preview & toggles, centre-bottom settings column clear of the left artwork and right box, centred Launch footer, and Fleet Operations setup button art | Matches the Fleet Operations Instant Action layout and backdrop framing |
| Advanced Options (`Screen::Advanced`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Stock Armada II 500x450 arranged modal | 665x485 (normalized 4:3) modal with two inner blue-bordered panes and OK/Cancel/Default footer | Matches the Fleet Operations Advanced Options VCL form proportions |
| Map Select (`Screen::MapSelect`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Stock Armada II 407x288 modal panel | 660x343 (normalized 4:3) modal panel matching the Map Select VCL form | Matches the Fleet Operations Map Select modal proportions |
| Single Player (`Screen::SinglePlayer`) | Fo3, FleetOps4, Fo4 (`UiProfile::FleetOps`) | Arranged footer buttons | Footer Previous Menu (left) and Load Game (right) aligned to the Fleet Operations Single Player backdrop footer | Matches the Fleet Operations Single Player backdrop proportions |
