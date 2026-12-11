# PR #1776: FO loading screen follows the Fleet Operations hook

Evidence grade for every row: read from the executable, static (the hook that reads the loading-screen
ODF; its defaults are the same in all three hook builds). The zero colour is read from the file image
(static); how the draw routine treats a negative thickness is not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a mounted loading-screen ODF | Sta1Classic, Sta2Classic, Native | read and drawn under any stock UI look | not read; the screen's own look stays | neither Armada executable reads the file; only the Fleet Operations hook does |
| a key the ODF lacks (bar position, size, tip text, tip sprite) | Fo3, FleetOps4, Fo4 | STA64's own placeholder fractions | the hook's own default for each key | the hook has fixed defaults |
| bar colours absent | Fo3, FleetOps4, Fo4 | the theme's fill colour | the zero colour (black) | the hook's default is the zero colour |
| `loadbarColorEnd` absent | Fo3, FleetOps4, Fo4 | the start colour | the zero colour: the bar fades from the start colour to black | the hook does not fall back to the start colour |
| values beyond the window | Fo3, FleetOps4, Fo4 | every number clamped to 0..1 and the bar kept inside the window | taken as written, a bar may run past the window; only a number that is not finite falls back to the default | the hook has no range checks |
| `loadbarVertical` | Fo3, FleetOps4, Fo4 | filled bottom-up on the plain axes | the hook's swapped axes (position x scales with the window height, position y and the thickness with its width, the length with its height), growing top-down | the hook computes it so |
| `loadbarInvert` | Fo3, FleetOps4, Fo4 | mirrored the fill along the bar only | starts at the far end and also negates the thickness: a horizontal bar extends upward from its y, a vertical one leftward from its x | the hook negates length and thickness |
