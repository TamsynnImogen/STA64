# PR #2029: Keep Fleet Operations module choices selectable when individual rectangles are missing

Evidence grade: static for independent module slot rectangles (#1961). Tested with synthetic STA64 content. Fallback grid placement uses STA64 controls and does not claim measured original pixels.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Module button rectangles | FO3, Evolution and Roots stock HUD | Mixed layouts could hide unpositioned choices or lose the authored layout | Place valid slots independently and page only the remaining choices in the grid, keeping each slot's mask, tip and lock state | An invalid or absent rectangle must not hide a build choice |
| Generic module picker | Profiles with module catalogues | Grouped grid | Retain the grouped grid for every slot | Preserve the generic controls |
