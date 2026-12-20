# PR #2352: Special weapon palette: mixed selections as in the original

Evidence grade: read from the executable and the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| special buttons of a selection | Sta2Classic, Fo3, FleetOps4, Fo4 | only the specials every selected unit has at the same sim slot | the selected craft's lists united place by place into the palette's own list (12 places stock, 55 Fleet Operations) | the engine merges each craft's list into the palette |
| same mode | Sta2Classic | every special its own button | a weapon with the class and ordnance of one already listed joins its button, within one craft and across the selection | the engine's mode test |
| same mode | Fo3, FleetOps4, Fo4 | every special its own button | as stock, and the `buttonSlot` value must match too | the hooks replace the mode test |
| choice dialog contents | Fo3, FleetOps4, Fo4 | the dialog's buttons were the craft's first list places, a same-mode weapon included | a weapon of a mode already in the craft's list takes no place, so it is not in the dialog either | the dialog is filled from the craft's list, which the mode test fills |
| first palette place | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft's seventh special (falls back into list place 0) had a button | no button in a single selection, or while the palette's place 0 is still free | the palette shows its list from the second place on |
| press on a mixed selection | Sta2Classic, Fo3, FleetOps4, Fo4 | one order at one slot for every selected unit | one order per distinct slot: every craft with a weapon of the mode that may fire it now, at its own first such weapon | the engine looks up each craft's own weapon of that mode |
| plain press with the weapon on somewhere | Sta2Classic, Fo3, FleetOps4, Fo4 | every unit toggled on its own (off ones switched on) | only the craft that have it on are ordered (switched off) | the button sends "off" when any giver is on |
| Shift with a press | Sta2Classic, Fo3, FleetOps4, Fo4 | no difference | switches on: only the craft that have it off are ordered | the button sends "on" with Shift |
| lit button | Sta2Classic | lit when any selected unit has it on | lit only when every craft with it has it on | stock draws a partly active button as an enabled one |
| every rule above | Native, Sta1Classic | the specials every unit shares, one order per slot | unchanged | no change asked there |
