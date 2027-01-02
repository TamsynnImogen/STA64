# PR #3052: Hover bracket, unit tooltips and panel bars as in Fleet Operations and Roots

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Size of the bracket around the unit under the pointer | Fo3, FleetOps4, Fo4 | The shield's width times the selection effect's larger, outer factor: a tenth too large. | The shield's width times the fit (and `shieldScale` in Roots). Place, facing and the hull covering it are unchanged. | Measured in Roots on a station and a small ship; the same routine in the Armada II and Roots executables, static; the other two games inferred. |
| Hull and shield bars over a unit | Fo3, FleetOps4, Fo4 | 2 pixels high, the hull bar at the top of the unit's box. | 6 units of the HUD sheet's canvas high (about 5 pixels at 1080 lines), the hull bar 4 and the shield bar 12 units above the box. | Read from the hooks, static; measured in Roots at one window size, the scaling by the sheet inferred. |
| Tooltip over a unit | Fo3, FleetOps4, Fo4 | The unit's plain name, at once. | After `tooltipDelay` the name and the class's `unitName` (in FleetOps4 and Fo4 its `tooltip` text); after `verboseTooltipDelay` the name, the `tooltip` text and the `verboseTooltip` text below. | Read from the hooks, static; the verbose text measured in Roots. |
| Colours of the unit panel's and the group tiles' bars | Fo3, FleetOps4, Fo4 | Shields blue, hull green to red. | Shields green to red, hull blue to yellow. | Read from the hooks, static; measured in Roots. |
| A unit without shields in those bars | Fo3, FleetOps4, Fo4 | No bar in the shields' place. | The hull in both places. | Read from the hooks, static. |
| `specialEnergyDisplayMode` in the unit panel | Fo3, FleetOps4, Fo4 | Always a percentage. | The text of the mode, as in the info bar. | Read from the hooks, static; measured in Roots. |
| The words of `specialEnergyDisplayMode = 2` (ready, empty) | Fo3, FleetOps4, Fo4 | The info bar showed the string table's key. | The mounted game's own words. | The string table was not asked. |
