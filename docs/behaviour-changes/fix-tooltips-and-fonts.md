# PR #2965: Tooltips and fonts follow the installed game

Evidence grade: read from the executables and the Fleet Operations hooks, static, except where a row says STA64's own. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Interface font | Fo3, FleetOps4 | The nearest font of the install in whole multiples. | Roots' rule: a font per window width, one texel a pixel. | The three hooks carry the same font code. |
| Font of the HUD's own labels | Sta1Classic | Any font file of the install, in whole multiples. | Its one font, scaled with the HUD without steps. Titles, tooltips and chat lines keep STA64's sizes. | The engine opens two fonts by name and has no sizes. |
| Letters on a layout file that is not 4:3 | Sta2Classic | Stretched on one axis. | Even. | STA64's own: no original sheet has another shape. |
| Long ship names in the selection panel | Fo3, FleetOps4, Fo4 | Cut at their rectangle. | Run on. | The engine does not cut them. |
| Ship icons of a selected group | Fo4 | No name. | Each carries the ship's name in the small font, up to 16 ships. | The Roots hook adds it. |
| Tooltip box in the Fleet Operations look | Fo3, FleetOps4, Fo4 | STA64's plain box. | Armada II's box, partly transparent, with hotkey letters underlined and the framed mode in its frame. **A unit still shows its plain name.** | The hooks keep Armada II's tooltip code. |
| Help button's tooltip mode | Sta2Classic, Fo3, FleetOps4, Fo4 | At the pointer at every start. | As last chosen (`tooltip_mode` in the settings file). | The original keeps it in the player's profile. |
| `capTooltip`, `capTooltipReached`, `capTooltipOver` | Fo3, Native | Not shown; a full limit said "is full". | The limit's text with the count ends the build item's verbose tooltip, locked or not, and what the class counts for when that is more than one. | The hook's tooltip. |
| Special button of a replacement weapon | FleetOps4, Fo4 | No costs. | A cost line; `required` amounts above zero stand in for the cost. | The hooks' tooltip. |
| `specialEnergyDisplayMode = 2` without the string or the rate | Fo3, FleetOps4, Fo4 | A percentage. | The key as written; without a rate no time. | The hook looks the text up. No time without a rate is STA64's own rule (the hook divides by zero there). |
| Interface text without its closing quote | all but Native | Shown with the stray quote. | Counts as absent, also in the unit name a Roots mission script reads and in the names of missing module requirements. | The engines read text between two quotes. |
| Chat lines, subtitles of mission scripts | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's own size. | The game's default text font. | The engine draws them so. |
| Wrapped centred titles | Sta2Classic, Fo3, FleetOps4, Fo4 | The block was centred, its lines were not. | Each line is centred. | As the original. |
| Loading tip | Fo3, FleetOps4, Fo4 | A fixed size. | The game's default text font for the window's width. | The hooks draw it so. |
