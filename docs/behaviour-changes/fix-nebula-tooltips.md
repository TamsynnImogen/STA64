# PR #3045: Nebulae have their tooltip again

Evidence grade: read from the executables and the Fleet Operations hooks, static; key presence read from data. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Pointer resting on a nebula | Sta2Classic, Fo3, FleetOps4, Fo4, Native | No tooltip. | The class's `tooltip` text, else its `unitName`, after `tooltipDelay`; after `verboseTooltipDelay` with the `verboseTooltip` text below. Only within 16 canvas units of the middle or the middle half of the model's box, and only while the nebula is in sight. | The original picks a nebula for its tooltip alone. Native takes the same rule. |
| A nebula made in the match, owned by a player | Sta2Classic, Fo3, FleetOps4, Fo4 | Could be pointed at and clicked like an object. | Tooltip only; no selection, order or ring. | The original's nebulae ignore the interface. |
