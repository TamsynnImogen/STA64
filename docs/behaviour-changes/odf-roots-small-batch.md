# PR #2515: unlisted specials, stored special orders, beam switch-off guard, input map keys and trade rally height

Evidence grade for every row: read from the executable, static (the Fleet Operations hooks and the Roots engine read
the same way, static, unless the row says otherwise).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| special button and the tech tree | FleetOps4, Fo4 | a special the tree does not list kept its button; requirements flagged `buttonHideUnavailable` were not asked | no button for a special the tree does not list as an object of its own, or while a flagged requirement of its entry is unmet for the owner; a granted weapon and the `wc_` hotkey still skip the test | the hooks' tree lookup gives no item, so not possible; the hooks' button test (hooks, static) |
| held special order unready on arrival | Sta2Classic, Fo3, FleetOps4, Fo4 | kept waiting in reach and fired once the reload, energy or ammunition allowed | spent on arrival: nothing fires, the order's follow-up runs. Reverses STA64's earlier "fires once ready" reading | the order path triggers once in reach and asks no readiness; the weapon's own update drops the shot |
| switch-off of a running beam or area effect (`toggleweapon`, `areacannon`, `areamissile`) | Sta2Classic, Fo3, FleetOps4, Fo4 | switched off at once | ignored while the reload its switch-on started still runs (the order is spent, the weapon stays on); acts at once after it, or with no shot delay | the weapon update drops a request while its shot timer runs; switching off does not reload it |
| input map mouse position and speed lines | Sta2Classic, Fo3, FleetOps4, Fo4 | a condition that never held, so the chord never became true | no condition, as an unknown key; as the block's last line, no chord | the engine's chord reader takes only discrete channels |
| input map key words starting with a digit | Sta2Classic, Fo3, FleetOps4, Fo4 | unknown key | the key at that place of the engine's key table (no key past its end) | the reader takes a number as the table place |
| input map key name `Key000` | Sta2Classic, Fo3, FleetOps4, Fo4 | a name for no key | unknown name | the engine's table has no such name |
| trading station default rally height | Sta2Classic, Fo3, FleetOps4, Fo4 | the station's origin height when it has no build list | the model's sphere-centre height, as a yard's | both rally routines start from the sphere centre |
