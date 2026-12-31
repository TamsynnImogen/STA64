# PR #0000: Stop key and Controls page

Evidence grade: read from the executable, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a stop key the player chose, and S and Space where the input map gives none | Sta2Classic, Fo3, FleetOps4, Fo4 | every selected unit stopped and a producer lost its whole queue | the palette's stop command, as from the map's key: one selected unit needs the command's `source` flags, and a producer loses the build in work only | one rule for the command, whichever key gives it (decided 2026-12-31) |
| stop on a producer that builds | Sta2Classic, Fo3, FleetOps4, Fo4 | the build ended; the producer went on firing | it stops as well; the rest of its queue goes on | the command reaches the unit too |
| a command and the open menu | Sta2Classic, Fo3, FleetOps4, Fo4 | the menu stayed open | it closes. The alert, autonomy, buy, sell and recycle commands leave it | same switch in the palette |
| cancel and the open menu | Sta2Classic, Fo3, FleetOps4, Fo4 | closed the build menu only | closes any menu of the palette, under the same condition as before | same |
| `keymapLabel` | Sta1Classic | not read | the control of `Input.map` with that label builds the item, also at a yard at work; with an `Input.map` the items' `hotkeyLabel` keys on the build page no longer act | Armada I's build keys |
| the key for the next ship | FleetOps4 | W | left bracket | read from data: W is Roots' |
| Controls page: keys shown | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's default for every order but Stop | the input map's key for each order it gives one | it is the key that works |
| Controls page: S or Space for another action | all | refused until Stop was bound to something else | taken; Stop keeps the other one | STA64's own page: most games take Stop's key from their input map |
| Controls page: a key the map gives an order, or a special weapon | Sta2Classic, Fo3, FleetOps4, Fo4 | not noticed, except for Stop | refused for an order; told for a weapon | STA64's own page |
| a build key on a group, camera reset, view switch, strategic icon or Armada I rail key | all with build keys | both acted | the build only | STA64's own rule for its fixed keys, now for all of them |
