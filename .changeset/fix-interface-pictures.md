---
"sta64": patch
---

Armada I: HUD pictures under the `interface` sprite material are cut out as in the original (pixels from half alpha up at full colour, the rest not drawn, hard rims) instead of blended. The objectives panel, the bridge scene and the marks over units (selection mark, bars, rank and system icons) now take a picture from the race's `interfaceSprites` table before the common one, and the panel and the bridge follow the sprite material as buttons do. A race cursor `<cursor>_<race>` is used only in Fleet Operations, Roots and STA64's own content, no longer in Armada I and II.
