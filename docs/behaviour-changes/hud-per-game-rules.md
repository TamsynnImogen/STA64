# PR #1788: HUD name colours, status tiers and tooltip delays follow each game

Evidence grade for every row: read from the executable and the hook DLLs, static (Armada I, stock
Armada II, the Fleet Operations 3.x and 4 engines with their hooks, the Roots engine with its hook).
Not measured on the bench (#1772 lists the checks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| selected name colour (single and builder panel) | Sta2Classic | `nameTextColor`, else `infoTextColor` | `infoTextColor` | stock Armada II has no reader of `nameTextColor` |
| selected name colour | Fo4 | `nameTextColor`, else `infoTextColor` | `shipNameColor`, else `infoTextColor` | the Roots hook reads `shipNameColor` in that place and never `nameTextColor` |
| selected class colour | Sta2Classic | `classTextColor`, else `infoTextColor` | `infoTextColor` | only the Fleet Operations hooks read `classTextColor` |
| info-bar name colour (unit under the pointer) | all | `shipNameColor`, else the theme's text colour | `infoTextColor`, else the theme's text colour | every engine draws that name in `infoTextColor` |
| readout tier colours (`systemIconHealthyColor`, `systemIconLowColor`, `systemIconCriticalColor`) | Fo4 | fixed tiers at a half and a quarter; zero took `systemIconDestroyedColor` or the palette | tiers on the owner race's `crewYellowStatus` / `crewRedStatus`; zero is critical unless the layout states `systemIconDestroyedColor`; negative is grey | the Roots engine picks these colours on the race's thresholds |
| tooltip delays | Sta1Classic, Fo3, FleetOps4, Fo4 under a stock look; Sta2Classic under the Armada II look without the stock font | STA64's own delays | `tooltipDelay` / `verboseTooltipDelay` of the component ODF, else the engine's default (Armada I's verbose default is shorter) | every engine reads the component ODF |
| `verbose` in unit and weapon ODFs | all | used when `verboseTooltip` was absent | not read | the unit and weapon readers read `verboseTooltip` only |
| `verboseTooltip` in command ODFs | all | used when `verbose` was absent | not read | the command reader reads `verbose` only |
| `weapon<n>IconPos` | Sta2Classic, Native | weapon pictures placed on the selected panel | none | only the Fleet Operations hooks (Roots included) read it |
| `captainNameColor` | all | coloured the captain row, the construction rig's job text included | colours an A2FOExtensions captain name only; the job text takes the row's own keys, then `infoTextColor` | no engine or hook reads it; A2FOExtensions colours its captain name with it |
