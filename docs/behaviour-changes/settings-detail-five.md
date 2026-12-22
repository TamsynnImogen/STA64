# PR #2460: Settings: graphics detail has five steps, one per starfield detail row

Evidence grade: not measured (client setting, no original behaviour involved).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `graphics_detail` setting and options slider | all | Three steps (low, default, high), caption "Low / Default / High"; starfield rows 0, 2, 4 | Five steps (lowest to highest), caption "Lowest / Low / Medium / High / Highest"; step n is starfield detail row n; nebula quality: steps 0-1 low, 2 default, 3-4 high | One step per original detail row |
| `graphics_detail` in `settings.cfg` | all | `version = 1`, values `auto`, 0, 1, 2 | `version = 2`, values `auto`, 0 to 4; a version 1 file (or one without a version line) is migrated 0 to 0, 1 to 2, 2 to 4 on read, so a player's old choice keeps its starfield row and nebula quality; a file written by this build is not readable as `graphics_detail` 3 or 4 by an older build (default kept, warning) | Format follows the new scale |
