# PR #1710: command palette flags and dest follow each game's rule

Evidence grade for every row: read from the executable, static (stock Armada
II, both Fleet Operations hooks, the Roots engine; one rule for the whole
Armada II family, only the data differs). Not measured in game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transporter` | Sta2Classic, Fo3, FleetOps4, Fo4 | the sim refused a transport order from a unit with `transporter = 0` | the sim takes the order; the flag gates only the player's palette (stock HUD by the command's source, STA64 HUD by the flag) | the original's order path has no reader of the flag |
| `transporter` (sim gate) | Native | the sim refused a transport order from a unit with `transporter = 0` | the sim takes the order; the player's palette still hides the command for such a unit (STA64 HUD by the flag) | one sim rule for all profiles: the flag is a palette gate; a script or computer player order is no longer refused for it (STA64's AI issues none) |
| `transporter` absent (STA64 HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | an original ODF without the key could transport (any crewed unit) | the palette does not offer transport | the engine's default for the flag is off |
| `facility`, `has_crew` (recrew) | Sta2Classic, Fo3, FleetOps4, Fo4 | stations only; an absent key counted as on | any ship or station with both keys 1; absent is off | the engine makes the recrew helper only when both flags are set, on any ship or station |
| orders, formations and AI menu openers (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | shown when a command inside the menu passed for the selection | orders: any selected unit has `ship` or `facility`; formations: the first selected unit has `ship`; AI: any selected unit has `alert` | the engine opens these menus by fixed rules, not by their contents |
| command key with a target (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | always armed the pick, waiting for a click | gives the order at once when the object under the cursor has a flag the command's `dest` names (empty space counts as `spatial_object`); a command without a target goes out at once | the engine's execute check on a key press |
| unknown names in `source` / `sourceNot` | Sta2Classic, Fo3, FleetOps4, Fo4 | counted as a flag that is off (a `source` name made the command unavailable) | ignored | the engine drops names it does not know when it reads the lists |
| object with no flag at all | Sta2Classic, Fo3, FleetOps4, Fo4 | got every command with an empty source list | gets no command unless the command names a `sourceNot` | the engine's availability check |
| `show_sw_autonomy` default | Sta2Classic, Fo3, FleetOps4, Fo4 | on with any fraction of `maxSpecialEnergy` | on with at least one whole point | the engine reads the key as an integer |
| `alert` default | Sta2Classic, Fo3, FleetOps4, Fo4 | on for producer classes except one | on for every producer class | the producer constructor defaults it to on |
