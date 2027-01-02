# PR #3047: Roots' larger fonts are read and have their real size

Evidence grade: measured on the bench (Roots at 3440x1440, 1920x1080 and 1280x960), except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A font whose picture is larger than its `@referenceWidth` / `@referenceHeight` | FleetOps4, Fo4; Sta2Classic and Fo3 where a mod brings such a font | The font was skipped as damaged, because its letters were looked for in the wrong place on the picture. The HUD, tooltips, chat and the briefing then took the largest font left, about half the original's size, in large windows; the briefing's headings in every window. | The font is used: each letter is drawn at its numbers times picture over reference, and taken from the picture as the engine takes it, which counts the picture as the corner of one with power-of-two sides. | So measured in Roots. Fo3, FleetOps4 and Sta2Classic have the same text routine (read from the executable, static) and were not seen with such a font. |
| Letter widths with a fraction in an Armada II font file | all but Sta1Classic | Counted as written. | The fraction is dropped. | A space in Roots' fonts is written with one and is narrower on screen. |
| Where the boxes and texts of the objectives start in the mission's objectives window | Sta2Classic, Fo3, FleetOps4, Fo4, on a layout file that is not 1600 wide | Their fixed offsets counted in the layout file's units. On a wide one the boxes stood left of the window's edge. | The offsets count on a canvas 1600 wide. | The engine's text space. Seen in Roots on a 4:3 and on a wide layout. |
| Notes after the objectives in the mission's objectives window | Sta2Classic, Fo3, FleetOps4, Fo4 | As far below the last objective as the objectives are from each other. | Half a line further down. | As in Roots; the others have the same window (read from the executable, static). |

Unchanged, because Roots looks the same: the boxes of the objectives stand right at the left edge of the window's
picture, and the headings close to it. Roots' text also keeps its size in pixels in every window wider than the one its
largest font is made for. Texts outside the stock font rule keep their font and size.
