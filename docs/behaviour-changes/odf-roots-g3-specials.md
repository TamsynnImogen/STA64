# PR #2209: ODF: special-weapon buttons, toggles and resource weapons per game

Evidence grade for every row: read from the executable and the Fleet Operations hooks, static, unless the row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| button resource weapon (`resourceweapon` not always active for its owner) | Fo3, FleetOps4, Fo4, Native | never worked, no button | a special button; each press switches it on or off, and while on it pays its amounts | the hooks' resource weapon is a toggle button when not always active |
| `specialEnergyCost` on a resource weapon | Fo3, FleetOps4, Fo4, Native | ignored | charged from the carrier's special energy per second (whole for `oneTimeMode`); energy that would fall below zero pays nothing and switches a button off | the hooks charge it before each application |
| `oneTimeMode` on a button resource weapon | Fo3, FleetOps4, Fo4, Native | nothing | the lump on every tick while on and the energy lasts | the hooks' lump factor applies on every active tick (original quirk, kept) |
| resource weapon timing within a tick | Fo3, FleetOps4, Fo4, Native | a one-time lump was paid before the economy step, the per-second amounts after the trade step | both after the trade step, in unit and hardpoint order | the resource weapon class's per-tick routine in the hooks handles both (read from the hooks, static) |
| special-weapon list fill order | Fo3, FleetOps4, Fo4 (Sta2Classic too, with no content difference in stock A2) | replace weapons placed after every other special | every special placed in hardpoint order | the engine walks the craft's weapons in order |
| `buttonSlot` absent in the upgrade status match | Fo3, FleetOps4, Fo4 | 0 | 1 | the base weapon template sets 1 |
| choice dialog contents (`showChoiceDialog`) | Fo3, FleetOps4, Fo4 | replace specials without a target, in sim order | the first places of the special-weapon list (up to the bar's fixed count), in place order | the hooks fill the bar from the craft's special buttons |
| repeated special order switch-off | every profile | by class (regeneration, speed boost, area effect, self-destruct) | by the weapon's `toggle` (those classes force it on), plus the self-destruct countdown (measured) | the engine's special-attack handler reads the weapon's toggle flag |
| resource weapon counts as an attack weapon when `special` is unset | Fo3, FleetOps4, Fo4, Native | yes | no: every resource weapon is a special | the resource weapon class makes no attack |
| Native palette | Native | no resource weapon button | a button for a resource weapon that is not always active for the player and has a slot above zero | the button switches it |
