# PR #2539: Special-weapon buttons count only craft that may fire now

Evidence grade: read from the executable, static (and the hooks, static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buttonSlot` palette light | Sta2Classic | A special button lit only when every selected craft with the weapon's mode had it on, ready or not | It lights when every selected craft that may fire the weapon now has it on, and there is at least one; craft that may not fire now are left out | The stock palette counts only the craft that may fire the weapon now for the button state |
| `buttonSlot` palette light, `isToggledOn` | FleetOps4, Fo3, Fo4 | A button lit when any selected craft with the mode had it on or started toggled on, ready or not | Only craft that may fire the weapon now light it | The hooks count the same craft as the stock palette |
